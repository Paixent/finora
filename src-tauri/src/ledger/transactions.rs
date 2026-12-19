//! Buchungen (Umsätze). Importierte Buchungen behalten die Bankdaten unverändert;
//! änderbar sind nur Kategorie und Notiz. Von Hand angelegte (z. B. Bargeld) sind ganz änderbar.

use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter, types::Value};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::categories;
use super::rules::{Candidate, Direction, Matcher};
use super::{clean, fold, new_id, normalize_iban, now, valid_date};
use crate::error::{FinoraError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Manual,
    Csv,
    Fints,
    Pdf,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Csv => "csv",
            Self::Fints => "fints",
            Self::Pdf => "pdf",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "csv" => Self::Csv,
            "fints" => Self::Fints,
            "pdf" => Self::Pdf,
            _ => Self::Manual,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CategorySource {
    Manual,
    Rule,
    Ai,
}

impl CategorySource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Rule => "rule",
            Self::Ai => "ai",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        match s {
            "manual" => Some(Self::Manual),
            "rule" => Some(Self::Rule),
            "ai" => Some(Self::Ai),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transaction {
    pub id: String,
    pub account_id: String,
    pub booking_date: String,
    pub value_date: Option<String>,
    pub amount: i64,
    pub currency: String,
    pub counterparty: Option<String>,
    pub counterparty_iban: Option<String>,
    pub counterparty_bic: Option<String>,
    pub purpose: Option<String>,
    pub booking_text: Option<String>,
    pub creditor_id: Option<String>,
    pub mandate_ref: Option<String>,
    pub end_to_end_ref: Option<String>,
    pub category_id: Option<String>,
    pub category_source: Option<CategorySource>,
    pub rule_id: Option<String>,
    pub note: Option<String>,
    pub source: Source,
    pub import_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

const COLUMNS: &str = "t.id, t.account_id, t.booking_date, t.value_date, t.amount, t.currency,
    t.counterparty, t.counterparty_iban, t.counterparty_bic, t.purpose, t.booking_text,
    t.creditor_id, t.mandate_ref, t.end_to_end_ref, t.category_id, t.category_source, t.rule_id,
    t.note, t.source, t.import_id, t.created_at, t.updated_at";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Transaction> {
    Ok(Transaction {
        id: r.get(0)?,
        account_id: r.get(1)?,
        booking_date: r.get(2)?,
        value_date: r.get(3)?,
        amount: r.get(4)?,
        currency: r.get(5)?,
        counterparty: r.get(6)?,
        counterparty_iban: r.get(7)?,
        counterparty_bic: r.get(8)?,
        purpose: r.get(9)?,
        booking_text: r.get(10)?,
        creditor_id: r.get(11)?,
        mandate_ref: r.get(12)?,
        end_to_end_ref: r.get(13)?,
        category_id: r.get(14)?,
        category_source: r
            .get::<_, Option<String>>(15)?
            .as_deref()
            .and_then(CategorySource::parse),
        rule_id: r.get(16)?,
        note: r.get(17)?,
        source: Source::parse(&r.get::<_, String>(18)?),
        import_id: r.get(19)?,
        created_at: r.get(20)?,
        updated_at: r.get(21)?,
    })
}

pub fn get(conn: &Connection, id: &str) -> Result<Transaction> {
    conn.query_row(
        &format!("SELECT {COLUMNS} FROM transactions t WHERE t.id = ?1 AND t.deleted_at IS NULL"),
        params![id],
        from_row,
    )
    .optional()?
    .ok_or(FinoraError::NotFound)
}

/// Fingerabdruck für die Duplikaterkennung: Datum, Betrag, Empfänger und
/// Verwendungszweck ohne Leer- und Sonderzeichen. Unabhängig vom CSV-Format der Bank.
pub fn fingerprint(
    booking_date: &str,
    amount: i64,
    counterparty: Option<&str>,
    purpose: Option<&str>,
) -> String {
    let squash = |s: Option<&str>| -> String {
        fold(s.unwrap_or(""))
            .chars()
            .filter(|c| c.is_alphanumeric())
            .collect()
    };
    let text = format!(
        "{booking_date}|{amount}|{}|{}",
        squash(counterparty),
        squash(purpose)
    );
    let digest = Sha256::digest(text.as_bytes());
    data_encoding::HEXLOWER.encode(&digest[..16])
}

// ---------- Abfrage ----------

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TxFilter {
    pub account_id: Option<String>,
    /// Kategorie inkl. Unterkategorien; `"none"` = ohne Kategorie.
    pub category_id: Option<String>,
    pub search: Option<String>,
    /// Ab Datum `YYYY-MM-DD`
    pub from: Option<String>,
    /// Bis einschließlich Datum `YYYY-MM-DD`
    pub to: Option<String>,
    pub direction: Option<Direction>,
    pub import_id: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TxPage {
    pub items: Vec<Transaction>,
    pub total: i64,
    /// Summe der Eingänge ohne Umbuchungen (Cent)
    pub income: i64,
    /// Summe der Ausgänge ohne Umbuchungen (Cent, negativ)
    pub expense: i64,
}

/// Liest einen Suchbegriff als Betrag, z. B. „12,99“ oder „-1.200“.
fn search_amount(s: &str) -> Option<i64> {
    let s = s
        .trim()
        .trim_start_matches(['-', '+'])
        .replace(['€', ' '], "");
    if s.is_empty()
        || !s
            .chars()
            .all(|c| c.is_ascii_digit() || c == ',' || c == '.')
    {
        return None;
    }
    let (int, frac) = match s.rfind([',', '.']) {
        Some(i) if s.len() - i - 1 <= 2 => (&s[..i], &s[i + 1..]),
        _ => (s.as_str(), ""),
    };
    let int: String = int.chars().filter(char::is_ascii_digit).collect();
    let int: i64 = if int.is_empty() { 0 } else { int.parse().ok()? };
    let frac: i64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().ok()? * 10,
        _ => frac.parse().ok()?,
    };
    int.checked_mul(100)?.checked_add(frac)
}

fn where_clause(f: &TxFilter) -> (String, Vec<Value>) {
    let mut parts = vec!["t.deleted_at IS NULL".to_string()];
    let mut values: Vec<Value> = Vec::new();
    if let Some(a) = f.account_id.as_ref().filter(|s| !s.is_empty()) {
        parts.push("t.account_id = ?".into());
        values.push(Value::Text(a.clone()));
    }
    match f.category_id.as_deref().filter(|s| !s.is_empty()) {
        Some("none") => parts.push("t.category_id IS NULL".into()),
        Some(c) => {
            parts.push(
                "t.category_id IN (SELECT id FROM categories WHERE id = ? OR parent_id = ?)".into(),
            );
            values.push(Value::Text(c.into()));
            values.push(Value::Text(c.into()));
        }
        None => {}
    }
    if let Some(i) = f.import_id.as_ref().filter(|s| !s.is_empty()) {
        parts.push("t.import_id = ?".into());
        values.push(Value::Text(i.clone()));
    }
    if let Some(s) = f.search.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let escaped = s
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        let mut clause = String::from(
            "(t.counterparty LIKE ? ESCAPE '\\' OR t.purpose LIKE ? ESCAPE '\\'
              OR t.note LIKE ? ESCAPE '\\' OR t.booking_text LIKE ? ESCAPE '\\'
              OR t.counterparty_iban LIKE ? ESCAPE '\\'",
        );
        for _ in 0..5 {
            values.push(Value::Text(pattern.clone()));
        }
        if let Some(cents) = search_amount(s) {
            clause.push_str(" OR abs(t.amount) = ?");
            values.push(Value::Integer(cents));
        }
        clause.push(')');
        parts.push(clause);
    }
    if let Some(from) = f.from.as_ref().filter(|s| !s.is_empty()) {
        parts.push("t.booking_date >= ?".into());
        values.push(Value::Text(from.clone()));
    }
    if let Some(to) = f.to.as_ref().filter(|s| !s.is_empty()) {
        parts.push("t.booking_date <= ?".into());
        values.push(Value::Text(to.clone()));
    }
    match f.direction {
        Some(Direction::In) => parts.push("t.amount > 0".into()),
        Some(Direction::Out) => parts.push("t.amount < 0".into()),
        None => {}
    }
    (format!(" WHERE {}", parts.join(" AND ")), values)
}

/// Neueste Buchungen zuerst, mit Summen über den ganzen Filter.
pub fn query(conn: &Connection, filter: &TxFilter) -> Result<TxPage> {
    let (clause, values) = where_clause(filter);
    let (total, income, expense): (i64, i64, i64) = conn.query_row(
        &format!(
            "SELECT COUNT(*),
                    COALESCE(SUM(CASE WHEN t.amount > 0 AND COALESCE(c.kind, '') <> 'transfer' THEN t.amount END), 0),
                    COALESCE(SUM(CASE WHEN t.amount < 0 AND COALESCE(c.kind, '') <> 'transfer' THEN t.amount END), 0)
             FROM transactions t LEFT JOIN categories c ON c.id = t.category_id{clause}"
        ),
        params_from_iter(values.iter()),
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let limit = filter.limit.unwrap_or(200).min(5_000);
    let offset = filter.offset.unwrap_or(0);
    let mut stmt = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM transactions t{clause}
         ORDER BY t.booking_date DESC, t.created_at DESC, t.id LIMIT {limit} OFFSET {offset}"
    ))?;
    let items = stmt
        .query_map(params_from_iter(values.iter()), from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(TxPage {
        items,
        total,
        income,
        expense,
    })
}

// ---------- Ändern ----------

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TxInput {
    /// Leer = neue Buchung von Hand.
    pub id: Option<String>,
    pub account_id: String,
    pub booking_date: String,
    pub amount: i64,
    pub counterparty: Option<String>,
    pub counterparty_iban: Option<String>,
    pub purpose: Option<String>,
    pub category_id: Option<String>,
    pub note: Option<String>,
}

fn check_category(conn: &Connection, id: &Option<String>) -> Result<()> {
    if let Some(id) = id
        && !categories::exists(conn, id)?
    {
        return Err(FinoraError::Invalid("category"));
    }
    Ok(())
}

/// Legt eine Buchung von Hand an oder ändert eine Buchung. Ohne Kategorie
/// versucht Finora, sie per Regel zuzuordnen.
pub fn save_manual(conn: &Connection, input: TxInput) -> Result<Transaction> {
    let category = clean(input.category_id);
    check_category(conn, &category)?;
    let note = clean(input.note);
    let ts = now();

    if let Some(id) = input.id.as_deref().filter(|s| !s.is_empty()) {
        let current = get(conn, id)?;
        let category_source = category.as_ref().map(|_| CategorySource::Manual.as_str());
        let category_changed = category != current.category_id;
        if current.source != Source::Manual {
            // Bankdaten bleiben, wie die Bank sie geliefert hat.
            conn.execute(
                "UPDATE transactions SET note = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, note, ts],
            )?;
            if category_changed {
                set_category(conn, &[id.to_string()], category)?;
            }
            return get(conn, id);
        }
        let fields = validate_manual(conn, &input.account_id, &input.booking_date, input.amount)?;
        let counterparty = clean(input.counterparty);
        let iban = input.counterparty_iban.as_deref().and_then(normalize_iban);
        let purpose = clean(input.purpose);
        if category_changed {
            conn.execute(
                "UPDATE transactions SET category_id = ?2, category_source = ?3, rule_id = NULL WHERE id = ?1",
                params![id, category, category_source],
            )?;
        }
        conn.execute(
            "UPDATE transactions SET account_id = ?2, booking_date = ?3, amount = ?4, counterparty = ?5,
                    counterparty_iban = ?6, purpose = ?7, note = ?8, updated_at = ?9
             WHERE id = ?1",
            params![
                id,
                input.account_id,
                fields,
                input.amount,
                counterparty,
                iban,
                purpose,
                note,
                ts
            ],
        )?;
        return get(conn, id);
    }

    let date = validate_manual(conn, &input.account_id, &input.booking_date, input.amount)?;
    let counterparty = clean(input.counterparty);
    let iban = input.counterparty_iban.as_deref().and_then(normalize_iban);
    let purpose = clean(input.purpose);
    let (category_id, category_source, rule_id) = match category {
        Some(c) => (Some(c), Some(CategorySource::Manual.as_str()), None),
        None => {
            let hit = Matcher::load(conn)?.categorize(&Candidate {
                account_id: &input.account_id,
                counterparty: counterparty.as_deref(),
                purpose: purpose.as_deref(),
                booking_text: None,
                iban: iban.as_deref(),
                amount: input.amount,
            });
            match hit {
                Some(h) => (
                    Some(h.category_id),
                    Some(CategorySource::Rule.as_str()),
                    h.rule_id,
                ),
                None => (None, None, None),
            }
        }
    };
    let id = new_id()?;
    let currency: String = conn.query_row(
        "SELECT currency FROM accounts WHERE id = ?1",
        params![input.account_id],
        |r| r.get(0),
    )?;
    conn.execute(
        "INSERT INTO transactions (id, account_id, booking_date, amount, currency, counterparty,
                                   counterparty_iban, purpose, category_id, category_source, rule_id,
                                   note, source, fingerprint, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?14, '', ?13, ?13)",
        params![
            id,
            input.account_id,
            date,
            input.amount,
            currency,
            counterparty,
            iban,
            purpose,
            category_id,
            category_source,
            rule_id,
            note,
            ts,
            Source::Manual.as_str()
        ],
    )?;
    get(conn, &id)
}

