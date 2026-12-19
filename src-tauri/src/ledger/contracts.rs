//! Verträge und Abos: Miete, Strom, Handy, Streaming, Versicherungen,
//! Daueraufträge, aber auch regelmäßige Einnahmen wie das Gehalt.
//!
//! Gespeichert wird, was der Nutzer bestätigt (Betrag, Rhythmus, Laufzeit,
//! Kündigungsfrist). Letzte Zahlung, Preisänderung und nächste Fälligkeit
//! leitet Finora aus den Buchungen ab, die zum Erkennungstext passen.

use chrono::{Days, Months, NaiveDate};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::recurring::{ContractKind, Interval};
use super::{accounts, categories, clean, fold, new_id, now};
use crate::error::{FinoraError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeUnit {
    Days,
    Weeks,
    Months,
}

impl NoticeUnit {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Days => "days",
            Self::Weeks => "weeks",
            Self::Months => "months",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "days" => Self::Days,
            "weeks" => Self::Weeks,
            _ => Self::Months,
        }
    }

    /// Datum, bis zu dem spätestens gekündigt werden muss.
    fn before(self, end: NaiveDate, value: u32) -> Option<NaiveDate> {
        match self {
            Self::Days => end.checked_sub_days(Days::new(value.into())),
            Self::Weeks => end.checked_sub_days(Days::new(7 * u64::from(value))),
            Self::Months => end.checked_sub_months(Months::new(value)),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contract {
    pub id: String,
    pub name: String,
    pub kind: ContractKind,
    pub account_id: Option<String>,
    pub category_id: Option<String>,
    /// Vereinbarter Betrag je Zahlung (Cent, negativ = Ausgabe)
    pub amount: i64,
    pub interval: Interval,
    /// Gespeicherte nächste Fälligkeit (nur nötig, solange es keine Buchung gibt)
    pub next_date: Option<String>,
    pub match_pattern: Option<String>,
    pub term_end: Option<String>,
    pub notice_value: Option<u32>,
    pub notice_unit: Option<NoticeUnit>,
    pub renewal_months: Option<u32>,
    pub note: Option<String>,
    pub ended_at: Option<String>,
    pub created_at: String,
    // ---- abgeleitet ----
    pub last_date: Option<String>,
    pub last_amount: Option<i64>,
    /// Betrag der Zahlung davor, wenn er anders war (Preisänderung)
    pub previous_amount: Option<i64>,
    /// Aktueller Betrag: letzte Zahlung, sonst der vereinbarte
    pub current_amount: i64,
    /// Auf einen Monat umgerechnet
    pub monthly: i64,
    /// Zahlungen in den letzten zwölf Monaten
    pub payments: i64,
    pub paid_last_year: i64,
    /// Nächste erwartete Zahlung (heute oder später)
    pub due_date: Option<String>,
    /// Aktuelles Laufzeitende (bei automatischer Verlängerung fortgeschrieben)
    pub current_term_end: Option<String>,
    /// Spätester Kündigungstermin für das aktuelle Laufzeitende
    pub cancel_by: Option<String>,
    pub active: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ContractInput {
    /// Leer = neu anlegen.
    pub id: Option<String>,
    pub name: String,
    pub kind: Option<ContractKind>,
    pub account_id: Option<String>,
    pub category_id: Option<String>,
    pub amount: i64,
    pub interval: Option<Interval>,
    pub next_date: Option<String>,
    pub match_pattern: Option<String>,
    pub term_end: Option<String>,
    pub notice_value: Option<u32>,
    pub notice_unit: Option<NoticeUnit>,
    pub renewal_months: Option<u32>,
    pub note: Option<String>,
    pub ended_at: Option<String>,
}

const SELECT: &str = "
    SELECT id, name, kind, account_id, category_id, amount, interval, next_date, match_pattern,
           term_end, notice_value, notice_unit, renewal_months, note, ended_at, created_at
    FROM contracts WHERE deleted_at IS NULL";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Contract> {
    let amount: i64 = r.get(5)?;
    let interval = Interval::parse(&r.get::<_, String>(6)?);
    Ok(Contract {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: ContractKind::parse(&r.get::<_, String>(2)?),
        account_id: r.get(3)?,
        category_id: r.get(4)?,
        amount,
        interval,
        next_date: r.get(7)?,
        match_pattern: r.get(8)?,
        term_end: r.get(9)?,
        notice_value: r.get(10)?,
        notice_unit: r
            .get::<_, Option<String>>(11)?
            .map(|s| NoticeUnit::parse(&s)),
        renewal_months: r.get(12)?,
        note: r.get(13)?,
        ended_at: r.get(14)?,
        created_at: r.get(15)?,
        last_date: None,
        last_amount: None,
        previous_amount: None,
        current_amount: amount,
        monthly: interval.monthly(amount),
        payments: 0,
        paid_last_year: 0,
        due_date: None,
        current_term_end: None,
        cancel_by: None,
        active: true,
    })
}

/// Eine Buchung zum Abgleich mit den Erkennungstexten.
#[derive(Debug, Clone)]
pub struct Booking {
    pub date: NaiveDate,
    pub amount: i64,
    text: String,
}

/// Buchungen der letzten 13 Monate (neueste zuerst).
pub fn bookings(conn: &Connection, today: NaiveDate) -> Result<Vec<Booking>> {
    let since = today.checked_sub_months(Months::new(13)).unwrap_or(today);
    let mut stmt = conn.prepare(
        "SELECT booking_date, amount, COALESCE(counterparty, ''), COALESCE(purpose, '')
         FROM transactions WHERE deleted_at IS NULL AND booking_date >= ?1
         ORDER BY booking_date DESC, created_at DESC",
    )?;
    let rows = stmt
        .query_map(params![since.to_string()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(date, amount, cp, purpose)| {
            Some(Booking {
                date: parse(&date)?,
                amount,
                text: format!("{} | {}", fold(&cp), fold(&purpose)),
            })
        })
        .collect())
}

fn parse(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

/// Ergänzt die abgeleiteten Felder.
pub fn derive(mut c: Contract, bookings: &[Booking], today: NaiveDate) -> Contract {
    let pattern = c.match_pattern.as_deref().map(fold).unwrap_or_default();
    let target = c.amount.abs().max(1);
    let matched: Vec<&Booking> = if pattern.chars().filter(|ch| ch.is_alphanumeric()).count() < 2 {
        Vec::new()
    } else {
        bookings
            .iter()
            .filter(|b| {
                (b.amount > 0) == (c.amount > 0)
                    && b.amount.abs() * 3 >= target
                    && b.amount.abs() <= target * 3
                    && b.text.contains(&pattern)
            })
            .collect()
    };
    let year_ago = today.checked_sub_months(Months::new(12)).unwrap_or(today);
    let recent: Vec<&&Booking> = matched.iter().filter(|b| b.date > year_ago).collect();
    c.payments = recent.len() as i64;
    c.paid_last_year = recent.iter().map(|b| b.amount).sum();
    if let Some(last) = matched.first() {
        c.last_date = Some(last.date.to_string());
        c.last_amount = Some(last.amount);
        c.current_amount = last.amount;
        c.previous_amount = matched
            .get(1)
            .filter(|p| p.amount != last.amount)
            .map(|p| p.amount);
    }
    c.monthly = c.interval.monthly(c.current_amount);

    let ended = c.ended_at.as_deref().and_then(parse);
    c.active = ended.is_none_or(|e| e > today);
    let anchor = match matched.first() {
        Some(last) => c.interval.step(last.date, 1),
        None => c.next_date.as_deref().and_then(parse),
    };
    c.due_date = anchor
        .and_then(|a| c.interval.next_on_or_after(a, today))
        .filter(|d| ended.is_none_or(|e| *d < e))
        .map(|d| d.to_string());

    if let Some(end) = c.term_end.as_deref().and_then(parse) {
        let mut current = Some(end);
        if let Some(months) = c.renewal_months.filter(|m| *m > 0) {
            let mut n = 0;
            while let Some(d) = current.filter(|d| *d < today) {
                n += 1;
                current = end.checked_add_months(Months::new(months * n));
                if n > 1200 || current.is_some_and(|x| x <= d) {
                    current = None;
                }
            }
        } else if end < today {
            current = None;
        }
        c.current_term_end = current.map(|d| d.to_string());
        if let (Some(end), Some(value), Some(unit)) = (current, c.notice_value, c.notice_unit) {
            c.cancel_by = unit.before(end, value).map(|d| d.to_string());
        }
    }
    if !c.active {
        c.due_date = None;
        c.cancel_by = None;
    }
    c
}

pub fn list(conn: &Connection, today: NaiveDate) -> Result<Vec<Contract>> {
    let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY name COLLATE NOCASE"))?;
    let rows = stmt
        .query_map([], from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let b = bookings(conn, today)?;
    Ok(rows.into_iter().map(|c| derive(c, &b, today)).collect())
}

pub fn get(conn: &Connection, id: &str, today: NaiveDate) -> Result<Contract> {
    let c = conn
        .query_row(&format!("{SELECT} AND id = ?1"), params![id], from_row)
        .optional()?
        .ok_or(FinoraError::NotFound)?;
    Ok(derive(c, &bookings(conn, today)?, today))
}

fn date(s: Option<String>) -> Result<Option<String>> {
    match clean(s) {
        Some(d) if parse(&d).is_none() => Err(FinoraError::Invalid("date")),
        other => Ok(other),
    }
}

pub fn save(conn: &Connection, input: ContractInput, today: NaiveDate) -> Result<Contract> {
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(FinoraError::Invalid("name"));
    }
    if input.amount == 0 || input.amount.abs() > 10_000_000_000 {
        return Err(FinoraError::Invalid("amount"));
    }
    let account = clean(input.account_id);
    if let Some(a) = &account {
        accounts::get(conn, a).map_err(|_| FinoraError::Invalid("account"))?;
    }
    let category = clean(input.category_id);
    if let Some(c) = &category
        && !categories::exists(conn, c)?
    {
        return Err(FinoraError::Invalid("category"));
    }
    let pattern = clean(input.match_pattern);
    if pattern.as_deref().is_some_and(|p| p.chars().count() > 80) {
        return Err(FinoraError::Invalid("pattern"));
    }
    let next_date = date(input.next_date)?;
    let term_end = date(input.term_end)?;
    let ended_at = date(input.ended_at)?;
    let notice_value = input.notice_value.filter(|v| *v > 0);
    if notice_value.is_some_and(|v| v > 730) {
        return Err(FinoraError::Invalid("notice"));
    }
    let notice_unit = notice_value.map(|_| input.notice_unit.unwrap_or(NoticeUnit::Months));
    let renewal = input.renewal_months.filter(|m| *m > 0);
    if renewal.is_some_and(|m| m > 120) {
        return Err(FinoraError::Invalid("renewal"));
    }
    let kind = input.kind.unwrap_or(if input.amount > 0 {
        ContractKind::Income
    } else {
        ContractKind::Contract
    });
    let interval = input.interval.unwrap_or(Interval::Monthly);
    let note = clean(input.note);
    let ts = now();
    let values = params![
        name,
        kind.as_str(),
        account,
        category,
        input.amount,
        interval.as_str(),
        next_date,
        pattern,
        term_end,
        notice_value,
        notice_unit.map(NoticeUnit::as_str),
        renewal,
        note,
        ended_at,
        ts
    ];
    let id = match input.id.as_deref().filter(|s| !s.is_empty()) {
        Some(id) => {
            let mut all: Vec<&dyn rusqlite::ToSql> = values.to_vec();
            all.push(&id);
            let changed = conn.execute(
                "UPDATE contracts SET name = ?1, kind = ?2, account_id = ?3, category_id = ?4,
                        amount = ?5, interval = ?6, next_date = ?7, match_pattern = ?8,
                        term_end = ?9, notice_value = ?10, notice_unit = ?11,
                        renewal_months = ?12, note = ?13, ended_at = ?14, updated_at = ?15
                 WHERE id = ?16 AND deleted_at IS NULL",
                all.as_slice(),
            )?;
            if changed == 0 {
                return Err(FinoraError::NotFound);
            }
            id.to_string()
        }
        None => {
            let id = new_id()?;
            let mut all: Vec<&dyn rusqlite::ToSql> = values.to_vec();
            all.push(&id);
            conn.execute(
                "INSERT INTO contracts (name, kind, account_id, category_id, amount, interval,
                        next_date, match_pattern, term_end, notice_value, notice_unit,
                        renewal_months, note, ended_at, updated_at, id, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?15)",
                all.as_slice(),
            )?;
            id
        }
    };
    get(conn, &id, today)
}

pub fn delete(conn: &Connection, id: &str) -> Result<()> {
    let n = conn.execute(
        "UPDATE contracts SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now()],
    )?;
    if n == 0 {
        return Err(FinoraError::NotFound);
    }
    Ok(())
}

/// Beim Löschen eines Kontos: Verweise von Verträgen und Ratenkäufen entfernen.
pub fn unlink_account(conn: &Connection, account_id: &str) -> Result<()> {
    conn.execute(
        "UPDATE contracts SET account_id = NULL WHERE account_id = ?1",
        params![account_id],
    )?;
    conn.execute(
        "UPDATE plans SET account_id = NULL WHERE account_id = ?1",
        params![account_id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::accounts::{self, AccountInput};
    use crate::ledger::transactions::{self, TxInput};

    fn d(s: &str) -> NaiveDate {
        parse(s).unwrap()
    }

    fn booking(date: &str, amount: i64, cp: &str) -> Booking {
        Booking {
            date: d(date),
            amount,
            text: format!("{} | ", fold(cp)),
        }
    }

    fn contract(amount: i64, interval: Interval, pattern: Option<&str>) -> Contract {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.query_row(
            "SELECT 'x', 'Test', 'subscription', NULL, NULL, ?1, ?2, NULL, ?3, NULL, NULL, NULL, NULL, NULL, NULL, ''",
            params![amount, interval.as_str(), pattern],
            from_row,
        )
        .unwrap()
    }

    #[test]
    fn derives_payments_price_change_and_due_date() {
        let today = d("2026-12-19");
        let b = vec![
            booking("2026-12-05", -1_399, "NETFLIX INTERNATIONAL B.V."),
            booking("2026-12-01", -6_342, "REWE"),
            booking("2026-11-05", -1_299, "Netflix International B.V."),
            booking("2026-10-05", -1_299, "Netflix International B.V."),
            booking("2026-10-05", 1_299, "Netflix Erstattung"),
            booking("2025-11-05", -1_299, "Netflix International B.V."),
        ];
        let c = derive(
            contract(-1_299, Interval::Monthly, Some("Netflix")),
            &b,
            today,
        );
        assert_eq!(c.last_date.as_deref(), Some("2026-12-05"));
        assert_eq!(c.current_amount, -1_399);
        assert_eq!(c.previous_amount, Some(-1_299));
        assert_eq!(
            c.payments, 3,
            "nur die letzten zwölf Monate, keine Erstattung"
        );
        assert_eq!(c.paid_last_year, -3_997);
        assert_eq!(c.due_date.as_deref(), Some("2027-01-05"));
        assert_eq!(c.monthly, -1_399);
        assert!(c.active);
    }

    #[test]
    fn without_bookings_uses_stored_date() {
        let today = d("2026-12-19");
        let mut c = contract(-11_900, Interval::Yearly, None);
        c.next_date = Some("2025-03-01".into());
        let c = derive(c, &[], today);
        assert_eq!(c.due_date.as_deref(), Some("2027-03-01"));
        assert_eq!(c.monthly, -992);
        assert_eq!(c.last_date, None);
    }

    #[test]
    fn notice_period_with_renewal() {
        let today = d("2026-12-19");
        let mut c = contract(-3_999, Interval::Monthly, None);
        c.term_end = Some("2025-06-30".into());
        c.renewal_months = Some(12);
        c.notice_value = Some(3);
        c.notice_unit = Some(NoticeUnit::Months);
        let c = derive(c, &[], today);
        assert_eq!(c.current_term_end.as_deref(), Some("2027-06-30"));
        assert_eq!(c.cancel_by.as_deref(), Some("2027-03-30"));

        let mut once = contract(-3_999, Interval::Monthly, None);
        once.term_end = Some("2026-01-31".into());
        once.notice_value = Some(4);
        once.notice_unit = Some(NoticeUnit::Weeks);
        let once = derive(once, &[], today);
        assert_eq!(
            once.current_term_end, None,
            "abgelaufen, keine Verlängerung"
        );
        assert_eq!(once.cancel_by, None);

        let mut ended = contract(-3_999, Interval::Monthly, None);
        ended.next_date = Some("2026-12-01".into());
        ended.ended_at = Some("2026-12-31".into());
        let ended = derive(ended, &[], today);
        assert!(ended.active);
        assert_eq!(
            ended.due_date, None,
            "die nächste Zahlung läge nach dem Ende"
        );
    }

    #[test]
    fn save_validate_list_delete() {
        let (_d, conn) = crate::db::test_conn();
        let today = chrono::Local::now().date_naive();
        let acc = accounts::save(
            &conn,
            AccountInput {
                name: "Giro".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let last = today.checked_sub_days(Days::new(3)).unwrap();
        transactions::save_manual(
            &conn,
            TxInput {
                account_id: acc.id.clone(),
                booking_date: last.to_string(),
                amount: -2_990,
                counterparty: Some("FitX Deutschland GmbH".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let bad = |input: ContractInput| save(&conn, input, today).unwrap_err().to_string();
        assert!(bad(ContractInput::default()).contains("name"));
        assert!(
            bad(ContractInput {
                name: "Fitness".into(),
                ..Default::default()
            })
            .contains("amount")
        );
        assert!(
            bad(ContractInput {
                name: "Fitness".into(),
                amount: -2_990,
                term_end: Some("31.12.2026".into()),
                ..Default::default()
            })
            .contains("date")
        );
        let c = save(
            &conn,
            ContractInput {
                name: " Fitnessstudio ".into(),
                amount: -2_990,
                account_id: Some(acc.id.clone()),
                category_id: Some("b-fitness".into()),
                match_pattern: Some("FitX".into()),
                notice_value: Some(1),
                ..Default::default()
            },
            today,
        )
        .unwrap();
        assert_eq!(c.name, "Fitnessstudio");
        assert_eq!(c.kind, ContractKind::Contract);
        assert_eq!(c.interval, Interval::Monthly);
        assert_eq!(c.notice_unit, Some(NoticeUnit::Months));
        assert_eq!(c.last_date.as_deref(), Some(last.to_string().as_str()));
        assert_eq!(c.payments, 1);

        let c = save(
            &conn,
            ContractInput {
                id: Some(c.id.clone()),
                name: "FitX".into(),
                amount: -3_490,
                account_id: Some(acc.id.clone()),
                kind: Some(ContractKind::Subscription),
                interval: Some(Interval::Monthly),
                ..Default::default()
            },
            today,
        )
        .unwrap();
        assert_eq!(c.name, "FitX");
        assert_eq!(c.match_pattern, None);
        assert_eq!(c.current_amount, -3_490);
        assert_eq!(list(&conn, today).unwrap().len(), 1);

        accounts::delete(&conn, &acc.id).unwrap();
        assert_eq!(get(&conn, &c.id, today).unwrap().account_id, None);
        delete(&conn, &c.id).unwrap();
        assert!(list(&conn, today).unwrap().is_empty());
        assert!(matches!(delete(&conn, &c.id), Err(FinoraError::NotFound)));
    }
}
