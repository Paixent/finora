//! Monatsbudgets je Ausgabenkategorie mit Ampel.
//!
//! Ein Budget gilt für eine Kategorie samt Unterkategorien. Ausgegeben ist die
//! Summe aller Buchungen des Monats in diesen Kategorien (Erstattungen mindern
//! sie). Die Ampel: grün unter 80 %, gelb ab 80 %, rot über 100 %.

use chrono::{Datelike, Months, NaiveDate};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use super::{new_id, now};
use crate::error::{FinoraError, Result};

/// Ab diesem Anteil (in Prozent) wird die Ampel gelb.
pub const WARN_PERCENT: i64 = 80;
const MAX_AMOUNT: i64 = 10_000_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    Warn,
    Over,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Budget {
    pub id: String,
    pub category_id: String,
    /// Budget pro Monat in Cent (positiv)
    pub amount: i64,
    /// Im Monat ausgegeben (positiv, Erstattungen abgezogen, nie unter 0)
    pub spent: i64,
    /// Ausgegeben in Prozent des Budgets (gerundet)
    pub percent: i64,
    pub status: Status,
    /// Durchschnitt der drei Monate davor (positiv)
    pub average: i64,
    /// Anteil des Monats, der schon vergangen ist (0–100, 100 für vergangene Monate)
    pub elapsed: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BudgetInput {
    pub id: Option<String>,
    pub category_id: String,
    pub amount: i64,
}

/// Vorschlag für ein Budget aus den Ausgaben der letzten drei Monate.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetSuggestion {
    pub category_id: String,
    pub average: i64,
    /// Vorgeschlagenes Budget: Durchschnitt, auf 10 € aufgerundet
    pub amount: i64,
}

fn month_start(month: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d")
        .map_err(|_| FinoraError::Invalid("month"))
}

/// Ausgaben (positiv) je Kategorie-ID im Zeitraum, Unterkategorien unter ihrer
/// Oberkategorie zusammengefasst und zusätzlich einzeln.
fn spent_by_category(
    conn: &Connection,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<std::collections::HashMap<String, i64>> {
    let mut stmt = conn.prepare(
        "SELECT t.category_id, c.parent_id, SUM(t.amount)
         FROM transactions t JOIN categories c ON c.id = t.category_id
         WHERE t.deleted_at IS NULL AND t.booking_date >= ?1 AND t.booking_date < ?2
           AND c.kind = 'expense'
         GROUP BY t.category_id",
    )?;
    let rows = stmt
        .query_map(params![from.to_string(), to.to_string()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut out = std::collections::HashMap::new();
    for (id, parent, sum) in rows {
        *out.entry(id).or_insert(0) -= sum;
        if let Some(parent) = parent {
            *out.entry(parent).or_insert(0) -= sum;
        }
    }
    Ok(out)
}

fn status(spent: i64, amount: i64) -> (i64, Status) {
    let percent = if amount > 0 {
        (spent * 100 + amount / 2) / amount
    } else {
        0
    };
    let status = if spent > amount {
        Status::Over
    } else if percent >= WARN_PERCENT {
        Status::Warn
    } else {
        Status::Ok
    };
    (percent, status)
}

/// Durchschnitt der (bis zu drei) vollen Monate vor `start` je Kategorie.
/// Monate, bevor die Daten beginnen, zählen nicht mit.
fn averages(conn: &Connection, start: NaiveDate) -> Result<std::collections::HashMap<String, i64>> {
    let first: Option<String> = conn.query_row(
        "SELECT MIN(booking_date) FROM transactions WHERE deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;
    let first = first.and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok());
    let months = super::forecast::full_months(first, start);
    let Some(oldest) = months.last() else {
        return Ok(std::collections::HashMap::new());
    };
    let n = months.len() as i64;
    let mut sums = spent_by_category(conn, month_start(oldest)?, start)?;
    for v in sums.values_mut() {
        *v = (*v).max(0) / n;
    }
    Ok(sums)
}

/// Budgets für den Monat `YYYY-MM`.
pub fn list(conn: &Connection, month: &str, today: NaiveDate) -> Result<Vec<Budget>> {
    let start = month_start(month)?;
    let end = start
        .checked_add_months(Months::new(1))
        .ok_or(FinoraError::Invalid("month"))?;
    let spent = spent_by_category(conn, start, end)?;
    let avg = averages(conn, start)?;
    let days = (end - start).num_days();
    let elapsed = if today >= end {
        100
    } else if today < start {
        0
    } else {
        (today - start).num_days().saturating_add(1) * 100 / days
    };
    let mut stmt = conn.prepare(
        "SELECT b.id, b.category_id, b.amount FROM budgets b
         JOIN categories c ON c.id = b.category_id AND c.deleted_at IS NULL
         WHERE b.deleted_at IS NULL ORDER BY b.created_at",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(|(id, category_id, amount)| {
            let s = spent.get(&category_id).copied().unwrap_or(0).max(0);
            let (percent, status) = status(s, amount);
            Budget {
                average: avg.get(&category_id).copied().unwrap_or(0),
                id,
                category_id,
                amount,
                spent: s,
                percent,
                status,
                elapsed,
            }
        })
        .collect())
}

/// Budget-Vorschläge für Ausgaben-Oberkategorien ohne Budget, größte zuerst.
pub fn suggestions(conn: &Connection, today: NaiveDate) -> Result<Vec<BudgetSuggestion>> {
    let start = today.with_day(1).unwrap_or(today);
    let avg = averages(conn, start)?;
    let mut stmt = conn.prepare(
        "SELECT c.id FROM categories c
         WHERE c.deleted_at IS NULL AND c.parent_id IS NULL AND c.kind = 'expense'
           AND NOT EXISTS (SELECT 1 FROM budgets b
                           WHERE b.category_id = c.id AND b.deleted_at IS NULL)",
    )?;
    let ids = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut out: Vec<BudgetSuggestion> = ids
        .into_iter()
        .filter_map(|id| {
            let average = avg.get(&id).copied().unwrap_or(0);
            (average >= 1_000).then(|| BudgetSuggestion {
                category_id: id,
                average,
                amount: (average + 999) / 1_000 * 1_000,
            })
        })
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.average));
    Ok(out)
}

