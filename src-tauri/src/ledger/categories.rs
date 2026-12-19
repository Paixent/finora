//! Kategorien mit einer Ebene Unterkategorien (z. B. „Essen & Trinken › Supermarkt“).
//!
//! Standard-Kategorien haben feste IDs (`b-<key>`) und keinen eigenen Namen: die
//! Oberfläche übersetzt `category.<key>`. Benennt man sie um, gilt der eigene Name.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::rules::{Direction, RuleField, RuleOp};
use super::{clean, new_id, now};
use crate::db::{get_meta, set_meta};
use crate::error::{FinoraError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CategoryKind {
    Expense,
    Income,
    /// Umbuchung zwischen eigenen Konten, Sparen: zählt weder als Einnahme noch als Ausgabe.
    Transfer,
}

impl CategoryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Expense => "expense",
            Self::Income => "income",
            Self::Transfer => "transfer",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "income" => Self::Income,
            "transfer" => Self::Transfer,
            _ => Self::Expense,
        }
    }
}

/// ID der Standard-Kategorie für Umbuchungen zwischen eigenen Konten.
pub const TRANSFER_ID: &str = "b-transfer";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    pub id: String,
    pub parent_id: Option<String>,
    pub builtin_key: Option<String>,
    pub name: Option<String>,
    pub kind: CategoryKind,
    pub color: Option<String>,
    pub sort_order: i64,
    pub transaction_count: i64,
    pub rule_count: i64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CategoryInput {
    pub id: Option<String>,
    pub parent_id: Option<String>,
    /// Bei Standard-Kategorien: leer = übersetzten Namen behalten.
    pub name: Option<String>,
    pub kind: Option<CategoryKind>,
    pub color: Option<String>,
}

const SELECT: &str = "
    SELECT c.id, c.parent_id, c.builtin_key, c.name, c.kind, c.color, c.sort_order,
           (SELECT COUNT(*) FROM transactions t WHERE t.category_id = c.id AND t.deleted_at IS NULL),
           (SELECT COUNT(*) FROM rules r WHERE r.category_id = c.id AND r.deleted_at IS NULL)
    FROM categories c
    WHERE c.deleted_at IS NULL";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Category> {
    Ok(Category {
        id: r.get(0)?,
        parent_id: r.get(1)?,
        builtin_key: r.get(2)?,
        name: r.get(3)?,
        kind: CategoryKind::parse(&r.get::<_, String>(4)?),
        color: r.get(5)?,
        sort_order: r.get(6)?,
        transaction_count: r.get(7)?,
        rule_count: r.get(8)?,
    })
}

