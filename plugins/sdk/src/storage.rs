//! Eigene Daten des Plugins. Sie liegen verschlüsselt in der Datenbank von Finora;
//! andere Plugins sehen sie nicht. Werte sind beliebiges JSON (je Schlüssel bis 1 MB,
//! zusammen bis 16 MB).

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::host::{Error, call};

/// Liest einen Wert; `None`, wenn es ihn nicht gibt oder er nicht passt.
pub fn get<T: DeserializeOwned>(key: &str) -> Option<T> {
    let v = call("storage.get", json!({ "key": key })).ok()?;
    if v.is_null() {
        return None;
    }
    serde_json::from_value(v).ok()
}

pub fn set<T: Serialize>(key: &str, value: &T) -> Result<(), Error> {
    let value = serde_json::to_value(value).map_err(|e| Error {
        code: "invalid".into(),
        message: e.to_string(),
    })?;
    call("storage.set", json!({ "key": key, "value": value })).map(|_| ())
}

pub fn delete(key: &str) -> Result<bool, Error> {
    call("storage.delete", json!({ "key": key })).map(|v| v.as_bool().unwrap_or(false))
}

/// Schlüssel mit diesem Anfang, sortiert.
pub fn keys(prefix: &str) -> Vec<String> {
    call("storage.list", json!({ "prefix": prefix }))
        .ok()
        .and_then(|v| serde_json::from_value(v).ok())
        .unwrap_or_default()
}

/// Alle Werte mit diesem Schlüssel-Anfang, die zum Typ passen (nach Schlüssel sortiert).
pub fn entries<T: DeserializeOwned>(prefix: &str) -> Vec<(String, T)> {
    let Ok(Value::Array(list)) = call("storage.entries", json!({ "prefix": prefix })) else {
        return Vec::new();
    };
    list.into_iter()
        .filter_map(|e| {
            let key = e["key"].as_str()?.to_string();
            let value = serde_json::from_value(e["value"].clone()).ok()?;
            Some((key, value))
        })
        .collect()
}

/// Fortlaufende Nummer (z. B. für IDs neuer Einträge); Plugins haben keinen Zufall.
pub fn next_id(counter: &str) -> u64 {
    let n = get::<u64>(counter).unwrap_or(0) + 1;
    let _ = set(counter, &n);
    n
}
