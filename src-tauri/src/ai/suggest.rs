//! Buchungen ohne Kategorie für die KI aufbereiten, Antworten prüfen und übernehmen.
//!
//! Ablauf: `prepare` sammelt offene Buchungen, fasst gleiche zusammen, anonymisiert
//! sie und baut die Anfragen genau so, wie sie gesendet werden (Vorschau). Nach dem
//! Senden prüft `interpret` die Antwort gegen die echten Daten. `apply` übernimmt,
//! was der Nutzer bestätigt hat.

use std::collections::HashMap;

use rusqlite::{Connection, params};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::anonymize::{Anonymizer, PERSON, looks_like_person};
use super::settings::{AiSettings, Provider};
use crate::error::{FinoraError, Result};
use crate::ledger::rules::{self, Direction, Rule, RuleField, RuleInput, RuleOp};
use crate::ledger::{fold, new_id, now};

/// Höchstens so viele Posten pro Anfrage (hält Antworten kurz und Fehler klein).
pub const BATCH: usize = 60;
/// Höchstens so viele Posten pro Durchgang; der Rest folgt beim nächsten Mal.
pub const MAX_ITEMS: usize = 300;
/// Höchstens so viele eigene Zuordnungen als Beispiele.
const MAX_EXAMPLES: usize = 40;

/// Anweisung an die KI. Bewusst auf Englisch: das verstehen alle Modelle am besten.
pub const SYSTEM_PROMPT: &str = "You sort the bank transactions of a private person in Germany into budget categories.

The user message is JSON with:
- \"categories\": the allowed categories (id, name, kind: expense, income or transfer).
- \"examples\" (optional): transactions the person has already sorted by hand. Follow these preferences for similar transactions.
- \"transactions\": the transactions to sort: item number, counterparty, purpose, bookingText, amount in EUR (negative = money going out) or direction (\"in\" or \"out\"), and count (how often the same transaction occurs).

Private data has been replaced by placeholders: [Person], [IBAN], [NR] (numbers such as customer or card numbers) and [E-MAIL]. Never guess what is behind a placeholder.

Return exactly one suggestion for every transaction:
- item: the item number.
- category: the id of the best fitting category. For money going out prefer expense categories, for money coming in prefer income categories, unless it is clearly a refund or a transfer. Use \"\" if no category fits or you are unsure.
- confidence: \"high\", \"medium\" or \"low\".
- ruleField and rulePattern: if a short text reliably identifies this kind of transaction (usually the merchant name in the counterparty, for example \"netflix\"), suggest it as a rule: ruleField \"counterparty\" or \"purpose\", rulePattern that text in lower case, without numbers or placeholders. Otherwise ruleField \"none\" and rulePattern \"\". Never suggest rules for payments between private persons.

Answer only with JSON in this format:
{\"suggestions\":[{\"item\":1,\"category\":\"c3\",\"confidence\":\"high\",\"ruleField\":\"counterparty\",\"rulePattern\":\"netflix\"}]}";

// ---------- Antwortformat ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Confidence {
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AnswerRuleField {
    Counterparty,
    Purpose,
    None,
}

/// Ein Vorschlag, wie ihn die KI liefert.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AnswerItem {
    /// The item number of the transaction.
    pub item: u32,
    /// Category id from the list, or "" if none fits.
    pub category: String,
    pub confidence: Confidence,
    /// Field of a suggested rule, or "none".
    pub rule_field: AnswerRuleField,
    /// Text the field must contain, in lower case; "" without a rule.
    pub rule_pattern: String,
}

#[derive(Debug, Clone, Deserialize, JsonSchema)]
pub struct Answer {
    pub suggestions: Vec<AnswerItem>,
}

/// JSON-Schema der Antwort für Anbieter ohne eigene Rust-Bibliothek. Alle Felder
/// sind Pflicht und es gibt keine Verweise: so verstehen es OpenAI (strict),
/// Gemini, Ollama und Claude Code gleichermaßen.
pub fn answer_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "suggestions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "item": { "type": "integer" },
                        "category": { "type": "string" },
                        "confidence": { "type": "string", "enum": ["high", "medium", "low"] },
                        "ruleField": { "type": "string", "enum": ["counterparty", "purpose", "none"] },
                        "rulePattern": { "type": "string" }
                    },
                    "required": ["item", "category", "confidence", "ruleField", "rulePattern"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["suggestions"],
        "additionalProperties": false
    })
}

