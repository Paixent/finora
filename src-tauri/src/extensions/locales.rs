//! Sprachdateien. Englisch (`en.json`) ist die Basis und in Finora eingebaut,
//! Deutsch ebenso. Weitere Sprachen liegen als `<code>.json` im Ordner `locales/`
//! des Datenordners: von Hand übersetzt, aus dem Marketplace oder von der KI erzeugt.
//!
//! Beim Installieren vergleicht der Kern jede Datei mit der englischen Basis:
//! unbekannte Schlüssel fallen weg, Texte mit anderen Platzhaltern als im Englischen
//! ebenso (dafür erscheint dann der englische Text). So kann eine Sprachdatei die
//! App nicht kaputt machen.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

use serde::Serialize;
use serde_json::Value;

use super::{ext, lenient_json, valid_lang, valid_version, write_atomic};
use crate::error::{FinoraError, Result};

/// Englische Basis, dieselbe Datei wie in der Oberfläche.
const BASE: &str = include_str!("../../../src/lib/i18n/locales/en.json");

/// Fest eingebaute Sprachen; sie lassen sich nicht ersetzen.
pub const BUILTIN: [&str; 2] = ["en", "de"];

pub const MAX_SIZE: usize = 2 * 1024 * 1024;

/// Zusätzliche Angaben, die eine Sprachdatei haben darf (nicht in en.json).
const EXTRA_META: [&str; 3] = ["meta.code", "meta.version", "meta.author"];

pub fn base() -> &'static BTreeMap<String, String> {
    static CELL: OnceLock<BTreeMap<String, String>> = OnceLock::new();
    CELL.get_or_init(|| serde_json::from_str(BASE).expect("en.json ist gültig"))
}

/// Platzhalter wie `{count}` in einem Text, sortiert.
pub fn placeholders(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end)
                if end > 0
                    && after[..end]
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_') =>
            {
                out.push(&after[..end]);
                rest = &after[end + 1..];
            }
            _ => rest = after,
        }
    }
    out.sort_unstable();
    out
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Locale {
    pub code: String,
    /// Name der Sprache in ihr selbst, z. B. „Français“
    pub name: String,
    pub version: Option<String>,
    pub author: Option<String>,
    /// Übersetzte Schlüssel
    pub translated: usize,
    /// Schlüssel in der englischen Basis
    pub total: usize,
    pub dict: BTreeMap<String, String>,
}

impl Locale {
    pub fn to_json(&self) -> Result<Vec<u8>> {
        let mut dict = self.dict.clone();
        dict.insert("meta.code".into(), self.code.clone());
        if let Some(v) = &self.version {
            dict.insert("meta.version".into(), v.clone());
        }
        if let Some(a) = &self.author {
            dict.insert("meta.author".into(), a.clone());
        }
        let mut out = serde_json::to_vec_pretty(&dict)?;
        out.push(b'\n');
        Ok(out)
    }
}

/// Was beim Prüfen auffiel.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    /// Schlüssel, die es im Englischen nicht gibt
    pub unknown: usize,
    /// Texte mit falschen Platzhaltern (es gilt der englische)
    pub placeholders: Vec<String>,
    /// Fehlende Schlüssel (es gilt der englische)
    pub missing: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checked {
    pub locale: Locale,
    pub report: Report,
}

/// Prüft eine Sprachdatei. `code` überschreibt `meta.code` (z. B. aus dem Dateinamen).
pub fn check(bytes: &[u8], code: Option<&str>) -> Result<Checked> {
    if bytes.len() > MAX_SIZE {
        return Err(ext("too_large", format!("{} Bytes", bytes.len())));
    }
    let v = lenient_json(bytes)?;
    let obj = v
        .as_object()
        .ok_or_else(|| ext("locale_format", "kein JSON-Objekt"))?;
    let meta = |k: &str| obj.get(k).and_then(Value::as_str).map(str::trim);
    let code = code
        .or(meta("meta.code"))
        .unwrap_or("")
        .trim()
        .to_lowercase()
        .replace('_', "-");
    if !valid_lang(&code) {
        return Err(ext(
            "locale_code",
            format!("ungültiger Sprachcode {code:?}"),
        ));
    }
    let base = base();
    let mut dict = BTreeMap::new();
    let mut report = Report::default();
    for (key, value) in obj {
        if EXTRA_META.contains(&key.as_str()) {
            continue;
        }
        let Some(english) = base.get(key) else {
            report.unknown += 1;
            continue;
        };
        let Some(text) = value.as_str() else {
            report.unknown += 1;
            continue;
        };
        let text: String = text
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .collect();
        if text.trim().is_empty() {
            continue;
        }
        if placeholders(&text) != placeholders(english) {
            report.placeholders.push(key.clone());
            continue;
        }
        dict.insert(key.clone(), text);
    }
    let name = dict
        .get("meta.language")
        .cloned()
        .ok_or_else(|| ext("locale_name", "meta.language fehlt"))?;
    // Eine Sprachdatei muss mehr als nur den Namen enthalten.
    if dict.len() < 10 {
        return Err(ext("locale_empty", format!("{} Texte", dict.len())));
    }
    report.missing = base.len() - dict.len();
    let total = base.len();
    let translated = dict.len();
    Ok(Checked {
        locale: Locale {
            code,
            name,
            version: meta("meta.version")
                .filter(|v| valid_version(v))
                .map(str::to_string),
            author: super::read_line(obj.get("meta.author"), 80),
            translated,
            total,
            dict,
        },
        report,
    })
}

