//! Wiederkehrende Zahlungen: Rhythmen (monatlich, jährlich …) und das Erkennen von
//! Abos, Verträgen und regelmäßigen Einnahmen in den Buchungen.
//!
//! Erkannt wird nur, was eindeutig regelmäßig ist: gleicher Empfänger, ähnlicher
//! Betrag, gleichmäßige Abstände und zuletzt noch gebucht. Der Nutzer bestätigt
//! jeden Vorschlag, erst dann wird daraus ein Vertrag.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, Days, Months, NaiveDate};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use super::{fold, now};
use crate::error::Result;

/// Wie oft eine Zahlung wiederkehrt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interval {
    Weekly,
    Biweekly,
    Monthly,
    Quarterly,
    HalfYearly,
    Yearly,
}

impl Interval {
    pub const ALL: [Self; 6] = [
        Self::Weekly,
        Self::Biweekly,
        Self::Monthly,
        Self::Quarterly,
        Self::HalfYearly,
        Self::Yearly,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Weekly => "weekly",
            Self::Biweekly => "biweekly",
            Self::Monthly => "monthly",
            Self::Quarterly => "quarterly",
            Self::HalfYearly => "half_yearly",
            Self::Yearly => "yearly",
        }
    }

    pub fn parse(s: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|i| i.as_str() == s)
            .unwrap_or(Self::Monthly)
    }

    /// Ungefähre Länge in Tagen.
    pub fn days(self) -> f64 {
        match self {
            Self::Weekly => 7.0,
            Self::Biweekly => 14.0,
            Self::Monthly => 30.44,
            Self::Quarterly => 91.31,
            Self::HalfYearly => 182.62,
            Self::Yearly => 365.25,
        }
    }

    /// Abstände in Tagen, die noch als dieser Rhythmus gelten.
    fn range(self) -> (i64, i64) {
        match self {
            Self::Weekly => (5, 9),
            Self::Biweekly => (12, 16),
            Self::Monthly => (25, 35),
            Self::Quarterly => (80, 100),
            Self::HalfYearly => (170, 195),
            Self::Yearly => (345, 385),
        }
    }

    fn from_gap(days: i64) -> Option<Self> {
        Self::ALL.into_iter().find(|i| {
            let (lo, hi) = i.range();
            (lo..=hi).contains(&days)
        })
    }

    /// Mindestzahl an Buchungen, damit der Rhythmus als sicher gilt.
    fn min_count(self) -> usize {
        match self {
            Self::Weekly | Self::Biweekly => 4,
            Self::Monthly => 3,
            Self::Quarterly | Self::HalfYearly | Self::Yearly => 2,
        }
    }

    /// Datum `n` Rhythmen nach `start`. Monate werden vom Startdatum aus gezählt,
    /// damit z. B. der 31. nicht nach und nach zum 28. wird.
    pub fn step(self, start: NaiveDate, n: u32) -> Option<NaiveDate> {
        let months = |m: u32| start.checked_add_months(Months::new(m.checked_mul(n)?));
        match self {
            Self::Weekly => start.checked_add_days(Days::new(7 * u64::from(n))),
            Self::Biweekly => start.checked_add_days(Days::new(14 * u64::from(n))),
            Self::Monthly => months(1),
            Self::Quarterly => months(3),
            Self::HalfYearly => months(6),
            Self::Yearly => months(12),
        }
    }

    /// Erste Fälligkeit ab `from` (einschließlich), ausgehend von `anchor`.
    pub fn next_on_or_after(self, anchor: NaiveDate, from: NaiveDate) -> Option<NaiveDate> {
        if anchor >= from {
            return Some(anchor);
        }
        // Grob vorspringen, dann genau weiterzählen.
        let approx = ((from - anchor).num_days() as f64 / self.days()).floor() as u32;
        let mut n = approx.saturating_sub(1);
        loop {
            let d = self.step(anchor, n)?;
            if d >= from {
                return Some(d);
            }
            n += 1;
        }
    }

    /// Betrag auf einen Monat umgerechnet (gerundet auf ganze Cent).
    pub fn monthly(self, amount: i64) -> i64 {
        let (num, den) = match self {
            Self::Weekly => (52, 12),
            Self::Biweekly => (26, 12),
            Self::Monthly => (1, 1),
            Self::Quarterly => (1, 3),
            Self::HalfYearly => (1, 6),
            Self::Yearly => (1, 12),
        };
        let v = amount * num;
        // kaufmännisch runden, auch bei negativen Beträgen
        if v >= 0 {
            (v + den / 2) / den
        } else {
            -((-v + den / 2) / den)
        }
    }
}

