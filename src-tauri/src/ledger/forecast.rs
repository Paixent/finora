//! Prognose: Kontostand der nächsten Monate und „Was wäre wenn“.
//!
//! Grundlage sind feste Zahlungen (Verträge, Raten) mit ihren Terminen und für
//! alles Übrige der Durchschnitt der letzten drei vollen Monate. Konten der Art
//! „Depot“ zählen nicht mit, weil ihr Wert schwankt.

use std::collections::HashMap;

use chrono::{Datelike, Days, Months, NaiveDate};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use super::contracts::{self, Contract};
use super::plans::{self, Plan};
use crate::error::{FinoraError, Result};

/// Höchstens so viele Monate voraus.
pub const MAX_MONTHS: u32 = 24;
/// Volle Monate für die Durchschnittswerte.
const AVERAGE_MONTHS: u32 = 3;

/// Eine gedachte Änderung, z. B. Gehaltserhöhung oder neuer Ratenkauf.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Scenario {
    pub label: String,
    /// Betrag pro Monat in Cent (negativ = Ausgabe)
    pub amount: i64,
    /// Erster Monat `YYYY-MM`
    pub start: String,
    /// Anzahl Monate, `None` = dauerhaft, `1` = einmalig
    pub months: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Basis {
    /// Heutiger Stand aller Konten außer Depots
    pub balance: i64,
    /// Volle Monate, aus denen die Durchschnitte stammen (0–3)
    pub months_used: u32,
    pub avg_income: i64,
    pub avg_expense: i64,
    /// Verträge pro Monat
    pub fixed_income: i64,
    pub fixed_expense: i64,
    /// Raten pro Monat (negativ)
    pub plans: i64,
    /// Alles Übrige pro Monat: Durchschnitt minus feste Zahlungen
    pub variable_income: i64,
    pub variable_expense: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Month {
    /// `YYYY-MM`
    pub month: String,
    pub fixed_income: i64,
    pub fixed_expense: i64,
    pub plans: i64,
    pub variable_income: i64,
    pub variable_expense: i64,
    pub scenarios: i64,
    pub net: i64,
    /// Stand am Monatsende
    pub balance: i64,
    /// Stand am Monatsende ohne „Was wäre wenn“
    pub base_balance: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Forecast {
    pub today: String,
    pub basis: Basis,
    pub months: Vec<Month>,
}

/// Tiefster erwarteter Stand eines Girokontos in den nächsten Tagen.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountLow {
    pub account_id: String,
    pub name: String,
    pub balance: i64,
    pub lowest: i64,
    pub date: String,
    pub overdraft_limit: Option<i64>,
}

fn month_start(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

fn add_months(d: NaiveDate, n: u32) -> NaiveDate {
    d.checked_add_months(Months::new(n)).unwrap_or(d)
}

fn ym(d: NaiveDate) -> String {
    d.format("%Y-%m").to_string()
}

/// Kontostand aller nicht archivierten Konten außer Depots.
fn liquid_balance(conn: &Connection) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(a.opening_balance + (
                SELECT COALESCE(SUM(t.amount), 0) FROM transactions t
                WHERE t.account_id = a.id AND t.deleted_at IS NULL)), 0)
         FROM accounts a WHERE a.deleted_at IS NULL AND a.archived = 0 AND a.kind <> 'depot'",
        [],
        |r| r.get(0),
    )?)
}

/// Einnahmen und Ausgaben je Konto und Monat (ohne Umbuchungen und Depots).
struct History {
    /// (Konto, Monat) → (Einnahmen, Ausgaben)
    sums: HashMap<(String, String), (i64, i64)>,
    first: Option<NaiveDate>,
}