fn validate_manual(conn: &Connection, account_id: &str, date: &str, amount: i64) -> Result<String> {
    let exists: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM accounts WHERE id = ?1 AND deleted_at IS NULL)",
        params![account_id],
        |r| r.get(0),
    )?;
    if !exists {
        return Err(FinoraError::Invalid("account"));
    }
    if !valid_date(date) {
        return Err(FinoraError::Invalid("date"));
    }
    if amount == 0 || amount.abs() > 100_000_000_000 {
        return Err(FinoraError::Invalid("amount"));
    }
    Ok(date.to_string())
}

/// Setzt die Kategorie mehrerer Buchungen von Hand (`None` = ohne Kategorie).
pub fn set_category(
    conn: &Connection,
    ids: &[String],
    category_id: Option<String>,
) -> Result<usize> {
    let category = clean(category_id);
    check_category(conn, &category)?;
    let source = category.as_ref().map(|_| CategorySource::Manual.as_str());
    let tx = conn.unchecked_transaction()?;
    let ts = now();
    let mut changed = 0;
    for id in ids {
        changed += tx.execute(
            "UPDATE transactions SET category_id = ?2, category_source = ?3, rule_id = NULL, updated_at = ?4
             WHERE id = ?1 AND deleted_at IS NULL",
            params![id, category, source, ts],
        )?;
    }
    tx.commit()?;
    Ok(changed)
}