/// Art eines Vertrags (für Anzeige, Auswertung und Vorschläge).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContractKind {
    Subscription,
    Contract,
    Insurance,
    StandingOrder,
    Loan,
    Income,
    Other,
}

impl ContractKind {
    pub const ALL: [Self; 7] = [
        Self::Subscription,
        Self::Contract,
        Self::Insurance,
        Self::StandingOrder,
        Self::Loan,
        Self::Income,
        Self::Other,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Subscription => "subscription",
            Self::Contract => "contract",
            Self::Insurance => "insurance",
            Self::StandingOrder => "standing_order",
            Self::Loan => "loan",
            Self::Income => "income",
            Self::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|k| k.as_str() == s)
            .unwrap_or(Self::Other)
    }

    /// Vorschlag anhand von Kategorie und Buchungstext.
    fn guess(category_id: Option<&str>, booking_text: Option<&str>, income: bool) -> Self {
        let key = category_id.and_then(|c| c.strip_prefix("b-")).unwrap_or("");
        match key {
            "subscriptions" => return Self::Subscription,
            "insurance" => return Self::Insurance,
            "loans" => return Self::Loan,
            "rent" | "utilities" | "internet" | "fitness" => return Self::Contract,
            _ => {}
        }
        if income {
            return Self::Income;
        }
        if booking_text.is_some_and(|b| fold(b).contains("dauerauftrag")) {
            return Self::StandingOrder;
        }
        Self::Contract
    }
}

/// Eine Buchung, soweit sie für das Erkennen gebraucht wird.
#[derive(Debug, Clone)]
pub struct TxLite {
    pub id: String,
    pub account_id: String,
    pub date: NaiveDate,
    pub amount: i64,
    pub counterparty: String,
    pub booking_text: Option<String>,
    pub category_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sample {
    pub date: String,
    pub amount: i64,
}

/// Ein erkannter Kandidat für einen Vertrag.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    /// Schlüssel zum Ignorieren (Richtung, Empfänger, Rhythmus)
    pub key: String,
    /// Empfänger, wie er zuletzt gebucht wurde
    pub name: String,
    /// Text, an dem künftige Buchungen erkannt werden (gefaltet)
    pub pattern: String,
    pub kind: ContractKind,
    pub interval: Interval,
    /// Letzter Betrag in Cent
    pub amount: i64,
    /// Betrag davor, wenn er sich geändert hat
    pub previous_amount: Option<i64>,
    pub monthly: i64,
    pub count: usize,
    pub first_date: String,
    pub last_date: String,
    pub next_date: String,
    pub account_id: String,
    pub category_id: Option<String>,
    /// Die letzten Buchungen, neueste zuerst
    pub samples: Vec<Sample>,
}

