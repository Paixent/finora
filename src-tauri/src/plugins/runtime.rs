//! Führt ein Plugin in einer WebAssembly-Sandbox aus (Interpreter `wasmi`).
//!
//! Ein Plugin bekommt keinen Zugriff auf Dateien, Netz, Uhr oder Zufall. Es kann
//! nur zwei Funktionen von Finora aufrufen (`finora.host_call` und
//! `finora.host_result`) und darüber genau die Daten abfragen, die der Nutzer
//! freigegeben hat (siehe [`super::host`]). Rechenzeit (Fuel), Speicher und die
//! Größe aller Nachrichten sind begrenzt. Für jeden Aufruf entsteht eine frische
//! Instanz; ein Plugin behält nichts im Speicher.
//!
//! Schnittstelle (Version 1):
//!
//! - Das Plugin exportiert `memory`, `finora_alloc(len: i32) -> i32` und
//!   `finora_handle(ptr: i32, len: i32) -> i64`. Finora schreibt die Anfrage als JSON
//!   in den Speicher des Plugins; die Antwort ist JSON an `(ptr << 32) | len`.
//! - `finora.host_call(ptr: i32, len: i32) -> i32` nimmt `{"method", "params"}` als
//!   JSON und gibt die Länge der Antwort zurück (negativ bei Fehlern der Schnittstelle).
//! - `finora.host_result(ptr: i32)` kopiert diese Antwort an `ptr`.

use serde_json::{Value, json};
use wasmi::{
    Caller, CompilationMode, Config, Engine, Extern, Linker, Memory, Module, Store, StoreLimits,
    StoreLimitsBuilder,
};

use crate::error::Result;
use crate::extensions::ext;

/// Grenzen für einen Aufruf.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Rechenschritte (etwa eine WebAssembly-Anweisung je Einheit)
    pub fuel: u64,
    /// Arbeitsspeicher des Plugins in Bytes
    pub memory: usize,
    /// Größte Anfrage oder Antwort in Bytes (in beide Richtungen)
    pub message: usize,
    /// Aufrufe von Finora-Funktionen je Aufruf des Plugins
    pub host_calls: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            fuel: 2_000_000_000,
            memory: 64 * 1024 * 1024,
            message: 4 * 1024 * 1024,
            host_calls: 2_000,
        }
    }
}

/// Was ein Plugin von Finora abfragen kann. Die Umsetzung prüft die Rechte.
pub trait Host {
    /// Antwortet mit dem Ergebnis oder einer Fehlermeldung für das Plugin.
    fn call(&mut self, method: &str, params: Value) -> std::result::Result<Value, HostError>;
}

#[derive(Debug, Clone, PartialEq)]
pub struct HostError {
    /// z. B. `permission`, `invalid`, `not_found`, `limit`
    pub code: &'static str,
    pub message: String,
}

impl HostError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

struct State {
    limits: StoreLimits,
    host: Box<dyn Host>,
    max_message: usize,
    calls_left: u32,
    /// Antwort des letzten `host_call`, bis das Plugin sie mit `host_result` abholt
    result: Vec<u8>,
}

fn memory(caller: &Caller<'_, State>) -> Option<Memory> {
    match caller.get_export("memory") {
        Some(Extern::Memory(m)) => Some(m),
        _ => None,
    }
}

/// `finora.host_call`: liest die Anfrage, ruft den Host und merkt sich die Antwort.
fn host_call(mut caller: Caller<'_, State>, ptr: i32, len: i32) -> i32 {
    let Some(mem) = memory(&caller) else {
        return -1;
    };
    let (ptr, len) = (ptr as u32 as usize, len as u32 as usize);
    if len > caller.data().max_message {
        return -2;
    }
    let mut buf = vec![0u8; len];
    if mem.read(&caller, ptr, &mut buf).is_err() {
        return -1;
    }
    let reply = if caller.data().calls_left == 0 {
        json!({"error": {"code": "limit", "message": "zu viele Aufrufe"}})
    } else {
        caller.data_mut().calls_left -= 1;
        match serde_json::from_slice::<Value>(&buf) {
            Ok(req) => {
                let method = req["method"].as_str().unwrap_or("").to_string();
                let params = req.get("params").cloned().unwrap_or(Value::Null);
                match caller.data_mut().host.call(&method, params) {
                    Ok(v) => json!({ "ok": v }),
                    Err(e) => json!({"error": {"code": e.code, "message": e.message}}),
                }
            }
            Err(e) => json!({"error": {"code": "invalid", "message": e.to_string()}}),
        }
    };
    let bytes = serde_json::to_vec(&reply).unwrap_or_default();
    if bytes.len() > caller.data().max_message {
        let small = json!({"error": {"code": "limit", "message": "Antwort zu groß"}});
        caller.data_mut().result = small.to_string().into_bytes();
    } else {
        caller.data_mut().result = bytes;
    }
    caller.data().result.len() as i32
}

