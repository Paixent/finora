//! Themes als Dateien, nach dem Prinzip von Texture Packs: Mehrere Themes können
//! gleichzeitig aktiv sein; welches oben in der Liste steht, gewinnt. Ein Theme darf
//! nur einen Teil festlegen, z. B. nur die Farben im PDF. Dann gilt für alles andere
//! das nächste Theme darunter.
//!
//! Format (JSON, siehe docs/THEMES.md):
//!
//! ```json
//! { "type": "finora-theme", "format": 1, "id": "ozean", "name": {"de": "Ozean"},
//!   "version": "1.0.0", "light": {"accent": "#0b5cad"}, "dark": {…},
//!   "export": {…}, "pdf": {…}, "excel": {…} }
//! ```
//!
//! Die Oberfläche setzt den Stapel zusammen (`src/lib/themes.svelte.ts`); der Kern
//! prüft und speichert die Dateien.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::Serialize;
use serde_json::{Map, Value};

use super::{Text, ext, lenient_json, read_line, read_text, valid_id, valid_version, write_atomic};
use crate::error::Result;

/// Größte erlaubte Theme-Datei.
pub const MAX_SIZE: usize = 256 * 1024;

/// Mitgelieferte Themes. Die Dateien liegen bei der Oberfläche (`src/lib/themes/`).
const BUILTIN: [&str; 6] = [
    include_str!("../../../src/lib/themes/finora-rot.json"),
    include_str!("../../../src/lib/themes/schwarz-weiss.json"),
    include_str!("../../../src/lib/themes/ozean.json"),
    include_str!("../../../src/lib/themes/wald.json"),
    include_str!("../../../src/lib/themes/aubergine.json"),
    include_str!("../../../src/lib/themes/druckfreundlich.json"),
];

/// Bereiche eines Themes: App hell und dunkel, beide Exporte, nur PDF, nur Excel.
pub const AREAS: [&str; 5] = ["light", "dark", "export", "pdf", "excel"];

/// Variablen, die ein Theme in der App setzen darf (CSS-Variablen ohne `--`).
pub const APP_KEYS: [&str; 28] = [
    "accent",
    "accent-strong",
    "accent-ink",
    "accent-soft",
    "panel",
    "panel-deep",
    "panel-ink",
    "bg",
    "surface",
    "surface-2",
    "ink",
    "ink-2",
    "ink-3",
    "line",
    "line-strong",
    "ok",
    "warn",
    "warn-soft",
    "danger",
    "danger-soft",
    "focus",
    "chart-1",
    "chart-2",
    "chart-muted",
    "radius-s",
    "radius-m",
    "radius-l",
    "font",
];

/// Farben, die PDF und Excel übernehmen.
pub const EXPORT_KEYS: [&str; 11] = [
    "accent",
    "accent-ink",
    "ink",
    "ink-2",
    "ink-3",
    "line",
    "surface-2",
    "chart-1",
    "chart-2",
    "ok",
    "danger",
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub format: u32,
    pub id: String,
    pub name: Text,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    pub version: String,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub light: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub dark: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub export: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub pdf: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub excel: BTreeMap<String, String>,
}

impl Theme {
    fn area_mut(&mut self, area: &str) -> &mut BTreeMap<String, String> {
        match area {
            "light" => &mut self.light,
            "dark" => &mut self.dark,
            "export" => &mut self.export,
            "pdf" => &mut self.pdf,
            _ => &mut self.excel,
        }
    }

    /// Als hübsch formatiertes JSON zum Speichern und Teilen.
    pub fn to_json(&self) -> Result<Vec<u8>> {
        let mut out = serde_json::to_vec_pretty(self)?;
        out.push(b'\n');
        Ok(out)
    }
}

/// Ein Theme in der Liste: mitgeliefert oder vom Nutzer installiert.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(flatten)]
    pub theme: Theme,
    pub builtin: bool,
}

/// Ergebnis der Prüfung: das bereinigte Theme und was dabei wegfiel.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Checked {
    pub theme: Theme,
    /// Unbekannte oder ungültige Einträge, z. B. `light.akzent`
    pub dropped: Vec<String>,
}

/// `#abc` oder `#aabbcc` → `#aabbcc`.
fn color(v: &Value) -> Option<String> {
    crate::export::hex(v.as_str())
}

