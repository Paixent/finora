//! Regeln ordnen Buchungen automatisch einer Kategorie zu: nach Schlagwort
//! (Empfänger, Verwendungszweck, Buchungstext), IBAN, Richtung und Betrag.
//!
//! Reihenfolge: eigene Regeln vor Standard-Regeln, dann höhere Priorität, dann die
//! genauere Regel (IBAN vor „ist gleich“ vor „beginnt mit“ vor „enthält“), dann das längere Muster.
//! Überweisungen an eigene Konten werden vorher als Umbuchung erkannt.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::categories::{self, TRANSFER_ID};
use super::{accounts, fold, new_id, normalize_iban, now};
use crate::error::{FinoraError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleField {
    /// Empfänger, Verwendungszweck und Buchungstext
    Any,
    Counterparty,
    Purpose,
    Iban,
}

impl RuleField {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Counterparty => "counterparty",
            Self::Purpose => "purpose",
            Self::Iban => "iban",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "counterparty" => Self::Counterparty,
            "purpose" => Self::Purpose,
            "iban" => Self::Iban,
            _ => Self::Any,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleOp {
    Contains,
    Equals,
    StartsWith,
}

impl RuleOp {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Contains => "contains",
            Self::Equals => "equals",
            Self::StartsWith => "starts_with",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "equals" => Self::Equals,
            "starts_with" => Self::StartsWith,
            _ => Self::Contains,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// Eingang (Betrag > 0)
    In,
    /// Ausgang (Betrag < 0)
    Out,
}

impl Direction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::In => "in",
            Self::Out => "out",
        }
    }
    fn parse(s: &str) -> Option<Self> {
        match s {
            "in" => Some(Self::In),
            "out" => Some(Self::Out),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub category_id: String,
    pub field: RuleField,
    pub operator: RuleOp,
    pub pattern: String,
    pub direction: Option<Direction>,
    /// Untergrenze des Betrags in Cent (ohne Vorzeichen).
    pub amount_min: Option<i64>,
    pub amount_max: Option<i64>,
    pub priority: i64,
    pub enabled: bool,
    pub builtin: bool,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleInput {
    #[serde(default)]
    pub id: Option<String>,
    pub category_id: String,
    pub field: RuleField,
    pub operator: RuleOp,
    pub pattern: String,
    #[serde(default)]
    pub direction: Option<Direction>,
    #[serde(default)]
    pub amount_min: Option<i64>,
    #[serde(default)]
    pub amount_max: Option<i64>,
    #[serde(default)]
    pub priority: i64,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

const SELECT: &str = "
    SELECT r.id, r.category_id, r.field, r.operator, r.pattern, r.direction, r.amount_min,
           r.amount_max, r.priority, r.enabled, r.builtin, r.created_at
    FROM rules r
    JOIN categories c ON c.id = r.category_id AND c.deleted_at IS NULL
    WHERE r.deleted_at IS NULL";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Rule> {
    Ok(Rule {
        id: r.get(0)?,
        category_id: r.get(1)?,
        field: RuleField::parse(&r.get::<_, String>(2)?),
        operator: RuleOp::parse(&r.get::<_, String>(3)?),
        pattern: r.get(4)?,
        direction: r
            .get::<_, Option<String>>(5)?
            .as_deref()
            .and_then(Direction::parse),
        amount_min: r.get(6)?,
        amount_max: r.get(7)?,
        priority: r.get(8)?,
        enabled: r.get::<_, i64>(9)? != 0,
        builtin: r.get::<_, i64>(10)? != 0,
        created_at: r.get(11)?,
    })
}

pub fn list(conn: &Connection) -> Result<Vec<Rule>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT} ORDER BY r.builtin, r.priority DESC, r.created_at"
    ))?;
    let rows = stmt
        .query_map([], from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn get(conn: &Connection, id: &str) -> Result<Rule> {
    conn.query_row(&format!("{SELECT} AND r.id = ?1"), params![id], from_row)
        .optional()?
        .ok_or(FinoraError::NotFound)
}

fn validate(conn: &Connection, input: &RuleInput) -> Result<String> {
    if !categories::exists(conn, &input.category_id)? {
        return Err(FinoraError::Invalid("category"));
    }
    let pattern = match input.field {
        RuleField::Iban => normalize_iban(&input.pattern).unwrap_or_default(),
        _ => input.pattern.trim().to_string(),
    };
    if pattern.is_empty() || pattern.chars().count() > 200 {
        return Err(FinoraError::Invalid("pattern"));
    }
    if input.amount_min.is_some_and(|v| v < 0)
        || input.amount_max.is_some_and(|v| v < 0)
        || matches!((input.amount_min, input.amount_max), (Some(a), Some(b)) if a > b)
    {
        return Err(FinoraError::Invalid("amount"));
    }
    Ok(pattern)
}

pub fn save(conn: &Connection, input: RuleInput) -> Result<Rule> {
    let pattern = validate(conn, &input)?;
    let ts = now();
    let values = (
        input.category_id.as_str(),
        input.field.as_str(),
        input.operator.as_str(),
        pattern.as_str(),
        input.direction.map(|d| d.as_str()),
        input.amount_min,
        input.amount_max,
        input.priority,
        i64::from(input.enabled),
    );
    match input.id.as_deref().filter(|s| !s.is_empty()) {
        Some(id) => {
            let changed = conn.execute(
                "UPDATE rules SET category_id = ?2, field = ?3, operator = ?4, pattern = ?5,
                        direction = ?6, amount_min = ?7, amount_max = ?8, priority = ?9,
                        enabled = ?10, updated_at = ?11
                 WHERE id = ?1 AND deleted_at IS NULL",
                params![
                    id, values.0, values.1, values.2, values.3, values.4, values.5, values.6,
                    values.7, values.8, ts
                ],
            )?;
            if changed == 0 {
                return Err(FinoraError::NotFound);
            }
            get(conn, id)
        }
        None => {
            let id = new_id()?;
            conn.execute(
                "INSERT INTO rules (id, category_id, field, operator, pattern, direction, amount_min,
                                    amount_max, priority, enabled, builtin, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11, ?11)",
                params![
                    id, values.0, values.1, values.2, values.3, values.4, values.5, values.6,
                    values.7, values.8, ts
                ],
            )?;
            get(conn, &id)
        }
    }
}