/// `finora.host_result`: kopiert die letzte Antwort in den Speicher des Plugins.
fn host_result(mut caller: Caller<'_, State>, ptr: i32) {
    let Some(mem) = memory(&caller) else { return };
    let data = std::mem::take(&mut caller.data_mut().result);
    let _ = mem.write(&mut caller, ptr as u32 as usize, &data);
}

fn engine() -> Engine {
    let mut config = Config::default();
    config.consume_fuel(true);
    // Nur übersetzen, was das Plugin wirklich ausführt: schneller Start.
    config.compilation_mode(CompilationMode::Lazy);
    Engine::new(&config)
}

/// Übersetzt Fehler aus der Sandbox in eine verständliche Meldung.
fn trap(e: impl std::fmt::Display) -> crate::error::FinoraError {
    let msg = e.to_string();
    let lower = msg.to_lowercase();
    if lower.contains("fuel") {
        ext("plugin_timeout", msg)
    } else if lower.contains("memory") || lower.contains("limit") {
        ext("plugin_memory", msg)
    } else {
        ext("plugin_failed", msg)
    }
}

/// Prüft, ob eine `.wasm`-Datei als Plugin taugt (gültig, nur erlaubte Importe,
/// nötige Exporte), ohne sie auszuführen.
pub fn validate(wasm: &[u8]) -> Result<()> {
    let engine = engine();
    let module = Module::new(&engine, wasm).map_err(|e| ext("plugin_format", e.to_string()))?;
    for import in module.imports() {
        let ok =
            import.module() == "finora" && matches!(import.name(), "host_call" | "host_result");
        if !ok {
            return Err(ext(
                "plugin_import",
                format!("{}.{} ist nicht erlaubt", import.module(), import.name()),
            ));
        }
    }
    for name in ["memory", "finora_alloc", "finora_handle"] {
        if module.get_export(name).is_none() {
            return Err(ext("plugin_abi", format!("Export {name} fehlt")));
        }
    }
    Ok(())
}

