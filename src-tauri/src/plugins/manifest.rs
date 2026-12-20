//! Beschreibung eines Plugins. Sie steckt als eigener Abschnitt (`finora:manifest`)
//! in der `.wasm`-Datei, so dass ein Plugin genau eine Datei ist.
//!
//! ```json
//! { "type": "finora-plugin", "format": 1, "id": "verleihen", "name": {"de": "…"},
//!   "version": "1.0.0", "api": 1, "permissions": ["storage"],
//!   "pages": [{"id": "main", "title": {"de": "…"}, "icon": "swap"}],
//!   "widgets": [{"id": "summary", "title": {"de": "…"}}] }
//! ```

use serde::Serialize;
use serde_json::Value;

use crate::error::Result;
use crate::extensions::{
    Text, compare_versions, ext, lenient_json, read_line, read_text, valid_id, valid_version,
};

/// Name des Abschnitts in der `.wasm`-Datei.
pub const SECTION: &str = "finora:manifest";

/// Version der Schnittstelle zwischen Finora und Plugins.
pub const API_VERSION: u64 = 1;

/// Rechte, die ein Plugin anfragen kann. `storage` (eigene Daten) hat jedes Plugin.
pub const PERMISSIONS: [&str; 6] = [
    "storage",
    "accounts",
    "categories",
    "transactions",
    "reports",
    "budgets",
];

/// Symbole aus der App, die ein Plugin für seine Seiten nutzen kann.
pub const ICONS: [&str; 17] = [
    "puzzle", "swap", "wallet", "calendar", "gauge", "trend", "target", "layers", "chart", "list",
    "tag", "bell", "check", "file", "bank", "wand", "users",
];

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub id: String,
    pub title: Text,
    pub icon: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    pub id: String,
    pub name: Text,
    pub description: Option<Text>,
    pub author: Option<String>,
    pub version: String,
    pub api: u64,
    pub min_app_version: Option<String>,
    pub permissions: Vec<String>,
    pub pages: Vec<View>,
    pub widgets: Vec<View>,
    pub homepage: Option<String>,
}

/// Liest eine Zahl im LEB128-Format (wie in WebAssembly üblich).
fn leb128(bytes: &[u8], pos: &mut usize) -> Option<u32> {
    let mut result: u32 = 0;
    for shift in (0..35).step_by(7) {
        let b = *bytes.get(*pos)?;
        *pos += 1;
        result |= u32::from(b & 0x7f).checked_shl(shift)?;
        if b & 0x80 == 0 {
            return Some(result);
        }
    }
    None
}

/// Inhalt eines eigenen Abschnitts („custom section“) einer `.wasm`-Datei.
pub fn custom_section<'a>(wasm: &'a [u8], name: &str) -> Option<&'a [u8]> {
    if wasm.len() < 8 || &wasm[..4] != b"\0asm" {
        return None;
    }
    let mut pos = 8;
    while pos < wasm.len() {
        let id = wasm[pos];
        pos += 1;
        let size = leb128(wasm, &mut pos)? as usize;
        let end = pos.checked_add(size)?;
        if end > wasm.len() {
            return None;
        }
        if id == 0 {
            let mut p = pos;
            let len = leb128(wasm, &mut p)? as usize;
            let name_end = p.checked_add(len)?;
            if name_end <= end && &wasm[p..name_end] == name.as_bytes() {
                return Some(&wasm[name_end..end]);
            }
        }
        pos = end;
    }
    None
}

/// Nur sichere Links (https) zur Projektseite.
fn homepage(v: Option<&Value>) -> Option<String> {
    let s = read_line(v, 200)?;
    (s.starts_with("https://") && !s.contains(char::is_whitespace)).then_some(s)
}

fn views(v: Option<&Value>, default_icon: &str) -> Result<Vec<View>> {
    let Some(list) = v.and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut out: Vec<View> = Vec::new();
    for item in list.iter().take(8) {
        let id = item["id"].as_str().unwrap_or("").to_string();
        if !valid_id(&id) || out.iter().any(|v| v.id == id) {
            return Err(ext("plugin_manifest", format!("ungültige Ansicht {id:?}")));
        }
        let title = read_text(item.get("title"), 40, "title")?
            .ok_or_else(|| ext("plugin_manifest", "Ansicht ohne Titel"))?;
        let icon = item["icon"]
            .as_str()
            .filter(|i| ICONS.contains(i))
            .unwrap_or(default_icon)
            .to_string();
        out.push(View { id, title, icon });
    }
    Ok(out)
}

/// Liest und prüft die Beschreibung aus einer `.wasm`-Datei.
pub fn read(wasm: &[u8]) -> Result<Manifest> {
    if wasm.len() < 8 || &wasm[..4] != b"\0asm" {
        return Err(ext("plugin_format", "keine WebAssembly-Datei"));
    }
    let section = custom_section(wasm, SECTION)
        .ok_or_else(|| ext("plugin_manifest", "Abschnitt finora:manifest fehlt"))?;
    parse(section)
}