/// Ecken: Zahl oder `"8px"`, 0 bis 24 Pixel.
fn radius(v: &Value) -> Option<String> {
    let n = match v {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().trim_end_matches("px").trim().parse().ok()?,
        _ => return None,
    };
    (0.0..=24.0)
        .contains(&n)
        .then(|| format!("{}px", (n * 10.0).round() / 10.0))
}

/// Schriftnamen, durch Kommas getrennt; nur harmlose Zeichen, damit nichts anderes
/// in die Stilregeln gelangt.
fn font(v: &Value) -> Option<String> {
    let s = v.as_str()?.trim();
    let ok = !s.is_empty()
        && s.len() <= 160
        && s.chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | ',' | '-' | '\'' | '_'));
    ok.then(|| s.to_string())
}

fn value(key: &str, v: &Value) -> Option<String> {
    match key {
        "radius-s" | "radius-m" | "radius-l" => radius(v),
        "font" => font(v),
        _ => color(v),
    }
}

/// Prüft eine Theme-Datei und gibt sie bereinigt zurück.
pub fn check(bytes: &[u8]) -> Result<Checked> {
    if bytes.len() > MAX_SIZE {
        return Err(ext("too_large", format!("{} Bytes", bytes.len())));
    }
    let v = lenient_json(bytes)?;
    let obj = v
        .as_object()
        .ok_or_else(|| ext("theme_format", "kein JSON-Objekt"))?;
    check_object(obj)
}

fn check_object(obj: &Map<String, Value>) -> Result<Checked> {
    if obj.get("type").and_then(Value::as_str) != Some("finora-theme") {
        return Err(ext("theme_format", "type muss \"finora-theme\" sein"));
    }
    if obj.get("format").and_then(Value::as_u64) != Some(1) {
        return Err(ext("theme_version", "format muss 1 sein"));
    }
    let id = obj.get("id").and_then(Value::as_str).unwrap_or("").trim();
    if !valid_id(id) {
        return Err(ext("id", format!("ungültige Kennung {id:?}")));
    }
    let name = read_text(obj.get("name"), 60, "name")?.ok_or_else(|| ext("name", "name fehlt"))?;
    let version = obj
        .get("version")
        .and_then(Value::as_str)
        .filter(|v| valid_version(v))
        .unwrap_or("1.0.0")
        .to_string();
    let mut theme = Theme {
        kind: "finora-theme",
        format: 1,
        id: id.to_string(),
        name,
        description: read_text(obj.get("description"), 400, "description")?,
        author: read_line(obj.get("author"), 80),
        version,
        light: BTreeMap::new(),
        dark: BTreeMap::new(),
        export: BTreeMap::new(),
        pdf: BTreeMap::new(),
        excel: BTreeMap::new(),
    };
    let mut dropped = Vec::new();
    for area in AREAS {
        let Some(section) = obj.get(area) else {
            continue;
        };
        let Some(section) = section.as_object() else {
            dropped.push(area.to_string());
            continue;
        };
        let allowed: &[&str] = if area == "light" || area == "dark" {
            &APP_KEYS
        } else {
            &EXPORT_KEYS
        };
        for (key, raw) in section {
            // Auch `--accent` oder `Accent` annehmen, wie man es aus CSS kennt.
            let key = key.trim().trim_start_matches("--").to_lowercase();
            match (allowed.contains(&key.as_str()), value(&key, raw)) {
                (true, Some(val)) => {
                    theme.area_mut(area).insert(key, val);
                }
                _ => dropped.push(format!("{area}.{key}")),
            }
        }
    }
    if AREAS.iter().all(|a| theme.area_mut(a).is_empty()) {
        return Err(ext(
            "theme_empty",
            "das Theme legt keine einzige Farbe fest",
        ));
    }
    Ok(Checked { theme, dropped })
}

/// Die mitgelieferten Themes, in fester Reihenfolge.
pub fn builtin() -> Vec<Theme> {
    BUILTIN
        .iter()
        .map(|s| {
            check(s.as_bytes())
                .expect("mitgeliefertes Theme ist gültig")
                .theme
        })
        .collect()
}

pub fn is_builtin(id: &str) -> bool {
    builtin().iter().any(|t| t.id == id)
}

