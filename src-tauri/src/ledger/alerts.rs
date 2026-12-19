//! Warnungen: drohender Dispo, Budgets, ungewöhnlich hohe Ausgaben, doppelte
//! Abbuchungen, Preiserhöhungen und Kündigungsfristen.
//!
//! Warnungen werden bei jeder Abfrage neu berechnet. Jede hat einen festen
//! Schlüssel; ausgeblendete Schlüssel stehen in `alerts_dismissed`.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, Days, Months, NaiveDate};
use rusqlite::{Connection, params};
use serde::Serialize;

use super::budgets::{self, Status};
use super::commitments;
use super::contracts::{self, Contract};
use super::forecast;
use super::plans;
use super::recurring::name_key;
use super::{fold, now};
use crate::error::Result;

/// Zeitraum, in dem Buchungen auf Auffälligkeiten geprüft werden.
const RECENT_DAYS: u64 = 30;
/// Vorausschau für den Dispo.
const OVERDRAFT_DAYS: u64 = 30;
/// Kündigungsfristen in so vielen Tagen sind dringend.
const URGENT_DAYS: i64 = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Danger,
    Warn,
    Info,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Overdraft,
    Budget,
    Unusual,
    Duplicate,
    Price,
    Cancel,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Alert {
    pub key: String,
    pub kind: Kind,
    pub level: Level,
    /// Datum, um das es geht (Buchung, Frist, tiefster Stand)
    pub date: String,
    /// Konto-, Vertrags- oder Empfängername; bei Budgets die Kategorie-ID
    pub name: String,
    /// Betrag in Cent (z. B. Abbuchung, tiefster Stand, ausgegeben)
    pub amount: i64,
    /// Vergleichswert (üblicher Betrag, alter Preis, Budget, Dispo-Rahmen)
    pub other: Option<i64>,
    /// Betroffene Buchungen, Konten oder Verträge
    pub ids: Vec<String>,
}

struct Expense {
    id: String,
    account_id: String,
    date: NaiveDate,
    amount: i64,
    key: String,
    text: String,
    category_id: Option<String>,
    counterparty: String,
}

fn expenses(conn: &Connection, since: NaiveDate) -> Result<Vec<Expense>> {
    let mut stmt = conn.prepare(
        "SELECT t.id, t.account_id, t.booking_date, t.amount, COALESCE(t.counterparty, ''),
                COALESCE(t.purpose, ''), t.category_id
         FROM transactions t LEFT JOIN categories c ON c.id = t.category_id
         WHERE t.deleted_at IS NULL AND t.amount < 0 AND t.booking_date >= ?1
           AND COALESCE(c.kind, '') <> 'transfer' AND COALESCE(t.category_id, '') <> 'b-cash'
         ORDER BY t.booking_date, t.id",
    )?;
    let rows = stmt
        .query_map(params![since.to_string()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, Option<String>>(6)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, account_id, date, amount, cp, purpose, category_id)| {
            Some(Expense {
                id,
                account_id,
                date: NaiveDate::parse_from_str(&date, "%Y-%m-%d").ok()?,
                amount,
                key: name_key(&cp),
                text: format!("{} | {}", fold(&cp), fold(&purpose)),
                category_id,
                counterparty: if cp.trim().is_empty() {
                    purpose.trim().to_string()
                } else {
                    cp.trim().to_string()
                },
            })
        })
        .collect())
}

fn median(mut v: Vec<i64>) -> i64 {
    v.sort_unstable();
    v[v.len() / 2]
}

