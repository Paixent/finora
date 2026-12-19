//! Monats- und Jahresberichte: Einnahmen, Ausgaben, Sparquote, Kategorien,
//! Empfänger und größte Ausgaben, jeweils mit dem Zeitraum davor zum Vergleich.
//!
//! Umbuchungen zwischen eigenen Konten (Kategorien der Art „Umbuchung“) zählen
//! weder als Einnahme noch als Ausgabe, genau wie in der Umsatzliste. Die
//! Kategorie-Tabellen summieren sich exakt zu den Gesamtwerten: Ausgaben sind
//! alle Abbuchungen, Einnahmen alle Eingänge, jeweils nach Oberkategorie.

use std::collections::HashMap;

use chrono::{Datelike, Months, NaiveDate};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use super::transactions::{self, Transaction, TxFilter};
use super::{budgets, networth};
use crate::error::{FinoraError, Result};

/// So viele Empfänger und größte Ausgaben enthält ein Bericht.
const TOP: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PeriodKind {
    Month,
    Year,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Period {
    pub kind: PeriodKind,
    /// `YYYY-MM` oder `YYYY`
    pub key: String,
    /// Erster Tag `YYYY-MM-DD`
    pub from: String,
    /// Letzter Tag einschließlich
    pub to: String,
    /// Zeitraum liegt ganz in der Vergangenheit
    pub complete: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Totals {
    pub income: i64,
    /// Negativ
    pub expense: i64,
    pub net: i64,
    /// Anteil der Einnahmen, der übrig blieb, in Prozent (eine Nachkommastelle);
    /// `None` ohne Einnahmen
    pub rate: Option<f64>,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CategoryLine {
    /// Oberkategorie, `None` = ohne Kategorie
    pub category_id: Option<String>,
    pub amount: i64,
    pub previous: i64,
    /// Anteil an der Summe in Prozent (eine Nachkommastelle)
    pub share: f64,
    pub count: i64,
    /// Monatsbudget, nur im Monatsbericht
    pub budget: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PayeeLine {
    pub name: String,
    /// Negativ
    pub amount: i64,
    pub count: i64,
}

/// Ein Tag (Monatsbericht) oder Monat (Jahresbericht).
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Point {
    /// `YYYY-MM-DD` oder `YYYY-MM`
    pub key: String,
    pub income: i64,
    pub expense: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub period: Period,
    pub previous: Period,
    pub totals: Totals,
    pub previous_totals: Totals,
    /// Größte zuerst
    pub expenses: Vec<CategoryLine>,
    pub income: Vec<CategoryLine>,
    pub series: Vec<Point>,
    pub previous_series: Vec<Point>,
    /// Empfänger mit den höchsten Ausgaben
    pub payees: Vec<PayeeLine>,
    /// Größte einzelne Ausgaben
    pub largest: Vec<Transaction>,
    pub uncategorized: i64,
    /// In Sparziele und Rücklagen eingezahlt minus entnommen
    pub saved: i64,
    /// Nettovermögen am Ende des Zeitraums und Veränderung dazu
    pub net_worth: Option<i64>,
    pub net_worth_change: Option<i64>,
    /// Ältester Monat mit Buchungen `YYYY-MM` (Grenze fürs Blättern)
    pub first_month: Option<String>,
}

fn date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

fn iso(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

fn ym(d: NaiveDate) -> String {
    d.format("%Y-%m").to_string()
}

/// Erster und letzter Tag eines Zeitraums.
fn bounds(kind: PeriodKind, key: &str) -> Result<(NaiveDate, NaiveDate)> {
    let bad = FinoraError::Invalid("period");
    let (first, months) = match kind {
        PeriodKind::Month if key.len() == 7 => (date(&format!("{key}-01")), 1),
        PeriodKind::Year if key.len() == 4 => (date(&format!("{key}-01-01")), 12),
        _ => (None, 0),
    };
    let first = first.ok_or(bad)?;
    let last = first
        .checked_add_months(Months::new(months))
        .and_then(|d| d.pred_opt())
        .ok_or(FinoraError::Invalid("period"))?;
    Ok((first, last))
}

fn period(kind: PeriodKind, first: NaiveDate, last: NaiveDate, today: NaiveDate) -> Period {
    Period {
        kind,
        key: match kind {
            PeriodKind::Month => ym(first),
            PeriodKind::Year => first.year().to_string(),
        },
        from: iso(first),
        to: iso(last),
        complete: last < today,
    }
}

/// Der Zeitraum davor: Vormonat oder Vorjahr.
fn previous(kind: PeriodKind, first: NaiveDate) -> Result<(NaiveDate, NaiveDate)> {
    let months = match kind {
        PeriodKind::Month => 1,
        PeriodKind::Year => 12,
    };
    let start = first
        .checked_sub_months(Months::new(months))
        .ok_or(FinoraError::Invalid("period"))?;
    let end = first.pred_opt().ok_or(FinoraError::Invalid("period"))?;
    Ok((start, end))
}

fn rate(income: i64, net: i64) -> Option<f64> {
    (income > 0).then(|| (net as f64 * 1000.0 / income as f64).round() / 10.0)
}

fn share(part: i64, total: i64) -> f64 {
    if total == 0 {
        0.0
    } else {
        (part as f64 * 1000.0 / total as f64).round() / 10.0
    }
}

fn totals(conn: &Connection, from: NaiveDate, to: NaiveDate) -> Result<Totals> {
    let page = transactions::query(
        conn,
        &TxFilter {
            from: Some(iso(from)),
            to: Some(iso(to)),
            limit: Some(0),
            ..Default::default()
        },
    )?;
    let net = page.income + page.expense;
    Ok(Totals {
        income: page.income,
        expense: page.expense,
        net,
        rate: rate(page.income, net),
        count: page.total,
    })
}

/// Summen je Oberkategorie: (Ausgaben, Einnahmen, Anzahl Ausgaben, Anzahl Einnahmen).
type CategorySums = HashMap<Option<String>, (i64, i64, i64, i64)>;

fn by_category(conn: &Connection, from: NaiveDate, to: NaiveDate) -> Result<CategorySums> {
    let mut stmt = conn.prepare(
        "SELECT COALESCE(c.parent_id, c.id) AS top,
                SUM(CASE WHEN t.amount < 0 THEN t.amount ELSE 0 END),
                SUM(CASE WHEN t.amount > 0 THEN t.amount ELSE 0 END),
                SUM(CASE WHEN t.amount < 0 THEN 1 ELSE 0 END),
                SUM(CASE WHEN t.amount > 0 THEN 1 ELSE 0 END)
         FROM transactions t
         LEFT JOIN categories c ON c.id = t.category_id
         WHERE t.deleted_at IS NULL AND COALESCE(c.kind, '') <> 'transfer'
           AND t.booking_date BETWEEN ?1 AND ?2
         GROUP BY top",
    )?;
    let rows = stmt
        .query_map(params![iso(from), iso(to)], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                (r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?),
            ))
        })?
        .collect::<rusqlite::Result<HashMap<_, _>>>()?;
    Ok(rows)
}

fn lines(
    now: &CategorySums,
    before: &CategorySums,
    expense: bool,
    total: i64,
    budgets: &HashMap<String, i64>,
) -> Vec<CategoryLine> {
    let pick = |v: &(i64, i64, i64, i64)| {
        if expense { (v.0, v.2) } else { (v.1, v.3) }
    };
    let mut out: Vec<CategoryLine> = now
        .iter()
        .filter_map(|(id, v)| {
            let (amount, count) = pick(v);
            (amount != 0).then(|| CategoryLine {
                category_id: id.clone(),
                amount,
                previous: before.get(id).map(|b| pick(b).0).unwrap_or(0),
                share: share(amount, total),
                count,
                budget: id.as_ref().and_then(|i| budgets.get(i).copied()),
            })
        })
        .collect();
    // Kategorien, die nur im Zeitraum davor vorkamen, mit 0 zeigen
    for (id, v) in before {
        let (amount, _) = pick(v);
        if amount != 0 && !now.get(id).is_some_and(|n| pick(n).0 != 0) {
            out.push(CategoryLine {
                category_id: id.clone(),
                amount: 0,
                previous: amount,
                share: 0.0,
                count: 0,
                budget: id.as_ref().and_then(|i| budgets.get(i).copied()),
            });
        }
    }
    out.sort_by(|a, b| {
        a.amount
            .abs()
            .cmp(&b.amount.abs())
            .reverse()
            .then(a.previous.abs().cmp(&b.previous.abs()).reverse())
            .then(a.category_id.cmp(&b.category_id))
    });
    out
}

/// Tages- oder Monatswerte über den ganzen Zeitraum, auch leere.
fn series(
    conn: &Connection,
    kind: PeriodKind,
    from: NaiveDate,
    to: NaiveDate,
) -> Result<Vec<Point>> {
    let len = match kind {
        PeriodKind::Month => 10,
        PeriodKind::Year => 7,
    };
    let mut stmt = conn.prepare(
        "SELECT substr(t.booking_date, 1, ?3),
                SUM(CASE WHEN t.amount > 0 THEN t.amount ELSE 0 END),
                SUM(CASE WHEN t.amount < 0 THEN t.amount ELSE 0 END)
         FROM transactions t
         LEFT JOIN categories c ON c.id = t.category_id
         WHERE t.deleted_at IS NULL AND COALESCE(c.kind, '') <> 'transfer'
           AND t.booking_date BETWEEN ?1 AND ?2
         GROUP BY 1",
    )?;
    let sums = stmt
        .query_map(params![iso(from), iso(to), len], |r| {
            Ok((
                r.get::<_, String>(0)?,
                (r.get::<_, i64>(1)?, r.get::<_, i64>(2)?),
            ))
        })?
        .collect::<rusqlite::Result<HashMap<_, _>>>()?;
    let keys: Vec<String> = match kind {
        PeriodKind::Month => from.iter_days().take_while(|d| *d <= to).map(iso).collect(),
        PeriodKind::Year => (0..12)
            .filter_map(|m| from.checked_add_months(Months::new(m)))
            .map(ym)
            .collect(),
    };
    Ok(keys
        .into_iter()
        .map(|key| {
            let (income, expense) = sums.get(&key).copied().unwrap_or_default();
            Point {
                key,
                income,
                expense,
            }
        })
        .collect())
}

fn payees(conn: &Connection, from: NaiveDate, to: NaiveDate) -> Result<Vec<PayeeLine>> {
    let mut stmt = conn.prepare(
        "SELECT MAX(trim(t.counterparty)), SUM(t.amount), COUNT(*)
         FROM transactions t
         LEFT JOIN categories c ON c.id = t.category_id
         WHERE t.deleted_at IS NULL AND COALESCE(c.kind, '') <> 'transfer'
           AND t.amount < 0 AND trim(COALESCE(t.counterparty, '')) <> ''
           AND t.booking_date BETWEEN ?1 AND ?2
         GROUP BY lower(trim(t.counterparty))
         ORDER BY 2 ASC, 1 ASC
         LIMIT ?3",
    )?;
    let rows = stmt
        .query_map(params![iso(from), iso(to), TOP as i64], |r| {
            Ok(PayeeLine {
                name: r.get(0)?,
                amount: r.get(1)?,
                count: r.get(2)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn largest(conn: &Connection, from: NaiveDate, to: NaiveDate) -> Result<Vec<Transaction>> {
    let mut stmt = conn.prepare(
        "SELECT t.id FROM transactions t
         LEFT JOIN categories c ON c.id = t.category_id
         WHERE t.deleted_at IS NULL AND COALESCE(c.kind, '') <> 'transfer'
           AND t.amount < 0 AND t.booking_date BETWEEN ?1 AND ?2
         ORDER BY t.amount ASC, t.booking_date DESC, t.id
         LIMIT ?3",
    )?;
    let ids = stmt
        .query_map(params![iso(from), iso(to), TOP as i64], |r| {
            r.get::<_, String>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    ids.iter().map(|id| transactions::get(conn, id)).collect()
}

/// Alle Buchungen des Zeitraums, älteste zuerst (für den Excel-Export).
pub fn all_transactions(conn: &Connection, report: &Report) -> Result<Vec<Transaction>> {
    let mut items = transactions::query(
        conn,
        &TxFilter {
            from: Some(report.period.from.clone()),
            to: Some(report.period.to.clone()),
            limit: Some(u32::MAX),
            ..Default::default()
        },
    )?
    .items;
    items.reverse();
    Ok(items)
}

fn saved(conn: &Connection, from: NaiveDate, to: NaiveDate) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(e.amount), 0) FROM goal_entries e
         JOIN goals g ON g.id = e.goal_id AND g.deleted_at IS NULL
         WHERE e.deleted_at IS NULL AND e.date BETWEEN ?1 AND ?2",
        params![iso(from), iso(to)],
        |r| r.get(0),
    )?)
}

pub fn report(conn: &Connection, kind: PeriodKind, key: &str, today: NaiveDate) -> Result<Report> {
    let (first, last) = bounds(kind, key)?;
    let (pfirst, plast) = previous(kind, first)?;
    let totals_now = totals(conn, first, last)?;
    let totals_before = totals(conn, pfirst, plast)?;
    let now = by_category(conn, first, last)?;
    let before = by_category(conn, pfirst, plast)?;
    let budgets: HashMap<String, i64> = match kind {
        PeriodKind::Month => budgets::list(conn, &ym(first), today)?
            .into_iter()
            .map(|b| (b.category_id, b.amount))
            .collect(),
        PeriodKind::Year => HashMap::new(),
    };
    let uncategorized: i64 = conn.query_row(
        "SELECT COUNT(*) FROM transactions
         WHERE deleted_at IS NULL AND category_id IS NULL AND booking_date BETWEEN ?1 AND ?2",
        params![iso(first), iso(last)],
        |r| r.get(0),
    )?;
    let first_month: Option<String> = conn.query_row(
        "SELECT substr(MIN(booking_date), 1, 7) FROM transactions WHERE deleted_at IS NULL",
        [],
        |r| r.get(0),
    )?;

    // Nettovermögen am Ende des Zeitraums (oder heute, wenn er noch läuft)
    let (net_worth, net_worth_change) = if first > today {
        (None, None)
    } else {
        let nw = networth::net_worth(conn, today)?;
        let end = ym(last.min(today));
        let before_end = ym(plast.min(today));
        let at = |m: &str| nw.history.iter().find(|h| h.month == m).map(|h| h.net);
        let value = at(&end);
        (value, value.zip(at(&before_end)).map(|(a, b)| a - b))
    };

    Ok(Report {
        period: period(kind, first, last, today),
        previous: period(kind, pfirst, plast, today),
        expenses: lines(&now, &before, true, totals_now.expense, &budgets),
        income: lines(&now, &before, false, totals_now.income, &budgets),
        totals: totals_now,
        previous_totals: totals_before,
        series: series(conn, kind, first, last)?,
        previous_series: series(conn, kind, pfirst, plast)?,
        payees: payees(conn, first, last)?,
        largest: largest(conn, first, last)?,
        uncategorized,
        saved: saved(conn, first, last)?,
        net_worth,
        net_worth_change,
        first_month,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::accounts::{self, AccountInput, AccountKind};
    use crate::ledger::transactions::TxInput;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn book(conn: &Connection, acc: &str, date: &str, amount: i64, who: &str, cat: Option<&str>) {
        transactions::save_manual(
            conn,
            TxInput {
                account_id: acc.into(),
                booking_date: date.into(),
                amount,
                counterparty: Some(who.into()),
                category_id: cat.map(Into::into),
                ..Default::default()
            },
        )
        .unwrap();
    }

    fn setup() -> (tempfile::TempDir, Connection, String) {
        let (dir, conn) = crate::db::test_conn();
        let giro = accounts::save(
            &conn,
            AccountInput {
                name: "Giro".into(),
                kind: Some(AccountKind::Giro),
                opening_balance: Some(100_000),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
        // November
        book(
            &conn,
            &giro,
            "2026-11-01",
            250_000,
            "Arbeitgeber",
            Some("b-salary"),
        );
        book(
            &conn,
            &giro,
            "2026-11-03",
            -90_000,
            "Vermieter",
            Some("b-rent"),
        );
        book(
            &conn,
            &giro,
            "2026-11-10",
            -8_000,
            "Rewe",
            Some("b-groceries"),
        );
        // Dezember
        book(
            &conn,
            &giro,
            "2026-12-01",
            250_000,
            "Arbeitgeber",
            Some("b-salary"),
        );
        book(
            &conn,
            &giro,
            "2026-12-02",
            -90_000,
            "Vermieter",
            Some("b-rent"),
        );
        book(
            &conn,
            &giro,
            "2026-12-05",
            -6_000,
            "REWE ",
            Some("b-groceries"),
        );
        book(
            &conn,
            &giro,
            "2026-12-09",
            -4_000,
            "Rewe",
            Some("b-groceries"),
        );
        book(
            &conn,
            &giro,
            "2026-12-12",
            2_000,
            "Rewe",
            Some("b-groceries"),
        );
        book(
            &conn,
            &giro,
            "2026-12-15",
            -50_000,
            "Tagesgeld",
            Some("b-savings"),
        );
        book(&conn, &giro, "2026-12-16", -1_500, "Kiosk", None);
        (dir, conn, giro)
    }

    #[test]
    fn month_totals_categories_and_comparison() {
        let (_d, conn, _) = setup();
        let r = report(&conn, PeriodKind::Month, "2026-12", d("2026-12-19")).unwrap();
        assert_eq!(r.period.from, "2026-12-01");
        assert_eq!(r.period.to, "2026-12-31");
        assert!(!r.period.complete);
        assert_eq!(r.previous.key, "2026-11");
        assert!(r.previous.complete);
        // Umbuchung aufs Tagesgeld zählt nicht
        assert_eq!(r.totals.income, 252_000);
        assert_eq!(r.totals.expense, -101_500);
        assert_eq!(r.totals.net, 150_500);
        assert_eq!(r.totals.rate, Some(59.7));
        assert_eq!(r.previous_totals.net, 152_000);
        // Ausgaben nach Oberkategorie, summieren sich zur Gesamtsumme
        let sum: i64 = r.expenses.iter().map(|l| l.amount).sum();
        assert_eq!(sum, r.totals.expense);
        assert_eq!(r.expenses[0].category_id.as_deref(), Some("b-housing"));
        assert_eq!(r.expenses[0].amount, -90_000);
        assert_eq!(r.expenses[0].previous, -90_000);
        let food = r
            .expenses
            .iter()
            .find(|l| l.category_id.as_deref() == Some("b-food"))
            .unwrap();
        assert_eq!(
            (food.amount, food.previous, food.count),
            (-10_000, -8_000, 2)
        );
        assert!(
            r.expenses
                .iter()
                .any(|l| l.category_id.is_none() && l.amount == -1_500)
        );
        // Erstattung im Supermarkt zählt als Einnahme
        let sum: i64 = r.income.iter().map(|l| l.amount).sum();
        assert_eq!(sum, r.totals.income);
        assert_eq!(r.uncategorized, 1);
        assert_eq!(r.series.len(), 31);
        assert_eq!(r.series[1].expense, -90_000);
        assert_eq!(r.previous_series.len(), 30);
        assert_eq!(r.first_month.as_deref(), Some("2026-11"));
    }

    #[test]
    fn payees_and_largest() {
        let (_d, conn, _) = setup();
        let r = report(&conn, PeriodKind::Month, "2026-12", d("2026-12-19")).unwrap();
        assert_eq!(r.payees[0].name, "Vermieter");
        // „REWE “ und „Rewe“ sind derselbe Empfänger, die Erstattung zählt hier nicht
        let rewe = r
            .payees
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case("rewe"))
            .unwrap();
        assert_eq!((rewe.amount, rewe.count), (-10_000, 2));
        assert!(!r.payees.iter().any(|p| p.name == "Tagesgeld"));
        assert_eq!(r.largest[0].amount, -90_000);
        assert_eq!(r.largest.len(), 4);
    }

    #[test]
    fn year_report_and_net_worth() {
        let (_d, conn, _) = setup();
        let r = report(&conn, PeriodKind::Year, "2026", d("2026-12-19")).unwrap();
        assert_eq!(r.series.len(), 12);
        assert_eq!(r.series[10].key, "2026-11");
        assert_eq!(r.series[10].income, 250_000);
        assert_eq!(r.totals.income, 502_000);
        assert_eq!(r.previous.key, "2025");
        assert_eq!(r.previous_totals.count, 0);
        // Anfangsstand plus alle Buchungen; die Umbuchung verlässt das Giro,
        // ein Tagesgeld-Konto gibt es im Test nicht
        assert_eq!(r.net_worth, Some(100_000 + 152_000 + 150_500 - 50_000));
        assert!(r.expenses.iter().all(|l| l.budget.is_none()));
    }

    #[test]
    fn rejects_bad_periods() {
        let (_d, conn, _) = setup();
        let today = d("2026-12-19");
        for (kind, key) in [
            (PeriodKind::Month, "2026"),
            (PeriodKind::Month, "2026-13"),
            (PeriodKind::Year, "2026-12"),
            (PeriodKind::Year, "abcd"),
        ] {
            assert!(matches!(
                report(&conn, kind, key, today),
                Err(FinoraError::Invalid("period"))
            ));
        }
    }
}