pub fn get(conn: &Connection, id: &str, today: NaiveDate) -> Result<Budget> {
    let month = today.format("%Y-%m").to_string();
    list(conn, &month, today)?
        .into_iter()
        .find(|b| b.id == id)
        .ok_or(FinoraError::NotFound)
}

pub fn save(conn: &Connection, input: BudgetInput, today: NaiveDate) -> Result<Budget> {
    if !(1..=MAX_AMOUNT).contains(&input.amount) {
        return Err(FinoraError::Invalid("amount"));
    }
    let kind: Option<String> = conn
        .query_row(
            "SELECT kind FROM categories WHERE id = ?1 AND deleted_at IS NULL",
            params![input.category_id],
            |r| r.get(0),
        )
        .optional()?;
    if kind.as_deref() != Some("expense") {
        return Err(FinoraError::Invalid("category"));
    }
    let ts = now();
    let id = match input.id.filter(|s| !s.is_empty()) {
        Some(id) => {
            let changed = conn.execute(
                "UPDATE budgets SET category_id = ?2, amount = ?3, updated_at = ?4
                 WHERE id = ?1 AND deleted_at IS NULL",
                params![id, input.category_id, input.amount, ts],
            )?;
            if changed == 0 {
                return Err(FinoraError::NotFound);
            }
            id
        }
        None => {
            // Pro Kategorie gibt es nur ein Budget: vorhandenes überschreiben.
            let existing: Option<String> = conn
                .query_row(
                    "SELECT id FROM budgets WHERE category_id = ?1 AND deleted_at IS NULL",
                    params![input.category_id],
                    |r| r.get(0),
                )
                .optional()?;
            match existing {
                Some(id) => {
                    conn.execute(
                        "UPDATE budgets SET amount = ?2, updated_at = ?3 WHERE id = ?1",
                        params![id, input.amount, ts],
                    )?;
                    id
                }
                None => {
                    let id = new_id()?;
                    conn.execute(
                        "INSERT INTO budgets (id, category_id, amount, created_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?4)",
                        params![id, input.category_id, input.amount, ts],
                    )?;
                    id
                }
            }
        }
    };
    // Doppelte nach Kategoriewechsel aufräumen: das zuletzt gespeicherte gilt.
    conn.execute(
        "UPDATE budgets SET deleted_at = ?3, updated_at = ?3
         WHERE category_id = ?1 AND id <> ?2 AND deleted_at IS NULL",
        params![input.category_id, id, ts],
    )?;
    get(conn, &id, today)
}

pub fn delete(conn: &Connection, id: &str) -> Result<()> {
    let ts = now();
    let changed = conn.execute(
        "UPDATE budgets SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, ts],
    )?;
    if changed == 0 {
        return Err(FinoraError::NotFound);
    }
    Ok(())
}