/// Gefalteter Empfänger ohne Ziffern: „REWE Markt 4711“ → „rewe markt“.
pub fn name_key(counterparty: &str) -> String {
    fold(counterparty)
        .split_whitespace()
        .map(|w| {
            w.chars()
                .filter(|c| !c.is_ascii_digit())
                .collect::<String>()
        })
        .filter(|w| w.chars().any(char::is_alphabetic))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Teilt Buchungen eines Empfängers nach Betragsstufen (z. B. 0,99 € und 9,99 €
/// bei Apple). Preiserhöhungen bis etwa 25 % bleiben in derselben Stufe.
fn clusters(txs: &[&TxLite]) -> Vec<Vec<TxLite>> {
    let mut sorted: Vec<&TxLite> = txs.to_vec();
    sorted.sort_by_key(|t| t.amount.abs());
    let mut out: Vec<Vec<TxLite>> = Vec::new();
    for t in sorted {
        let fits = out.last().is_some_and(|c| {
            let lo = c[0].amount.abs().max(1);
            let prev = c[c.len() - 1].amount.abs().max(1);
            t.amount.abs() * 100 <= prev * 125 && t.amount.abs() * 100 <= lo * 160
        });
        match out.last_mut() {
            Some(c) if fits => c.push(t.clone()),
            _ => out.push(vec![t.clone()]),
        }
    }
    out
}

fn median(v: &mut [i64]) -> i64 {
    v.sort_unstable();
    v[v.len() / 2]
}

/// Sucht regelmäßige Zahlungen. `txs` sollten die letzten 15 Monate abdecken,
/// ohne Umbuchungen.
pub fn detect(txs: &[TxLite], today: NaiveDate) -> Vec<Suggestion> {
    let mut groups: HashMap<(bool, String), Vec<&TxLite>> = HashMap::new();
    for t in txs {
        let key = name_key(&t.counterparty);
        if key.chars().filter(|c| c.is_alphabetic()).count() < 2 || t.amount == 0 {
            continue;
        }
        groups.entry((t.amount > 0, key)).or_default().push(t);
    }
    let mut out = Vec::new();
    for ((income, key), list) in groups {
        if list.len() < 2 {
            continue;
        }
        for mut c in clusters(&list) {
            c.sort_by(|a, b| a.date.cmp(&b.date).then(a.id.cmp(&b.id)));
            // Mehrere Buchungen am selben Tag zählen einmal.
            c.dedup_by(|b, a| a.date == b.date);
            if let Some(s) = judge(&c, income, &key, today) {
                out.push(s);
            }
        }
    }
    out.sort_by(|a, b| {
        b.monthly
            .abs()
            .cmp(&a.monthly.abs())
            .then(a.name.cmp(&b.name))
    });
    out
}

fn judge(c: &[TxLite], income: bool, key: &str, today: NaiveDate) -> Option<Suggestion> {
    if c.len() < 2 {
        return None;
    }
    let mut gaps: Vec<i64> = c
        .windows(2)
        .map(|w| (w[1].date - w[0].date).num_days())
        .collect();
    let interval = Interval::from_gap(median(&mut gaps.clone()))?;
    if c.len() < interval.min_count() {
        return None;
    }
    // Mindestens drei Viertel der Abstände müssen passen (eine ausgelassene
    // Zahlung, also der doppelte Abstand, ist erlaubt).
    let (lo, hi) = interval.range();
    let fitting = gaps
        .iter_mut()
        .filter(|g| (lo..=hi).contains(*g) || (2 * lo..=2 * hi).contains(*g))
        .count();
    if fitting * 4 < gaps.len() * 3 {
        return None;
    }
    let last = c.last()?;
    // Zuletzt noch gebucht? Sonst ist der Vertrag vermutlich beendet.
    let overdue = (today - last.date).num_days() as f64;
    if overdue > interval.days() * 1.5 + 7.0 {
        return None;
    }
    let prev = &c[c.len() - 2];
    let previous_amount = (prev.amount != last.amount).then_some(prev.amount);
    let mut cats: HashMap<&str, usize> = HashMap::new();
    for t in c {
        if let Some(cat) = t.category_id.as_deref() {
            *cats.entry(cat).or_default() += 1;
        }
    }
    let category_id = cats
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0)))
        .map(|(c, _)| c.to_string());
    let kind = ContractKind::guess(category_id.as_deref(), last.booking_text.as_deref(), income);
    let next = interval.step(last.date, 1)?;
    Some(Suggestion {
        key: format!(
            "{}|{}|{}",
            if income { "in" } else { "out" },
            key,
            interval.as_str()
        ),
        name: last.counterparty.trim().to_string(),
        pattern: key.to_string(),
        kind,
        interval,
        amount: last.amount,
        previous_amount,
        monthly: interval.monthly(last.amount),
        count: c.len(),
        first_date: c[0].date.to_string(),
        last_date: last.date.to_string(),
        next_date: next.to_string(),
        account_id: last.account_id.clone(),
        category_id,
        samples: c
            .iter()
            .rev()
            .take(6)
            .map(|t| Sample {
                date: t.date.to_string(),
                amount: t.amount,
            })
            .collect(),
    })
}

