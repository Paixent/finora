//! Nettovermögen: was einem gehört minus Schulden, heute und im Verlauf.
//!
//! Besitz sind alle Konten mit Guthaben, Depots mit ihrem eingetragenen Wert.
//! Schulden sind Konten im Minus (Dispo, Kreditkarte) und die offenen Raten aus
//! Ratenkäufen und Krediten. Der Verlauf rechnet vom heutigen Stand rückwärts:
//! Stand am Monatsende = heute minus alle späteren Buchungen. Depots ändern
//! ihren Wert auch ohne Buchungen, deshalb merkt sich Finora für sie den Stand
//! jedes Monats, in dem er angesehen oder geändert wurde.

use std::collections::HashMap;

use chrono::{Datelike, Months, NaiveDate};
use rusqlite::{Connection, params};
use serde::Serialize;

use super::accounts::{self, Account, AccountKind};
use super::{now, plans};
use crate::error::Result;

/// Höchstens so viele Monate Verlauf.
pub const MAX_MONTHS: usize = 120;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountValue {
    pub account_id: String,
    pub name: String,
    pub kind: AccountKind,
    pub balance: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanDebt {
    pub plan_id: String,
    pub name: String,
    pub remaining: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetMonth {
    /// `YYYY-MM`
    pub month: String,
    pub assets: i64,
    /// Schulden (positiv)
    pub debts: i64,
    pub net: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetWorth {
    pub today: String,
    pub assets: i64,
    pub debts: i64,
    pub net: i64,
    pub accounts: Vec<AccountValue>,
    pub plans: Vec<PlanDebt>,
    /// Älteste zuerst, der letzte Eintrag ist der laufende Monat
    pub history: Vec<NetMonth>,
    /// Veränderung zum Ende des Vormonats
    pub change_month: Option<i64>,
    /// Veränderung zum gleichen Monat im Vorjahr
    pub change_year: Option<i64>,
}

fn ym(d: NaiveDate) -> String {
    d.format("%Y-%m").to_string()
}

fn month_end(start: NaiveDate) -> NaiveDate {
    start
        .checked_add_months(Months::new(1))
        .and_then(|d| d.pred_opt())
        .unwrap_or(start)
}

/// Merkt sich den heutigen Wert aller Depots für den laufenden Monat.
pub fn remember(conn: &Connection, accounts: &[Account], today: NaiveDate) -> Result<()> {
    let month = ym(today);
    let ts = now();
    for a in accounts
        .iter()
        .filter(|a| a.kind == AccountKind::Depot && !a.archived)
    {
        conn.execute(
            "INSERT INTO balance_snapshots (month, account_id, balance, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (month, account_id) DO UPDATE
             SET balance = excluded.balance, updated_at = excluded.updated_at",
            params![month, a.id, a.balance, ts],
        )?;
    }
    Ok(())
}

pub fn net_worth(conn: &Connection, today: NaiveDate) -> Result<NetWorth> {
    let all = accounts::list(conn)?;
    remember(conn, &all, today)?;
    let accounts: Vec<Account> = all.into_iter().filter(|a| !a.archived).collect();

    // Buchungen je Konto und Monat
    let mut sums: HashMap<(String, String), i64> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT account_id, substr(booking_date, 1, 7), SUM(amount) FROM transactions
         WHERE deleted_at IS NULL GROUP BY 1, 2",
    )?;
    for row in stmt.query_map([], |r| {
        Ok((
            (r.get::<_, String>(0)?, r.get::<_, String>(1)?),
            r.get::<_, i64>(2)?,
        ))
    })? {
        let (k, v) = row?;
        sums.insert(k, v);
    }
    let mut snapshots: HashMap<(String, String), i64> = HashMap::new();
    let mut stmt = conn.prepare("SELECT account_id, month, balance FROM balance_snapshots")?;
    for row in stmt.query_map([], |r| {
        Ok((
            (r.get::<_, String>(0)?, r.get::<_, String>(1)?),
            r.get::<_, i64>(2)?,
        ))
    })? {
        let (k, v) = row?;
        snapshots.insert(k, v);
    }

    // Erster Monat mit Daten
    let current = today.with_day(1).unwrap_or(today);
    let ids: Vec<&str> = accounts.iter().map(|a| a.id.as_str()).collect();
    let first = sums
        .keys()
        .chain(snapshots.keys())
        .filter(|(a, _)| ids.contains(&a.as_str()))
        .filter_map(|(_, m)| NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").ok())
        .min()
        .unwrap_or(current)
        .min(current);
    let mut months: Vec<NaiveDate> = Vec::new();
    let mut m = current;
    while m >= first && months.len() < MAX_MONTHS {
        months.push(m);
        match m.checked_sub_months(Months::new(1)) {
            Some(prev) => m = prev,
            None => break,
        }
    }
    months.reverse();
    let keys: Vec<String> = months.iter().map(|m| ym(*m)).collect();

    // Stand je Konto am Monatsende, vom heutigen Stand rückwärts
    let mut history: Vec<NetMonth> = keys
        .iter()
        .map(|k| NetMonth {
            month: k.clone(),
            ..Default::default()
        })
        .collect();
    for a in &accounts {
        let mut balance = a.balance;
        for i in (0..keys.len()).rev() {
            if i + 1 < keys.len() {
                balance -= sums
                    .get(&(a.id.clone(), keys[i + 1].clone()))
                    .copied()
                    .unwrap_or(0);
                if a.kind == AccountKind::Depot
                    && let Some(s) = snapshots.get(&(a.id.clone(), keys[i].clone()))
                {
                    balance = *s;
                }
            }
            if balance >= 0 {
                history[i].assets += balance;
            } else {
                history[i].debts -= balance;
            }
        }
    }

    // Offene Raten am jeweiligen Monatsende
    let plans = plans::list(conn, today)?;
    for (i, start) in months.iter().enumerate() {
        let end = if i + 1 == months.len() {
            today
        } else {
            month_end(*start)
        };
        for p in &plans {
            let begins = NaiveDate::parse_from_str(&p.first_date, "%Y-%m-%d")
                .ok()
                .and_then(|d| d.with_day(1));
            if begins.is_some_and(|b| b <= *start) {
                history[i].debts += plans::derive(p.clone(), end).remaining_amount;
            }
        }
    }
    for h in &mut history {
        h.net = h.assets - h.debts;
    }

    let last = history.last().cloned().unwrap_or_default();
    let back = |n: usize| {
        history
            .len()
            .checked_sub(n + 1)
            .map(|i| last.net - history[i].net)
    };
    Ok(NetWorth {
        today: today.to_string(),
        assets: last.assets,
        debts: last.debts,
        net: last.net,
        change_month: back(1),
        change_year: back(12),
        accounts: accounts
            .into_iter()
            .map(|a| AccountValue {
                account_id: a.id,
                name: a.name,
                kind: a.kind,
                balance: a.balance,
            })
            .collect(),
        plans: plans
            .into_iter()
            .filter(|p| p.remaining_amount > 0)
            .map(|p| PlanDebt {
                plan_id: p.id,
                name: p.name,
                remaining: p.remaining_amount,
            })
            .collect(),
        history,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::accounts::AccountInput;
    use crate::ledger::plans::PlanInput;
    use crate::ledger::transactions::{self, TxInput};

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn account(conn: &Connection, name: &str, kind: AccountKind, balance: i64) -> String {
        accounts::save(
            conn,
            AccountInput {
                name: name.into(),
                kind: Some(kind),
                opening_balance: Some(balance),
                ..Default::default()
            },
        )
        .unwrap()
        .id
    }

    fn book(conn: &Connection, acc: &str, date: &str, amount: i64) {
        transactions::save_manual(
            conn,
            TxInput {
                account_id: acc.into(),
                booking_date: date.into(),
                amount,
                counterparty: Some("Test".into()),
                ..Default::default()
            },
        )
        .unwrap();
    }

    #[test]
    fn assets_debts_and_history() {
        let (_d, conn) = crate::db::test_conn();
        let today = d("2026-12-19");
        let giro = account(&conn, "Giro", AccountKind::Giro, 100_000);
        let card = account(&conn, "Karte", AccountKind::CreditCard, 0);
        // Oktober +2.000, November −500, Dezember +300
        book(&conn, &giro, "2026-10-01", 200_000);
        book(&conn, &giro, "2026-11-10", -50_000);
        book(&conn, &giro, "2026-12-01", 30_000);
        book(&conn, &card, "2026-12-05", -20_000);
        plans::save(
            &conn,
            PlanInput {
                name: "Sofa".into(),
                installment: 10_000,
                count: 3,
                first_date: "2026-11-15".into(),
                ..Default::default()
            },
            today,
        )
        .unwrap();

        let nw = net_worth(&conn, today).unwrap();
        // Giro 1.000 + 2.000 − 500 + 300 = 2.800; Karte −200; Sofa: 1 Rate offen
        assert_eq!(nw.assets, 280_000);
        assert_eq!(nw.debts, 20_000 + 10_000);
        assert_eq!(nw.net, 250_000);
        let months: Vec<&str> = nw.history.iter().map(|h| h.month.as_str()).collect();
        assert_eq!(months, ["2026-10", "2026-11", "2026-12"]);
        // Ende Oktober: Giro 3.000, Sofa noch nicht gekauft
        assert_eq!(nw.history[0].net, 300_000);
        // Ende November: Giro 2.500, Sofa: 2 Raten offen
        assert_eq!(nw.history[1].assets, 250_000);
        assert_eq!(nw.history[1].debts, 20_000);
        assert_eq!(nw.change_month, Some(250_000 - 230_000));
        assert_eq!(nw.change_year, None);
        assert_eq!(nw.plans.len(), 1);
        assert_eq!(nw.plans[0].remaining, 10_000);
    }

    #[test]
    fn depot_values_are_remembered() {
        let (_d, conn) = crate::db::test_conn();
        let giro = account(&conn, "Giro", AccountKind::Giro, 50_000);
        book(&conn, &giro, "2026-10-01", 10_000);
        let depot = account(&conn, "Depot", AccountKind::Depot, 1_000_000);

        // Im November angesehen: 10.000 €
        let nov = net_worth(&conn, d("2026-11-20")).unwrap();
        assert_eq!(nov.net, 1_060_000);
        // Im Dezember steht das Depot bei 12.000 €
        accounts::set_balance(&conn, &depot, 1_200_000).unwrap();
        let dec = net_worth(&conn, d("2026-12-19")).unwrap();
        let by_month: HashMap<&str, i64> = dec
            .history
            .iter()
            .map(|h| (h.month.as_str(), h.net))
            .collect();
        assert_eq!(by_month["2026-12"], 1_260_000);
        assert_eq!(by_month["2026-11"], 1_060_000, "gemerkter Depotwert");
        assert_eq!(dec.change_month, Some(200_000));
        // Oktober: kein gemerkter Wert, also wie November
        assert_eq!(by_month["2026-10"], 1_060_000);
    }

    #[test]
    fn empty_database() {
        let (_d, conn) = crate::db::test_conn();
        let nw = net_worth(&conn, d("2026-12-19")).unwrap();
        assert_eq!(nw.net, 0);
        assert_eq!(nw.history.len(), 1);
        assert_eq!(nw.change_month, None);
    }
}
