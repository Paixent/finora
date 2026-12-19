//! Ratenkäufe, zinsfreie Ratenzahlungen („Buy now, pay later“, z. B. Klarna in
//! drei Raten) und Kredite.
//!
//! Gespeichert wird der Plan (Rate, Anzahl, erste Fälligkeit, Rhythmus). Was
//! bezahlt ist und was noch offen ist, ergibt sich aus dem Zahlungsplan: Eine
//! Rate gilt ab ihrem Fälligkeitstag als bezahlt. Wird ein Plan vorzeitig
//! abgelöst, gilt er ab diesem Tag als erledigt.

use chrono::NaiveDate;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::recurring::Interval;
use super::{accounts, categories, clean, new_id, now};
use crate::error::{FinoraError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanKind {
    /// Ratenkauf beim Händler oder über eine Bank
    Installment,
    /// Zinsfrei in wenigen Raten (Klarna, PayPal …)
    Bnpl,
    /// Kredit, Darlehen
    Loan,
}

impl PlanKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Installment => "installment",
            Self::Bnpl => "bnpl",
            Self::Loan => "loan",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "bnpl" => Self::Bnpl,
            "loan" => Self::Loan,
            _ => Self::Installment,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub id: String,
    pub name: String,
    pub kind: PlanKind,
    pub provider: Option<String>,
    pub account_id: Option<String>,
    pub category_id: Option<String>,
    /// Kaufpreis bzw. Kreditsumme (Cent, positiv)
    pub principal: Option<i64>,
    /// Rate (Cent, positiv)
    pub installment: i64,
    pub count: u32,
    /// Abweichende letzte Rate
    pub final_amount: Option<i64>,
    pub first_date: String,
    pub interval: Interval,
    pub paid_off_at: Option<String>,
    pub note: Option<String>,
    pub created_at: String,
    // ---- abgeleitet ----
    /// Summe aller Raten
    pub total: i64,
    /// Zinsen und Gebühren (Summe der Raten minus Kaufpreis), wenn der Kaufpreis bekannt ist
    pub interest: Option<i64>,
    pub paid_count: u32,
    pub paid_amount: i64,
    pub remaining_amount: i64,
    pub next_date: Option<String>,
    pub next_amount: Option<i64>,
    pub end_date: String,
    pub done: bool,
    /// Rate auf einen Monat umgerechnet (0, wenn erledigt)
    pub monthly: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PlanInput {
    pub id: Option<String>,
    pub name: String,
    pub kind: Option<PlanKind>,
    pub provider: Option<String>,
    pub account_id: Option<String>,
    pub category_id: Option<String>,
    pub principal: Option<i64>,
    pub installment: i64,
    pub count: u32,
    pub final_amount: Option<i64>,
    pub first_date: String,
    pub interval: Option<Interval>,
    pub paid_off_at: Option<String>,
    pub note: Option<String>,
}

const SELECT: &str = "
    SELECT id, name, kind, provider, account_id, category_id, principal, installment, count,
           final_amount, first_date, interval, paid_off_at, note, created_at
    FROM plans WHERE deleted_at IS NULL";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Plan> {
    Ok(Plan {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: PlanKind::parse(&r.get::<_, String>(2)?),
        provider: r.get(3)?,
        account_id: r.get(4)?,
        category_id: r.get(5)?,
        principal: r.get(6)?,
        installment: r.get(7)?,
        count: r.get(8)?,
        final_amount: r.get(9)?,
        first_date: r.get(10)?,
        interval: Interval::parse(&r.get::<_, String>(11)?),
        paid_off_at: r.get(12)?,
        note: r.get(13)?,
        created_at: r.get(14)?,
        total: 0,
        interest: None,
        paid_count: 0,
        paid_amount: 0,
        remaining_amount: 0,
        next_date: None,
        next_amount: None,
        end_date: String::new(),
        done: false,
        monthly: 0,
    })
}