/// Buchungen der letzten 15 Monate ohne Umbuchungen und Bargeld.
pub fn load(conn: &Connection, today: NaiveDate) -> Result<Vec<TxLite>> {
    let since = today
        .checked_sub_months(Months::new(15))
        .unwrap_or(today)
        .with_day(1)
        .unwrap_or(today);
    let mut stmt = conn.prepare(
        "SELECT t.id, t.account_id, t.booking_date, t.amount, t.counterparty, t.booking_text, t.category_id
         FROM transactions t
         LEFT JOIN categories c ON c.id = t.category_id
         WHERE t.deleted_at IS NULL AND t.booking_date >= ?1
           AND COALESCE(c.kind, '') <> 'transfer'
           AND COALESCE(t.category_id, '') <> 'b-cash'
           AND t.counterparty IS NOT NULL",
    )?;
    let rows = stmt
        .query_map(params![since.to_string()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, Option<String>>(5)?,
                r.get::<_, Option<String>>(6)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .filter_map(
            |(id, account_id, date, amount, counterparty, booking_text, category_id)| {
                Some(TxLite {
                    id,
                    account_id,
                    date: NaiveDate::parse_from_str(&date, "%Y-%m-%d").ok()?,
                    amount,
                    counterparty,
                    booking_text,
                    category_id,
                })
            },
        )
        .collect())
}

/// Vorschläge ohne bereits angelegte Verträge und ohne ignorierte.
pub fn suggestions(conn: &Connection, today: NaiveDate) -> Result<Vec<Suggestion>> {
    let dismissed: HashSet<String> = {
        let mut stmt = conn.prepare("SELECT key FROM recurring_dismissed")?;
        stmt.query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };
    let patterns: Vec<(bool, String)> = {
        let mut stmt = conn.prepare(
            "SELECT amount, match_pattern FROM contracts
             WHERE deleted_at IS NULL AND match_pattern IS NOT NULL AND match_pattern <> ''",
        )?;
        stmt.query_map([], |r| {
            Ok((r.get::<_, i64>(0)? > 0, r.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?
    };
    let txs = load(conn, today)?;
    Ok(detect(&txs, today)
        .into_iter()
        .filter(|s| !dismissed.contains(&s.key))
        .filter(|s| {
            let income = s.amount > 0;
            !patterns
                .iter()
                .any(|(inc, p)| *inc == income && s.pattern.contains(&fold(p)))
        })
        .collect())
}

pub fn dismiss(conn: &Connection, key: &str) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO recurring_dismissed (key, created_at) VALUES (?1, ?2)",
        params![key, now()],
    )?;
    Ok(())
}

/// Ignorierte Vorschläge wieder anzeigen.
pub fn reset_dismissed(conn: &Connection) -> Result<usize> {
    Ok(conn.execute("DELETE FROM recurring_dismissed", [])?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn tx(date: &str, amount: i64, cp: &str) -> TxLite {
        TxLite {
            id: format!("{cp}-{date}-{amount}"),
            account_id: "a".into(),
            date: d(date),
            amount,
            counterparty: cp.into(),
            booking_text: None,
            category_id: None,
        }
    }

    #[test]
    fn steps_and_monthly_amounts() {
        let i = Interval::Monthly;
        assert_eq!(i.step(d("2026-01-31"), 1), Some(d("2026-02-28")));
        assert_eq!(i.step(d("2026-01-31"), 2), Some(d("2026-03-31")));
        assert_eq!(
            Interval::Quarterly.step(d("2026-11-15"), 1),
            Some(d("2027-02-15"))
        );
        assert_eq!(
            i.next_on_or_after(d("2026-01-15"), d("2026-12-19")),
            Some(d("2027-01-15"))
        );
        assert_eq!(
            i.next_on_or_after(d("2026-01-15"), d("2026-12-15")),
            Some(d("2026-12-15"))
        );
        assert_eq!(
            Interval::Weekly.next_on_or_after(d("2026-12-01"), d("2026-12-19")),
            Some(d("2026-12-22"))
        );
        assert_eq!(Interval::Yearly.monthly(-12_000), -1_000);
        assert_eq!(Interval::Quarterly.monthly(-1_000), -333);
        assert_eq!(Interval::Weekly.monthly(1_000), 4_333);
        assert_eq!(Interval::parse("half_yearly"), Interval::HalfYearly);
    }

    #[test]
    fn finds_monthly_subscription_with_price_change() {
        let mut txs = vec![
            tx("2026-08-05", -1_299, "Netflix International B.V."),
            tx("2026-09-05", -1_299, "Netflix International B.V."),
            tx("2026-10-06", -1_299, "Netflix International B.V."),
            tx("2026-11-05", -1_399, "NETFLIX INTERNATIONAL B.V."),
            tx("2026-12-05", -1_399, "Netflix International B.V."),
        ];
        txs[0].category_id = Some("b-subscriptions".into());
        txs[4].category_id = Some("b-subscriptions".into());
        let found = detect(&txs, d("2026-12-19"));
        assert_eq!(found.len(), 1);
        let s = &found[0];
        assert_eq!(s.interval, Interval::Monthly);
        assert_eq!(s.kind, ContractKind::Subscription);
        assert_eq!(s.amount, -1_399);
        assert_eq!(s.previous_amount, None, "die letzten beiden sind gleich");
        assert_eq!(s.count, 5);
        assert_eq!(s.next_date, "2027-01-05");
        assert_eq!(s.pattern, "netflix international b.v.");
        assert_eq!(s.key, "out|netflix international b.v.|monthly");
        assert_eq!(s.samples[0].amount, -1_399);
    }

    #[test]
    fn yearly_insurance_and_salary() {
        let mut txs = vec![
            tx("2025-12-01", -11_350, "Allianz Versicherungs-AG"),
            tx("2026-12-01", -11_900, "Allianz Versicherungs-AG"),
        ];
        txs[1].category_id = Some("b-insurance".into());
        for m in ["09", "10", "11", "12"] {
            txs.push(tx(&format!("2026-{m}-01"), 248_312, "Muster GmbH"));
        }
        let found = detect(&txs, d("2026-12-19"));
        assert_eq!(found.len(), 2);
        let salary = found.iter().find(|s| s.amount > 0).unwrap();
        assert_eq!(salary.kind, ContractKind::Income);
        assert_eq!(salary.interval, Interval::Monthly);
        let ins = found.iter().find(|s| s.amount < 0).unwrap();
        assert_eq!(ins.interval, Interval::Yearly);
        assert_eq!(ins.kind, ContractKind::Insurance);
        assert_eq!(ins.previous_amount, Some(-11_350));
        assert_eq!(ins.monthly, -992);
    }

    #[test]
    fn ignores_irregular_and_ended_payments() {
        let txs = vec![
            // Supermarkt: unregelmäßige Abstände und Beträge
            tx("2026-11-02", -4_210, "REWE Markt 4711"),
            tx("2026-11-05", -1_830, "REWE Markt 4711"),
            tx("2026-11-14", -6_342, "REWE Markt 0815"),
            tx("2026-11-19", -2_100, "REWE Markt 4711"),
            tx("2026-12-01", -5_120, "REWE Markt 4711"),
            // Abo, das im Sommer endete
            tx("2026-04-10", -999, "Disney Plus"),
            tx("2026-05-10", -999, "Disney Plus"),
            tx("2026-06-10", -999, "Disney Plus"),
            // nur zweimal monatlich: zu wenig
            tx("2026-11-20", -500, "Spendenverein"),
            tx("2026-12-20", -500, "Spendenverein"),
        ];
        assert!(detect(&txs, d("2026-12-19")).is_empty());
    }

    #[test]
    fn splits_amount_levels_of_one_merchant() {
        let mut txs = Vec::new();
        for m in ["09", "10", "11", "12"] {
            txs.push(tx(&format!("2026-{m}-03"), -99, "Apple.com/bill"));
            txs.push(tx(&format!("2026-{m}-12"), -1_099, "APPLE.COM/BILL"));
        }
        let found = detect(&txs, d("2026-12-19"));
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|s| s.interval == Interval::Monthly));
        assert_eq!(found[0].amount, -1_099, "größerer Betrag zuerst");
    }

    #[test]
    fn tolerates_one_missed_month() {
        let txs = vec![
            tx("2026-06-15", -2_990, "FitX Deutschland GmbH"),
            tx("2026-07-15", -2_990, "FitX Deutschland GmbH"),
            tx("2026-09-15", -2_990, "FitX Deutschland GmbH"),
            tx("2026-10-15", -2_990, "FitX Deutschland GmbH"),
            tx("2026-11-16", -2_990, "FitX Deutschland GmbH"),
            tx("2026-12-15", -2_990, "FitX Deutschland GmbH"),
        ];
        let found = detect(&txs, d("2026-12-19"));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].interval, Interval::Monthly);
        assert_eq!(found[0].kind, ContractKind::Contract);
    }

    #[test]
    fn suggestions_skip_dismissed_and_existing() {
        let (_d, conn) = crate::db::test_conn();
        let acc = crate::ledger::accounts::save(
            &conn,
            crate::ledger::accounts::AccountInput {
                name: "Giro".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let today = chrono::Local::now().date_naive();
        for n in (1..=4).rev() {
            for (cp, amount) in [("Spotify AB", -1_299), ("Stadtwerke Musterstadt", -12_900)] {
                let date = today.checked_sub_months(Months::new(n)).unwrap();
                crate::ledger::transactions::save_manual(
                    &conn,
                    crate::ledger::transactions::TxInput {
                        account_id: acc.id.clone(),
                        booking_date: date.to_string(),
                        amount,
                        counterparty: Some(cp.into()),
                        ..Default::default()
                    },
                )
                .unwrap();
            }
        }
        let found = suggestions(&conn, today).unwrap();
        assert_eq!(found.len(), 2);
        let spotify = found.iter().find(|s| s.pattern == "spotify ab").unwrap();
        assert_eq!(
            spotify.kind,
            ContractKind::Subscription,
            "Regel ordnet Spotify zu"
        );
        dismiss(&conn, &spotify.key).unwrap();
        conn.execute(
            "INSERT INTO contracts (id, name, kind, amount, interval, match_pattern, created_at, updated_at)
             VALUES ('c1', 'Strom', 'contract', -12900, 'monthly', 'Stadtwerke', '', '')",
            [],
        )
        .unwrap();
        assert!(suggestions(&conn, today).unwrap().is_empty());
        assert_eq!(reset_dismissed(&conn).unwrap(), 1);
        assert_eq!(suggestions(&conn, today).unwrap().len(), 1);
    }
}
