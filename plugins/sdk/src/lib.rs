//! # Finora Plugin SDK
//!
//! Bausteine für Plugins, die in Finora in einer WebAssembly-Sandbox laufen.
//! Ein Plugin ist eine `.wasm`-Datei mit eingebauter Beschreibung (`manifest.json`)
//! und einer Funktion, die Anfragen beantwortet:
//!
//! ```ignore
//! use finora_plugin_sdk::{Request, Response, ui};
//!
//! fn handle(req: Request) -> Result<Response, String> {
//!     Ok(Response::new(vec![ui::heading("Hallo Finora")]))
//! }
//!
//! finora_plugin_sdk::plugin!(include_bytes!("../manifest.json"), handle);
//! ```
//!
//! Finora fragt das Plugin bei jedem Anzeigen (`kind = "render"`) und bei jedem Klick
//! auf eine Schaltfläche (`kind = "action"`). Die Antwort beschreibt die Oberfläche
//! als JSON-Bausteine ([`ui`]); Finora zeichnet sie im Stil der App. Eigene Daten
//! speichert ein Plugin mit [`storage`]; Daten aus Finora (Berichte, Budgets …)
//! bekommt es über [`host::call`], wenn der Nutzer das Recht dazu freigegeben hat.
//!
//! Ausführliche Anleitung: `docs/PLUGINS.md` im Finora-Repository.

pub mod date;
pub mod host;
pub mod storage;
pub mod text;
pub mod ui;

pub use serde_json::{self, Map, Value, json};

use serde::{Deserialize, Serialize};

/// Umgebung eines Aufrufs.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Context {
    /// Sprache der Oberfläche, z. B. `de` oder `en`
    pub locale: String,
    /// Heutiges Datum `YYYY-MM-DD` (Plugins haben keine eigene Uhr)
    pub today: String,
    #[serde(default)]
    pub app_version: String,
}

/// Anfrage von Finora.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    /// `render` (anzeigen) oder `action` (Klick auf eine Schaltfläche, Formular)
    pub kind: String,
    /// `page:<id>` oder `widget:<id>` aus der Beschreibung
    pub target: String,
    /// Name der Aktion bei `kind = "action"`
    #[serde(default)]
    pub action: Option<String>,
    /// Wert, den die Schaltfläche mitgibt (`payload`)
    #[serde(default)]
    pub payload: Value,
    /// Eingaben eines Formulars: Beträge in Cent, Kästchen als `true`/`false`, sonst Text
    #[serde(default)]
    pub values: Map<String, Value>,
    /// Zustand der Ansicht, den das Plugin in der letzten Antwort zurückgegeben hat
    #[serde(default)]
    pub state: Value,
    pub context: Context,
}

impl Request {
    pub fn is_action(&self, name: &str) -> bool {
        self.kind == "action" && self.action.as_deref() == Some(name)
    }

    /// Text-Eingabe eines Formulars (getrimmt, leer = `None`).
    pub fn text(&self, name: &str) -> Option<String> {
        self.values
            .get(name)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    }

    /// Betrag in Cent aus einem Feld der Art `money`.
    pub fn cents(&self, name: &str) -> Option<i64> {
        self.values.get(name).and_then(Value::as_i64)
    }

    pub fn checked(&self, name: &str) -> bool {
        self.values
            .get(name)
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    /// `payload` als Text.
    pub fn payload_str(&self) -> Option<&str> {
        self.payload.as_str()
    }
}

/// Antwort an Finora.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Response {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub ui: Vec<Value>,
    /// Wird beim nächsten Aufruf als `state` mitgeschickt
    pub state: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub toast: Option<Value>,
    /// Zu einer anderen Seite des Plugins wechseln, z. B. `page:main`
    #[serde(skip_serializing_if = "Option::is_none")]
    pub navigate: Option<String>,
}

impl Response {
    pub fn new(ui: Vec<Value>) -> Self {
        Self {
            ui,
            ..Self::default()
        }
    }