/// Installierte Sprachen (ohne die eingebauten), nach Code sortiert.
pub fn list(dir: &Path) -> Vec<Locale> {
    let mut out: Vec<Locale> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            let code = path.file_stem()?.to_str()?.to_string();
            if path.extension()? != "json" || BUILTIN.contains(&code.as_str()) {
                return None;
            }
            let bytes = fs::read(&path).ok()?;
            check(&bytes, Some(&code)).ok().map(|c| c.locale)
        })
        .collect();
    out.sort_by(|a, b| a.code.cmp(&b.code));
    out
}

pub fn install(dir: &Path, bytes: &[u8], code: Option<&str>) -> Result<Checked> {
    let checked = check(bytes, code)?;
    if BUILTIN.contains(&checked.locale.code.as_str()) {
        return Err(ext("builtin", checked.locale.code.clone()));
    }
    write_atomic(
        dir,
        &format!("{}.json", checked.locale.code),
        &checked.locale.to_json()?,
    )?;
    Ok(checked)
}

pub fn installed_version(dir: &Path, code: &str) -> Option<String> {
    list(dir)
        .into_iter()
        .find(|l| l.code == code)
        .map(|l| l.version.unwrap_or_else(|| "0.0.0".into()))
}

pub fn remove(dir: &Path, code: &str) -> Result<()> {
    if !valid_lang(code) {
        return Err(ext("locale_code", code.to_string()));
    }
    if BUILTIN.contains(&code) {
        return Err(ext("builtin", code.to_string()));
    }
    let path = dir.join(format!("{code}.json"));
    if !path.exists() {
        return Err(FinoraError::NotFound);
    }
    fs::remove_file(path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(extra: &str) -> String {
        let mut entries: Vec<String> = base()
            .iter()
            .take(30)
            .map(|(k, v)| {
                format!(
                    "{}: {}",
                    serde_json::to_string(k).unwrap(),
                    serde_json::to_string(&format!("FR {v}")).unwrap()
                )
            })
            .collect();
        entries.push(r#""meta.language": "Français""#.into());
        entries.push(r#""meta.code": "fr""#.into());
        entries.push(r#""meta.version": "1.0.0""#.into());
        if !extra.is_empty() {
            entries.push(extra.into());
        }
        format!("{{{}}}", entries.join(","))
    }

    #[test]
    fn finds_placeholders() {
        assert_eq!(placeholders("{count} von {total}"), vec!["count", "total"]);
        assert_eq!(placeholders("{ kein } {x-y} {}"), Vec::<&str>::new());
        assert_eq!(placeholders("{a}{a}"), vec!["a", "a"]);
        // Die Reihenfolge darf sich in einer Übersetzung ändern.
        assert_eq!(
            placeholders("{total} : {count}"),
            placeholders("{count} von {total}")
        );
    }

    #[test]
    fn checks_against_english() {
        let key = base()
            .iter()
            .find(|(_, v)| v.contains("{count}"))
            .map(|(k, _)| k.clone())
            .unwrap();
        let extra = format!(r#""{key}": "ohne Platzhalter", "gibt.es.nicht": "x""#);
        let c = check(sample(&extra).as_bytes(), None).unwrap();
        assert_eq!(c.locale.code, "fr");
        assert_eq!(c.locale.name, "Français");
        assert_eq!(c.locale.version.as_deref(), Some("1.0.0"));
        assert!(!c.locale.dict.contains_key(&key));
        assert_eq!(c.report.placeholders, vec![key]);
        assert_eq!(c.report.unknown, 1);
        assert_eq!(c.locale.total, base().len());
        assert_eq!(c.report.missing, c.locale.total - c.locale.translated);
    }

    #[test]
    fn rejects_bad_files() {
        assert!(check(b"[]", Some("fr")).is_err());
        assert!(check(br#"{"meta.language":"X"}"#, Some("fr")).is_err());
        assert!(check(sample("").as_bytes(), Some("../de")).is_err());
        let dir = tempfile::tempdir().unwrap();
        assert!(install(dir.path(), sample("").as_bytes(), Some("de")).is_err());
    }

    #[test]
    fn install_list_remove() {
        let dir = tempfile::tempdir().unwrap();
        install(dir.path(), sample("").as_bytes(), None).unwrap();
        let all = list(dir.path());
        assert_eq!(all.len(), 1);
        assert_eq!(all[0].code, "fr");
        assert_eq!(
            installed_version(dir.path(), "fr").as_deref(),
            Some("1.0.0")
        );
        // Gespeichert wird bereinigt, mit Code.
        let saved = fs::read_to_string(dir.path().join("fr.json")).unwrap();
        assert!(saved.contains("\"meta.code\": \"fr\""));
        remove(dir.path(), "fr").unwrap();
        assert!(list(dir.path()).is_empty());
        assert!(remove(dir.path(), "en").is_err());
    }
}