/// Ruft `finora_handle` mit `request` auf und gibt die Antwort zurück.
pub fn call(wasm: &[u8], request: &Value, host: Box<dyn Host>, limits: Limits) -> Result<Value> {
    validate(wasm)?;
    let engine = engine();
    let module = Module::new(&engine, wasm).map_err(|e| ext("plugin_format", e.to_string()))?;
    let state = State {
        limits: StoreLimitsBuilder::new()
            .memory_size(limits.memory)
            .instances(1)
            .memories(1)
            .tables(1)
            .table_elements(100_000)
            .trap_on_grow_failure(true)
            .build(),
        host,
        max_message: limits.message,
        calls_left: limits.host_calls,
        result: Vec::new(),
    };
    let mut store = Store::new(&engine, state);
    store.limiter(|s| &mut s.limits);
    store.set_fuel(limits.fuel).map_err(trap)?;

    let mut linker = Linker::<State>::new(&engine);
    linker
        .func_wrap("finora", "host_call", host_call)
        .and_then(|l| l.func_wrap("finora", "host_result", host_result))
        .map_err(|e| ext("plugin_failed", e.to_string()))?;
    let instance = linker
        .instantiate_and_start(&mut store, &module)
        .map_err(trap)?;

    let mem = instance
        .get_memory(&store, "memory")
        .ok_or_else(|| ext("plugin_abi", "memory fehlt"))?;
    let alloc = instance
        .get_typed_func::<i32, i32>(&store, "finora_alloc")
        .map_err(|e| ext("plugin_abi", e.to_string()))?;
    let handle = instance
        .get_typed_func::<(i32, i32), i64>(&store, "finora_handle")
        .map_err(|e| ext("plugin_abi", e.to_string()))?;

    let input = serde_json::to_vec(request)?;
    if input.len() > limits.message {
        return Err(ext("plugin_memory", "Anfrage zu groß"));
    }
    let ptr = alloc.call(&mut store, input.len() as i32).map_err(trap)?;
    mem.write(&mut store, ptr as u32 as usize, &input)
        .map_err(trap)?;
    let packed = handle
        .call(&mut store, (ptr, input.len() as i32))
        .map_err(trap)? as u64;
    let (out_ptr, out_len) = ((packed >> 32) as usize, (packed & 0xffff_ffff) as usize);
    if out_len > limits.message {
        return Err(ext("plugin_memory", "Antwort zu groß"));
    }
    let mut out = vec![0u8; out_len];
    mem.read(&store, out_ptr, &mut out).map_err(trap)?;
    let reply: Value = serde_json::from_slice(&out)
        .map_err(|e| ext("plugin_response", format!("keine gültige Antwort: {e}")))?;
    if let Some(msg) = reply.get("error").and_then(Value::as_str) {
        return Err(ext(
            "plugin_failed",
            msg.chars().take(500).collect::<String>(),
        ));
    }
    if !reply.is_object() {
        return Err(ext("plugin_response", "Antwort ist kein Objekt"));
    }
    Ok(reply)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Host für Tests: antwortet auf `echo` und zählt Aufrufe.
    pub struct Echo;

    impl Host for Echo {
        fn call(&mut self, method: &str, params: Value) -> std::result::Result<Value, HostError> {
            match method {
                "echo" => Ok(params),
                _ => Err(HostError::new("unknown", method.to_string())),
            }
        }
    }

    /// Minimales Plugin in WebAssembly-Text: gibt die Anfrage unverändert zurück
    /// bzw. ruft vorher `host_call` mit festem Text auf.
    pub const ECHO: &str = r#"
      (module
        (import "finora" "host_call" (func $call (param i32 i32) (result i32)))
        (import "finora" "host_result" (func $result (param i32)))
        (memory (export "memory") 2)
        (global $next (mut i32) (i32.const 1024))
        (data (i32.const 16) "{\"method\":\"echo\",\"params\":{\"x\":1}}")
        (func (export "finora_alloc") (param $n i32) (result i32)
          (local $p i32)
          (local.set $p (global.get $next))
          (global.set $next (i32.add (global.get $next) (local.get $n)))
          (local.get $p))
        (func (export "finora_handle") (param $p i32) (param $n i32) (result i64)
          (local $len i32)
          ;; Host einmal aufrufen und Antwort an 60000 ablegen (wird nicht benutzt)
          (local.set $len (call $call (i32.const 16) (i32.const 34)))
          (call $result (i32.const 60000))
          ;; Anfrage zurückgeben
          (i64.or
            (i64.shl (i64.extend_i32_u (local.get $p)) (i64.const 32))
            (i64.extend_i32_u (local.get $n)))))
    "#;

    fn wasm(text: &str) -> Vec<u8> {
        wat::parse_str(text).unwrap()
    }

    #[test]
    fn runs_and_answers() {
        let req = json!({"kind": "render", "target": "page:main"});
        let reply = call(&wasm(ECHO), &req, Box::new(Echo), Limits::default()).unwrap();
        assert_eq!(reply, req);
    }

    #[test]
    fn endless_loop_runs_out_of_fuel() {
        let looping = ECHO.replace(
            "(local.set $len (call $call (i32.const 16) (i32.const 34)))",
            "(loop $l (br $l))",
        );
        let limits = Limits {
            fuel: 1_000_000,
            ..Limits::default()
        };
        let err = call(&wasm(&looping), &json!({}), Box::new(Echo), limits).unwrap_err();
        assert_eq!(err.code(), "extension");
        assert!(matches!(
            err,
            crate::error::FinoraError::Extension("plugin_timeout", _)
        ));
    }

    #[test]
    fn memory_is_limited() {
        let greedy = ECHO.replace(
            "(local.set $len (call $call (i32.const 16) (i32.const 34)))",
            "(drop (memory.grow (i32.const 2000)))",
        );
        let err = call(
            &wasm(&greedy),
            &json!({}),
            Box::new(Echo),
            Limits::default(),
        )
        .unwrap_err();
        assert!(matches!(
            err,
            crate::error::FinoraError::Extension("plugin_memory", _)
        ));
    }

    #[test]
    fn foreign_imports_are_refused() {
        let wasi = ECHO.replace(
            r#"(import "finora" "host_result" (func $result (param i32)))"#,
            r#"(import "wasi_snapshot_preview1" "fd_write" (func $result (param i32)))"#,
        );
        let err = validate(&wasm(&wasi)).unwrap_err();
        assert!(matches!(
            err,
            crate::error::FinoraError::Extension("plugin_import", _)
        ));
        let no_handle = ECHO.replace("(export \"finora_handle\")", "");
        assert!(validate(&wasm(&no_handle)).is_err());
        assert!(validate(b"\0asm kaputt").is_err());
    }

    #[test]
    fn host_call_limit() {
        // Ein Plugin, das den Host in einer Schleife aufruft, wird gebremst, aber nicht abgebrochen.
        let many = ECHO.replace(
            "(local.set $len (call $call (i32.const 16) (i32.const 34)))",
            "(local.set $len (i32.const 0))
             (block $done (loop $l
               (drop (call $call (i32.const 16) (i32.const 34)))
               (local.set $len (i32.add (local.get $len) (i32.const 1)))
               (br_if $l (i32.lt_u (local.get $len) (i32.const 50)))))",
        );
        let limits = Limits {
            host_calls: 10,
            ..Limits::default()
        };
        assert!(call(&wasm(&many), &json!({"a": 1}), Box::new(Echo), limits).is_ok());
    }
}