/// Ausgaben, die deutlich über dem Üblichen liegen: beim selben Empfänger
/// mindestens doppelt so hoch (und 20 € mehr), sonst in der Kategorie viermal
/// so hoch wie der Schnitt und mindestens 150 €.
fn unusual(all: &[Expense], contracts: &[Contract], recent: NaiveDate) -> Vec<Alert> {
    let patterns: Vec<String> = contracts
        .iter()
        .filter_map(|c| c.match_pattern.as_deref().map(fold))
        .filter(|p| p.chars().filter(|c| c.is_alphanumeric()).count() >= 2)
        .collect();
    let mut by_key: HashMap<&str, Vec<&Expense>> = HashMap::new();
    let mut by_cat: HashMap<&str, Vec<&Expense>> = HashMap::new();
    for e in all {
        if e.key.len() >= 2 {
            by_key.entry(&e.key).or_default().push(e);
        }
        if let Some(c) = &e.category_id {
            by_cat.entry(c).or_default().push(e);
        }
    }
    let mut out = Vec::new();
    for e in all.iter().filter(|e| e.date >= recent) {
        // Verträge (z. B. Jahresbeiträge) sind bekannt und nicht ungewöhnlich.
        if patterns.iter().any(|p| e.text.contains(p.as_str())) {
            continue;
        }
        let amount = -e.amount;
        let same: Vec<i64> = by_key
            .get(e.key.as_str())
            .map(|v| {
                v.iter()
                    .filter(|x| x.id != e.id && x.date < e.date)
                    .map(|x| -x.amount)
                    .collect()
            })
            .unwrap_or_default();
        let usual = if same.len() >= 3 {
            let m = median(same);
            (amount >= 2 * m && amount - m >= 2_000).then_some(m)
        } else {
            let six = e.date.checked_sub_months(Months::new(6)).unwrap_or(e.date);
            let cat: Vec<i64> = e
                .category_id
                .as_deref()
                .and_then(|c| by_cat.get(c))
                .map(|v| {
                    v.iter()
                        .filter(|x| x.id != e.id && x.date >= six)
                        .map(|x| -x.amount)
                        .collect()
                })
                .unwrap_or_default();
            if cat.len() >= 5 && amount >= 15_000 {
                let avg = cat.iter().sum::<i64>() / cat.len() as i64;
                (amount >= 4 * avg).then_some(avg)
            } else {
                None
            }
        };
        if let Some(usual) = usual {
            out.push(Alert {
                key: format!("unusual|{}", e.id),
                kind: Kind::Unusual,
                level: Level::Warn,
                date: e.date.to_string(),
                name: e.counterparty.clone(),
                amount: e.amount,
                other: Some(-usual),
                ids: vec![e.id.clone()],
            });
        }
    }
    out
}

/// Gleicher Betrag an denselben Empfänger vom selben Konto innerhalb von drei Tagen.
fn duplicates(all: &[Expense], recent: NaiveDate) -> Vec<Alert> {
    let mut groups: HashMap<(&str, i64, &str), Vec<&Expense>> = HashMap::new();
    for e in all
        .iter()
        .filter(|e| e.date >= recent && e.amount <= -500 && e.key.len() >= 2)
    {
        groups
            .entry((&e.account_id, e.amount, &e.key))
            .or_default()
            .push(e);
    }
    let mut out = Vec::new();
    for list in groups.values() {
        for pair in list.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if (b.date - a.date).num_days() <= 3 {
                out.push(Alert {
                    key: format!("duplicate|{}|{}", a.id, b.id),
                    kind: Kind::Duplicate,
                    level: Level::Warn,
                    date: b.date.to_string(),
                    name: b.counterparty.clone(),
                    amount: b.amount,
                    other: None,
                    ids: vec![a.id.clone(), b.id.clone()],
                });
            }
        }
    }
    out
}

fn dismissed(conn: &Connection) -> Result<HashSet<String>> {
    let mut stmt = conn.prepare("SELECT key FROM alerts_dismissed")?;
    let keys = stmt
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<HashSet<String>>>()?;
    Ok(keys)
}

/// Alle aktuellen Warnungen, wichtigste zuerst.
pub fn list(conn: &Connection, today: NaiveDate) -> Result<Vec<Alert>> {
    let mut out = Vec::new();

    for low in forecast::account_lows(conn, OVERDRAFT_DAYS, today)? {
        let beyond = low.overdraft_limit.is_none_or(|l| low.lowest < -l);
        out.push(Alert {
            key: format!("overdraft|{}|{}", low.account_id, low.date),
            kind: Kind::Overdraft,
            level: if beyond { Level::Danger } else { Level::Warn },
            date: low.date,
            name: low.name,
            amount: low.lowest,
            other: low.overdraft_limit,
            ids: vec![low.account_id],
        });
    }

    let month = today.format("%Y-%m").to_string();
    for b in budgets::list(conn, &month, today)? {
        let level = match b.status {
            Status::Over => Level::Danger,
            Status::Warn => Level::Warn,
            Status::Ok => continue,
        };
        out.push(Alert {
            key: format!("budget|{}|{month}|{:?}", b.category_id, b.status).to_lowercase(),
            kind: Kind::Budget,
            level,
            date: today.to_string(),
            name: b.category_id.clone(),
            amount: b.spent,
            other: Some(b.amount),
            ids: vec![b.id],
        });
    }

    let contract_list = contracts::list(conn, today)?;
    let plan_list = plans::list(conn, today)?;
    let summary = commitments::summarize(&contract_list, &plan_list, 0, today);
    for r in summary.reminders {
        out.push(Alert {
            key: format!("cancel|{}|{}", r.id, r.cancel_by),
            kind: Kind::Cancel,
            level: if r.days_left <= URGENT_DAYS {
                Level::Danger
            } else {
                Level::Warn
            },
            date: r.cancel_by,
            name: r.name,
            amount: r.days_left,
            other: None,
            ids: vec![r.id],
        });
    }
    for p in summary.price_changes {
        out.push(Alert {
            key: format!("price|{}|{}", p.id, p.date),
            kind: Kind::Price,
            level: Level::Info,
            date: p.date,
            name: p.name,
            amount: p.current,
            other: Some(p.previous),
            ids: vec![p.id],
        });
    }

    let recent = today
        .checked_sub_days(Days::new(RECENT_DAYS))
        .unwrap_or(today);
    let since = today
        .checked_sub_months(Months::new(12))
        .and_then(|d| d.with_day(1))
        .unwrap_or(today);
    let all = expenses(conn, since)?;
    out.extend(unusual(&all, &contract_list, recent));
    out.extend(duplicates(&all, recent));

    let hidden = dismissed(conn)?;
    out.retain(|a| !hidden.contains(&a.key));
    out.sort_by(|a, b| a.level.cmp(&b.level).then(b.date.cmp(&a.date)));
    Ok(out)
}