/// Löscht eine Buchung (weich). Der Fingerabdruck bleibt, damit ein späterer
/// Import dieselbe Buchung nicht wieder anlegt.
pub fn delete(conn: &Connection, id: &str) -> Result<()> {
    let changed = conn.execute(
        "UPDATE transactions SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now()],
    )?;
    if changed == 0 {
        return Err(FinoraError::NotFound);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::accounts::{self, AccountInput};

    #[test]
    fn fingerprint_ignores_spacing_and_case() {
        let a = fingerprint(
            "2026-12-01",
            -1299,
            Some("NETFLIX.COM"),
            Some("Abo  12/2026"),
        );
        let b = fingerprint("2026-12-01", -1299, Some("netflix com"), Some("ABO 122026"));
        let c = fingerprint(
            "2026-12-02",
            -1299,
            Some("NETFLIX.COM"),
            Some("Abo 12/2026"),
        );
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.len(), 32);
    }

    #[test]
    fn amount_search() {
        assert_eq!(search_amount("12,99"), Some(1299));
        assert_eq!(search_amount("-1.200"), Some(120_000));
        assert_eq!(search_amount("1.234,5"), Some(123_450));
        assert_eq!(search_amount("7"), Some(700));
        assert_eq!(search_amount("Netflix"), None);
    }

    #[test]
    fn manual_entries_query_and_edit() {
        let (_d, conn) = crate::db::test_conn();
        let cash = accounts::save(
            &conn,
            AccountInput {
                name: "Bargeld".into(),
                kind: Some(accounts::AccountKind::Cash),
                ..Default::default()
            },
        )
        .unwrap();
        let mk = |date: &str, amount: i64, cp: &str| {
            save_manual(
                &conn,
                TxInput {
                    account_id: cash.id.clone(),
                    booking_date: date.into(),
                    amount,
                    counterparty: Some(cp.into()),
                    ..Default::default()
                },
            )
            .unwrap()
        };
        let lidl = mk("2026-11-03", -1845, "LIDL sagt Danke");
        let gift = mk("2026-11-20", 5000, "Oma");
        let move_ = mk("2026-12-01", -10000, "Sparen");
        assert_eq!(lidl.category_id.as_deref(), Some("b-groceries"));
        assert_eq!(lidl.category_source, Some(CategorySource::Rule));
        assert_eq!(gift.category_id, None);
        set_category(
            &conn,
            std::slice::from_ref(&move_.id),
            Some("b-transfer".into()),
        )
        .unwrap();

        let all = query(&conn, &TxFilter::default()).unwrap();
        assert_eq!(all.total, 3);
        assert_eq!(all.items[0].id, move_.id, "neueste zuerst");
        assert_eq!(all.income, 5000);
        assert_eq!(all.expense, -1845, "Umbuchung zählt nicht");

        let q = |f: TxFilter| query(&conn, &f).unwrap().total;
        assert_eq!(
            q(TxFilter {
                category_id: Some("b-food".into()),
                ..Default::default()
            }),
            1,
            "Oberkategorie enthält Unterkategorien"
        );
        assert_eq!(
            q(TxFilter {
                category_id: Some("none".into()),
                ..Default::default()
            }),
            1
        );
        assert_eq!(
            q(TxFilter {
                search: Some("18,45".into()),
                ..Default::default()
            }),
            1
        );
        assert_eq!(
            q(TxFilter {
                search: Some("oma".into()),
                ..Default::default()
            }),
            1
        );
        assert_eq!(
            q(TxFilter {
                from: Some("2026-11-10".into()),
                to: Some("2026-11-30".into()),
                ..Default::default()
            }),
            1
        );
        assert_eq!(
            q(TxFilter {
                direction: Some(Direction::Out),
                ..Default::default()
            }),
            2
        );

        // Ändern: Kategorie von Hand und Notiz.
        let edited = save_manual(
            &conn,
            TxInput {
                id: Some(gift.id.clone()),
                account_id: cash.id.clone(),
                booking_date: "2026-11-21".into(),
                amount: 6000,
                counterparty: Some("Oma Erna".into()),
                category_id: Some("b-other_income".into()),
                note: Some("Geburtstag".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(edited.amount, 6000);
        assert_eq!(edited.category_source, Some(CategorySource::Manual));
        assert_eq!(edited.note.as_deref(), Some("Geburtstag"));

        assert!(matches!(
            save_manual(
                &conn,
                TxInput {
                    account_id: cash.id.clone(),
                    booking_date: "2026-13-01".into(),
                    amount: 1,
                    ..Default::default()
                }
            ),
            Err(FinoraError::Invalid("date"))
        ));
        assert!(matches!(
            save_manual(
                &conn,
                TxInput {
                    account_id: cash.id.clone(),
                    booking_date: "2026-12-01".into(),
                    amount: 0,
                    ..Default::default()
                }
            ),
            Err(FinoraError::Invalid("amount"))
        ));

        delete(&conn, &lidl.id).unwrap();
        assert_eq!(q(TxFilter::default()), 2);
        assert!(matches!(get(&conn, &lidl.id), Err(FinoraError::NotFound)));
    }
}
