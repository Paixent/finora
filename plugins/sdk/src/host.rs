//! Aufrufe an Finora. In der Sandbox gehen sie über `finora.host_call`; in Tests
//! (nicht WebAssembly) beantwortet sie eine Attrappe ([`mock`]).

use serde_json::{Value, json};

/// Fehler, den Finora meldet (z. B. Code `permission`, wenn ein Recht fehlt).
#[derive(Debug, Clone, PartialEq)]
pub struct Error {
    pub code: String,
    pub message: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl From<Error> for String {
    fn from(e: Error) -> Self {
        e.to_string()
    }
}

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "finora")]
unsafe extern "C" {
    fn host_call(ptr: *const u8, len: usize) -> i32;
    fn host_result(ptr: *mut u8);
}

#[cfg(target_arch = "wasm32")]
fn raw(request: &[u8]) -> Vec<u8> {
    let len = unsafe { host_call(request.as_ptr(), request.len()) };
    if len < 0 {
        return br#"{"error":{"code":"abi","message":"host_call fehlgeschlagen"}}"#.to_vec();
    }
    let mut buf = vec![0u8; len as usize];
    unsafe { host_result(buf.as_mut_ptr()) };
    buf
}

#[cfg(not(target_arch = "wasm32"))]
fn raw(request: &[u8]) -> Vec<u8> {
    mock::handle(request)
}

/// Ruft eine Methode von Finora auf, z. B. `reports.get`.
///
/// | Methode | Recht | Parameter |
/// |---|---|---|
/// | `storage.get/set/delete/list/entries` | – | `key`, `value`, `prefix` |
/// | `accounts.list` | `accounts` | – |
/// | `categories.list` | `categories` | – |
/// | `transactions.query` | `transactions` | `from`, `to`, `accountId`, `categoryId`, `search`, `limit`, `offset` |
/// | `reports.get` | `reports` | `kind` (`month`/`year`), `key` (`2026-11`/`2026`) |
/// | `budgets.list` | `budgets` | `month` |
/// | `log` | – | `message` |
pub fn call(method: &str, params: Value) -> Result<Value, Error> {
    let request = json!({ "method": method, "params": params }).to_string();
    let reply: Value = serde_json::from_slice(&raw(request.as_bytes())).map_err(|e| Error {
        code: "abi".into(),
        message: e.to_string(),
    })?;
    if let Some(ok) = reply.get("ok") {
        return Ok(ok.clone());
    }
    Err(Error {
        code: reply["error"]["code"].as_str().unwrap_or("unknown").into(),
        message: reply["error"]["message"].as_str().unwrap_or("").into(),
    })
}

/// Schreibt einen Eintrag ins Logbuch von Finora (höchstens einige je Aufruf).
pub fn log(message: &str) {
    let _ = call("log", json!({ "message": message }));
}

/// Attrappe von Finora für Tests auf dem eigenen Rechner: Speicher im Arbeitsspeicher
/// und feste Antworten für andere Methoden.
#[cfg(not(target_arch = "wasm32"))]
pub mod mock {
    use std::cell::RefCell;
    use std::collections::{BTreeMap, HashMap};

    use serde_json::{Value, json};

    #[derive(Default)]
    struct Mock {
        storage: BTreeMap<String, Value>,
        responses: HashMap<String, Value>,
        logs: Vec<String>,
    }

    thread_local! {
        static MOCK: RefCell<Mock> = RefCell::new(Mock::default());
    }

    /// Leert Speicher, Antworten und Logbuch.
    pub fn reset() {
        MOCK.with(|m| *m.borrow_mut() = Mock::default());
    }

    /// Feste Antwort für eine Methode (z. B. `reports.get`). Für Methoden mit
    /// Parametern kann der Schlüssel `methode|wert` sein, z. B. `reports.get|2026-11`.
    pub fn respond(method: &str, value: Value) {
        MOCK.with(|m| m.borrow_mut().responses.insert(method.into(), value));
    }

    pub fn logs() -> Vec<String> {
        MOCK.with(|m| m.borrow().logs.clone())
    }

    pub fn storage() -> BTreeMap<String, Value> {
        MOCK.with(|m| m.borrow().storage.clone())
    }

    pub(crate) fn handle(request: &[u8]) -> Vec<u8> {
        let req: Value = serde_json::from_slice(request).unwrap_or(Value::Null);
        let method = req["method"].as_str().unwrap_or("");
        let p = &req["params"];
        let key = p["key"].as_str().unwrap_or("").to_string();
        let prefix = p["prefix"].as_str().unwrap_or("").to_string();
        let reply = MOCK.with(|m| {
            let mut m = m.borrow_mut();
            match method {
                "storage.get" => json!({ "ok": m.storage.get(&key).cloned().unwrap_or(Value::Null) }),
                "storage.set" => {
                    m.storage.insert(key, p["value"].clone());
                    json!({ "ok": null })
                }
                "storage.delete" => json!({ "ok": m.storage.remove(&key).is_some() }),
                "storage.list" => json!({ "ok": m.storage.keys().filter(|k| k.starts_with(&prefix)).collect::<Vec<_>>() }),
                "storage.entries" => json!({ "ok": m.storage.iter()
                    .filter(|(k, _)| k.starts_with(&prefix))
                    .map(|(k, v)| json!({ "key": k, "value": v }))
                    .collect::<Vec<_>>() }),
                "log" => {
                    m.logs.push(p["message"].as_str().unwrap_or("").into());
                    json!({ "ok": null })
                }
                _ => {
                    let specific = p
                        .as_object()
                        .and_then(|o| o.values().find_map(Value::as_str))
                        .map(|v| format!("{method}|{v}"));
                    let found = specific
                        .and_then(|k| m.responses.get(&k).cloned())
                        .or_else(|| m.responses.get(method).cloned());
                    match found {
                        Some(v) => json!({ "ok": v }),
                        None => json!({ "error": { "code": "unknown", "message": method } }),
                    }
                }
            }
        });
        serde_json::to_vec(&reply).unwrap_or_default()
    }
}