pub fn dismiss(conn: &Connection, key: &str) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO alerts_dismissed (key, created_at) VALUES (?1, ?2)",
        params![key, now()],
    )?;
    Ok(())
}

/// Ausgeblendete Warnungen wieder anzeigen.
pub fn reset(conn: &Connection) -> Result<usize> {
    Ok(conn.execute("DELETE FROM alerts_dismissed", [])?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::accounts::{self, AccountInput};
    use crate::ledger::transactions::{self, TxInput};

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn e(id: &str, date: &str, amount: i64, cp: &str, cat: Option<&str>) -> Expense {
        Expense {
            id: id.into(),
            account_id: "a".into(),
            date: d(date),
            amount,
            key: name_key(cp),
            text: format!("{} | ", fold(cp)),
            category_id: cat.map(Into::into),
            counterparty: cp.into(),
        }
    }

    #[test]
    fn unusual_by_merchant_and_category() {
        let all = vec![
            e("1", "2026-09-03", -6_000, "Stadtwerke", None),
            e("2", "2026-10-03", -6_200, "Stadtwerke", None),
            e("3", "2026-11-03", -5_900, "Stadtwerke", None),
            e("4", "2026-12-03", -18_000, "Stadtwerke", None),
            // Kategorie „Freizeit“: sonst um 30 €, jetzt 400 € bei einem neuen Händler
            e("5", "2026-08-10", -3_000, "Kino", Some("b-leisure")),
            e("6", "2026-09-10", -2_500, "Bowling", Some("b-leisure")),
            e("7", "2026-10-10", -3_500, "Kino", Some("b-leisure")),
            e("8", "2026-11-10", -3_000, "Zoo", Some("b-leisure")),
            e("9", "2026-11-20", -2_800, "Kino", Some("b-leisure")),
            e(
                "10",
                "2026-12-10",
                -40_000,
                "Konzertkasse",
                Some("b-leisure"),
            ),
            e("11", "2026-12-11", -9_000, "Theater", Some("b-leisure")),
        ];
        let found = unusual(&all, &[], d("2026-11-19"));
        let ids: Vec<_> = found.iter().map(|a| a.ids[0].as_str()).collect();
        assert_eq!(ids, vec!["4", "10"]);
        assert_eq!(found[0].other, Some(-6_000));
    }

    #[test]
    fn duplicates_within_three_days() {
        let all = vec![
            e("1", "2026-12-01", -4_999, "Amazon", None),
            e("2", "2026-12-03", -4_999, "Amazon", None),
            e("3", "2026-12-10", -4_999, "Amazon", None),
            e("4", "2026-12-04", -300, "Bäcker", None),
            e("5", "2026-12-04", -300, "Bäcker", None),
        ];
        let found = duplicates(&all, d("2026-11-19"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].key, "duplicate|1|2");
    }

    #[test]
    fn list_and_dismiss() {
        let (_d, conn) = crate::db::test_conn();
        let acc = accounts::save(
            &conn,
            AccountInput {
                name: "Giro".into(),
                opening_balance: Some(50_000),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
        let today = chrono::Local::now().date_naive();
        for days in [5, 4] {
            transactions::save_manual(
                &conn,
                TxInput {
                    account_id: acc.clone(),
                    booking_date: (today - Days::new(days)).to_string(),
                    amount: -2_999,
                    counterparty: Some("Online-Shop GmbH".into()),
                    ..Default::default()
                },
            )
            .unwrap();
        }
        let alerts = list(&conn, today).unwrap();
        let dup = alerts.iter().find(|a| a.kind == Kind::Duplicate).unwrap();
        assert_eq!(dup.amount, -2_999);
        dismiss(&conn, &dup.key).unwrap();
        assert!(
            list(&conn, today)
                .unwrap()
                .iter()
                .all(|a| a.kind != Kind::Duplicate)
        );
        assert_eq!(reset(&conn).unwrap(), 1);
    }
}
