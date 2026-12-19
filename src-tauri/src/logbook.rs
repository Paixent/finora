//! Logbuch: protokolliert alles, was Finora tut (Anmeldung, Updates, Einstellungen,
//! später Bankabruf, Importe, KI-Anfragen, Plugins).
//!
//! Einträge speichern nur einen Aktionsschlüssel (z. B. `security.unlocked`) und
//! Details als JSON. Den lesbaren Text erzeugt die Oberfläche in der gewählten Sprache.
//!
//! Solange die Datenbank gesperrt ist, landen Einträge in einer Warteschlange-Datei
//! (`pending-log.jsonl`, ohne persönliche Daten) und werden beim Entsperren übernommen.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use chrono::{SecondsFormat, Utc};
use rusqlite::{Connection, params_from_iter, types::Value};
use serde::{Deserialize, Serialize};

use crate::error::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Level::Info => "info",
            Level::Warn => "warn",
            Level::Error => "error",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "warn" => Level::Warn,
            "error" => Level::Error,
            _ => Level::Info,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<i64>,
    /// Zeitpunkt in UTC (RFC 3339).
    pub ts: String,
    pub level: Level,
    /// Bereich, z. B. `app`, `security`, `update`, `settings`.
    pub category: String,
    /// Aktionsschlüssel, z. B. `security.unlocked`.
    pub action: String,
    #[serde(default)]
    pub details: serde_json::Value,
}