pub fn list(conn: &Connection) -> Result<Vec<Category>> {
    let mut stmt = conn.prepare(&format!("{SELECT} ORDER BY c.sort_order, c.created_at"))?;
    let rows = stmt
        .query_map([], from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn get(conn: &Connection, id: &str) -> Result<Category> {
    conn.query_row(&format!("{SELECT} AND c.id = ?1"), params![id], from_row)
        .optional()?
        .ok_or(FinoraError::NotFound)
}

/// Prüft, ob es die Kategorie gibt (und sie nicht gelöscht ist).
pub fn exists(conn: &Connection, id: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM categories WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

/// Legt eine Kategorie an oder ändert sie. Unterkategorien übernehmen die Art der Oberkategorie.
pub fn save(conn: &Connection, input: CategoryInput) -> Result<Category> {
    let name = clean(input.name);
    if name.as_ref().is_some_and(|n| n.chars().count() > 60) {
        return Err(FinoraError::Invalid("name"));
    }
    let id = input.id.as_deref().filter(|s| !s.is_empty());
    let parent_id = clean(input.parent_id);
    let mut kind = input.kind.unwrap_or(CategoryKind::Expense);
    if let Some(parent) = &parent_id {
        let p = get(conn, parent).map_err(|_| FinoraError::Invalid("parent"))?;
        if p.parent_id.is_some() || Some(parent.as_str()) == id {
            // Nur eine Ebene Unterkategorien.
            return Err(FinoraError::Invalid("parent"));
        }
        if let Some(id) = id {
            let has_children: bool = conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM categories WHERE parent_id = ?1 AND deleted_at IS NULL)",
                params![id],
                |r| r.get(0),
            )?;
            if has_children {
                return Err(FinoraError::Invalid("parent"));
            }
        }
        kind = p.kind;
    }
    let color = clean(input.color);
    let ts = now();
    match id {
        Some(id) => {
            let current = get(conn, id)?;
            if name.is_none() && current.builtin_key.is_none() {
                return Err(FinoraError::Invalid("name"));
            }
            let tx = conn.unchecked_transaction()?;
            tx.execute(
                "UPDATE categories SET parent_id = ?2, name = ?3, kind = ?4, color = ?5, updated_at = ?6
                 WHERE id = ?1",
                params![id, parent_id, name, kind.as_str(), color, ts],
            )?;
            // Unterkategorien folgen der Art der Oberkategorie.
            tx.execute(
                "UPDATE categories SET kind = ?2, updated_at = ?3 WHERE parent_id = ?1 AND deleted_at IS NULL",
                params![id, kind.as_str(), ts],
            )?;
            tx.commit()?;
            get(conn, id)
        }
        None => {
            if name.is_none() {
                return Err(FinoraError::Invalid("name"));
            }
            let id = new_id()?;
            let order: i64 = conn.query_row(
                "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM categories",
                [],
                |r| r.get(0),
            )?;
            conn.execute(
                "INSERT INTO categories (id, parent_id, name, kind, color, sort_order, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                params![id, parent_id, name, kind.as_str(), color, order, ts],
            )?;
            get(conn, &id)
        }
    }
}

/// Setzt eine umbenannte Standard-Kategorie auf den übersetzten Namen zurück.
pub fn reset_name(conn: &Connection, id: &str) -> Result<Category> {
    conn.execute(
        "UPDATE categories SET name = NULL, updated_at = ?2 WHERE id = ?1 AND builtin_key IS NOT NULL",
        params![id, now()],
    )?;
    get(conn, id)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteResult {
    pub categories: usize,
    pub transactions: usize,
    pub rules: usize,
}

/// Löscht eine Kategorie samt Unterkategorien und deren Regeln. Buchungen einer
/// gelöschten Unterkategorie wandern in die Oberkategorie, sonst werden sie unkategorisiert.
pub fn delete(conn: &Connection, id: &str) -> Result<DeleteResult> {
    let cat = get(conn, id)?;
    let tx = conn.unchecked_transaction()?;
    let ts = now();
    let mut ids = vec![id.to_string()];
    {
        let mut stmt =
            tx.prepare("SELECT id FROM categories WHERE parent_id = ?1 AND deleted_at IS NULL")?;
        let children = stmt
            .query_map(params![id], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        ids.extend(children);
    }
    let mut result = DeleteResult {
        categories: 0,
        transactions: 0,
        rules: 0,
    };
    for cid in &ids {
        result.transactions += tx.execute(
            "UPDATE transactions SET category_id = ?2,
                    category_source = CASE WHEN ?2 IS NULL THEN NULL ELSE category_source END,
                    rule_id = NULL, updated_at = ?3
             WHERE category_id = ?1 AND deleted_at IS NULL",
            params![cid, cat.parent_id, ts],
        )?;
        result.rules += tx.execute(
            "UPDATE rules SET deleted_at = ?2, updated_at = ?2 WHERE category_id = ?1 AND deleted_at IS NULL",
            params![cid, ts],
        )?;
        // Verträge und Ratenkäufe wandern wie die Buchungen in die Oberkategorie.
        for table in ["contracts", "plans"] {
            tx.execute(
                &format!(
                    "UPDATE {table} SET category_id = ?2, updated_at = ?3 WHERE category_id = ?1"
                ),
                params![cid, cat.parent_id, ts],
            )?;
        }
        super::budgets::move_category(&tx, cid, cat.parent_id.as_deref())?;
        result.categories += tx.execute(
            "UPDATE categories SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
            params![cid, ts],
        )?;
    }
    tx.commit()?;
    Ok(result)
}

// ---------- Standard-Kategorien und -Regeln ----------

const DEFAULTS_JSON: &str = include_str!("../../../src/lib/ledger/defaults.json");

#[derive(Deserialize)]
struct Defaults {
    categories: Vec<DefaultCategory>,
    rules: Vec<DefaultRule>,
}

#[derive(Deserialize)]
struct DefaultCategory {
    key: String,
    kind: CategoryKind,
    color: String,
    children: Vec<String>,
}

#[derive(Deserialize)]
struct DefaultRule {
    category: String,
    field: RuleField,
    op: RuleOp,
    pattern: String,
    direction: Option<Direction>,
    #[serde(default)]
    priority: i64,
}

fn defaults() -> Defaults {
    serde_json::from_str(DEFAULTS_JSON).expect("defaults.json ist gültig (Test prüft das)")
}

/// Alle Schlüssel der Standard-Kategorien (für den Übersetzungstest).
#[cfg(test)]
pub fn builtin_keys() -> Vec<String> {
    defaults()
        .categories
        .into_iter()
        .flat_map(|c| std::iter::once(c.key).chain(c.children))
        .collect()
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in super::fold(s).chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if c == ' ' {
            out.push('_');
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches(['-', '_']).to_string()
}

/// Legt beim ersten Öffnen die Standard-Kategorien und -Regeln an. Gelöschte
/// Einträge kommen nicht zurück, weil sie mit fester ID weich gelöscht bleiben.
pub fn seed_defaults(conn: &Connection) -> Result<()> {
    const MARK: &str = "seeded_defaults";
    if get_meta(conn, MARK)?.is_some() {
        return Ok(());
    }
    let d = defaults();
    let tx = conn.unchecked_transaction()?;
    let ts = now();
    let mut order = 0i64;
    for c in &d.categories {
        order += 1;
        tx.execute(
            "INSERT OR IGNORE INTO categories (id, parent_id, builtin_key, kind, color, sort_order, created_at, updated_at)
             VALUES (?1, NULL, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![format!("b-{}", c.key), c.key, c.kind.as_str(), c.color, order, ts],
        )?;
        for child in &c.children {
            order += 1;
            tx.execute(
                "INSERT OR IGNORE INTO categories (id, parent_id, builtin_key, kind, color, sort_order, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, ?6)",
                params![
                    format!("b-{child}"),
                    format!("b-{}", c.key),
                    child,
                    c.kind.as_str(),
                    order,
                    ts
                ],
            )?;
        }
    }
    for r in &d.rules {
        let dir = r.direction.map(|d| d.as_str()).unwrap_or("any");
        let id = format!("b-rule-{}-{}-{dir}", r.category, slug(&r.pattern));
        tx.execute(
            "INSERT OR IGNORE INTO rules (id, category_id, field, operator, pattern, direction, priority,
                                          enabled, builtin, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, 1, ?8, ?8)",
            params![
                id,
                format!("b-{}", r.category),
                r.field.as_str(),
                r.op.as_str(),
                r.pattern,
                r.direction.map(|d| d.as_str()),
                r.priority,
                ts
            ],
        )?;
    }
    set_meta(&tx, MARK, "1")?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    #[test]
    fn defaults_are_consistent() {
        let d = defaults();
        let keys: HashSet<String> = builtin_keys().into_iter().collect();
        assert_eq!(keys.len(), builtin_keys().len(), "Schlüssel doppelt");
        for r in &d.rules {
            assert!(
                keys.contains(&r.category),
                "Regel für unbekannte Kategorie {}",
                r.category
            );
            assert_eq!(
                super::super::fold(&r.pattern),
                r.pattern.replace('ü', "ue"),
                "Muster klein schreiben"
            );
        }
        assert!(keys.contains("transfer"));
    }

    #[test]
    fn builtin_names_are_translated() {
        for file in [
            include_str!("../../../src/lib/i18n/locales/en.json"),
            include_str!("../../../src/lib/i18n/locales/de.json"),
        ] {
            let dict: HashMap<String, String> = serde_json::from_str(file).unwrap();
            for key in builtin_keys() {
                assert!(
                    dict.contains_key(&format!("category.{key}")),
                    "category.{key} fehlt"
                );
            }
        }
    }

    #[test]
    fn seeding_is_idempotent_and_respects_deletions() {
        let (_d, conn) = crate::db::test_conn();
        let first = list(&conn).unwrap();
        assert_eq!(first.len(), builtin_keys().len());
        let rules: i64 = conn
            .query_row("SELECT COUNT(*) FROM rules", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            rules as usize,
            defaults().rules.len(),
            "Regel-IDs eindeutig"
        );

        delete(&conn, "b-education").unwrap();
        conn.execute("DELETE FROM meta WHERE key = 'seeded_defaults'", [])
            .unwrap();
        seed_defaults(&conn).unwrap();
        assert!(!exists(&conn, "b-education").unwrap(), "bleibt gelöscht");
        assert_eq!(list(&conn).unwrap().len(), first.len() - 1);
    }

    #[test]
    fn subcategories_and_deletion() {
        let (_d, conn) = crate::db::test_conn();
        let top = save(
            &conn,
            CategoryInput {
                name: Some("Haustier".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let sub = save(
            &conn,
            CategoryInput {
                name: Some("Futter".into()),
                parent_id: Some(top.id.clone()),
                kind: Some(CategoryKind::Income),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(sub.kind, CategoryKind::Expense, "Art der Oberkategorie");
        // Keine dritte Ebene.
        assert!(matches!(
            save(
                &conn,
                CategoryInput {
                    name: Some("Nassfutter".into()),
                    parent_id: Some(sub.id.clone()),
                    ..Default::default()
                }
            ),
            Err(FinoraError::Invalid("parent"))
        ));
        // Oberkategorie mit Kindern kann nicht selbst Unterkategorie werden.
        assert!(matches!(
            save(
                &conn,
                CategoryInput {
                    id: Some(top.id.clone()),
                    name: Some("Haustier".into()),
                    parent_id: Some("b-leisure".into()),
                    ..Default::default()
                }
            ),
            Err(FinoraError::Invalid("parent"))
        ));
        // Umbenennen einer Standard-Kategorie und zurücksetzen.
        let renamed = save(
            &conn,
            CategoryInput {
                id: Some("b-groceries".into()),
                parent_id: Some("b-food".into()),
                name: Some("Lebensmittel".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(renamed.name.as_deref(), Some("Lebensmittel"));
        assert_eq!(reset_name(&conn, "b-groceries").unwrap().name, None);

        let result = delete(&conn, &top.id).unwrap();
        assert_eq!(result.categories, 2);
        assert!(!exists(&conn, &sub.id).unwrap());
        assert!(matches!(get(&conn, "nope"), Err(FinoraError::NotFound)));
    }
}