fn history(conn: &Connection, from: NaiveDate, to: NaiveDate) -> Result<History> {
    let mut stmt = conn.prepare(
        "SELECT t.account_id, substr(t.booking_date, 1, 7),
                SUM(CASE WHEN t.amount > 0 THEN t.amount ELSE 0 END),
                SUM(CASE WHEN t.amount < 0 THEN t.amount ELSE 0 END)
         FROM transactions t
         JOIN accounts a ON a.id = t.account_id AND a.deleted_at IS NULL AND a.kind <> 'depot'
         LEFT JOIN categories c ON c.id = t.category_id
         WHERE t.deleted_at IS NULL AND COALESCE(c.kind, '') <> 'transfer'
           AND t.booking_date >= ?1 AND t.booking_date < ?2
         GROUP BY t.account_id, substr(t.booking_date, 1, 7)",
    )?;
    let sums = stmt
        .query_map(params![from.to_string(), to.to_string()], |r| {
            Ok((
                (r.get::<_, String>(0)?, r.get::<_, String>(1)?),
                (r.get::<_, i64>(2)?, r.get::<_, i64>(3)?),
            ))
        })?
        .collect::<rusqlite::Result<HashMap<_, _>>>()?;
    let first: Option<String> = conn.query_row(
        "SELECT MIN(t.booking_date) FROM transactions t
         JOIN accounts a ON a.id = t.account_id AND a.deleted_at IS NULL AND a.kind <> 'depot'
         WHERE t.deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    Ok(History {
        sums,
        first: first.and_then(|f| NaiveDate::parse_from_str(&f, "%Y-%m-%d").ok()),
    })
}

/// Volle Monate vor dem Monat von `today`, für die es schon Daten gibt
/// (neueste zuerst, höchstens drei).
pub(super) fn full_months(first: Option<NaiveDate>, today: NaiveDate) -> Vec<String> {
    let Some(first) = first else {
        return Vec::new();
    };
    // Ein Monat zählt, wenn die Daten spätestens am 5. beginnen.
    let earliest = first.checked_sub_days(Days::new(4)).unwrap_or(first);
    let current = month_start(today);
    (1..=AVERAGE_MONTHS)
        .filter_map(|n| current.checked_sub_months(Months::new(n)))
        .filter(|m| *m >= earliest)
        .map(ym)
        .collect()
}

/// Feste Zahlungen eines Vertrags im Zeitraum `[from, to]`.
fn contract_dates(c: &Contract, from: NaiveDate, to: NaiveDate) -> Vec<NaiveDate> {
    let parse = |s: &str| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok();
    let Some(first) = c.due_date.as_deref().and_then(parse) else {
        return Vec::new();
    };
    let end = c.ended_at.as_deref().and_then(parse);
    let mut out = Vec::new();
    let mut n = 0;
    while let Some(d) = c.interval.step(first, n) {
        if d > to || end.is_some_and(|e| d >= e) || n > 400 {
            break;
        }
        if d >= from {
            out.push(d);
        }
        n += 1;
    }
    out
}

/// Offene Raten eines Plans im Zeitraum `[from, to]`, nur nach `today`.
fn plan_dates(p: &Plan, from: NaiveDate, to: NaiveDate, today: NaiveDate) -> Vec<(NaiveDate, i64)> {
    if p.done {
        return Vec::new();
    }
    p.schedule()
        .into_iter()
        .filter(|(d, _)| *d > today && *d >= from && *d <= to)
        .collect()
}

/// Durchschnittliche Einnahmen und Ausgaben pro Monat aus den letzten vollen
/// Monaten (ohne Umbuchungen und Depots). Ausgaben negativ. Dazu die Zahl der
/// Monate, aus denen der Durchschnitt stammt (0–3).
pub fn averages(conn: &Connection, today: NaiveDate) -> Result<(i64, i64, u32)> {
    let current = month_start(today);
    let from = current
        .checked_sub_months(Months::new(AVERAGE_MONTHS))
        .unwrap_or(current);
    let hist = history(conn, from, current)?;
    let months = full_months(hist.first, today);
    let n = months.len() as i64;
    if n == 0 {
        return Ok((0, 0, 0));
    }
    let (mut income, mut expense) = (0, 0);
    for ((_, m), (i, e)) in &hist.sums {
        if months.contains(m) {
            income += i;
            expense += e;
        }
    }
    Ok((income / n, expense / n, n as u32))
}

/// Durchschnittswerte und feste Zahlungen pro Monat.
fn basis(
    conn: &Connection,
    contracts: &[Contract],
    plans: &[Plan],
    today: NaiveDate,
) -> Result<(Basis, History, Vec<String>)> {
    let current = month_start(today);
    let from = current
        .checked_sub_months(Months::new(AVERAGE_MONTHS))
        .unwrap_or(current);
    let hist = history(conn, from, current)?;
    let months = full_months(hist.first, today);
    let n = months.len() as i64;
    let (mut income, mut expense) = (0, 0);
    for ((_, m), (i, e)) in &hist.sums {
        if months.contains(m) {
            income += i;
            expense += e;
        }
    }
    let active: Vec<&Contract> = contracts.iter().filter(|c| c.active).collect();
    let fixed_income: i64 = active
        .iter()
        .filter(|c| c.current_amount > 0)
        .map(|c| c.monthly)
        .sum();
    let fixed_expense: i64 = active
        .iter()
        .filter(|c| c.current_amount < 0)
        .map(|c| c.monthly)
        .sum();
    let plan_monthly: i64 = -plans
        .iter()
        .filter(|p| !p.done)
        .map(|p| p.monthly)
        .sum::<i64>();
    let (avg_income, avg_expense) = if n > 0 {
        (income / n, expense / n)
    } else {
        (0, 0)
    };
    // Nur feste Zahlungen abziehen, die in den Vergleichsmonaten schon gebucht
    // wurden. Neue Verträge oder Raten sind im Durchschnitt noch nicht enthalten.
    let window = months
        .iter()
        .filter_map(|m| NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").ok())
        .min()
        .unwrap_or(current);
    let booked = |c: &&&Contract| {
        c.last_date
            .as_deref()
            .is_some_and(|d| d >= window.to_string().as_str())
    };
    let hist_income: i64 = active
        .iter()
        .filter(|c| c.current_amount > 0)
        .filter(booked)
        .map(|c| c.monthly)
        .sum();
    let hist_expense: i64 = active
        .iter()
        .filter(|c| c.current_amount < 0)
        .filter(booked)
        .map(|c| c.monthly)
        .sum();
    let hist_plans: i64 = if n > 0 {
        -plans
            .iter()
            .flat_map(|p| p.schedule())
            .filter(|(d, _)| *d >= window && *d < current)
            .map(|(_, a)| a)
            .sum::<i64>()
            / n
    } else {
        0
    };
    let b = Basis {
        balance: liquid_balance(conn)?,
        months_used: n as u32,
        avg_income,
        avg_expense,
        fixed_income,
        fixed_expense,
        plans: plan_monthly,
        variable_income: if n > 0 {
            (avg_income - hist_income).max(0)
        } else {
            0
        },
        variable_expense: if n > 0 {
            (avg_expense - hist_expense - hist_plans).min(0)
        } else {
            0
        },
    };
    Ok((b, hist, months))
}

fn scenario_applies(s: &Scenario, month: NaiveDate) -> bool {
    let Ok(start) = NaiveDate::parse_from_str(&format!("{}-01", s.start), "%Y-%m-%d") else {
        return false;
    };
    month >= start && s.months.is_none_or(|n| month < add_months(start, n))
}

fn validate(scenarios: &[Scenario]) -> Result<()> {
    for s in scenarios {
        if s.label.chars().count() > 80 {
            return Err(FinoraError::Invalid("name"));
        }
        if s.amount.abs() > 10_000_000_000 {
            return Err(FinoraError::Invalid("amount"));
        }
        if NaiveDate::parse_from_str(&format!("{}-01", s.start), "%Y-%m-%d").is_err() {
            return Err(FinoraError::Invalid("month"));
        }
        if s.months.is_some_and(|n| n == 0 || n > 600) {
            return Err(FinoraError::Invalid("count"));
        }
    }
    Ok(())
}

/// Rechnet die Prognose aus bereits geladenen Daten (für Tests ohne Datenbank).
pub fn project(
    basis: Basis,
    contracts: &[Contract],
    plans: &[Plan],
    scenarios: &[Scenario],
    months: u32,
    today: NaiveDate,
) -> Forecast {
    let current = month_start(today);
    let mut balance = basis.balance;
    let mut base = basis.balance;
    let mut out = Vec::new();
    for i in 0..months.clamp(1, MAX_MONTHS) {
        let start = add_months(current, i);
        let end = add_months(start, 1).pred_opt().unwrap_or(start);
        let from = if i == 0 { today } else { start };
        let mut m = Month {
            month: ym(start),
            ..Default::default()
        };
        for c in contracts.iter().filter(|c| c.active) {
            let total = c.current_amount * contract_dates(c, from, end).len() as i64;
            if c.current_amount > 0 {
                m.fixed_income += total;
            } else {
                m.fixed_expense += total;
            }
        }
        for p in plans {
            m.plans -= plan_dates(p, from, end, today)
                .iter()
                .map(|(_, a)| a)
                .sum::<i64>();
        }
        // Im laufenden Monat nur der Rest ab morgen
        let days = (end - start).num_days() + 1;
        let left = if i == 0 {
            (end - today).num_days()
        } else {
            days
        };
        m.variable_income = basis.variable_income * left / days;
        m.variable_expense = basis.variable_expense * left / days;
        m.scenarios = scenarios
            .iter()
            .filter(|s| scenario_applies(s, start))
            .map(|s| s.amount)
            .sum();
        let without =
            m.fixed_income + m.fixed_expense + m.plans + m.variable_income + m.variable_expense;
        m.net = without + m.scenarios;
        balance += m.net;
        base += without;
        m.balance = balance;
        m.base_balance = base;
        out.push(m);
    }
    Forecast {
        today: today.to_string(),
        basis,
        months: out,
    }
}

pub fn forecast(
    conn: &Connection,
    months: u32,
    scenarios: &[Scenario],
    today: NaiveDate,
) -> Result<Forecast> {
    validate(scenarios)?;
    let contracts = contracts::list(conn, today)?;
    let plans = plans::list(conn, today)?;
    let (b, _, _) = basis(conn, &contracts, &plans, today)?;
    Ok(project(b, &contracts, &plans, scenarios, months, today))
}

/// Girokonten, deren Stand in den nächsten `days` Tagen voraussichtlich unter 0
/// fällt. Verträge und Raten ohne Konto zählen beim Girokonto mit den meisten
/// Buchungen.
pub fn account_lows(conn: &Connection, days: u64, today: NaiveDate) -> Result<Vec<AccountLow>> {
    let contracts = contracts::list(conn, today)?;
    let plans = plans::list(conn, today)?;
    let (b, hist, months) = basis(conn, &contracts, &plans, today)?;
    let mut stmt = conn.prepare(
        "SELECT a.id, a.name, a.overdraft_limit,
                a.opening_balance + COALESCE((SELECT SUM(t.amount) FROM transactions t
                    WHERE t.account_id = a.id AND t.deleted_at IS NULL), 0),
                (SELECT COUNT(*) FROM transactions t WHERE t.account_id = a.id AND t.deleted_at IS NULL)
         FROM accounts a
         WHERE a.deleted_at IS NULL AND a.archived = 0 AND a.kind = 'giro'
         ORDER BY 5 DESC, a.sort_order",
    )?;
    let accounts = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<i64>>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let Some(main) = accounts.first().map(|a| a.0.clone()) else {
        return Ok(Vec::new());
    };
    // Anteil jedes Kontos an Einnahmen und Ausgaben der Vergleichsmonate
    let (mut inc_total, mut exp_total) = (0i64, 0i64);
    let mut per_account: HashMap<&str, (i64, i64)> = HashMap::new();
    for ((acc, m), (i, e)) in &hist.sums {
        if months.contains(m) {
            inc_total += i;
            exp_total += e;
            let entry = per_account.entry(acc.as_str()).or_default();
            entry.0 += i;
            entry.1 += e;
        }
    }
    let end = today.checked_add_days(Days::new(days)).unwrap_or(today);
    let mut out = Vec::new();
    for (id, name, limit, balance) in accounts {
        let mine = |acc: &Option<String>| acc.as_deref().unwrap_or(&main) == id;
        let mut events: HashMap<NaiveDate, i64> = HashMap::new();
        for c in contracts.iter().filter(|c| c.active && mine(&c.account_id)) {
            for d in contract_dates(c, today, end) {
                *events.entry(d).or_default() += c.current_amount;
            }
        }
        for p in plans.iter().filter(|p| mine(&p.account_id)) {
            for (d, a) in plan_dates(p, today, end, today) {
                *events.entry(d).or_default() -= a;
            }
        }
        let (inc, exp) = per_account.get(id.as_str()).copied().unwrap_or_default();
        // Übrige Einnahmen und Ausgaben gleichmäßig über den Monat verteilt
        let daily_in = if inc_total > 0 {
            b.variable_income as f64 * inc as f64 / inc_total as f64 / 30.44
        } else {
            0.0
        };
        let daily_out = if exp_total < 0 {
            b.variable_expense as f64 * exp as f64 / exp_total as f64 / 30.44
        } else {
            0.0
        };
        let mut running = balance as f64;
        let (mut lowest, mut low_date) = (balance, today);
        let mut d = today;
        while d <= end {
            if d > today {
                running += daily_in + daily_out;
            }
            running += *events.get(&d).unwrap_or(&0) as f64;
            let r = running.round() as i64;
            if r < lowest {
                lowest = r;
                low_date = d;
            }
            d = d.succ_opt().unwrap_or(end + Days::new(1));
        }
        if lowest < 0 {
            out.push(AccountLow {
                account_id: id,
                name,
                balance,
                lowest,
                date: low_date.to_string(),
                overdraft_limit: limit,
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::accounts::{self, AccountInput};
    use crate::ledger::contracts::ContractInput;
    use crate::ledger::plans::{PlanInput, PlanKind};
    use crate::ledger::recurring::Interval;
    use crate::ledger::transactions::{self, TxInput};

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn book(conn: &Connection, acc: &str, date: &str, amount: i64, cp: &str) {
        transactions::save_manual(
            conn,
            TxInput {
                account_id: acc.into(),
                booking_date: date.into(),
                amount,
                counterparty: Some(cp.into()),
                ..Default::default()
            },
        )
        .unwrap();
    }

    /// Girokonto mit 1.000 €, drei Monate Gehalt 2.500 €, Miete 900 €, Einkäufe 600 €.
    fn setup() -> (tempfile::TempDir, Connection, String) {
        let (dir, conn) = crate::db::test_conn();
        let acc = accounts::save(
            &conn,
            AccountInput {
                name: "Giro".into(),
                opening_balance: Some(100_000),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
        for m in ["2026-09", "2026-10", "2026-11"] {
            book(&conn, &acc, &format!("{m}-01"), 250_000, "Muster GmbH");
            book(&conn, &acc, &format!("{m}-02"), -90_000, "Hausverwaltung");
            book(&conn, &acc, &format!("{m}-12"), -60_000, "Supermarkt");
        }
        (dir, conn, acc)
    }

    #[test]
    fn averages_minus_fixed_payments() {
        let (_d, conn, acc) = setup();
        let today = d("2026-12-19");
        let save = |name: &str, amount: i64, pattern: &str| {
            contracts::save(
                &conn,
                ContractInput {
                    name: name.into(),
                    amount,
                    match_pattern: Some(pattern.into()),
                    account_id: Some(acc.clone()),
                    ..Default::default()
                },
                today,
            )
            .unwrap();
        };
        save("Gehalt", 250_000, "Muster");
        save("Miete", -90_000, "Hausverwaltung");
        plans::save(
            &conn,
            PlanInput {
                name: "Sofa".into(),
                kind: Some(PlanKind::Bnpl),
                installment: 10_000,
                count: 3,
                first_date: "2026-12-20".into(),
                ..Default::default()
            },
            today,
        )
        .unwrap();
        let f = forecast(&conn, 3, &[], today).unwrap();
        let b = &f.basis;
        assert_eq!(b.balance, 100_000 + 3 * (250_000 - 150_000));
        assert_eq!(b.months_used, 3);
        assert_eq!(b.avg_income, 250_000);
        assert_eq!(b.avg_expense, -150_000);
        assert_eq!(b.variable_income, 0);
        assert_eq!(
            b.variable_expense, -60_000,
            "ohne Miete; die neue Rate war noch nicht in den Umsätzen"
        );
        assert_eq!(b.plans, -10_000);
        // Dezember: nur Rate am 20. und 12 von 31 Tagen übrige Ausgaben
        let dec = &f.months[0];
        assert_eq!(dec.month, "2026-12");
        assert_eq!(dec.fixed_income, 0);
        assert_eq!(dec.plans, -10_000);
        assert_eq!(dec.variable_expense, -60_000 * 12 / 31);
        let jan = &f.months[1];
        assert_eq!(jan.fixed_income, 250_000);
        assert_eq!(jan.fixed_expense, -90_000);
        assert_eq!(jan.plans, -10_000);
        assert_eq!(jan.net, 250_000 - 90_000 - 10_000 - 60_000);
        assert_eq!(jan.balance, dec.balance + jan.net);
        let feb = &f.months[2];
        assert_eq!(feb.plans, -10_000, "letzte Rate am 20.02.");

        // Was wäre wenn: ab Februar 200 € mehr Gehalt, im Januar einmalig 1.000 € Urlaub
        let scenarios = vec![
            Scenario {
                label: "Gehaltserhöhung".into(),
                amount: 20_000,
                start: "2027-02".into(),
                months: None,
            },
            Scenario {
                label: "Urlaub".into(),
                amount: -100_000,
                start: "2027-01".into(),
                months: Some(1),
            },
        ];
        let w = forecast(&conn, 3, &scenarios, today).unwrap();
        assert_eq!(w.months[0].scenarios, 0);
        assert_eq!(w.months[1].scenarios, -100_000);
        assert_eq!(w.months[2].scenarios, 20_000);
        assert_eq!(w.months[2].base_balance, f.months[2].balance);
        assert_eq!(w.months[2].balance, f.months[2].balance - 80_000);
    }

    #[test]
    fn little_history_and_bad_scenarios() {
        let (_d, conn) = crate::db::test_conn();
        let acc = accounts::save(
            &conn,
            AccountInput {
                name: "Giro".into(),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
        // Daten erst ab Mitte November: kein voller Monat
        book(&conn, &acc, "2026-11-16", -5_000, "Bäcker");
        let f = forecast(&conn, 6, &[], d("2026-12-19")).unwrap();
        assert_eq!(f.basis.months_used, 0);
        assert_eq!(f.months.len(), 6);
        assert!(f.months.iter().all(|m| m.net == 0));
        let bad = Scenario {
            label: "x".into(),
            amount: 1,
            start: "2027-13".into(),
            months: None,
        };
        assert!(forecast(&conn, 3, &[bad], d("2026-12-19")).is_err());
    }

    #[test]
    fn warns_before_overdraft() {
        let (_d, conn, acc) = setup();
        let today = d("2026-12-19");
        // Stand 4.000 €; Miete und eine große Rate ohne Gehalt als Vertrag
        contracts::save(
            &conn,
            ContractInput {
                name: "Miete".into(),
                amount: -90_000,
                interval: Some(Interval::Monthly),
                next_date: Some("2027-01-02".into()),
                ..Default::default()
            },
            today,
        )
        .unwrap();
        plans::save(
            &conn,
            PlanInput {
                name: "Auto".into(),
                kind: Some(PlanKind::Loan),
                installment: 450_000,
                count: 1,
                first_date: "2026-12-28".into(),
                ..Default::default()
            },
            today,
        )
        .unwrap();
        let lows = account_lows(&conn, 30, today).unwrap();
        assert_eq!(lows.len(), 1);
        assert_eq!(lows[0].account_id, acc);
        assert_eq!(lows[0].balance, 400_000);
        assert!(lows[0].lowest < 0);
        assert!(lows[0].date.as_str() >= "2026-12-28");
        assert_eq!(account_lows(&conn, 5, today).unwrap().len(), 0);
    }
}