/// Liest eine Antwort, auch wenn ein Modell sie in Text oder Codeblöcke packt.
pub fn parse_answer(text: &str) -> Result<Answer> {
    let bad = |e: String| FinoraError::Ai("response", e);
    let start = text
        .find('{')
        .ok_or_else(|| bad("keine JSON-Antwort".into()))?;
    let end = text
        .rfind('}')
        .ok_or_else(|| bad("keine JSON-Antwort".into()))?;
    if end < start {
        return Err(bad("keine JSON-Antwort".into()));
    }
    serde_json::from_str(&text[start..=end]).map_err(|e| bad(e.to_string()))
}

// ---------- Vorbereitung ----------

/// Rohdaten einer Buchung (bleiben auf dem Rechner).
#[derive(Debug, Clone)]
struct RawTx {
    id: String,
    account_id: String,
    amount: i64,
    counterparty: Option<String>,
    purpose: Option<String>,
    booking_text: Option<String>,
    iban: Option<String>,
    creditor_id: Option<String>,
}

/// Ein Posten: gleiche Buchungen zusammengefasst, so wie er gesendet wird.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub item: usize,
    pub counterparty: Option<String>,
    pub purpose: Option<String>,
    pub booking_text: Option<String>,
    /// Typischer Betrag in Cent (fehlt, wenn Beträge nicht gesendet werden).
    pub amount: Option<i64>,
    pub direction: Direction,
    pub count: usize,
    /// Der Empfänger wurde als Privatperson erkannt und ersetzt.
    pub person: bool,
}

#[derive(Debug, Clone)]
struct Group {
    item: Item,
    txs: Vec<RawTx>,
}