pub fn delete(conn: &Connection, id: &str) -> Result<()> {
    let changed = conn.execute(
        "UPDATE rules SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, now()],
    )?;
    if changed == 0 {
        return Err(FinoraError::NotFound);
    }
    Ok(())
}

// ---------- Zuordnung ----------

/// Die Textfelder einer Buchung, gegen die Regeln geprüft werden.
#[derive(Debug, Clone, Copy, Default)]
pub struct Candidate<'a> {
    pub account_id: &'a str,
    pub counterparty: Option<&'a str>,
    pub purpose: Option<&'a str>,
    pub booking_text: Option<&'a str>,
    pub iban: Option<&'a str>,
    pub amount: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub category_id: String,
    /// `None` bei erkannter Umbuchung zwischen eigenen Konten.
    pub rule_id: Option<String>,
}

struct Prepared {
    id: String,
    category_id: String,
    field: RuleField,
    op: RuleOp,
    /// Bei IBAN-Regeln die normalisierte IBAN, sonst die Vergleichsform (`fold`).
    pattern: String,
    direction: Option<Direction>,
    min: Option<i64>,
    max: Option<i64>,
}

impl Prepared {
    fn new(rule: &Rule) -> Self {
        Self {
            id: rule.id.clone(),
            category_id: rule.category_id.clone(),
            field: rule.field,
            op: rule.operator,
            pattern: match rule.field {
                RuleField::Iban => normalize_iban(&rule.pattern).unwrap_or_default(),
                _ => fold(&rule.pattern),
            },
            direction: rule.direction,
            min: rule.amount_min,
            max: rule.amount_max,
        }
    }