/// Alle Themes: erst die mitgelieferten, dann die installierten (nach Namen).
/// Kaputte Dateien im Ordner werden übersprungen.
pub fn list(dir: &Path) -> Vec<Entry> {
    let mut out: Vec<Entry> = builtin()
        .into_iter()
        .map(|theme| Entry {
            theme,
            builtin: true,
        })
        .collect();
    let mut user: Vec<Entry> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| fs::read(e.path()).ok())
        .filter_map(|bytes| check(&bytes).ok())
        .filter(|c| !is_builtin(&c.theme.id))
        .map(|c| Entry {
            theme: c.theme,
            builtin: false,
        })
        .collect();
    user.sort_by(|a, b| a.theme.name.get("de").cmp(b.theme.name.get("de")));
    user.dedup_by(|a, b| a.theme.id == b.theme.id);
    out.extend(user);
    out
}

/// Installiert ein Theme (ersetzt eine ältere Fassung mit derselben Kennung).
pub fn install(dir: &Path, bytes: &[u8]) -> Result<Checked> {
    let checked = check(bytes)?;
    if is_builtin(&checked.theme.id) {
        return Err(ext(
            "builtin",
            format!("{} ist ein mitgeliefertes Theme", checked.theme.id),
        ));
    }
    write_atomic(
        dir,
        &format!("{}.json", checked.theme.id),
        &checked.theme.to_json()?,
    )?;
    Ok(checked)
}

/// Version eines installierten Themes, falls vorhanden.
pub fn installed_version(dir: &Path, id: &str) -> Option<String> {
    list(dir)
        .into_iter()
        .find(|e| e.theme.id == id)
        .map(|e| e.theme.version)
}

pub fn remove(dir: &Path, id: &str) -> Result<()> {
    if !valid_id(id) {
        return Err(ext("id", id.to_string()));
    }
    if is_builtin(id) {
        return Err(ext("builtin", id.to_string()));
    }
    let path = dir.join(format!("{id}.json"));
    if !path.exists() {
        return Err(crate::error::FinoraError::NotFound);
    }
    fs::remove_file(path)?;
    Ok(())
}

/// Die Datei eines Themes (mitgeliefert oder installiert), zum Exportieren.
pub fn file(dir: &Path, id: &str) -> Result<Vec<u8>> {
    list(dir)
        .into_iter()
        .find(|e| e.theme.id == id)
        .ok_or(crate::error::FinoraError::NotFound)?
        .theme
        .to_json()
}