/// Budgets einer gelöschten Kategorie gehen an die Oberkategorie, sonst weg.
pub fn move_category(conn: &Connection, from: &str, to: Option<&str>) -> Result<()> {
    let ts = now();
    match to {
        Some(to) => {
            conn.execute(
                "UPDATE budgets SET category_id = ?2, updated_at = ?3
                 WHERE category_id = ?1 AND deleted_at IS NULL
                   AND NOT EXISTS (SELECT 1 FROM budgets x WHERE x.category_id = ?2 AND x.deleted_at IS NULL)",
                params![from, to, ts],
            )?;
            conn.execute(
                "UPDATE budgets SET deleted_at = ?2, updated_at = ?2
                 WHERE category_id = ?1 AND deleted_at IS NULL",
                params![from, ts],
            )?;
        }
        None => {
            conn.execute(
                "UPDATE budgets SET deleted_at = ?2, updated_at = ?2
                 WHERE category_id = ?1 AND deleted_at IS NULL",
                params![from, ts],
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::accounts::{self, AccountInput};
    use crate::ledger::transactions::{self, TxInput};

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn book(conn: &Connection, acc: &str, date: &str, amount: i64, category: &str) {
        transactions::save_manual(
            conn,
            TxInput {
                account_id: acc.into(),
                booking_date: date.into(),
                amount,
                counterparty: Some("Test".into()),
                category_id: Some(category.into()),
                ..Default::default()
            },
        )
        .unwrap();
    }

    #[test]
    fn traffic_light_spent_and_average() {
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
        let food: String = conn
            .query_row(
                "SELECT id FROM categories WHERE parent_id IS NULL AND kind = 'expense' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        let child: Option<String> = conn
            .query_row(
                "SELECT id FROM categories WHERE parent_id = ?1 LIMIT 1",
                params![food],
                |r| r.get(0),
            )
            .optional()
            .unwrap();
        let child = child.unwrap_or_else(|| food.clone());
        // Drei Vormonate je 300 €, im Dezember 250 € ausgegeben und 20 € erstattet
        for m in ["2026-09-10", "2026-10-10", "2026-11-10"] {
            book(&conn, &acc, m, -30_000, &food);
        }
        book(&conn, &acc, "2026-12-03", -15_000, &food);
        book(&conn, &acc, "2026-12-08", -10_000, &child);
        book(&conn, &acc, "2026-12-09", 2_000, &child);
        let today = d("2026-12-19");
        let b = save(
            &conn,
            BudgetInput {
                category_id: food.clone(),
                amount: 30_000,
                ..Default::default()
            },
            today,
        )
        .unwrap();
        assert_eq!(
            b.spent, 23_000,
            "Unterkategorie zählt mit, Erstattung mindert"
        );
        assert_eq!(b.average, 30_000);
        assert_eq!(b.percent, 77);
        assert_eq!(b.status, Status::Ok);
        assert_eq!(b.elapsed, 61);

        // Zweites Budget für dieselbe Kategorie ersetzt das erste
        let b2 = save(
            &conn,
            BudgetInput {
                category_id: food.clone(),
                amount: 25_000,
                ..Default::default()
            },
            today,
        )
        .unwrap();
        assert_eq!(b2.id, b.id);
        assert_eq!(b2.status, Status::Warn);
        let nov = list(&conn, "2026-11", today).unwrap();
        assert_eq!(nov.len(), 1);
        assert_eq!(nov[0].status, Status::Over);
        assert_eq!(nov[0].elapsed, 100);

        assert!(
            suggestions(&conn, today)
                .unwrap()
                .iter()
                .all(|s| s.category_id != food)
        );
        assert!(matches!(
            save(
                &conn,
                BudgetInput {
                    category_id: "b-transfer".into(),
                    amount: 100,
                    ..Default::default()
                },
                today
            ),
            Err(FinoraError::Invalid("category"))
        ));
        delete(&conn, &b.id).unwrap();
        assert!(list(&conn, "2026-12", today).unwrap().is_empty());
    }

    #[test]
    fn suggests_rounded_averages() {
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
        let cat: String = conn
            .query_row(
                "SELECT id FROM categories WHERE parent_id IS NULL AND kind = 'expense' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        for m in ["2026-09-10", "2026-10-10", "2026-11-10"] {
            book(&conn, &acc, m, -12_345, &cat);
        }
        let s = suggestions(&conn, d("2026-12-19")).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].average, 12_345);
        assert_eq!(s[0].amount, 13_000);
    }

    #[test]
    fn average_only_over_months_with_data() {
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
        let cat: String = conn
            .query_row(
                "SELECT id FROM categories WHERE parent_id IS NULL AND kind = 'expense' LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        // Daten ab dem 2. November: nur der November ist ein voller Monat
        book(&conn, &acc, "2026-11-02", -20_000, &cat);
        book(&conn, &acc, "2026-11-20", -4_000, &cat);
        let s = suggestions(&conn, d("2026-12-19")).unwrap();
        assert_eq!(s[0].average, 24_000);
        // Ohne vollen Monat gibt es keine Vorschläge
        assert!(suggestions(&conn, d("2026-11-25")).unwrap().is_empty());
    }
}