    pub fn state(mut self, state: impl Serialize) -> Self {
        self.state = serde_json::to_value(state).unwrap_or(Value::Null);
        self
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Kurze Meldung unten im Fenster. `tone`: `ok`, `warn` oder `danger`.
    pub fn toast(mut self, text: impl Into<String>, tone: &str) -> Self {
        self.toast = Some(json!({ "text": text.into(), "tone": tone }));
        self
    }

    pub fn navigate(mut self, target: impl Into<String>) -> Self {
        self.navigate = Some(target.into());
        self
    }
}

/// Führt die Anfrage aus und gibt die Antwort als JSON zurück.
pub fn run(input: &[u8], handler: fn(Request) -> Result<Response, String>) -> Vec<u8> {
    let reply = match serde_json::from_slice::<Request>(input) {
        Ok(req) => match handler(req) {
            Ok(res) => {
                serde_json::to_value(res).unwrap_or_else(|e| json!({ "error": e.to_string() }))
            }
            Err(e) => json!({ "error": e }),
        },
        Err(e) => json!({ "error": format!("Anfrage nicht lesbar: {e}") }),
    };
    serde_json::to_vec(&reply).unwrap_or_default()
}

/// Speicher für Finora (`finora_alloc`). Jeder Aufruf hat eine frische Instanz,
/// daher muss nichts freigegeben werden.
#[doc(hidden)]
pub fn alloc(size: usize) -> *mut u8 {
    let mut buf: Vec<u8> = Vec::with_capacity(size);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// Einstieg für Finora (`finora_handle`).
///
/// # Safety
/// `ptr` und `len` beschreiben einen Bereich, den Finora vorher über `finora_alloc`
/// angelegt und beschrieben hat.
#[doc(hidden)]
pub unsafe fn handle(
    ptr: *mut u8,
    len: usize,
    handler: fn(Request) -> Result<Response, String>,
) -> u64 {
    let input = unsafe { std::slice::from_raw_parts(ptr, len) };
    let out = run(input, handler);
    let (out_ptr, out_len) = (out.as_ptr() as u64, out.len() as u64);
    std::mem::forget(out);
    (out_ptr << 32) | out_len
}

/// Baut die Beschreibung ein und exportiert die Funktionen für Finora.
///
/// ```ignore
/// finora_plugin_sdk::plugin!(include_bytes!("../manifest.json"), handle);
/// ```
#[macro_export]
macro_rules! plugin {
    ($manifest:expr, $handler:path) => {
        #[cfg_attr(target_arch = "wasm32", unsafe(link_section = "finora:manifest"))]
        #[used]
        static __FINORA_MANIFEST: [u8; $manifest.len()] = *$manifest;

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn finora_alloc(size: usize) -> *mut u8 {
            $crate::alloc(size)
        }

        #[cfg(target_arch = "wasm32")]
        #[unsafe(no_mangle)]
        pub extern "C" fn finora_handle(ptr: *mut u8, len: usize) -> u64 {
            unsafe { $crate::handle(ptr, len, $handler) }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello(req: Request) -> Result<Response, String> {
        if req.target == "page:boom" {
            return Err("kaputt".into());
        }
        Ok(Response::new(vec![ui::heading(req.context.locale)]).state(json!({"n": 1})))
    }

    #[test]
    fn runs_handler() {
        let input = br#"{"kind":"render","target":"page:main","context":{"locale":"de","today":"2026-12-20"}}"#;
        let out: Value = serde_json::from_slice(&run(input, hello)).unwrap();
        assert_eq!(out["ui"][0]["text"], "de");
        assert_eq!(out["state"]["n"], 1);
        let boom = br#"{"kind":"render","target":"page:boom","context":{"locale":"de","today":"2026-12-20"}}"#;
        let out: Value = serde_json::from_slice(&run(boom, hello)).unwrap();
        assert_eq!(out["error"], "kaputt");
        let out: Value = serde_json::from_slice(&run(b"{", hello)).unwrap();
        assert!(out["error"].as_str().unwrap().starts_with("Anfrage"));
    }
}