/// Beschreibung des Formats für die KI und den Kopier-Prompt.
pub fn format_help() -> String {
    format!(
        "Theme file format (JSON):\n\
         {{\"type\": \"finora-theme\", \"format\": 1, \"id\": \"<lowercase-id>\", \
         \"name\": {{\"de\": \"…\", \"en\": \"…\"}}, \"description\": {{\"de\": \"…\", \"en\": \"…\"}}, \
         \"author\": \"…\", \"version\": \"1.0.0\", \"light\": {{…}}, \"dark\": {{…}}, \
         \"export\": {{…}}, \"pdf\": {{…}}, \"excel\": {{…}}}}\n\
         All sections are optional, but at least one must set a value. Leave out what should come from the theme below.\n\
         \"light\" and \"dark\" are the app in light and dark mode. Allowed keys: {}.\n\
         \"export\" applies to PDF and Excel exports (always printed on white paper), \"pdf\" and \"excel\" only to one of them. Allowed keys: {}.\n\
         Colours are hex values like \"#0b5cad\". radius-* are pixels (0–24). font is a comma separated list of installed font names.\n\
         Meaning: accent = buttons, links, active navigation; accent-strong = accent on hover; accent-ink = text on accent; \
         accent-soft = light background of active items; panel/panel-deep/panel-ink = the coloured panel on the lock screen; \
         bg = window background; surface = cards; surface-2 = subtle fills; ink/ink-2/ink-3 = text from strong to faint; \
         line/line-strong = borders; ok/warn/danger (+ -soft backgrounds) = status; focus = keyboard focus ring; \
         chart-1/chart-2 = first and second chart series; chart-muted = comparison line.\n\
         Keep text contrast at least 4.5:1 (accent on surface, accent-ink on accent, ink on bg) and make chart-1 and chart-2 \
         distinguishable for colour-blind people.",
        APP_KEYS.join(", "),
        EXPORT_KEYS.join(", ")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_themes_are_valid_and_unique() {
        let all = builtin();
        assert_eq!(all.len(), BUILTIN.len());
        let mut ids: Vec<_> = all.iter().map(|t| t.id.clone()).collect();
        ids.dedup();
        assert_eq!(ids.len(), all.len());
        // Finora Rot ist vollständig und taugt als unterste Ebene.
        let rot = &all[0];
        assert_eq!(rot.id, "finora-rot");
        assert_eq!(rot.light.len(), APP_KEYS.len() - 4);
        assert_eq!(rot.dark.len(), APP_KEYS.len() - 4);
        // Druckfreundlich ändert nur Exporte.
        let druck = all.iter().find(|t| t.id == "druckfreundlich").unwrap();
        assert!(druck.light.is_empty() && druck.dark.is_empty());
        assert!(!druck.export.is_empty());
    }

    #[test]
    fn cleans_and_drops_unknown_values() {
        let c = check(
            br##"{"type":"finora-theme","format":1,"id":"test","name":"Test",
                "light":{"--Accent":"#ABC","bg":"red","radius-m":"12px","font":"Inter, sans-serif","x":"#000"},
                "pdf":{"chart-1":"#123456","panel":"#000000"},
                "dark":"kaputt"}"##,
        )
        .unwrap();
        assert_eq!(c.theme.light["accent"], "#aabbcc");
        assert_eq!(c.theme.light["radius-m"], "12px");
        assert_eq!(c.theme.light["font"], "Inter, sans-serif");
        assert_eq!(c.theme.pdf["chart-1"], "#123456");
        assert_eq!(c.theme.version, "1.0.0");
        let mut dropped = c.dropped.clone();
        dropped.sort();
        assert_eq!(dropped, vec!["dark", "light.bg", "light.x", "pdf.panel"]);
    }

    #[test]
    fn rejects_dangerous_or_broken_files() {
        let bad = |s: &str| check(s.as_bytes()).is_err();
        assert!(bad("[]"));
        assert!(bad(
            r##"{"type":"other","format":1,"id":"a1","name":"x","light":{"accent":"#000"}}"##
        ));
        assert!(bad(
            r##"{"type":"finora-theme","format":2,"id":"a1","name":"x","light":{"accent":"#000"}}"##
        ));
        assert!(bad(
            r##"{"type":"finora-theme","format":1,"id":"../x","name":"x","light":{"accent":"#000"}}"##
        ));
        assert!(bad(
            r##"{"type":"finora-theme","format":1,"id":"a1","name":"x","light":{"bg":"red"}}"##
        ));
        // CSS kann nicht eingeschleust werden: Schrift mit Klammern oder Semikolon fällt weg.
        let c = check(
            br##"{"type":"finora-theme","format":1,"id":"a1","name":"x",
                "light":{"accent":"#000","font":"x;} body{display:none"}}"##,
        )
        .unwrap();
        assert!(!c.theme.light.contains_key("font"));
        assert!(check(&vec![b' '; MAX_SIZE + 1]).is_err());
    }

    #[test]
    fn install_list_and_remove() {
        let dir = tempfile::tempdir().unwrap();
        let json = br##"{"type":"finora-theme","format":1,"id":"meer","name":{"de":"Meer"},
            "version":"1.2.0","light":{"accent":"#0b5cad"}}"##;
        install(dir.path(), json).unwrap();
        let all = list(dir.path());
        assert_eq!(all.len(), BUILTIN.len() + 1);
        assert!(!all.last().unwrap().builtin);
        assert_eq!(
            installed_version(dir.path(), "meer").as_deref(),
            Some("1.2.0")
        );
        // Eine kaputte Datei im Ordner stört die Liste nicht.
        fs::write(dir.path().join("kaputt.json"), "{").unwrap();
        assert_eq!(list(dir.path()).len(), BUILTIN.len() + 1);
        // Mitgelieferte lassen sich weder überschreiben noch löschen.
        let rot = br##"{"type":"finora-theme","format":1,"id":"finora-rot","name":"x","light":{"accent":"#000"}}"##;
        assert!(install(dir.path(), rot).is_err());
        assert!(remove(dir.path(), "finora-rot").is_err());
        remove(dir.path(), "meer").unwrap();
        assert_eq!(list(dir.path()).len(), BUILTIN.len());
        assert!(remove(dir.path(), "meer").is_err());
    }
}