    fn test(&self, text: &str) -> bool {
        match self.op {
            RuleOp::Contains => text.contains(&self.pattern),
            RuleOp::Equals => text == self.pattern,
            RuleOp::StartsWith => text.starts_with(&self.pattern),
        }
    }

    fn matches(&self, c: &Folded<'_>) -> bool {
        match self.direction {
            Some(Direction::In) if c.amount <= 0 => return false,
            Some(Direction::Out) if c.amount >= 0 => return false,
            _ => {}
        }
        let abs = c.amount.abs();
        if self.min.is_some_and(|m| abs < m) || self.max.is_some_and(|m| abs > m) {
            return false;
        }
        match self.field {
            RuleField::Iban => c.iban.as_deref().is_some_and(|i| self.test(i)),
            RuleField::Counterparty => self.test(&c.counterparty),
            RuleField::Purpose => self.test(&c.purpose),
            RuleField::Any => match self.op {
                RuleOp::Contains => c.all.contains(&self.pattern),
                _ => [&c.counterparty, &c.purpose, &c.booking_text]
                    .iter()
                    .any(|t| self.test(t)),
            },
        }
    }
}

struct Folded<'a> {
    account_id: &'a str,
    counterparty: String,
    purpose: String,
    booking_text: String,
    all: String,
    iban: Option<String>,
    amount: i64,
}

impl<'a> Folded<'a> {
    fn new(c: &Candidate<'a>) -> Self {
        let counterparty = fold(c.counterparty.unwrap_or(""));
        let purpose = fold(c.purpose.unwrap_or(""));
        let booking_text = fold(c.booking_text.unwrap_or(""));
        let all = format!("{counterparty} {purpose} {booking_text}");
        Self {
            account_id: c.account_id,
            counterparty,
            purpose,
            booking_text,
            all,
            iban: c.iban.and_then(normalize_iban),
            amount: c.amount,
        }
    }
}

/// Alle aktiven Regeln, sortiert und vorbereitet.
pub struct Matcher {
    rules: Vec<Prepared>,
    /// IBAN → Konto-ID der eigenen Konten
    own: HashMap<String, String>,
    transfer: bool,
}

fn specificity(r: &Rule) -> i64 {
    match (r.field, r.operator) {
        (RuleField::Iban, _) => 4,
        (_, RuleOp::Equals) => 3,
        (_, RuleOp::StartsWith) => 2,
        _ => 1,
    }
}

impl Matcher {
    pub fn from_rules(mut rules: Vec<Rule>, own: HashMap<String, String>, transfer: bool) -> Self {
        rules.retain(|r| r.enabled);
        rules.sort_by(|a, b| {
            a.builtin
                .cmp(&b.builtin)
                .then(b.priority.cmp(&a.priority))
                .then(specificity(b).cmp(&specificity(a)))
                .then(b.pattern.len().cmp(&a.pattern.len()))
                .then(a.created_at.cmp(&b.created_at))
        });
        Self {
            rules: rules.iter().map(Prepared::new).collect(),
            own,
            transfer,
        }
    }

    pub fn load(conn: &Connection) -> Result<Self> {
        let own = accounts::own_ibans(conn)?
            .into_iter()
            .map(|(id, iban)| (iban, id))
            .collect();
        let transfer = categories::exists(conn, TRANSFER_ID)?;
        Ok(Self::from_rules(list(conn)?, own, transfer))
    }

    pub fn categorize(&self, c: &Candidate<'_>) -> Option<Hit> {
        let f = Folded::new(c);
        if self.transfer
            && let Some(iban) = &f.iban
            && self.own.get(iban).is_some_and(|acc| acc != f.account_id)
        {
            return Some(Hit {
                category_id: TRANSFER_ID.into(),
                rule_id: None,
            });
        }
        self.rules.iter().find(|r| r.matches(&f)).map(|r| Hit {
            category_id: r.category_id.clone(),
            rule_id: Some(r.id.clone()),
        })
    }

