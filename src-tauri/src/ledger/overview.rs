//! Zahlen für die Übersicht: Gesamtsaldo, Einnahmen und Ausgaben im Monat,
//! größte Ausgabenbereiche und die letzten Buchungen.

use rusqlite::{Connection, params};
use serde::Serialize;

use super::transactions::{self, Transaction, TxFilter};
use crate::error::{FinoraError, Result};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategorySum {
    /// Oberkategorie (`None` = ohne Kategorie)
    pub category_id: Option<String>,
    pub amount: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthSums {
    pub income: i64,
    pub expense: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub account_count: i64,
    /// Summe der Kontostände aller nicht archivierten Konten (Cent)
    pub total_balance: i64,
    pub month: MonthSums,
    pub previous_month: MonthSums,
    pub uncategorized: i64,
    /// Ausgaben im Monat nach Oberkategorie, größte zuerst
    pub top_categories: Vec<CategorySum>,
    pub recent: Vec<Transaction>,
}

/// Erster und letzter Tag eines Monats `YYYY-MM`.
fn bounds(month: &str) -> Result<(String, String, String)> {
    let first = chrono::NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d")
        .map_err(|_| FinoraError::Invalid("month"))?;
    let next = first
        .checked_add_months(chrono::Months::new(1))
        .ok_or(FinoraError::Invalid("month"))?;
    let prev = first
        .checked_sub_months(chrono::Months::new(1))
        .ok_or(FinoraError::Invalid("month"))?;
    let last = next.pred_opt().ok_or(FinoraError::Invalid("month"))?;
    Ok((
        first.format("%Y-%m-%d").to_string(),
        last.format("%Y-%m-%d").to_string(),
        prev.format("%Y-%m").to_string(),
    ))
}

fn sums(conn: &Connection, month: &str) -> Result<MonthSums> {
    let (from, to, _) = bounds(month)?;
    let page = transactions::query(
        conn,
        &TxFilter {
            from: Some(from),
            to: Some(to),
            limit: Some(0),
            ..Default::default()
        },
    )?;
    Ok(MonthSums {
        income: page.income,
        expense: page.expense,
    })
}

pub fn summary(conn: &Connection, month: &str) -> Result<Overview> {
    let (from, to, prev) = bounds(month)?;
    let (account_count, total_balance): (i64, i64) = conn.query_row(
        "SELECT COUNT(*), COALESCE(SUM(a.opening_balance + (
                SELECT COALESCE(SUM(t.amount), 0) FROM transactions t
                WHERE t.account_id = a.id AND t.deleted_at IS NULL)), 0)
         FROM accounts a WHERE a.deleted_at IS NULL AND a.archived = 0",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let uncategorized: i64 = conn.query_row(
        "SELECT COUNT(*) FROM transactions WHERE deleted_at IS NULL AND category_id IS NULL",
        [],
        |r| r.get(0),
    )?;
    let mut stmt = conn.prepare(
        "SELECT COALESCE(c.parent_id, c.id) AS top, SUM(t.amount) AS total
         FROM transactions t
         LEFT JOIN categories c ON c.id = t.category_id
         WHERE t.deleted_at IS NULL AND t.amount < 0 AND t.booking_date BETWEEN ?1 AND ?2
           AND COALESCE(c.kind, 'expense') = 'expense'
         GROUP BY top ORDER BY total ASC LIMIT 6",
    )?;
    let top_categories = stmt
        .query_map(params![from, to], |r| {
            Ok(CategorySum {
                category_id: r.get(0)?,
                amount: r.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let recent = transactions::query(
        conn,
        &TxFilter {
            limit: Some(8),
            ..Default::default()
        },
    )?
    .items;
    Ok(Overview {
        account_count,
        total_balance,
        month: sums(conn, month)?,
        previous_month: sums(conn, &prev)?,
        uncategorized,
        top_categories,
        recent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn month_bounds() {
        assert_eq!(
            bounds("2026-02").unwrap(),
            ("2026-02-01".into(), "2026-02-28".into(), "2026-01".into())
        );
        assert_eq!(bounds("2026-01").unwrap().2, "2025-12");
        assert!(bounds("2026-13").is_err());
    }

    #[test]
    fn empty_database() {
        let (_d, conn) = crate::db::test_conn();
        let o = summary(&conn, "2026-12").unwrap();
        assert_eq!(o.account_count, 0);
        assert_eq!(o.total_balance, 0);
        assert!(o.recent.is_empty());
    }
}