impl Entry {
    pub fn new(level: Level, category: &str, action: &str, details: serde_json::Value) -> Self {
        Self {
            id: None,
            ts: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            level,
            category: category.into(),
            action: action.into(),
            details: if details.is_null() {
                serde_json::json!({})
            } else {
                details
            },
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Filter {
    pub category: Option<String>,
    pub level: Option<Level>,
    /// Freitext, durchsucht Aktion und Details.
    pub search: Option<String>,
    /// Ab diesem Zeitpunkt (RFC 3339 oder `YYYY-MM-DD`).
    pub from: Option<String>,
    /// Bis einschließlich diesem Zeitpunkt (RFC 3339 oder `YYYY-MM-DD`).
    pub to: Option<String>,
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    pub entries: Vec<Entry>,
    pub total: i64,
}

pub fn insert(conn: &Connection, entry: &Entry) -> Result<i64> {
    conn.execute(
        "INSERT INTO logbook (ts, level, category, action, details) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![
            entry.ts,
            entry.level.as_str(),
            entry.category,
            entry.action,
            serde_json::to_string(&entry.details)?
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

fn where_clause(filter: &Filter) -> (String, Vec<Value>) {
    let mut parts: Vec<&str> = Vec::new();
    let mut values: Vec<Value> = Vec::new();
    if let Some(c) = filter.category.as_ref().filter(|c| !c.is_empty()) {
        parts.push("category = ?");
        values.push(Value::Text(c.clone()));
    }
    if let Some(l) = filter.level {
        parts.push("level = ?");
        values.push(Value::Text(l.as_str().into()));
    }
    if let Some(s) = filter
        .search
        .as_ref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        parts.push("(action LIKE ? ESCAPE '\\' OR details LIKE ? ESCAPE '\\')");
        let escaped = s
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        let pattern = format!("%{escaped}%");
        values.push(Value::Text(pattern.clone()));
        values.push(Value::Text(pattern));
    }
    if let Some(from) = filter.from.as_ref().filter(|s| !s.is_empty()) {
        parts.push("ts >= ?");
        values.push(Value::Text(from.clone()));
    }
    if let Some(to) = filter.to.as_ref().filter(|s| !s.is_empty()) {
        // Ein reines Datum schließt den ganzen Tag ein.
        let bound = if to.len() == 10 {
            format!("{to}T23:59:59.999Z")
        } else {
            to.clone()
        };
        parts.push("ts <= ?");
        values.push(Value::Text(bound));
    }
    let sql = if parts.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", parts.join(" AND "))
    };
    (sql, values)
}

fn row_to_entry(row: &rusqlite::Row<'_>) -> rusqlite::Result<Entry> {
    let level: String = row.get(2)?;
    let details: String = row.get(5)?;
    Ok(Entry {
        id: Some(row.get(0)?),
        ts: row.get(1)?,
        level: Level::parse(&level),
        category: row.get(3)?,
        action: row.get(4)?,
        details: serde_json::from_str(&details).unwrap_or(serde_json::Value::Null),
    })
}

/// Neueste Einträge zuerst.
pub fn query(conn: &Connection, filter: &Filter) -> Result<Page> {
    let (clause, values) = where_clause(filter);
    let total: i64 = conn.query_row(
        &format!("SELECT count(*) FROM logbook{clause}"),
        params_from_iter(values.iter()),
        |r| r.get(0),
    )?;
    let limit = filter.limit.unwrap_or(200).min(10_000);
    let offset = filter.offset.unwrap_or(0);
    let mut stmt = conn.prepare(&format!(
        "SELECT id, ts, level, category, action, details FROM logbook{clause}
         ORDER BY ts DESC, id DESC LIMIT {limit} OFFSET {offset}"
    ))?;
    let entries = stmt
        .query_map(params_from_iter(values.iter()), row_to_entry)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(Page { entries, total })
}

/// Alle Einträge zum Filter (ohne Seitenbegrenzung), älteste zuerst – für den Export.
pub fn query_all(conn: &Connection, filter: &Filter) -> Result<Vec<Entry>> {
    let (clause, values) = where_clause(filter);
    let mut stmt = conn.prepare(&format!(
        "SELECT id, ts, level, category, action, details FROM logbook{clause} ORDER BY ts ASC, id ASC"
    ))?;
    let entries = stmt
        .query_map(params_from_iter(values.iter()), row_to_entry)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(entries)
}

pub fn categories(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT DISTINCT category FROM logbook ORDER BY category")?;
    let cats = stmt
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(cats)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Csv,
    Json,
}

fn csv_field(s: &str) -> String {
    if s.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Erzeugt den Export als Text. CSV nutzt Semikolon (Excel in Deutschland) und ein BOM.
pub fn render_export(entries: &[Entry], format: ExportFormat) -> Result<String> {
    Ok(match format {
        ExportFormat::Json => serde_json::to_string_pretty(entries)?,
        ExportFormat::Csv => {
            let mut out = String::from("\u{feff}id;zeit_utc;stufe;bereich;aktion;details\r\n");
            for e in entries {
                let line = [
                    e.id.map(|i| i.to_string()).unwrap_or_default(),
                    e.ts.clone(),
                    e.level.as_str().to_string(),
                    e.category.clone(),
                    e.action.clone(),
                    serde_json::to_string(&e.details)?,
                ]
                .iter()
                .map(|f| csv_field(f))
                .collect::<Vec<_>>()
                .join(";");
                out.push_str(&line);
                out.push_str("\r\n");
            }
            out
        }
    })
}

// ---------- Warteschlange für die Zeit vor dem Entsperren ----------

/// Hängt einen Eintrag an die Warteschlange-Datei an.
pub fn pending_append(path: &Path, entry: &Entry) -> Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    let line = serde_json::to_string(entry)?;
    writeln!(file, "{line}")?;
    Ok(())
}

/// Liest alle wartenden Einträge und löscht die Datei. Kaputte Zeilen werden übersprungen.
pub fn pending_drain(path: &Path) -> Result<Vec<Entry>> {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let entries = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| serde_json::from_str::<Entry>(l).ok())
        .collect();
    fs::remove_file(path)?;
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{crypto, db};
    use serde_json::json;

    fn test_db() -> (tempfile::TempDir, Connection) {
        let dir = tempfile::tempdir().unwrap();
        let key = crypto::generate_key().unwrap();
        let conn = db::open(&dir.path().join("t.db"), &key).unwrap();
        (dir, conn)
    }

    fn entry_at(
        ts: &str,
        level: Level,
        category: &str,
        action: &str,
        details: serde_json::Value,
    ) -> Entry {
        let mut e = Entry::new(level, category, action, details);
        e.ts = ts.into();
        e
    }

    #[test]
    fn insert_and_filter() {
        let (_d, conn) = test_db();
        insert(
            &conn,
            &entry_at(
                "2026-12-01T10:00:00.000Z",
                Level::Info,
                "app",
                "app.started",
                json!({"version": "0.1.0"}),
            ),
        )
        .unwrap();
        insert(
            &conn,
            &entry_at(
                "2026-12-02T10:00:00.000Z",
                Level::Warn,
                "security",
                "security.unlock_failed",
                json!({"reason": "auth_canceled"}),
            ),
        )
        .unwrap();
        insert(
            &conn,
            &entry_at(
                "2026-12-03T10:00:00.000Z",
                Level::Info,
                "security",
                "security.unlocked",
                json!({"method": "windows_hello"}),
            ),
        )
        .unwrap();

        let all = query(&conn, &Filter::default()).unwrap();
        assert_eq!(all.total, 3);
        assert_eq!(all.entries[0].action, "security.unlocked", "neueste zuerst");

        let sec = query(
            &conn,
            &Filter {
                category: Some("security".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(sec.total, 2);

        let warn = query(
            &conn,
            &Filter {
                level: Some(Level::Warn),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(warn.entries.len(), 1);
        assert_eq!(warn.entries[0].details["reason"], "auth_canceled");

        let hello = query(
            &conn,
            &Filter {
                search: Some("hello".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(hello.total, 1);

        let range = query(
            &conn,
            &Filter {
                from: Some("2026-12-02".into()),
                to: Some("2026-12-02".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(range.total, 1);

        let paged = query(
            &conn,
            &Filter {
                limit: Some(1),
                offset: Some(1),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(paged.entries.len(), 1);
        assert_eq!(paged.total, 3);

        assert_eq!(categories(&conn).unwrap(), vec!["app", "security"]);
    }

    #[test]
    fn search_escapes_wildcards() {
        let (_d, conn) = test_db();
        insert(
            &conn,
            &Entry::new(Level::Info, "app", "app.started", json!({})),
        )
        .unwrap();
        let r = query(
            &conn,
            &Filter {
                search: Some("%".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(r.total, 0);
    }

    #[test]
    fn export_formats() {
        let entries = vec![Entry {
            id: Some(1),
            ts: "2026-12-01T10:00:00.000Z".into(),
            level: Level::Info,
            category: "settings".into(),
            action: "settings.changed".into(),
            details: json!({"fields": ["language"], "note": "a;b"}),
        }];
        let csv = render_export(&entries, ExportFormat::Csv).unwrap();
        assert!(csv.starts_with('\u{feff}'));
        assert!(csv.contains("settings.changed"));
        assert!(
            csv.contains("\"{\"\"fields\"\""),
            "Details mit Semikolon werden gequotet"
        );
        let json = render_export(&entries, ExportFormat::Json).unwrap();
        let parsed: Vec<Entry> = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, entries);
    }

    #[test]
    fn pending_queue() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("pending-log.jsonl");
        assert!(pending_drain(&p).unwrap().is_empty());
        pending_append(
            &p,
            &Entry::new(
                Level::Info,
                "update",
                "update.installing",
                json!({"to": "0.2.0"}),
            ),
        )
        .unwrap();
        pending_append(
            &p,
            &Entry::new(Level::Warn, "security", "security.unlock_failed", json!({})),
        )
        .unwrap();
        std::fs::OpenOptions::new()
            .append(true)
            .open(&p)
            .unwrap()
            .write_all(b"kaputt\n")
            .unwrap();
        let drained = pending_drain(&p).unwrap();
        assert_eq!(drained.len(), 2);
        assert!(!p.exists());
    }
}