    /// Prüft nur eine einzelne Regel (für die Vorschau im Regel-Editor).
    pub fn single(rule: &Rule) -> Self {
        Self::from_rules(vec![rule.clone()], HashMap::new(), false)
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleTest {
    pub count: usize,
    /// Einige Treffer zur Ansicht: (Datum, Betrag, Empfänger, Verwendungszweck)
    pub samples: Vec<TestSample>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSample {
    pub booking_date: String,
    pub amount: i64,
    pub counterparty: Option<String>,
    pub purpose: Option<String>,
}

type TxText = (
    String,
    String,
    i64,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
);

fn all_texts(conn: &Connection, only_open: bool) -> Result<Vec<(String, TxText)>> {
    let mut stmt = conn.prepare(&format!(
        "SELECT id, account_id, booking_date, amount, counterparty, purpose, booking_text, counterparty_iban
         FROM transactions WHERE deleted_at IS NULL {}
         ORDER BY booking_date DESC",
        if only_open {
            "AND (category_id IS NULL OR category_source = 'rule')"
        } else {
            ""
        }
    ))?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                (
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                    r.get(6)?,
                    r.get(7)?,
                ),
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn candidate(t: &TxText) -> Candidate<'_> {
    Candidate {
        account_id: &t.0,
        amount: t.2,
        counterparty: t.3.as_deref(),
        purpose: t.4.as_deref(),
        booking_text: t.5.as_deref(),
        iban: t.6.as_deref(),
    }
}

/// Wie viele vorhandene Buchungen würde diese (noch nicht gespeicherte) Regel treffen?
pub fn test(conn: &Connection, input: RuleInput) -> Result<RuleTest> {
    let pattern = validate(conn, &input)?;
    let rule = Rule {
        id: String::new(),
        category_id: input.category_id,
        field: input.field,
        operator: input.operator,
        pattern,
        direction: input.direction,
        amount_min: input.amount_min,
        amount_max: input.amount_max,
        priority: 0,
        enabled: true,
        builtin: false,
        created_at: String::new(),
    };
    let m = Matcher::single(&rule);
    let mut count = 0;
    let mut samples = Vec::new();
    for (_, t) in all_texts(conn, false)? {
        if m.categorize(&candidate(&t)).is_some() {
            count += 1;
            if samples.len() < 5 {
                samples.push(TestSample {
                    booking_date: t.1.clone(),
                    amount: t.2,
                    counterparty: t.3.clone(),
                    purpose: t.4.clone(),
                });
            }
        }
    }
    Ok(RuleTest { count, samples })
}

/// Wendet die Regeln auf alle Buchungen ohne Kategorie und alle per Regel
/// zugeordneten an. Von Hand gesetzte Kategorien bleiben unangetastet.
/// Gibt die Zahl der geänderten Buchungen zurück.
pub fn apply(conn: &Connection) -> Result<usize> {
    let m = Matcher::load(conn)?;
    let current: HashMap<String, (Option<String>, Option<String>)> = {
        let mut stmt = conn.prepare(
            "SELECT id, category_id, rule_id FROM transactions
             WHERE deleted_at IS NULL AND (category_id IS NULL OR category_source = 'rule')",
        )?;
        stmt.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?
            .collect::<rusqlite::Result<_>>()?
    };
    let tx = conn.unchecked_transaction()?;
    let ts = now();
    let mut changed = 0;
    for (id, t) in all_texts(&tx, true)? {
        let hit = m.categorize(&candidate(&t));
        let (cat, rule) = match &hit {
            Some(h) => (Some(h.category_id.clone()), h.rule_id.clone()),
            None => (None, None),
        };
        let before = current.get(&id).cloned().unwrap_or((None, None));
        if before == (cat.clone(), rule.clone()) {
            continue;
        }
        tx.execute(
            "UPDATE transactions SET category_id = ?2, rule_id = ?3,
                    category_source = CASE WHEN ?2 IS NULL THEN NULL ELSE 'rule' END,
                    updated_at = ?4
             WHERE id = ?1",
            params![id, cat, rule, ts],
        )?;
        changed += 1;
    }
    tx.commit()?;
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(id: &str, cat: &str, field: RuleField, op: RuleOp, pattern: &str) -> Rule {
        Rule {
            id: id.into(),
            category_id: cat.into(),
            field,
            operator: op,
            pattern: pattern.into(),
            direction: None,
            amount_min: None,
            amount_max: None,
            priority: 0,
            enabled: true,
            builtin: true,
            created_at: "2026-01-01".into(),
        }
    }

    fn cand<'a>(counterparty: &'a str, purpose: &'a str, amount: i64) -> Candidate<'a> {
        Candidate {
            account_id: "a1",
            counterparty: Some(counterparty),
            purpose: Some(purpose),
            booking_text: Some("KARTENZAHLUNG"),
            iban: None,
            amount,
        }
    }

    #[test]
    fn matching_and_order() {
        let mut amazon = rule(
            "amazon",
            "online",
            RuleField::Counterparty,
            RuleOp::Contains,
            "amazon",
        );
        amazon.direction = Some(Direction::Out);
        let mut prime = rule(
            "prime",
            "subs",
            RuleField::Any,
            RuleOp::Contains,
            "Amazon Prime",
        );
        prime.priority = 10;
        let mut mine = rule(
            "mine",
            "own",
            RuleField::Purpose,
            RuleOp::Contains,
            "geschenk",
        );
        mine.builtin = false;
        let mut netflix = rule(
            "netflix",
            "subs",
            RuleField::Counterparty,
            RuleOp::StartsWith,
            "netflix",
        );
        netflix.amount_min = Some(1000);
        netflix.amount_max = Some(2000);
        let mut off = rule("off", "x", RuleField::Any, RuleOp::Contains, "rewe");
        off.enabled = false;
        let fee = rule(
            "fee",
            "fees",
            RuleField::Any,
            RuleOp::Contains,
            "Kontoführung",
        );
        let iban = rule(
            "iban",
            "rent",
            RuleField::Iban,
            RuleOp::Equals,
            "de89 3704 0044 0532 0130 00",
        );

        let m = Matcher::from_rules(
            vec![amazon, prime, mine, netflix, off, fee, iban],
            HashMap::from([("DE02120300000000202051".to_string(), "a2".to_string())]),
            true,
        );
        let cat = |c: Candidate<'_>| m.categorize(&c).map(|h| h.category_id);

        assert_eq!(
            cat(cand("AMAZON EU S.A R.L.", "Bestellung 123", -2999)).as_deref(),
            Some("online")
        );
        assert_eq!(
            cat(cand("AMAZON EU", "Gutschrift", 2999)),
            None,
            "nur Ausgänge"
        );
        assert_eq!(
            cat(cand("Amazon Digital", "AMAZON PRIME*AB12", -899)).as_deref(),
            Some("subs"),
            "Priorität"
        );
        assert_eq!(
            cat(cand("AMAZON EU", "Geschenk für Oma", -2999)).as_deref(),
            Some("own"),
            "eigene Regel zuerst"
        );
        assert_eq!(cat(cand("NETFLIX.COM", "", -1299)).as_deref(), Some("subs"));
        assert_eq!(
            cat(cand("NETFLIX.COM", "", -2599)),
            None,
            "Betrag außerhalb"
        );
        assert_eq!(cat(cand("REWE Markt", "", -1500)), None, "abgeschaltet");
        assert_eq!(
            cat(cand("Sparkasse", "Entgelt KONTOFUEHRUNG", -500)).as_deref(),
            Some("fees"),
            "Umlaute"
        );

        let mut rent = cand("Vermieter", "Miete Dezember", -90000);
        rent.iban = Some("DE89370400440532013000");
        assert_eq!(cat(rent).as_deref(), Some("rent"));

        let mut own = cand("Denis", "Sparen", -5000);
        own.iban = Some("DE02 1203 0000 0000 2020 51");
        let hit = m.categorize(&own).unwrap();
        assert_eq!(hit.category_id, TRANSFER_ID);
        assert_eq!(hit.rule_id, None);
        own.account_id = "a2";
        assert_eq!(
            m.categorize(&own),
            None,
            "Buchung im selben Konto ist keine Umbuchung"
        );
    }

    fn get_tx(conn: &Connection, id: &str) -> crate::ledger::transactions::Transaction {
        crate::ledger::transactions::get(conn, id).unwrap()
    }

    #[test]
    fn crud_test_and_apply() {
        use crate::ledger::accounts::{self, AccountInput};
        use crate::ledger::transactions::{self, TxInput};
        let (_d, conn) = crate::db::test_conn();
        let acc = accounts::save(
            &conn,
            AccountInput {
                name: "Giro".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let add = |cp: &str, amount: i64, cat: Option<&str>| {
            transactions::save_manual(
                &conn,
                TxInput {
                    account_id: acc.id.clone(),
                    booking_date: "2026-12-01".into(),
                    amount,
                    counterparty: Some(cp.into()),
                    category_id: cat.map(Into::into),
                    ..Default::default()
                },
            )
            .unwrap()
        };
        let a = add("Bäckerei Schmidt", -350, None);
        let b = add("Bäckerei Schmidt", -420, Some("b-restaurants"));
        let c = add("REWE Markt GmbH", -2500, None);

        let input = RuleInput {
            id: None,
            category_id: "b-groceries".into(),
            field: RuleField::Counterparty,
            operator: RuleOp::Contains,
            pattern: "bäckerei".into(),
            direction: Some(Direction::Out),
            amount_min: None,
            amount_max: None,
            priority: 0,
            enabled: true,
        };
        assert_eq!(test(&conn, input.clone()).unwrap().count, 2);
        let saved = save(&conn, input.clone()).unwrap();
        assert!(!saved.builtin);

        // c wurde schon beim Anlegen per Standard-Regel zugeordnet, a erst jetzt.
        assert_eq!(
            get_tx(&conn, &c.id).category_id.as_deref(),
            Some("b-groceries")
        );
        assert_eq!(apply(&conn).unwrap(), 1);
        let get = |id: &str| get_tx(&conn, id);
        assert_eq!(get(&a.id).category_id.as_deref(), Some("b-groceries"));
        assert_eq!(
            get(&b.id).category_id.as_deref(),
            Some("b-restaurants"),
            "von Hand bleibt"
        );
        assert_eq!(get(&c.id).category_id.as_deref(), Some("b-groceries"));
        assert_eq!(apply(&conn).unwrap(), 0, "nichts mehr zu tun");

        delete(&conn, &saved.id).unwrap();
        assert!(list(&conn).unwrap().iter().all(|r| r.id != saved.id));
        assert!(matches!(
            delete(&conn, &saved.id),
            Err(FinoraError::NotFound)
        ));

        let mut bad = input;
        bad.pattern = "  ".into();
        assert!(matches!(
            save(&conn, bad.clone()),
            Err(FinoraError::Invalid("pattern"))
        ));
        bad.pattern = "x".into();
        bad.amount_min = Some(500);
        bad.amount_max = Some(100);
        assert!(matches!(
            save(&conn, bad.clone()),
            Err(FinoraError::Invalid("amount"))
        ));
        bad.amount_max = None;
        bad.category_id = "gibt-es-nicht".into();
        assert!(matches!(
            save(&conn, bad),
            Err(FinoraError::Invalid("category"))
        ));
    }
}