pub fn parse(json: &[u8]) -> Result<Manifest> {
    let v = lenient_json(json)?;
    if v["type"] != "finora-plugin" || v["format"] != 1 {
        return Err(ext(
            "plugin_manifest",
            "type muss \"finora-plugin\" und format 1 sein",
        ));
    }
    let id = v["id"].as_str().unwrap_or("").to_string();
    if !valid_id(&id) {
        return Err(ext("id", format!("ungültige Kennung {id:?}")));
    }
    let api = v["api"].as_u64().unwrap_or(0);
    if api != API_VERSION {
        return Err(ext(
            "plugin_api",
            format!("Schnittstelle {api}, Finora kann {API_VERSION}"),
        ));
    }
    let version = v["version"]
        .as_str()
        .filter(|s| valid_version(s))
        .ok_or_else(|| ext("plugin_manifest", "version fehlt (z. B. 1.0.0)"))?
        .to_string();
    let min_app_version = v["minAppVersion"]
        .as_str()
        .filter(|s| valid_version(s))
        .map(str::to_string);
    if let Some(min) = &min_app_version
        && compare_versions(env!("CARGO_PKG_VERSION"), min).is_lt()
    {
        return Err(ext(
            "plugin_app_version",
            format!("braucht Finora {min} oder neuer"),
        ));
    }
    let mut permissions = vec!["storage".to_string()];
    for p in v["permissions"].as_array().into_iter().flatten() {
        let p = p.as_str().unwrap_or("");
        if !PERMISSIONS.contains(&p) {
            return Err(ext("plugin_permission", format!("unbekanntes Recht {p:?}")));
        }
        if !permissions.iter().any(|x| x == p) {
            permissions.push(p.to_string());
        }
    }
    let pages = views(v.get("pages"), "puzzle")?;
    let widgets = views(v.get("widgets"), "puzzle")?;
    if pages.is_empty() && widgets.is_empty() {
        return Err(ext("plugin_manifest", "keine Seite und kein Baustein"));
    }
    Ok(Manifest {
        id,
        name: read_text(v.get("name"), 60, "name")?.ok_or_else(|| ext("name", "name fehlt"))?,
        description: read_text(v.get("description"), 400, "description")?,
        author: read_line(v.get("author"), 80),
        version,
        api,
        min_app_version,
        permissions,
        pages,
        widgets,
        homepage: homepage(v.get("homepage")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"{"type":"finora-plugin","format":1,"id":"test","name":"Test",
        "version":"1.0.0","api":1,"permissions":["reports","budgets"],
        "pages":[{"id":"main","title":"Start","icon":"chart"}],
        "widgets":[{"id":"card","title":"Karte","icon":"unbekannt"}],
        "homepage":"javascript:alert(1)"}"#;

    /// Baut eine minimale `.wasm`-Datei mit einem eigenen Abschnitt.
    pub fn wasm_with_section(name: &str, data: &[u8]) -> Vec<u8> {
        let mut payload = vec![name.len() as u8];
        payload.extend_from_slice(name.as_bytes());
        payload.extend_from_slice(data);
        let mut out = b"\0asm\x01\0\0\0".to_vec();
        out.push(0);
        let mut size = payload.len();
        loop {
            let byte = (size & 0x7f) as u8;
            size >>= 7;
            if size == 0 {
                out.push(byte);
                break;
            }
            out.push(byte | 0x80);
        }
        out.extend(payload);
        out
    }

    #[test]
    fn reads_manifest_from_custom_section() {
        let wasm = wasm_with_section(SECTION, JSON.as_bytes());
        let m = read(&wasm).unwrap();
        assert_eq!(m.id, "test");
        assert_eq!(m.permissions, vec!["storage", "reports", "budgets"]);
        assert_eq!(m.pages[0].icon, "chart");
        assert_eq!(m.widgets[0].icon, "puzzle");
        assert_eq!(m.homepage, None);
        assert!(read(&wasm_with_section("anders", JSON.as_bytes())).is_err());
        assert!(read(b"MZ\x90\0kein wasm").is_err());
    }

    #[test]
    fn rejects_unknown_permissions_and_api() {
        let bad = |s: String| parse(s.as_bytes()).is_err();
        assert!(bad(JSON.replace("\"budgets\"", "\"network\"")));
        assert!(bad(JSON.replace("\"api\":1", "\"api\":2")));
        assert!(bad(JSON.replace("\"id\":\"test\"", "\"id\":\"../x\"")));
        assert!(bad(
            JSON.replace("\"version\":\"1.0.0\"", "\"version\":\"eins\"")
        ));
        assert!(bad(
            JSON.replace("\"api\":1", "\"api\":1,\"minAppVersion\":\"99.0.0\"")
        ));
    }
}
