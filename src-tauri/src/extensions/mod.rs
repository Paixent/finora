//! Erweiterungen: Themes und Sprachdateien als Dateien im Datenordner, dazu der
//! Marketplace, der sie (und Plugins) aus GitHub-Repositories lädt.
//!
//! Themes und Sprachdateien enthalten keine persönlichen Daten und werden schon vor
//! dem Entsperren gebraucht (Sperrbildschirm). Sie liegen deshalb unverschlüsselt
//! in `themes/` und `locales/` im Datenordner. Jede Datei wird beim Installieren
//! geprüft und bereinigt gespeichert; unbekannte Felder fallen weg.

pub mod locales;
pub mod marketplace;
pub mod themes;

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{FinoraError, Result};

pub fn ext(reason: &'static str, msg: impl Into<String>) -> FinoraError {
    FinoraError::Extension(reason, msg.into())
}

/// Kennung wie `ozean` oder `finora-rot`: Kleinbuchstaben, Ziffern, Bindestriche.
pub fn valid_id(id: &str) -> bool {
    let len = id.len();
    (2..=40).contains(&len)
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !id.starts_with('-')
        && !id.ends_with('-')
}

/// Version im Format `1.2.3`.
pub fn valid_version(v: &str) -> bool {
    let parts: Vec<&str> = v.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 6 && p.chars().all(|c| c.is_ascii_digit()))
}

/// Vergleicht `1.2.3` mit `1.10.0` als Zahlen. Ungültige Versionen gelten als `0.0.0`.
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let parse = |v: &str| -> [u64; 3] {
        let mut out = [0; 3];
        if valid_version(v) {
            for (i, p) in v.split('.').enumerate() {
                out[i] = p.parse().unwrap_or(0);
            }
        }
        out
    };
    parse(a).cmp(&parse(b))
}

/// Text in einer oder mehreren Sprachen: `"Ozean"` oder `{"de": "Ozean", "en": "Ocean"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Text {
    One(String),
    Many(BTreeMap<String, String>),
}

impl Text {
    /// Text in `lang`, sonst Englisch, sonst der erste.
    pub fn get(&self, lang: &str) -> &str {
        match self {
            Text::One(s) => s,
            Text::Many(m) => m
                .get(lang)
                .or_else(|| m.get("en"))
                .or_else(|| m.values().next())
                .map(String::as_str)
                .unwrap_or(""),
        }
    }
}

/// Sprachcode wie `de`, `fr` oder `pt-br` (klein geschrieben).
pub fn valid_lang(code: &str) -> bool {
    let mut parts = code.split('-');
    let first = parts.next().unwrap_or("");
    let rest: Vec<&str> = parts.collect();
    (2..=3).contains(&first.len())
        && first.chars().all(|c| c.is_ascii_lowercase())
        && rest.len() <= 1
        && rest.iter().all(|r| {
            (2..=8).contains(&r.len())
                && r.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// Liest einen Text aus JSON und prüft Länge und Sprachcodes. Steuerzeichen fallen weg.
pub fn read_text(v: Option<&Value>, max: usize, field: &'static str) -> Result<Option<Text>> {
    let clean = |s: &str| -> Result<String> {
        let s: String = s.chars().filter(|c| !c.is_control()).collect();
        let s = s.trim().to_string();
        if s.chars().count() > max {
            return Err(ext("text_too_long", field));
        }
        Ok(s)
    };
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let s = clean(s)?;
            Ok((!s.is_empty()).then_some(Text::One(s)))
        }
        Some(Value::Object(map)) => {
            let mut out = BTreeMap::new();
            for (lang, value) in map {
                let lang = lang.to_lowercase();
                let Some(s) = value.as_str() else { continue };
                if !valid_lang(&lang) || out.len() >= 40 {
                    continue;
                }
                let s = clean(s)?;
                if !s.is_empty() {
                    out.insert(lang, s);
                }
            }
            Ok((!out.is_empty()).then_some(Text::Many(out)))
        }
        Some(_) => Err(ext("format", field)),
    }
}

/// Kurzer, einzeiliger Text (Autor, Version) ohne Steuerzeichen.
pub fn read_line(v: Option<&Value>, max: usize) -> Option<String> {
    let s: String = v?.as_str()?.chars().filter(|c| !c.is_control()).collect();
    let s = s.trim();
    (!s.is_empty()).then(|| s.chars().take(max).collect())
}

/// Schreibt eine Datei atomar (erst temporär, dann umbenennen).
pub fn write_atomic(dir: &Path, name: &str, bytes: &[u8]) -> Result<()> {
    fs::create_dir_all(dir)?;
    let target = dir.join(name);
    let tmp = dir.join(format!(".{name}.tmp"));
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, &target)?;
    Ok(())
}

/// Entfernt einen UTF-8-BOM, den manche Editoren unter Windows schreiben.
pub fn strip_bom(bytes: &[u8]) -> &[u8] {
    bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)
}

/// Liest JSON, auch wenn es (z. B. aus einer KI-Antwort kopiert) in ```json … ```
/// steht oder Text davor und danach hat.
pub fn lenient_json(bytes: &[u8]) -> Result<Value> {
    let text = String::from_utf8_lossy(strip_bom(bytes)).into_owned();
    if let Ok(v) = serde_json::from_str::<Value>(text.trim()) {
        return Ok(v);
    }
    let start = text.find('{');
    let end = text.rfind('}');
    match (start, end) {
        (Some(s), Some(e)) if e > s => serde_json::from_str(&text[s..=e])
            .map_err(|err| ext("json", format!("kein gültiges JSON: {err}"))),
        _ => Err(ext("json", "kein JSON gefunden")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_versions_and_languages() {
        assert!(valid_id("finora-rot"));
        assert!(valid_id("a1"));
        assert!(!valid_id("A1"));
        assert!(!valid_id("-x"));
        assert!(!valid_id("x"));
        assert!(!valid_id("../x"));
        assert!(valid_version("1.0.0"));
        assert!(!valid_version("1.0"));
        assert!(!valid_version("1.0.0-beta"));
        assert_eq!(compare_versions("1.2.0", "1.10.0"), Ordering::Less);
        assert_eq!(compare_versions("2.0.0", "1.99.99"), Ordering::Greater);
        assert!(valid_lang("de"));
        assert!(valid_lang("pt-br"));
        assert!(!valid_lang("DE"));
        assert!(!valid_lang("d"));
        assert!(!valid_lang("de-"));
    }

    #[test]
    fn texts_in_several_languages() {
        let v: Value = serde_json::json!({"de": "Ozean", "en": "Ocean", "XX!": "?"});
        let t = read_text(Some(&v), 60, "name").unwrap().unwrap();
        assert_eq!(t.get("de"), "Ozean");
        assert_eq!(t.get("fr"), "Ocean");
        let long = Value::String("x".repeat(61));
        assert!(read_text(Some(&long), 60, "name").is_err());
        assert_eq!(
            read_text(Some(&Value::String("  ".into())), 60, "name").unwrap(),
            None
        );
    }

    #[test]
    fn json_from_ai_answers() {
        let v = lenient_json(b"Hier ist dein Theme:\n```json\n{\"id\": \"x\"}\n```\nViel Spass!")
            .unwrap();
        assert_eq!(v["id"], "x");
        assert!(lenient_json(b"nichts").is_err());
        assert_eq!(lenient_json(b"\xEF\xBB\xBF{\"a\":1}").unwrap()["a"], 1);
    }
}
