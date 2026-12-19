//! Zusammenfassung der Verpflichtungen für Übersicht und Vertragsseite:
//! Fixkosten pro Monat, Restschuld, nächste Abbuchungen und Kündigungsfristen.

use chrono::{Days, NaiveDate};
use rusqlite::Connection;
use serde::Serialize;

use super::contracts::{self, Contract};
use super::plans::{self, Plan};
use super::recurring;
use crate::error::Result;

/// So weit voraus zeigt Finora anstehende Zahlungen.
pub const UPCOMING_DAYS: u64 = 30;
/// So früh erinnert Finora an einen Kündigungstermin.
pub const REMINDER_DAYS: i64 = 60;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Upcoming {
    pub date: String,
    pub name: String,
    /// Cent, negativ = Ausgabe
    pub amount: i64,
    /// `contract` oder `plan`
    pub source: &'static str,
    pub id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub id: String,
    pub name: String,
    pub cancel_by: String,
    pub term_end: Option<String>,
    pub days_left: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PriceChange {
    pub id: String,
    pub name: String,
    pub previous: i64,
    pub current: i64,
    pub date: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// Laufende Ausgaben aus Verträgen pro Monat (negativ)
    pub fixed_monthly: i64,
    /// Regelmäßige Einnahmen pro Monat (positiv)
    pub income_monthly: i64,
    /// Raten pro Monat (negativ)
    pub plans_monthly: i64,
    /// Offene Restschuld aller Ratenkäufe (positiv)
    pub debt: i64,
    pub contracts: usize,
    pub open_plans: usize,
    pub upcoming: Vec<Upcoming>,
    pub reminders: Vec<Reminder>,
    pub price_changes: Vec<PriceChange>,
    pub suggestions: usize,
}

pub fn summarize(
    contracts: &[Contract],
    plans: &[Plan],
    suggestions: usize,
    today: NaiveDate,
) -> Summary {
    let horizon = today
        .checked_add_days(Days::new(UPCOMING_DAYS))
        .unwrap_or(today);
    let parse = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
    let active: Vec<&Contract> = contracts.iter().filter(|c| c.active).collect();

    let mut upcoming = Vec::new();
    for c in &active {
        let Some(first) = c.due_date.as_deref().and_then(parse) else {
            continue;
        };
        let end = c.ended_at.as_deref().and_then(parse);
        let mut n = 0;
        while let Some(d) = c.interval.step(first, n) {
            if d > horizon || end.is_some_and(|e| d >= e) {
                break;
            }
            upcoming.push(Upcoming {
                date: d.to_string(),
                name: c.name.clone(),
                amount: c.current_amount,
                source: "contract",
                id: c.id.clone(),
            });
            n += 1;
        }
    }
    for p in plans.iter().filter(|p| !p.done) {
        for (d, amount) in p.schedule() {
            if d > today && d <= horizon {
                upcoming.push(Upcoming {
                    date: d.to_string(),
                    name: p.name.clone(),
                    amount: -amount,
                    source: "plan",
                    id: p.id.clone(),
                });
            }
        }
    }
    upcoming.sort_by(|a, b| a.date.cmp(&b.date).then(a.name.cmp(&b.name)));

    let mut reminders: Vec<Reminder> = active
        .iter()
        .filter_map(|c| {
            let by = c.cancel_by.as_deref().and_then(parse)?;
            let days_left = (by - today).num_days();
            (0..=REMINDER_DAYS).contains(&days_left).then(|| Reminder {
                id: c.id.clone(),
                name: c.name.clone(),
                cancel_by: by.to_string(),
                term_end: c.current_term_end.clone(),
                days_left,
            })
        })
        .collect();
    reminders.sort_by_key(|r| r.days_left);

    let recent = today.checked_sub_days(Days::new(60)).unwrap_or(today);
    let price_changes = active
        .iter()
        .filter_map(|c| {
            // Nur Preiserhöhungen bei Ausgaben, kleine Schwankungen bei
            // Einnahmen wie dem Gehalt sind kein Hinweis wert.
            let previous = c
                .previous_amount
                .filter(|p| *p < 0 && c.current_amount < *p)?;
            let date = c.last_date.as_deref().and_then(parse)?;
            (date >= recent).then(|| PriceChange {
                id: c.id.clone(),
                name: c.name.clone(),
                previous,
                current: c.current_amount,
                date: date.to_string(),
            })
        })
        .collect();

    let open: Vec<&Plan> = plans.iter().filter(|p| !p.done).collect();
    Summary {
        fixed_monthly: active
            .iter()
            .filter(|c| c.current_amount < 0)
            .map(|c| c.monthly)
            .sum(),
        income_monthly: active
            .iter()
            .filter(|c| c.current_amount > 0)
            .map(|c| c.monthly)
            .sum(),
        plans_monthly: -open.iter().map(|p| p.monthly).sum::<i64>(),
        debt: open.iter().map(|p| p.remaining_amount).sum(),
        contracts: active.len(),
        open_plans: open.len(),
        upcoming,
        reminders,
        price_changes,
        suggestions,
    }
}

pub fn summary(conn: &Connection, today: NaiveDate) -> Result<Summary> {
    let c = contracts::list(conn, today)?;
    let p = plans::list(conn, today)?;
    let s = recurring::suggestions(conn, today)?.len();
    Ok(summarize(&c, &p, s, today))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::contracts::{ContractInput, NoticeUnit};
    use crate::ledger::plans::{PlanInput, PlanKind};
    use crate::ledger::recurring::{ContractKind, Interval};

    #[test]
    fn sums_upcoming_and_reminders() {
        let (_d, conn) = crate::db::test_conn();
        let today = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let save = |input: ContractInput| contracts::save(&conn, input, today).unwrap();
        save(ContractInput {
            name: "Miete".into(),
            amount: -89_000,
            next_date: Some("2027-01-01".into()),
            ..Default::default()
        });
        save(ContractInput {
            name: "Handy".into(),
            amount: -1_999,
            next_date: Some("2026-12-28".into()),
            term_end: Some("2027-01-31".into()),
            notice_value: Some(1),
            notice_unit: Some(NoticeUnit::Months),
            renewal_months: Some(12),
            ..Default::default()
        });
        save(ContractInput {
            name: "Kfz-Versicherung".into(),
            kind: Some(ContractKind::Insurance),
            amount: -48_000,
            interval: Some(Interval::Yearly),
            next_date: Some("2027-03-01".into()),
            ..Default::default()
        });
        save(ContractInput {
            name: "Gehalt".into(),
            amount: 250_000,
            next_date: Some("2027-01-01".into()),
            ..Default::default()
        });
        save(ContractInput {
            name: "Altes Abo".into(),
            amount: -999,
            next_date: Some("2026-12-20".into()),
            ended_at: Some("2026-12-01".into()),
            ..Default::default()
        });
        plans::save(
            &conn,
            PlanInput {
                name: "Sofa".into(),
                kind: Some(PlanKind::Bnpl),
                installment: 10_000,
                count: 3,
                first_date: "2026-12-05".into(),
                ..Default::default()
            },
            today,
        )
        .unwrap();

        let s = summary(&conn, today).unwrap();
        assert_eq!(s.contracts, 4, "beendetes Abo zählt nicht");
        assert_eq!(s.fixed_monthly, -89_000 - 1_999 - 4_000);
        assert_eq!(s.income_monthly, 250_000);
        assert_eq!(s.plans_monthly, -10_000);
        assert_eq!(s.debt, 20_000);
        assert_eq!(s.open_plans, 1);
        let names: Vec<_> = s
            .upcoming
            .iter()
            .map(|u| (u.date.as_str(), u.name.as_str()))
            .collect();
        assert_eq!(
            names,
            vec![
                ("2026-12-28", "Handy"),
                ("2027-01-01", "Gehalt"),
                ("2027-01-01", "Miete"),
                ("2027-01-05", "Sofa"),
            ]
        );
        assert_eq!(s.upcoming[3].amount, -10_000);
        assert_eq!(s.reminders.len(), 1);
        assert_eq!(s.reminders[0].cancel_by, "2026-12-31");
        assert_eq!(s.reminders[0].days_left, 12);
        assert!(s.price_changes.is_empty());
        assert_eq!(s.suggestions, 0);
    }

    #[test]
    fn price_changes_only_for_more_expensive_expenses() {
        let (_d, conn) = crate::db::test_conn();
        let today = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let make = |name: &str, previous: i64, current: i64, date: &str| {
            let input = ContractInput {
                name: name.into(),
                amount: current,
                ..Default::default()
            };
            let mut c = contracts::save(&conn, input, today).unwrap();
            c.previous_amount = Some(previous);
            c.current_amount = current;
            c.last_date = Some(date.into());
            c
        };
        let list = vec![
            make("Netflix", -1_799, -1_999, "2026-12-05"),
            make("Strom", -12_900, -11_500, "2026-12-02"),
            make("Gehalt", 247_312, 248_312, "2026-12-01"),
            make("Altes Abo", -999, -1_299, "2026-08-01"),
        ];
        let s = summarize(&list, &[], 0, today);
        let names: Vec<_> = s.price_changes.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Netflix"]);
        assert_eq!(s.price_changes[0].previous, -1_799);
    }
}