fn parse(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

impl Plan {
    /// Betrag der Rate Nummer `i` (ab 0).
    fn amount_of(&self, i: u32) -> i64 {
        match self.final_amount {
            Some(f) if i + 1 == self.count => f,
            _ => self.installment,
        }
    }

    /// Fälligkeiten mit Betrag.
    pub fn schedule(&self) -> Vec<(NaiveDate, i64)> {
        let Some(first) = parse(&self.first_date) else {
            return Vec::new();
        };
        (0..self.count)
            .filter_map(|i| Some((self.interval.step(first, i)?, self.amount_of(i))))
            .collect()
    }
}

pub fn derive(mut p: Plan, today: NaiveDate) -> Plan {
    let schedule = p.schedule();
    p.total = schedule.iter().map(|(_, a)| a).sum();
    p.interest = p.principal.map(|pr| p.total - pr);
    p.end_date = schedule
        .last()
        .map(|(d, _)| d.to_string())
        .unwrap_or_default();
    let paid_off = p.paid_off_at.as_deref().and_then(parse);
    if paid_off.is_some_and(|d| d <= today) {
        p.paid_count = p.count;
        p.paid_amount = p.total;
        p.done = true;
    } else {
        let paid: Vec<_> = schedule.iter().filter(|(d, _)| *d <= today).collect();
        p.paid_count = paid.len() as u32;
        p.paid_amount = paid.iter().map(|(_, a)| a).sum();
        p.done = p.paid_count >= p.count;
        if let Some((d, a)) = schedule.iter().find(|(d, _)| *d > today) {
            p.next_date = Some(d.to_string());
            p.next_amount = Some(*a);
        }
    }
    p.remaining_amount = p.total - p.paid_amount;
    p.monthly = if p.done {
        0
    } else {
        p.interval.monthly(p.installment)
    };
    p
}

pub fn list(conn: &Connection, today: NaiveDate) -> Result<Vec<Plan>> {
    let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY first_date DESC, name"))?;
    let rows = stmt
        .query_map([], from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut out: Vec<Plan> = rows.into_iter().map(|p| derive(p, today)).collect();
    // Offene zuerst, nach nächster Fälligkeit
    out.sort_by(|a, b| {
        a.done
            .cmp(&b.done)
            .then(a.next_date.cmp(&b.next_date))
            .then(b.end_date.cmp(&a.end_date))
    });
    Ok(out)
}

pub fn get(conn: &Connection, id: &str, today: NaiveDate) -> Result<Plan> {
    let p = conn
        .query_row(&format!("{SELECT} AND id = ?1"), params![id], from_row)
        .optional()?
        .ok_or(FinoraError::NotFound)?;
    Ok(derive(p, today))
}

pub fn save(conn: &Connection, input: PlanInput, today: NaiveDate) -> Result<Plan> {
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(FinoraError::Invalid("name"));
    }
    const MAX: i64 = 10_000_000_000;
    if input.installment <= 0 || input.installment > MAX {
        return Err(FinoraError::Invalid("installment"));
    }
    if input.count == 0 || input.count > 600 {
        return Err(FinoraError::Invalid("count"));
    }
    let principal = input.principal.filter(|p| *p != 0);
    if principal.is_some_and(|p| !(0..=MAX).contains(&p)) {
        return Err(FinoraError::Invalid("principal"));
    }
    let final_amount = input.final_amount.filter(|f| *f != 0);
    if final_amount.is_some_and(|f| !(0..=MAX).contains(&f)) {
        return Err(FinoraError::Invalid("installment"));
    }
    let first_date = input.first_date.trim().to_string();
    if parse(&first_date).is_none() {
        return Err(FinoraError::Invalid("date"));
    }
    let paid_off = clean(input.paid_off_at);
    if paid_off.as_deref().is_some_and(|d| parse(d).is_none()) {
        return Err(FinoraError::Invalid("date"));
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
    let kind = input.kind.unwrap_or(PlanKind::Installment);
    let interval = input.interval.unwrap_or(Interval::Monthly);
    let provider = clean(input.provider);
    let note = clean(input.note);
    let ts = now();
    let id = match input.id.as_deref().filter(|s| !s.is_empty()) {
        Some(id) => {
            let n = conn.execute(
                "UPDATE plans SET name = ?2, kind = ?3, provider = ?4, account_id = ?5,
                        category_id = ?6, principal = ?7, installment = ?8, count = ?9,
                        final_amount = ?10, first_date = ?11, interval = ?12,
                        paid_off_at = ?13, note = ?14, updated_at = ?15
                 WHERE id = ?1 AND deleted_at IS NULL",
                params![
                    id,
                    name,
                    kind.as_str(),
                    provider,
                    account,
                    category,
                    principal,
                    input.installment,
                    input.count,
                    final_amount,
                    first_date,
                    interval.as_str(),
                    paid_off,
                    note,
                    ts
                ],
            )?;
            if n == 0 {
                return Err(FinoraError::NotFound);
            }
            id.to_string()
        }
        None => {
            let id = new_id()?;
            conn.execute(
                "INSERT INTO plans (id, name, kind, provider, account_id, category_id, principal,
                        installment, count, final_amount, first_date, interval, paid_off_at, note,
                        created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)",
                params![
                    id,
                    name,
                    kind.as_str(),
                    provider,
                    account,
                    category,
                    principal,
                    input.installment,
                    input.count,
                    final_amount,
                    first_date,
                    interval.as_str(),
                    paid_off,
                    note,
                    ts
                ],
            )?;
            id
        }
    };
    get(conn, &id, today)
}

pub fn delete(conn: &Connection, id: &str) -> Result<()> {
    let n = conn.execute(
        "UPDATE plans SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now()],
    )?;
    if n == 0 {
        return Err(FinoraError::NotFound);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        parse(s).unwrap()
    }

    fn input(name: &str) -> PlanInput {
        PlanInput {
            name: name.into(),
            installment: 10_000,
            count: 3,
            first_date: "2026-11-15".into(),
            ..Default::default()
        }
    }

    #[test]
    fn bnpl_in_three_installments() {
        let (_d, conn) = crate::db::test_conn();
        let p = save(
            &conn,
            PlanInput {
                kind: Some(PlanKind::Bnpl),
                provider: Some("Klarna".into()),
                principal: Some(29_997),
                installment: 9_999,
                ..input("Sofa")
            },
            d("2026-12-19"),
        )
        .unwrap();
        assert_eq!(p.total, 29_997);
        assert_eq!(p.interest, Some(0));
        assert_eq!(p.paid_count, 2);
        assert_eq!(p.paid_amount, 19_998);
        assert_eq!(p.remaining_amount, 9_999);
        assert_eq!(p.next_date.as_deref(), Some("2027-01-15"));
        assert_eq!(p.end_date, "2027-01-15");
        assert_eq!(p.monthly, 9_999);
        assert!(!p.done);

        let later = get(&conn, &p.id, d("2027-01-15")).unwrap();
        assert!(later.done);
        assert_eq!(later.remaining_amount, 0);
        assert_eq!(later.monthly, 0);
        assert_eq!(later.next_date, None);
    }

    #[test]
    fn installment_with_interest_and_final_rate() {
        let (_d, conn) = crate::db::test_conn();
        let p = save(
            &conn,
            PlanInput {
                principal: Some(100_000),
                installment: 4_500,
                count: 24,
                final_amount: Some(3_000),
                first_date: "2026-01-31".into(),
                ..input("Fernseher")
            },
            d("2026-12-19"),
        )
        .unwrap();
        assert_eq!(p.total, 4_500 * 23 + 3_000);
        assert_eq!(p.interest, Some(6_500));
        assert_eq!(p.paid_count, 11, "Januar bis November");
        assert_eq!(p.next_date.as_deref(), Some("2026-12-31"));
        assert_eq!(p.end_date, "2027-12-31");
        assert_eq!(p.remaining_amount, 4_500 * 12 + 3_000);

        // vorzeitig abgelöst
        let p = save(
            &conn,
            PlanInput {
                id: Some(p.id.clone()),
                principal: Some(100_000),
                installment: 4_500,
                count: 24,
                final_amount: Some(3_000),
                first_date: "2026-01-31".into(),
                paid_off_at: Some("2026-12-01".into()),
                ..input("Fernseher")
            },
            d("2026-12-19"),
        )
        .unwrap();
        assert!(p.done);
        assert_eq!(p.remaining_amount, 0);
        assert_eq!(list(&conn, d("2026-12-19")).unwrap().len(), 1);
        delete(&conn, &p.id).unwrap();
        assert!(list(&conn, d("2026-12-19")).unwrap().is_empty());
    }

    #[test]
    fn validation() {
        let (_d, conn) = crate::db::test_conn();
        let today = d("2026-12-19");
        let err = |i: PlanInput| save(&conn, i, today).unwrap_err().to_string();
        assert!(err(input("")).contains("name"));
        assert!(
            err(PlanInput {
                installment: 0,
                ..input("x")
            })
            .contains("installment")
        );
        assert!(
            err(PlanInput {
                count: 0,
                ..input("x")
            })
            .contains("count")
        );
        assert!(
            err(PlanInput {
                first_date: "15.11.2026".into(),
                ..input("x")
            })
            .contains("date")
        );
        assert!(
            err(PlanInput {
                category_id: Some("gibt-es-nicht".into()),
                ..input("x")
            })
            .contains("category")
        );
    }
}
