//! Sparziele und Rücklagentöpfe.
//!
//! Ein Sparziel hat einen Zielbetrag und meist ein Datum (Urlaub, neues Rad).
//! Eine Rücklage ist ein Topf für Kosten, die sicher kommen, nur nicht jeden
//! Monat (Autoreparatur, Geschenke). Der Notgroschen ist die Rücklage für
//! Notfälle. Der Stand ergibt sich aus den Ein- und Auszahlungen, die man von
//! Hand einträgt. Liegt das Geld auf einem bestimmten Konto, zeigt Finora, wie
//! viel davon schon verplant ist und wie viel frei.

use std::collections::HashMap;

use chrono::{Datelike, NaiveDate};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::{accounts, clean, forecast, new_id, now};
use crate::error::{FinoraError, Result};

const MAX_AMOUNT: i64 = 10_000_000_000;
/// Empfehlung für den Notgroschen in Monatsausgaben.
pub const EMERGENCY_MONTHS: i64 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalKind {
    /// Sparziel mit Zielbetrag
    Goal,
    /// Rücklage für unregelmäßige Kosten
    Reserve,
    /// Notgroschen
    Emergency,
}

impl GoalKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Goal => "goal",
            Self::Reserve => "reserve",
            Self::Emergency => "emergency",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "reserve" => Self::Reserve,
            "emergency" => Self::Emergency,
            _ => Self::Goal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalStatus {
    /// Abgeschlossen (von Hand)
    Done,
    /// Zielbetrag erreicht
    Reached,
    /// Mit der geplanten Sparrate rechtzeitig erreicht
    OnTrack,
    /// Mit der geplanten Sparrate zu spät oder gar nicht
    Behind,
    /// Kein Zielbetrag oder kein Plan
    Open,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GoalEntry {
    pub id: String,
    pub goal_id: String,
    pub date: String,
    /// Cent, positiv = Einzahlung, negativ = Auszahlung
    pub amount: i64,
    pub note: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Goal {
    pub id: String,
    pub name: String,
    pub kind: GoalKind,
    pub target_amount: Option<i64>,
    pub target_date: Option<String>,
    /// Geplante Sparrate pro Monat
    pub monthly: Option<i64>,
    pub account_id: Option<String>,
    pub note: Option<String>,
    pub done_at: Option<String>,
    pub created_at: String,
    // ---- abgeleitet ----
    pub saved: i64,
    /// Ein- minus Auszahlungen im laufenden Monat
    pub this_month: i64,
    pub remaining: Option<i64>,
    /// Fortschritt in Prozent (abgerundet, kann über 100 liegen)
    pub percent: Option<i64>,
    /// Monate bis zum Zieldatum, den laufenden mitgezählt, wenn in ihm noch nichts eingezahlt wurde
    pub months_left: Option<u32>,
    /// Nötige Sparrate pro Monat, um das Zieldatum zu schaffen
    pub needed_monthly: Option<i64>,
    /// Monat `YYYY-MM`, in dem das Ziel mit der geplanten Sparrate erreicht ist
    pub projected: Option<String>,
    pub status: GoalStatus,
    /// Neueste zuerst
    pub entries: Vec<GoalEntry>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct GoalInput {
    pub id: Option<String>,
    pub name: String,
    pub kind: Option<GoalKind>,
    pub target_amount: Option<i64>,
    pub target_date: Option<String>,
    pub monthly: Option<i64>,
    pub account_id: Option<String>,
    pub note: Option<String>,
    pub done: bool,
    /// Nur beim Anlegen: schon gespart (wird als erste Einzahlung eingetragen)
    pub initial: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct EntryInput {
    pub id: Option<String>,
    pub goal_id: String,
    pub date: String,
    pub amount: i64,
    pub note: Option<String>,
}

/// Wie viel vom Guthaben eines Kontos schon für Ziele verplant ist.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountShare {
    pub account_id: String,
    pub name: String,
    pub balance: i64,
    pub allocated: i64,
    /// Guthaben minus verplant; negativ = mehr verplant als vorhanden
    pub free: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Emergency {
    /// Durchschnittliche Ausgaben pro Monat (positiv)
    pub monthly_expense: i64,
    /// Volle Monate, aus denen der Durchschnitt stammt (0–3)
    pub months_used: u32,
    /// Empfohlener Notgroschen
    pub suggested: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Goals {
    pub goals: Vec<Goal>,
    pub accounts: Vec<AccountShare>,
    /// Summe aller offenen Töpfe
    pub saved: i64,
    /// Geplante Sparraten pro Monat (offene Töpfe)
    pub monthly: i64,
    /// Diesen Monat eingezahlt (offene Töpfe)
    pub this_month: i64,
    pub emergency: Emergency,
}

const SELECT: &str = "
    SELECT id, name, kind, target_amount, target_date, monthly, account_id, note, done_at,
           created_at
    FROM goals WHERE deleted_at IS NULL";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Goal> {
    Ok(Goal {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: GoalKind::parse(&r.get::<_, String>(2)?),
        target_amount: r.get(3)?,
        target_date: r.get(4)?,
        monthly: r.get(5)?,
        account_id: r.get(6)?,
        note: r.get(7)?,
        done_at: r.get(8)?,
        created_at: r.get(9)?,
        saved: 0,
        this_month: 0,
        remaining: None,
        percent: None,
        months_left: None,
        needed_monthly: None,
        projected: None,
        status: GoalStatus::Open,
        entries: Vec::new(),
    })
}

fn parse(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

/// Monatsnummer seit Jahr 0, damit sich Monate einfach abziehen lassen.
fn month_index(d: NaiveDate) -> i64 {
    i64::from(d.year()) * 12 + i64::from(d.month0())
}

fn ceil_div(a: i64, b: i64) -> i64 {
    (a + b - 1) / b
}

/// Leitet Stand, Fortschritt und Plan aus den Buchungen ab.
pub fn derive(mut g: Goal, entries: Vec<GoalEntry>, today: NaiveDate) -> Goal {
    let current = today.format("%Y-%m").to_string();
    g.saved = entries.iter().map(|e| e.amount).sum();
    g.this_month = entries
        .iter()
        .filter(|e| e.date.starts_with(&current))
        .map(|e| e.amount)
        .sum();
    g.entries = entries;
    let paid_this_month = g.this_month > 0;
    g.remaining = g.target_amount.map(|t| (t - g.saved).max(0));
    g.percent = g
        .target_amount
        .filter(|t| *t > 0)
        .map(|t| g.saved.max(0) * 100 / t);
    let target_month = g.target_date.as_deref().and_then(parse).map(month_index);
    let now_month = month_index(today);
    g.months_left = target_month.map(|t| {
        let left = (t - now_month).max(0) + i64::from(!paid_this_month);
        left as u32
    });
    let remaining = g.remaining.unwrap_or(0);
    if remaining > 0 {
        if let Some(left) = g.months_left {
            g.needed_monthly = Some(ceil_div(remaining, i64::from(left.max(1))));
        }
        if let Some(rate) = g.monthly.filter(|m| *m > 0) {
            // Erste Rate in diesem Monat, wenn noch nichts eingezahlt wurde
            let first = now_month + i64::from(paid_this_month);
            let reached = first + ceil_div(remaining, rate) - 1;
            g.projected = Some(format!("{:04}-{:02}", reached / 12, reached % 12 + 1));
        }
    }
    g.status = if g.done_at.is_some() {
        GoalStatus::Done
    } else if g.target_amount.is_some() && remaining == 0 {
        GoalStatus::Reached
    } else if g.target_amount.is_none() {
        GoalStatus::Open
    } else {
        match (&g.projected, target_month) {
            (Some(p), Some(t)) => {
                let p = NaiveDate::parse_from_str(&format!("{p}-01"), "%Y-%m-%d")
                    .map(month_index)
                    .unwrap_or(i64::MAX);
                if p <= t {
                    GoalStatus::OnTrack
                } else {
                    GoalStatus::Behind
                }
            }
            (Some(_), None) => GoalStatus::OnTrack,
            (None, Some(_)) => GoalStatus::Behind,
            (None, None) => GoalStatus::Open,
        }
    };
    g
}

fn entries_by_goal(conn: &Connection) -> Result<HashMap<String, Vec<GoalEntry>>> {
    let mut stmt = conn.prepare(
        "SELECT id, goal_id, date, amount, note, created_at FROM goal_entries
         WHERE deleted_at IS NULL ORDER BY date DESC, created_at DESC",
    )?;
    let mut out: HashMap<String, Vec<GoalEntry>> = HashMap::new();
    let rows = stmt.query_map([], |r| {
        Ok(GoalEntry {
            id: r.get(0)?,
            goal_id: r.get(1)?,
            date: r.get(2)?,
            amount: r.get(3)?,
            note: r.get(4)?,
            created_at: r.get(5)?,
        })
    })?;
    for e in rows {
        let e = e?;
        out.entry(e.goal_id.clone()).or_default().push(e);
    }
    Ok(out)
}

fn rank(s: GoalStatus) -> u8 {
    match s {
        GoalStatus::Behind => 0,
        GoalStatus::OnTrack | GoalStatus::Open => 1,
        GoalStatus::Reached => 2,
        GoalStatus::Done => 3,
    }
}

/// Alle Töpfe mit Kontenaufteilung und Notgroschen-Empfehlung.
pub fn list(conn: &Connection, today: NaiveDate) -> Result<Goals> {
    let mut entries = entries_by_goal(conn)?;
    let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY created_at"))?;
    let rows = stmt
        .query_map([], from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut goals: Vec<Goal> = rows
        .into_iter()
        .map(|g| {
            let e = entries.remove(&g.id).unwrap_or_default();
            derive(g, e, today)
        })
        .collect();
    // Notgroschen zuerst, dann was Aufmerksamkeit braucht, Erledigtes zuletzt
    goals.sort_by_key(|g| {
        (
            g.status == GoalStatus::Done,
            g.kind != GoalKind::Emergency,
            rank(g.status),
        )
    });
    let open: Vec<&Goal> = goals.iter().filter(|g| g.done_at.is_none()).collect();
    let saved = open.iter().map(|g| g.saved).sum();
    let monthly = open.iter().filter_map(|g| g.monthly).sum();
    let this_month = open.iter().map(|g| g.this_month).sum();

    let mut allocated: HashMap<&str, i64> = HashMap::new();
    for g in &open {
        if let Some(a) = g.account_id.as_deref() {
            *allocated.entry(a).or_default() += g.saved.max(0);
        }
    }
    let accounts = accounts::list(conn)?
        .into_iter()
        .filter_map(|a| {
            let used = *allocated.get(a.id.as_str())?;
            Some(AccountShare {
                free: a.balance - used,
                account_id: a.id,
                name: a.name,
                balance: a.balance,
                allocated: used,
            })
        })
        .collect();

    let (_, expense, months_used) = forecast::averages(conn, today)?;
    let monthly_expense = -expense;
    Ok(Goals {
        goals,
        accounts,
        saved,
        monthly,
        this_month,
        emergency: Emergency {
            monthly_expense,
            months_used,
            suggested: round_up(monthly_expense * EMERGENCY_MONTHS, 10_000),
        },
    })
}

/// Auf volle `step` Cent aufrunden (für runde Empfehlungen).
fn round_up(v: i64, step: i64) -> i64 {
    if v <= 0 { 0 } else { ceil_div(v, step) * step }
}

pub fn get(conn: &Connection, id: &str, today: NaiveDate) -> Result<Goal> {
    let g = conn
        .query_row(&format!("{SELECT} AND id = ?1"), params![id], from_row)
        .optional()?
        .ok_or(FinoraError::NotFound)?;
    let entries = entries_by_goal(conn)?.remove(id).unwrap_or_default();
    Ok(derive(g, entries, today))
}

fn amount(v: Option<i64>, field: &'static str) -> Result<Option<i64>> {
    match v.filter(|v| *v != 0) {
        Some(v) if !(0..=MAX_AMOUNT).contains(&v) => Err(FinoraError::Invalid(field)),
        v => Ok(v),
    }
}

pub fn save(conn: &Connection, input: GoalInput, today: NaiveDate) -> Result<Goal> {
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(FinoraError::Invalid("name"));
    }
    let kind = input.kind.unwrap_or(GoalKind::Goal);
    let target = amount(input.target_amount, "target")?;
    if kind == GoalKind::Goal && target.is_none() {
        return Err(FinoraError::Invalid("target"));
    }
    let monthly = amount(input.monthly, "amount")?;
    let initial = amount(input.initial, "amount")?;
    let target_date = clean(input.target_date);
    if target_date.as_deref().is_some_and(|d| parse(d).is_none()) {
        return Err(FinoraError::Invalid("date"));
    }
    let account = clean(input.account_id);
    if let Some(a) = &account {
        accounts::get(conn, a).map_err(|_| FinoraError::Invalid("account"))?;
    }
    let note = clean(input.note);
    let ts = now();
    let id = match input.id.as_deref().filter(|s| !s.is_empty()) {
        Some(id) => {
            let before = get(conn, id, today)?;
            let done_at = match (input.done, before.done_at) {
                (true, Some(d)) => Some(d),
                (true, None) => Some(today.to_string()),
                (false, _) => None,
            };
            conn.execute(
                "UPDATE goals SET name = ?2, kind = ?3, target_amount = ?4, target_date = ?5,
                        monthly = ?6, account_id = ?7, note = ?8, done_at = ?9, updated_at = ?10
                 WHERE id = ?1 AND deleted_at IS NULL",
                params![
                    id,
                    name,
                    kind.as_str(),
                    target,
                    target_date,
                    monthly,
                    account,
                    note,
                    done_at,
                    ts
                ],
            )?;
            id.to_string()
        }
        None => {
            let id = new_id()?;
            let tx = conn.unchecked_transaction()?;
            tx.execute(
                "INSERT INTO goals (id, name, kind, target_amount, target_date, monthly,
                        account_id, note, done_at, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?10)",
                params![
                    id,
                    name,
                    kind.as_str(),
                    target,
                    target_date,
                    monthly,
                    account,
                    note,
                    input.done.then(|| today.to_string()),
                    ts
                ],
            )?;
            if let Some(amount) = initial {
                tx.execute(
                    "INSERT INTO goal_entries (id, goal_id, date, amount, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                    params![new_id()?, id, today.to_string(), amount, ts],
                )?;
            }
            tx.commit()?;
            id
        }
    };
    get(conn, &id, today)
}

/// Löscht einen Topf samt seinen Ein- und Auszahlungen (weich).
pub fn delete(conn: &Connection, id: &str) -> Result<()> {
    let ts = now();
    let tx = conn.unchecked_transaction()?;
    let n = tx.execute(
        "UPDATE goals SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, ts],
    )?;
    if n == 0 {
        return Err(FinoraError::NotFound);
    }
    tx.execute(
        "UPDATE goal_entries SET deleted_at = ?2, updated_at = ?2
         WHERE goal_id = ?1 AND deleted_at IS NULL",
        params![id, ts],
    )?;
    tx.commit()?;
    Ok(())
}

/// Trägt eine Ein- oder Auszahlung ein oder ändert sie. Ein Topf kann nicht
/// unter null fallen.
pub fn save_entry(conn: &Connection, input: EntryInput, today: NaiveDate) -> Result<Goal> {
    let goal = get(conn, &input.goal_id, today)?;
    if input.amount == 0 || input.amount.abs() > MAX_AMOUNT {
        return Err(FinoraError::Invalid("amount"));
    }
    let date = input.date.trim().to_string();
    if parse(&date).is_none() {
        return Err(FinoraError::Invalid("date"));
    }
    let id = input.id.filter(|s| !s.is_empty());
    let previous = id
        .as_deref()
        .map(|id| {
            goal.entries
                .iter()
                .find(|e| e.id == id)
                .map(|e| e.amount)
                .ok_or(FinoraError::NotFound)
        })
        .transpose()?
        .unwrap_or(0);
    if goal.saved - previous + input.amount < 0 {
        return Err(FinoraError::Invalid("withdrawal"));
    }
    let note = clean(input.note);
    let ts = now();
    match id {
        Some(id) => {
            conn.execute(
                "UPDATE goal_entries SET date = ?2, amount = ?3, note = ?4, updated_at = ?5
                 WHERE id = ?1 AND deleted_at IS NULL",
                params![id, date, input.amount, note, ts],
            )?;
        }
        None => {
            conn.execute(
                "INSERT INTO goal_entries (id, goal_id, date, amount, note, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
                params![new_id()?, goal.id, date, input.amount, note, ts],
            )?;
        }
    }
    get(conn, &goal.id, today)
}

/// Löscht eine Ein- oder Auszahlung und gibt den Topf danach zurück.
pub fn delete_entry(conn: &Connection, id: &str, today: NaiveDate) -> Result<Goal> {
    let goal_id: String = conn
        .query_row(
            "SELECT goal_id FROM goal_entries WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or(FinoraError::NotFound)?;
    let goal = get(conn, &goal_id, today)?;
    let amount = goal
        .entries
        .iter()
        .find(|e| e.id == id)
        .map_or(0, |e| e.amount);
    if goal.saved - amount < 0 {
        return Err(FinoraError::Invalid("withdrawal"));
    }
    conn.execute(
        "UPDATE goal_entries SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1",
        params![id, now()],
    )?;
    get(conn, &goal_id, today)
}

/// Beim Löschen eines Kontos: Töpfe bleiben, hängen aber an keinem Konto mehr.
pub fn unlink_account(conn: &Connection, account_id: &str) -> Result<()> {
    conn.execute(
        "UPDATE goals SET account_id = NULL WHERE account_id = ?1",
        params![account_id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::accounts::AccountInput;
    use crate::ledger::transactions::{self, TxInput};

    fn d(s: &str) -> NaiveDate {
        parse(s).unwrap()
    }

    fn input(name: &str) -> GoalInput {
        GoalInput {
            name: name.into(),
            target_amount: Some(120_000),
            ..Default::default()
        }
    }

    fn pay(conn: &Connection, goal: &str, date: &str, amount: i64) -> Goal {
        save_entry(
            conn,
            EntryInput {
                goal_id: goal.into(),
                date: date.into(),
                amount,
                ..Default::default()
            },
            d("2026-12-19"),
        )
        .unwrap()
    }

    #[test]
    fn goal_with_date_and_rate() {
        let (_d, conn) = crate::db::test_conn();
        let today = d("2026-12-19");
        // 1.200 € bis Juni 2027, 200 € schon da, 150 € pro Monat geplant
        let g = save(
            &conn,
            GoalInput {
                target_date: Some("2027-06-30".into()),
                monthly: Some(15_000),
                initial: Some(20_000),
                ..input("Urlaub")
            },
            today,
        )
        .unwrap();
        assert_eq!(g.saved, 20_000);
        assert_eq!(g.this_month, 20_000);
        assert_eq!(g.remaining, Some(100_000));
        assert_eq!(g.percent, Some(16));
        // Dezember ist bezahlt: Januar bis Juni bleiben
        assert_eq!(g.months_left, Some(6));
        assert_eq!(g.needed_monthly, Some(16_667));
        // 1.000 € / 150 € = 7 Raten ab Januar → Juli: zu spät
        assert_eq!(g.projected.as_deref(), Some("2027-07"));
        assert_eq!(g.status, GoalStatus::Behind);

        // Mit 200 € pro Monat klappt es
        let g = save(
            &conn,
            GoalInput {
                id: Some(g.id.clone()),
                target_date: Some("2027-06-30".into()),
                monthly: Some(20_000),
                ..input("Urlaub")
            },
            today,
        )
        .unwrap();
        assert_eq!(g.saved, 20_000, "Anfangsbetrag nur beim Anlegen");
        assert_eq!(g.projected.as_deref(), Some("2027-05"));
        assert_eq!(g.status, GoalStatus::OnTrack);

        let g = pay(&conn, &g.id, "2026-12-20", 100_000);
        assert_eq!(g.status, GoalStatus::Reached);
        assert_eq!(g.percent, Some(100));
        assert_eq!(g.needed_monthly, None);
        assert_eq!(g.entries.len(), 2);
    }

    #[test]
    fn current_month_counts_until_paid() {
        let (_d, conn) = crate::db::test_conn();
        let today = d("2026-12-19");
        let g = save(
            &conn,
            GoalInput {
                target_date: Some("2027-05-31".into()),
                monthly: Some(20_000),
                ..input("Rad")
            },
            today,
        )
        .unwrap();
        // Dezember bis Mai = 6 Monate
        assert_eq!(g.months_left, Some(6));
        assert_eq!(g.needed_monthly, Some(20_000));
        assert_eq!(g.projected.as_deref(), Some("2027-05"));
        assert_eq!(g.status, GoalStatus::OnTrack);
    }

    #[test]
    fn reserve_without_target_and_withdrawals() {
        let (_d, conn) = crate::db::test_conn();
        let today = d("2026-12-19");
        let g = save(
            &conn,
            GoalInput {
                name: "Auto".into(),
                kind: Some(GoalKind::Reserve),
                monthly: Some(5_000),
                ..Default::default()
            },
            today,
        )
        .unwrap();
        assert_eq!(g.status, GoalStatus::Open);
        assert_eq!(g.percent, None);
        pay(&conn, &g.id, "2026-11-01", 30_000);
        let g = pay(&conn, &g.id, "2026-12-05", -10_000);
        assert_eq!(g.saved, 20_000);
        assert_eq!(g.this_month, -10_000);

        // Mehr abheben als drin ist, geht nicht
        let err = save_entry(
            &conn,
            EntryInput {
                goal_id: g.id.clone(),
                date: "2026-12-10".into(),
                amount: -30_000,
                ..Default::default()
            },
            today,
        )
        .unwrap_err();
        assert!(err.to_string().contains("withdrawal"));

        // Einzahlung löschen, die die Auszahlung deckt, geht auch nicht
        let first = g.entries.iter().find(|e| e.amount == 30_000).unwrap();
        assert!(
            delete_entry(&conn, &first.id, today)
                .unwrap_err()
                .to_string()
                .contains("withdrawal")
        );
        let out = g.entries.iter().find(|e| e.amount < 0).unwrap();
        let g = delete_entry(&conn, &out.id, today).unwrap();
        assert_eq!(g.saved, 30_000);

        // Ändern einer Buchung
        let e = g.entries[0].clone();
        let g = save_entry(
            &conn,
            EntryInput {
                id: Some(e.id),
                goal_id: g.id.clone(),
                date: e.date,
                amount: 25_000,
                note: Some("korrigiert".into()),
            },
            today,
        )
        .unwrap();
        assert_eq!(g.saved, 25_000);
        assert_eq!(g.entries[0].note.as_deref(), Some("korrigiert"));
    }

    #[test]
    fn accounts_and_emergency() {
        let (_d, conn) = crate::db::test_conn();
        let today = d("2026-12-19");
        let giro = accounts::save(
            &conn,
            AccountInput {
                name: "Giro".into(),
                opening_balance: Some(500_000),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
        let savings = accounts::save(
            &conn,
            AccountInput {
                name: "Tagesgeld".into(),
                opening_balance: Some(300_000),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
        for m in ["2026-09", "2026-10", "2026-11"] {
            transactions::save_manual(
                &conn,
                TxInput {
                    account_id: giro.clone(),
                    booking_date: format!("{m}-03"),
                    amount: -123_400,
                    counterparty: Some("Miete".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        }
        let notgroschen = save(
            &conn,
            GoalInput {
                name: "Notgroschen".into(),
                kind: Some(GoalKind::Emergency),
                target_amount: Some(370_200),
                account_id: Some(savings.clone()),
                initial: Some(250_000),
                ..Default::default()
            },
            today,
        )
        .unwrap();
        save(
            &conn,
            GoalInput {
                account_id: Some(savings.clone()),
                initial: Some(80_000),
                ..input("Urlaub")
            },
            today,
        )
        .unwrap();
        let done = save(
            &conn,
            GoalInput {
                account_id: Some(savings.clone()),
                initial: Some(10_000),
                done: true,
                ..input("Alt")
            },
            today,
        )
        .unwrap();
        assert_eq!(done.status, GoalStatus::Done);
        assert_eq!(done.done_at.as_deref(), Some("2026-12-19"));

        let all = list(&conn, today).unwrap();
        assert_eq!(all.goals[0].id, notgroschen.id, "Notgroschen zuerst");
        assert_eq!(all.goals.last().unwrap().id, done.id, "Erledigtes zuletzt");
        assert_eq!(all.saved, 330_000);
        assert_eq!(all.accounts.len(), 1);
        let share = &all.accounts[0];
        assert_eq!(share.account_id, savings);
        assert_eq!(share.allocated, 330_000);
        assert_eq!(share.free, -30_000, "mehr verplant als vorhanden");
        assert_eq!(all.emergency.monthly_expense, 123_400);
        assert_eq!(all.emergency.months_used, 3);
        assert_eq!(all.emergency.suggested, 380_000);

        // Konto gelöscht: Topf bleibt ohne Konto
        accounts::delete(&conn, &savings).unwrap();
        assert_eq!(get(&conn, &notgroschen.id, today).unwrap().account_id, None);

        delete(&conn, &notgroschen.id).unwrap();
        assert_eq!(list(&conn, today).unwrap().goals.len(), 2);
    }

    #[test]
    fn validation() {
        let (_d, conn) = crate::db::test_conn();
        let today = d("2026-12-19");
        let err = |i: GoalInput| save(&conn, i, today).unwrap_err().to_string();
        assert!(err(input(" ")).contains("name"));
        assert!(
            err(GoalInput {
                target_amount: None,
                ..input("x")
            })
            .contains("target")
        );
        assert!(
            err(GoalInput {
                target_amount: Some(-5),
                ..input("x")
            })
            .contains("target")
        );
        assert!(
            err(GoalInput {
                target_date: Some("30.06.2027".into()),
                ..input("x")
            })
            .contains("date")
        );
        assert!(
            err(GoalInput {
                account_id: Some("fehlt".into()),
                ..input("x")
            })
            .contains("account")
        );
        let g = save(&conn, input("x"), today).unwrap();
        let entry = |amount: i64, date: &str| {
            save_entry(
                &conn,
                EntryInput {
                    goal_id: g.id.clone(),
                    date: date.into(),
                    amount,
                    ..Default::default()
                },
                today,
            )
            .unwrap_err()
            .to_string()
        };
        assert!(entry(0, "2026-12-01").contains("amount"));
        assert!(entry(100, "gestern").contains("date"));
    }
}