/// Was nach dem Senden gebraucht wird, um die Antwort zu prüfen.
#[derive(Debug, Clone)]
pub struct Pending {
    pub id: String,
    pub provider: Provider,
    pub model: String,
    pub payloads: Vec<String>,
    groups: Vec<Group>,
    /// Kurz-ID (`c1`) → Kategorie-ID
    categories: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub id: String,
    pub provider: Provider,
    pub model: String,
    pub items: Vec<Item>,
    /// Zahl der Buchungen in den Posten
    pub transactions: usize,
    /// Offene Buchungen, die diesmal nicht dabei sind (Obergrenze)
    pub remaining: usize,
    pub examples: usize,
    pub categories: usize,
    pub system_prompt: &'static str,
    /// Die Nachrichten genau so, wie sie gesendet werden (eine pro Anfrage).
    pub payloads: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PrepareInput {
    /// Anzeigenamen der Kategorien (ID → „Wohnen › Miete“), in der Sprache der App.
    pub labels: HashMap<String, String>,
    /// Nur diese Buchungen (z. B. aus einem Import); leer = alle ohne Kategorie.
    pub ids: Vec<String>,
}

fn load_open(conn: &Connection, ids: &[String]) -> Result<Vec<RawTx>> {
    let mut stmt = conn.prepare(
        "SELECT id, account_id, amount, counterparty, purpose, booking_text, counterparty_iban, creditor_id
         FROM transactions
         WHERE deleted_at IS NULL AND category_id IS NULL
         ORDER BY booking_date DESC, created_at DESC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(RawTx {
                id: r.get(0)?,
                account_id: r.get(1)?,
                amount: r.get(2)?,
                counterparty: r.get(3)?,
                purpose: r.get(4)?,
                booking_text: r.get(5)?,
                iban: r.get(6)?,
                creditor_id: r.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    if ids.is_empty() {
        return Ok(rows);
    }
    let wanted: std::collections::HashSet<&str> = ids.iter().map(String::as_str).collect();
    Ok(rows
        .into_iter()
        .filter(|t| wanted.contains(t.id.as_str()))
        .collect())
}

/// Text ohne Ziffern und Platzhalter, um gleiche Buchungen zu erkennen.
fn group_key(s: &str) -> String {
    fold(s)
        .split_whitespace()
        .filter(|w| !w.starts_with('['))
        .map(|w| {
            w.chars()
                .filter(|c| !c.is_ascii_digit())
                .collect::<String>()
        })
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn opt(s: String) -> Option<String> {
    (!s.trim().is_empty()).then_some(s)
}

fn direction(amount: i64) -> Direction {
    if amount < 0 {
        Direction::Out
    } else {
        Direction::In
    }
}

/// Median der Beträge (für „typischer Betrag“).
fn typical(txs: &[RawTx]) -> i64 {
    let mut a: Vec<i64> = txs.iter().map(|t| t.amount).collect();
    a.sort_unstable();
    a[a.len() / 2]
}

fn euros(cents: i64) -> Value {
    // Als Zahl mit zwei Nachkommastellen, z. B. -23.45
    let v = cents as f64 / 100.0;
    json!((v * 100.0).round() / 100.0)
}

struct Examples {
    rows: Vec<Value>,
}

fn examples(
    conn: &Connection,
    settings: &AiSettings,
    anon: &Anonymizer,
    short: &HashMap<String, String>,
) -> Result<Examples> {
    if !settings.learn {
        return Ok(Examples { rows: Vec::new() });
    }
    let mut stmt = conn.prepare(
        "SELECT counterparty, purpose, amount, category_id, creditor_id FROM transactions
         WHERE deleted_at IS NULL AND category_source = 'manual' AND category_id IS NOT NULL
         ORDER BY updated_at DESC LIMIT 300",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, Option<String>>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (cp, purpose, amount, cat, creditor) in rows {
        let Some(short_id) = short.get(&cat) else {
            continue;
        };
        let person = cp.as_deref().is_some_and(|c| {
            (settings.hide_people && looks_like_person(c, creditor.is_some()))
                || anon.contains_name(c)
        });
        let cp = if person {
            Some(PERSON.to_string())
        } else {
            cp.as_deref().map(|c| anon.text(c)).and_then(opt)
        };
        let purpose = purpose.as_deref().map(|p| anon.text(p)).and_then(opt);
        let key = format!(
            "{}|{}",
            group_key(cp.as_deref().unwrap_or("")),
            group_key(purpose.as_deref().unwrap_or(""))
        );
        if !seen.insert(key) {
            continue;
        }
        let mut row = json!({
            "counterparty": cp,
            "purpose": purpose,
            "category": short_id,
        });
        if settings.send_amounts {
            row["amount"] = euros(amount);
        } else {
            row["direction"] = json!(direction(amount).as_str());
        }
        out.push(row);
        if out.len() >= MAX_EXAMPLES {
            break;
        }
    }
    Ok(Examples { rows: out })
}

/// Baut die Vorschau und merkt sich, was zum Prüfen der Antwort nötig ist.
pub fn prepare(
    conn: &Connection,
    settings: &AiSettings,
    input: &PrepareInput,
) -> Result<(Preview, Pending)> {
    let open = load_open(conn, &input.ids)?;
    if open.is_empty() {
        return Err(FinoraError::Ai(
            "nothing",
            "keine Buchungen ohne Kategorie".into(),
        ));
    }

    // Personen erkennen, damit ihre Namen auch im Verwendungszweck verschwinden.
    let mut anon = Anonymizer::new(&settings.private_names);
    if settings.hide_people {
        for t in &open {
            if let Some(cp) = &t.counterparty
                && looks_like_person(cp, t.creditor_id.is_some())
            {
                anon.add_person(cp);
            }
        }
    }
    let mut person_numbers: HashMap<String, usize> = HashMap::new();

    // Gleiche Buchungen zusammenfassen.
    let mut groups: Vec<Group> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for t in open {
        let cp_raw = t.counterparty.clone().unwrap_or_default();
        let person = !cp_raw.is_empty()
            && ((settings.hide_people && looks_like_person(&cp_raw, t.creditor_id.is_some()))
                || anon.contains_name(&cp_raw));
        let counterparty = if person {
            let next = person_numbers.len() + 1;
            let n = *person_numbers.entry(fold(&cp_raw)).or_insert(next);
            Some(format!("[Person {n}]"))
        } else {
            opt(anon.text(&cp_raw))
        };
        let purpose = t.purpose.as_deref().map(|p| anon.text(p)).and_then(opt);
        let booking_text = t
            .booking_text
            .as_deref()
            .map(|b| anon.text(b))
            .and_then(opt);
        let dir = direction(t.amount);
        let key = format!(
            "{}|{}|{}|{}",
            counterparty.as_deref().unwrap_or(""),
            group_key(purpose.as_deref().unwrap_or("")),
            group_key(booking_text.as_deref().unwrap_or("")),
            dir.as_str()
        );
        match index.get(&key) {
            Some(&i) => groups[i].txs.push(t),
            None => {
                index.insert(key, groups.len());
                groups.push(Group {
                    item: Item {
                        item: 0,
                        counterparty,
                        purpose,
                        booking_text,
                        amount: None,
                        direction: dir,
                        count: 0,
                        person,
                    },
                    txs: vec![t],
                });
            }
        }
    }
    // Häufige Posten zuerst: sie bringen am meisten.
    groups.sort_by_key(|g| std::cmp::Reverse(g.txs.len()));
    let total: usize = groups.iter().map(|g| g.txs.len()).sum();
    groups.truncate(MAX_ITEMS);
    for (i, g) in groups.iter_mut().enumerate() {
        g.item.item = i + 1;
        g.item.count = g.txs.len();
        g.item.amount = settings.send_amounts.then(|| typical(&g.txs));
    }
    let included: usize = groups.iter().map(|g| g.txs.len()).sum();

    // Kategorien mit kurzen IDs (spart Platz und verrät keine internen IDs).
    let cats = crate::ledger::categories::list(conn)?;
    let mut short = HashMap::new();
    let mut back = HashMap::new();
    let mut cat_rows = Vec::new();
    for (i, c) in cats.iter().enumerate() {
        let s = format!("c{}", i + 1);
        let name = input
            .labels
            .get(&c.id)
            .cloned()
            .or_else(|| c.name.clone())
            .or_else(|| c.builtin_key.clone())
            .unwrap_or_else(|| c.id.clone());
        cat_rows.push(json!({ "id": s, "name": name, "kind": c.kind.as_str() }));
        short.insert(c.id.clone(), s.clone());
        back.insert(s, c.id.clone());
    }

    let ex = examples(conn, settings, &anon, &short)?;

    let payloads = groups
        .chunks(BATCH)
        .map(|chunk| {
            let txs: Vec<Value> = chunk
                .iter()
                .map(|g| {
                    let i = &g.item;
                    let mut row = json!({ "item": i.item });
                    if let Some(c) = &i.counterparty {
                        row["counterparty"] = json!(c);
                    }
                    if let Some(p) = &i.purpose {
                        row["purpose"] = json!(p);
                    }
                    if let Some(b) = &i.booking_text {
                        row["bookingText"] = json!(b);
                    }
                    match i.amount {
                        Some(a) => row["amount"] = euros(a),
                        None => row["direction"] = json!(i.direction.as_str()),
                    }
                    if i.count > 1 {
                        row["count"] = json!(i.count);
                    }
                    row
                })
                .collect();
            let mut msg = json!({ "categories": cat_rows, "transactions": txs });
            if !ex.rows.is_empty() {
                msg["examples"] = json!(ex.rows);
            }
            serde_json::to_string_pretty(&msg)
        })
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let id = new_id()?;
    let model = settings.model(settings.provider);
    let preview = Preview {
        id: id.clone(),
        provider: settings.provider,
        model: model.clone(),
        items: groups.iter().map(|g| g.item.clone()).collect(),
        transactions: included,
        remaining: total - included,
        examples: ex.rows.len(),
        categories: cats.len(),
        system_prompt: SYSTEM_PROMPT,
        payloads: payloads.clone(),
    };
    let pending = Pending {
        id,
        provider: settings.provider,
        model,
        payloads,
        groups,
        categories: back,
    };
    Ok((preview, pending))
}

// ---------- Antwort prüfen ----------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleSuggestion {
    pub field: RuleField,
    pub operator: RuleOp,
    pub pattern: String,
    pub direction: Direction,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion {
    pub item: usize,
    pub ids: Vec<String>,
    pub category_id: Option<String>,
    pub confidence: Confidence,
    pub rule: Option<RuleSuggestion>,
}

/// Übersetzt die Antworten der KI in geprüfte Vorschläge. Unbekannte Kategorien und
/// Regeln, die nicht auf die echten Buchungen passen, fallen weg.
pub fn interpret(pending: &Pending, answers: &[AnswerItem]) -> Vec<Suggestion> {
    let mut by_item: HashMap<usize, &AnswerItem> = HashMap::new();
    for a in answers {
        by_item.entry(a.item as usize).or_insert(a);
    }
    pending
        .groups
        .iter()
        .map(|g| {
            let a = by_item.get(&g.item.item);
            let category_id = a.and_then(|a| pending.categories.get(a.category.trim()).cloned());
            let rule = match (a, &category_id) {
                (Some(a), Some(cat)) if !g.item.person => check_rule(a, cat, g),
                _ => None,
            };
            Suggestion {
                item: g.item.item,
                ids: g.txs.iter().map(|t| t.id.clone()).collect(),
                category_id,
                confidence: a.map_or(Confidence::Low, |a| a.confidence),
                rule,
            }
        })
        .collect()
}

fn check_rule(a: &AnswerItem, category_id: &str, g: &Group) -> Option<RuleSuggestion> {
    let field = match a.rule_field {
        AnswerRuleField::Counterparty => RuleField::Counterparty,
        AnswerRuleField::Purpose => RuleField::Purpose,
        AnswerRuleField::None => return None,
    };
    let pattern = a.rule_pattern.trim().to_lowercase();
    if pattern.contains('[')
        || pattern.chars().filter(|c| c.is_alphabetic()).count() < 3
        || pattern.chars().filter(char::is_ascii_digit).count() >= 5
    {
        return None;
    }
    let dir = g.item.direction;
    let rule = Rule {
        id: String::new(),
        category_id: category_id.into(),
        field,
        operator: RuleOp::Contains,
        pattern: pattern.clone(),
        direction: Some(dir),
        amount_min: None,
        amount_max: None,
        priority: 0,
        enabled: true,
        builtin: false,
        created_at: String::new(),
    };
    let m = rules::Matcher::single(&rule);
    let all_match = g.txs.iter().all(|t| {
        m.categorize(&rules::Candidate {
            account_id: &t.account_id,
            counterparty: t.counterparty.as_deref(),
            purpose: t.purpose.as_deref(),
            booking_text: t.booking_text.as_deref(),
            iban: t.iban.as_deref(),
            amount: t.amount,
        })
        .is_some()
    });
    all_match.then_some(RuleSuggestion {
        field,
        operator: RuleOp::Contains,
        pattern,
        direction: dir,
    })
}

// ---------- Übernehmen ----------

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyItem {
    pub ids: Vec<String>,
    pub category_id: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ApplyInput {
    pub items: Vec<ApplyItem>,
    pub rules: Vec<RuleInput>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyResult {
    /// Buchungen, die eine Kategorie von der KI bekommen haben
    pub transactions: usize,
    /// neu angelegte Regeln
    pub rules: usize,
    /// weitere Buchungen, die die neuen Regeln zugeordnet haben
    pub by_rules: usize,
}

/// Übernimmt die bestätigten Vorschläge. Buchungen, die inzwischen eine Kategorie
/// haben, bleiben unverändert.
pub fn apply(conn: &Connection, input: ApplyInput) -> Result<ApplyResult> {
    let tx = conn.unchecked_transaction()?;
    let ts = now();
    let mut result = ApplyResult::default();
    for item in &input.items {
        if !crate::ledger::categories::exists(&tx, &item.category_id)? {
            return Err(FinoraError::Invalid("category"));
        }
        for id in &item.ids {
            result.transactions += tx.execute(
                "UPDATE transactions SET category_id = ?2, category_source = 'ai', rule_id = NULL, updated_at = ?3
                 WHERE id = ?1 AND deleted_at IS NULL AND category_id IS NULL",
                params![id, item.category_id, ts],
            )?;
        }
    }
    for rule in input.rules {
        rules::save(&tx, rule)?;
        result.rules += 1;
    }
    tx.commit()?;
    // Die neuen Regeln gleich auf die übrigen offenen Buchungen anwenden.
    if result.rules > 0 {
        result.by_rules = rules::apply(conn)?;
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_conn;
    use crate::ledger::accounts::{self, AccountInput};
    use crate::ledger::transactions::{self, TxInput};

    fn setup() -> (tempfile::TempDir, Connection, String) {
        let (dir, conn) = test_conn();
        let acc = accounts::save(
            &conn,
            AccountInput {
                name: "Giro".into(),
                ..Default::default()
            },
        )
        .unwrap();
        (dir, conn, acc.id)
    }

    fn add(
        conn: &Connection,
        acc: &str,
        cp: &str,
        purpose: &str,
        amount: i64,
        date: &str,
    ) -> String {
        transactions::save_manual(
            conn,
            TxInput {
                account_id: acc.into(),
                booking_date: date.into(),
                amount,
                counterparty: Some(cp.into()),
                purpose: Some(purpose.into()),
                ..Default::default()
            },
        )
        .unwrap()
        .id
    }

    #[test]
    fn prepares_anonymized_groups() {
        let (_d, conn, acc) = setup();
        // Bekannte Händler ordnen die Standardregeln schon zu; diese hier nicht.
        add(
            &conn,
            &acc,
            "Hobbyladen Krause GmbH",
            "Kd-Nr 1234567 Bastelbedarf",
            -1299,
            "2026-12-01",
        );
        add(
            &conn,
            &acc,
            "Hobbyladen Krause GmbH",
            "Kd-Nr 1234567 Bastelbedarf",
            -2599,
            "2026-11-01",
        );
        add(
            &conn,
            &acc,
            "Erika Musterfrau",
            "Danke Erika Musterfrau DE89370400440532013000",
            5000,
            "2026-12-02",
        );
        let settings = AiSettings {
            private_names: vec!["Denise Beispiel".into()],
            ..Default::default()
        };
        let (preview, pending) = prepare(&conn, &settings, &PrepareInput::default()).unwrap();
        assert_eq!(preview.items.len(), 2);
        assert_eq!(preview.transactions, 3);
        assert_eq!(preview.items[0].count, 2);
        assert_eq!(
            preview.items[0].purpose.as_deref(),
            Some("Kd-Nr [NR] Bastelbedarf")
        );
        // Typischer Betrag: der mittlere Wert (bei zwei Werten der höhere).
        assert_eq!(preview.items[0].amount, Some(-1299));
        let person = &preview.items[1];
        assert!(person.person);
        assert_eq!(person.counterparty.as_deref(), Some("[Person 1]"));
        assert_eq!(person.purpose.as_deref(), Some("Danke [Person] [IBAN]"));
        let all = preview.payloads.join("\n");
        for secret in ["Musterfrau", "Erika", "1234567", "DE8937"] {
            assert!(!all.contains(secret), "{secret} darf nicht gesendet werden");
        }
        assert!(all.contains("\"amount\": -12.99"));
        assert_eq!(pending.payloads.len(), 1);
    }

    #[test]
    fn without_amounts_only_direction() {
        let (_d, conn, acc) = setup();
        add(
            &conn,
            &acc,
            "Hobbyladen Krause GmbH",
            "Bastelbedarf",
            -1299,
            "2026-12-01",
        );
        let settings = AiSettings {
            send_amounts: false,
            ..Default::default()
        };
        let (preview, _) = prepare(&conn, &settings, &PrepareInput::default()).unwrap();
        assert_eq!(preview.items[0].amount, None);
        assert!(preview.payloads[0].contains("\"direction\": \"out\""));
        assert!(!preview.payloads[0].contains("12.99"));
    }

    #[test]
    fn nothing_to_do() {
        let (_d, conn, _) = setup();
        let err = prepare(&conn, &AiSettings::default(), &PrepareInput::default()).unwrap_err();
        assert!(matches!(err, FinoraError::Ai("nothing", _)));
    }

    #[test]
    fn interprets_and_applies() {
        let (_d, conn, acc) = setup();
        let a = add(
            &conn,
            &acc,
            "Hobbyladen Krause GmbH",
            "Bastelbedarf",
            -1299,
            "2026-12-01",
        );
        let b = add(&conn, &acc, "Erika Musterfrau", "Danke", 5000, "2026-12-02");
        let mut labels = HashMap::new();
        labels.insert("b-hobbies".to_string(), "Freizeit › Hobbys".to_string());
        let (preview, pending) = prepare(
            &conn,
            &AiSettings::default(),
            &PrepareInput {
                labels,
                ids: vec![],
            },
        )
        .unwrap();
        assert!(preview.payloads[0].contains("Freizeit › Hobbys"));
        let hobby_short = pending
            .categories
            .iter()
            .find(|(_, v)| v.as_str() == "b-hobbies")
            .map(|(k, _)| k.clone())
            .expect("Kategorie b-hobbies fehlt");
        let item_of = |name: &str| {
            preview
                .items
                .iter()
                .find(|i| i.counterparty.as_deref().is_some_and(|c| c.contains(name)))
                .map(|i| i.item)
                .unwrap()
        };
        let (shop, person) = (item_of("Hobbyladen"), item_of("[Person"));
        let answer = parse_answer(&format!(
            "Hier: ```json\n{{\"suggestions\":[
                {{\"item\":{shop},\"category\":\"{hobby_short}\",\"confidence\":\"high\",\"ruleField\":\"counterparty\",\"rulePattern\":\"Hobbyladen Krause\"}},
                {{\"item\":{person},\"category\":\"c999\",\"confidence\":\"low\",\"ruleField\":\"counterparty\",\"rulePattern\":\"[Person 1]\"}}
            ]}}\n```"
        ))
        .unwrap();
        let s = interpret(&pending, &answer.suggestions);
        let hobby = s.iter().find(|x| x.ids == vec![a.clone()]).unwrap();
        assert_eq!(hobby.category_id.as_deref(), Some("b-hobbies"));
        let rule = hobby.rule.as_ref().unwrap();
        assert_eq!(rule.pattern, "hobbyladen krause");
        assert_eq!(rule.direction, Direction::Out);
        let other = s.iter().find(|x| x.ids == vec![b.clone()]).unwrap();
        assert_eq!(other.category_id, None);
        assert!(other.rule.is_none());

        // Neue Buchung desselben Händlers: die neue Regel ordnet sie mit zu.
        let c = add(
            &conn,
            &acc,
            "HOBBYLADEN KRAUSE GMBH",
            "Farben",
            -899,
            "2026-12-03",
        );
        let result = apply(
            &conn,
            ApplyInput {
                items: vec![ApplyItem {
                    ids: hobby.ids.clone(),
                    category_id: "b-hobbies".into(),
                }],
                rules: vec![RuleInput {
                    id: None,
                    category_id: "b-hobbies".into(),
                    field: rule.field,
                    operator: rule.operator,
                    pattern: rule.pattern.clone(),
                    direction: Some(rule.direction),
                    amount_min: None,
                    amount_max: None,
                    priority: 0,
                    enabled: true,
                }],
            },
        )
        .unwrap();
        assert_eq!(result.transactions, 1);
        assert_eq!(result.rules, 1);
        assert_eq!(result.by_rules, 1);
        let ta = transactions::get(&conn, &a).unwrap();
        assert_eq!(ta.category_source, Some(transactions::CategorySource::Ai));
        let tc = transactions::get(&conn, &c).unwrap();
        assert_eq!(tc.category_id.as_deref(), Some("b-hobbies"));
        // Eine zweite Übernahme ändert nichts mehr.
        let again = apply(
            &conn,
            ApplyInput {
                items: vec![ApplyItem {
                    ids: vec![a.clone()],
                    category_id: "b-groceries".into(),
                }],
                rules: vec![],
            },
        )
        .unwrap();
        assert_eq!(again.transactions, 0);
    }

    #[test]
    fn learns_from_manual_choices() {
        let (_d, conn, acc) = setup();
        let id = add(
            &conn,
            &acc,
            "Bioladen Sonnenschein",
            "Einkauf",
            -2345,
            "2026-11-01",
        );
        transactions::set_category(&conn, &[id], Some("b-groceries".into())).unwrap();
        add(
            &conn,
            &acc,
            "Bioladen Sonnenschein",
            "Einkauf",
            -1999,
            "2026-12-01",
        );
        let (preview, _) =
            prepare(&conn, &AiSettings::default(), &PrepareInput::default()).unwrap();
        assert_eq!(preview.examples, 1);
        assert!(preview.payloads[0].contains("\"examples\""));
        let off = AiSettings {
            learn: false,
            ..Default::default()
        };
        let (preview, _) = prepare(&conn, &off, &PrepareInput::default()).unwrap();
        assert_eq!(preview.examples, 0);
    }

    #[test]
    fn schema_matches_answer_type() {
        let schema = answer_schema();
        let fields = schema["properties"]["suggestions"]["items"]["required"]
            .as_array()
            .unwrap()
            .len();
        assert_eq!(fields, 5);
        let sample = json!({"suggestions":[{"item":1,"category":"c1","confidence":"medium","ruleField":"none","rulePattern":""}]});
        let a: Answer = serde_json::from_value(sample).unwrap();
        assert_eq!(a.suggestions[0].rule_field, AnswerRuleField::None);
    }
}
