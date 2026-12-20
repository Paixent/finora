//! Plugin-System: Erweiterungen als WebAssembly-Dateien, die in einer Sandbox laufen.
//!
//! - Mitgelieferte Plugins (Verleihen, Monatsabschluss) stecken im Programm.
//! - Installierte Plugins liegen als `<id>.wasm` im Ordner `plugins/` des Datenordners.
//! - Ob ein Plugin an ist und welche Rechte der Nutzer freigegeben hat, steht in der
//!   verschlüsselten Datenbank (Tabelle `plugins`), zusammen mit der Prüfsumme der
//!   Datei. Ändert sich die Datei außerhalb von Finora, bleibt das Plugin aus, bis der
//!   Nutzer es wieder freigibt.
//! - Eigene Daten eines Plugins liegen in `plugin_data` (ebenfalls verschlüsselt).

pub mod host;
pub mod manifest;
pub mod runtime;

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::error::{FinoraError, Result};
use crate::extensions::{compare_versions, ext, valid_id, write_atomic};
use manifest::Manifest;

/// Größte erlaubte Plugin-Datei.
pub const MAX_SIZE: usize = 8 * 1024 * 1024;

/// Mitgelieferte Plugins, gebaut aus `plugins/` mit `npm run plugins:build`.
const BUILTIN: [(&str, &[u8]); 2] = [
    (
        "verleihen",
        include_bytes!("../../bundled-plugins/verleihen.wasm"),
    ),
    (
        "monatsabschluss",
        include_bytes!("../../bundled-plugins/monatsabschluss.wasm"),
    ),
];

pub fn sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn builtin_bytes(id: &str) -> Option<&'static [u8]> {
    BUILTIN.iter().find(|(i, _)| *i == id).map(|(_, b)| *b)
}

pub fn is_builtin(id: &str) -> bool {
    builtin_bytes(id).is_some()
}

/// Plugin in der Liste der Oberfläche.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plugin {
    #[serde(flatten)]
    pub manifest: Manifest,
    pub builtin: bool,
    pub enabled: bool,
    /// Freigegebene Rechte
    pub granted: Vec<String>,
    /// Die Datei hat sich seit der Freigabe geändert (nicht über Finora)
    pub changed: bool,
    /// War an, braucht aber eine neue Freigabe (geänderte Datei oder neue Rechte)
    pub needs_approval: bool,
    pub size: usize,
    /// Belegter Platz der eigenen Daten in Bytes
    pub data_size: i64,
}

struct Row {
    enabled: bool,
    granted: Vec<String>,
    sha256: Option<String>,
}

fn row(conn: &Connection, id: &str) -> Result<Option<Row>> {
    Ok(conn
        .query_row(
            "SELECT enabled, granted, sha256 FROM plugins WHERE id = ?1",
            [id],
            |r| {
                Ok(Row {
                    enabled: r.get::<_, i64>(0)? != 0,
                    granted: serde_json::from_str(&r.get::<_, String>(1)?).unwrap_or_default(),
                    sha256: r.get(2)?,
                })
            },
        )
        .optional()?)
}

fn upsert(
    conn: &Connection,
    id: &str,
    enabled: bool,
    granted: &[String],
    sha: &str,
    version: &str,
) -> Result<()> {
    let now = crate::ledger::now();
    conn.execute(
        "INSERT INTO plugins (id, enabled, granted, sha256, version, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)
         ON CONFLICT (id) DO UPDATE SET enabled = excluded.enabled, granted = excluded.granted,
             sha256 = excluded.sha256, version = excluded.version, updated_at = excluded.updated_at",
        params![
            id,
            enabled as i64,
            serde_json::to_string(granted)?,
            sha,
            version,
            now
        ],
    )?;
    Ok(())
}

/// Die Datei eines Plugins: mitgeliefert oder installiert.
pub fn wasm(dir: &Path, id: &str) -> Result<Vec<u8>> {
    if let Some(bytes) = builtin_bytes(id) {
        return Ok(bytes.to_vec());
    }
    if !valid_id(id) {
        return Err(ext("id", id.to_string()));
    }
    fs::read(dir.join(format!("{id}.wasm"))).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => FinoraError::NotFound,
        _ => e.into(),
    })
}

/// IDs der installierten Plugins (ohne mitgelieferte).
fn installed_ids(dir: &Path) -> Vec<String> {
    let mut ids: Vec<String> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if p.extension()? != "wasm" {
                return None;
            }
            let id = p.file_stem()?.to_str()?.to_string();
            (valid_id(&id) && !is_builtin(&id)).then_some(id)
        })
        .collect();
    ids.sort();
    ids
}

fn describe(conn: &Connection, id: &str, bytes: &[u8], builtin: bool) -> Result<Plugin> {
    let manifest = manifest::read(bytes)?;
    if manifest.id != id {
        return Err(ext(
            "plugin_manifest",
            format!("Datei {id}.wasm enthält Plugin {}", manifest.id),
        ));
    }
    let sha = sha256(bytes);
    let mut state = row(conn, id)?;
    // Mitgelieferte Plugins ändern sich mit jedem Update von Finora. Reichen die
    // freigegebenen Rechte weiter, bleibt das Plugin an.
    if builtin
        && let Some(r) = &state
        && r.sha256.as_deref() != Some(sha.as_str())
        && manifest.permissions.iter().all(|p| r.granted.contains(p))
    {
        upsert(conn, id, r.enabled, &r.granted, &sha, &manifest.version)?;
        state = row(conn, id)?;
    }
    let (enabled, granted, changed, needs_approval) = match state {
        Some(r) => {
            let same = r.sha256.as_deref() == Some(sha.as_str());
            let covered = manifest.permissions.iter().all(|p| r.granted.contains(p));
            let on = r.enabled && same && covered;
            (
                on,
                r.granted,
                !builtin && r.enabled && !same,
                r.enabled && !on,
            )
        }
        None => (false, Vec::new(), false, false),
    };
    Ok(Plugin {
        size: bytes.len(),
        data_size: host::usage(conn, id)?.0,
        manifest,
        builtin,
        enabled,
        granted,
        changed,
        needs_approval,
    })
}

/// Alle Plugins: mitgelieferte zuerst, dann installierte. Kaputte Dateien fehlen.
pub fn list(conn: &Connection, dir: &Path) -> Result<Vec<Plugin>> {
    let mut out = Vec::new();
    for (id, bytes) in BUILTIN {
        out.push(describe(conn, id, bytes, true)?);
    }
    for id in installed_ids(dir) {
        if let Ok(bytes) = wasm(dir, &id)
            && let Ok(p) = describe(conn, &id, &bytes, false)
        {
            out.push(p);
        }
    }
    Ok(out)
}

pub fn get(conn: &Connection, dir: &Path, id: &str) -> Result<Plugin> {
    let bytes = wasm(dir, id)?;
    describe(conn, id, &bytes, is_builtin(id))
}

/// Schaltet ein Plugin ein. `approved` sind die Rechte, die der Nutzer im
/// Dialog gesehen und bestätigt hat; sie müssen alle angefragten abdecken.
pub fn enable(conn: &Connection, dir: &Path, id: &str, approved: &[String]) -> Result<Plugin> {
    let bytes = wasm(dir, id)?;
    runtime::validate(&bytes)?;
    let m = manifest::read(&bytes)?;
    if !m.permissions.iter().all(|p| approved.contains(p)) {
        return Err(ext("plugin_permission", "nicht alle Rechte bestätigt"));
    }
    let granted: Vec<String> = m.permissions.clone();
    upsert(conn, id, true, &granted, &sha256(&bytes), &m.version)?;
    get(conn, dir, id)
}

pub fn disable(conn: &Connection, dir: &Path, id: &str) -> Result<Plugin> {
    let p = get(conn, dir, id)?;
    conn.execute(
        "UPDATE plugins SET enabled = 0, updated_at = ?2 WHERE id = ?1",
        params![id, crate::ledger::now()],
    )?;
    Ok(Plugin {
        enabled: false,
        ..p
    })
}

/// Ergebnis einer Installation.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub plugin: Plugin,
    /// Version vorher, falls es ein Update war
    pub previous: Option<String>,
}

/// Installiert oder aktualisiert ein Plugin aus einer Datei. War es an und braucht
/// die neue Fassung keine weiteren Rechte, bleibt es an; sonst ruht es mit dem
/// Hinweis „verlangt mehr Rechte“, bis der Nutzer sie bestätigt.
pub fn install(conn: &Connection, dir: &Path, bytes: &[u8]) -> Result<Installed> {
    if bytes.len() > MAX_SIZE {
        return Err(ext("too_large", format!("{} Bytes", bytes.len())));
    }
    let m = manifest::read(bytes)?;
    runtime::validate(bytes)?;
    if is_builtin(&m.id) {
        return Err(ext("builtin", m.id.clone()));
    }
    let previous = wasm(dir, &m.id)
        .ok()
        .and_then(|b| manifest::read(&b).ok())
        .map(|old| old.version);
    write_atomic(dir, &format!("{}.wasm", m.id), bytes)?;
    if let Some(r) = row(conn, &m.id)? {
        // Die alte Freigabe bleibt gespeichert; `describe` schaltet das Plugin ab,
        // solange sie die neuen Rechte nicht abdeckt.
        upsert(
            conn,
            &m.id,
            r.enabled,
            &r.granted,
            &sha256(bytes),
            &m.version,
        )?;
    }
    Ok(Installed {
        plugin: get(conn, dir, &m.id)?,
        previous,
    })
}

/// Entfernt ein installiertes Plugin; auf Wunsch auch seine Daten.
pub fn remove(conn: &Connection, dir: &Path, id: &str, delete_data: bool) -> Result<()> {
    if is_builtin(id) {
        return Err(ext("builtin", id.to_string()));
    }
    if !valid_id(id) {
        return Err(ext("id", id.to_string()));
    }
    let path = dir.join(format!("{id}.wasm"));
    if !path.exists() {
        return Err(FinoraError::NotFound);
    }
    fs::remove_file(path)?;
    conn.execute("DELETE FROM plugins WHERE id = ?1", [id])?;
    if delete_data {
        host::clear(conn, id)?;
    }
    Ok(())
}

/// Version eines Plugins (mitgeliefert oder installiert), für den Marketplace.
pub fn installed_version(dir: &Path, id: &str) -> Option<String> {
    let bytes = wasm(dir, id).ok()?;
    manifest::read(&bytes).ok().map(|m| m.version)
}

/// Name eines installierten Plugins (fürs Logbuch).
pub fn installed_name(dir: &Path, id: &str) -> Option<crate::extensions::Text> {
    let bytes = wasm(dir, id).ok()?;
    manifest::read(&bytes).ok().map(|m| m.name)
}

/// Prüft, ob ein Plugin aufgerufen werden darf, und gibt Datei und Rechte zurück.
pub fn ready(conn: &Connection, dir: &Path, id: &str) -> Result<(Vec<u8>, Plugin)> {
    let bytes = wasm(dir, id)?;
    let plugin = describe(conn, id, &bytes, is_builtin(id))?;
    if !plugin.enabled {
        let reason = if plugin.changed {
            "plugin_changed"
        } else if plugin.needs_approval {
            "plugin_approval"
        } else {
            "plugin_disabled"
        };
        return Err(ext(reason, id.to_string()));
    }
    Ok((bytes, plugin))
}

/// Neuere Version? (für Updates aus dem Marketplace)
pub fn is_newer(candidate: &str, installed: &str) -> bool {
    compare_versions(candidate, installed).is_gt()
}

/// Kategorienamen nur weitergeben, wenn das Plugin Kategorien sehen darf.
pub fn names_for(plugin: &Plugin, names: HashMap<String, String>) -> HashMap<String, String> {
    let allowed = ["categories", "reports", "budgets"]
        .iter()
        .any(|p| plugin.granted.iter().any(|g| g == p));
    if allowed { names } else { HashMap::new() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_conn;
    use serde_json::json;

    #[test]
    fn builtin_plugins_are_valid() {
        let (_dir, conn) = test_conn();
        let dir = tempfile::tempdir().unwrap();
        let list = list(&conn, dir.path()).unwrap();
        assert_eq!(list.len(), BUILTIN.len());
        for p in &list {
            assert!(p.builtin && !p.enabled);
            runtime::validate(&wasm(dir.path(), &p.manifest.id).unwrap()).unwrap();
        }
    }

    #[test]
    fn enable_needs_all_permissions_and_survives_updates() {
        let (_dir, conn) = test_conn();
        let dir = tempfile::tempdir().unwrap();
        let id = "monatsabschluss";
        let m = get(&conn, dir.path(), id).unwrap().manifest;
        assert!(enable(&conn, dir.path(), id, &["storage".into()]).is_err());
        let p = enable(&conn, dir.path(), id, &m.permissions).unwrap();
        assert!(p.enabled);
        assert!(ready(&conn, dir.path(), id).is_ok());
        // Ein Update von Finora ändert die Prüfsumme; mitgelieferte bleiben an.
        conn.execute("UPDATE plugins SET sha256 = 'alt' WHERE id = ?1", [id])
            .unwrap();
        assert!(get(&conn, dir.path(), id).unwrap().enabled);
        disable(&conn, dir.path(), id).unwrap();
        assert!(ready(&conn, dir.path(), id).is_err());
    }

    #[test]
    fn installed_plugin_changed_outside_needs_approval() {
        let (_dir, conn) = test_conn();
        let dir = tempfile::tempdir().unwrap();
        // Eine Kopie von „Verleihen“ unter anderem Namen als installiertes Plugin.
        let original = builtin_bytes("verleihen").unwrap();
        let section = manifest::custom_section(original, manifest::SECTION).unwrap();
        let mut json: serde_json::Value = serde_json::from_slice(section).unwrap();
        json["id"] = json!("kopie");
        let copy = replace_manifest(original, &serde_json::to_vec(&json).unwrap());
        let installed = install(&conn, dir.path(), &copy).unwrap();
        assert_eq!(installed.plugin.manifest.id, "kopie");
        assert!(installed.previous.is_none());
        enable(
            &conn,
            dir.path(),
            "kopie",
            &installed.plugin.manifest.permissions,
        )
        .unwrap();
        assert!(ready(&conn, dir.path(), "kopie").is_ok());
        // Datei von außen verändert: aus, bis erneut freigegeben.
        let mut tampered = copy.clone();
        tampered.extend_from_slice(&[0, 1, b'x']);
        fs::write(dir.path().join("kopie.wasm"), &tampered).unwrap();
        let p = get(&conn, dir.path(), "kopie").unwrap();
        assert!(!p.enabled && p.changed);
        assert!(ready(&conn, dir.path(), "kopie").is_err());
        // Über Finora installiert (gleiche Rechte): bleibt an.
        install(&conn, dir.path(), &copy).unwrap();
        enable(&conn, dir.path(), "kopie", &p.manifest.permissions).unwrap();
        let again = install(&conn, dir.path(), &copy).unwrap();
        assert!(again.plugin.enabled);
        assert_eq!(again.previous.as_deref(), Some("1.0.0"));
        // Ein Update, das mehr Rechte will: ruht mit Hinweis, bis bestätigt.
        json["permissions"] = json!(["reports"]);
        json["version"] = json!("1.1.0");
        let greedy = replace_manifest(original, &serde_json::to_vec(&json).unwrap());
        let updated = install(&conn, dir.path(), &greedy).unwrap();
        assert!(!updated.plugin.enabled && updated.plugin.needs_approval);
        assert!(!updated.plugin.changed);
        assert!(matches!(
            ready(&conn, dir.path(), "kopie"),
            Err(FinoraError::Extension("plugin_approval", _))
        ));
        let p = enable(
            &conn,
            dir.path(),
            "kopie",
            &updated.plugin.manifest.permissions,
        )
        .unwrap();
        assert!(p.enabled && !p.needs_approval);
        remove(&conn, dir.path(), "kopie", true).unwrap();
        assert!(get(&conn, dir.path(), "kopie").is_err());
        assert!(remove(&conn, dir.path(), "verleihen", true).is_err());
        assert!(install(&conn, dir.path(), original).is_err());
    }

    /// Echte Datenbank als Umgebung, wie in der App (ohne `log`).
    struct DbHost {
        conn: std::rc::Rc<Connection>,
        ctx: host::Context,
    }

    impl runtime::Host for DbHost {
        fn call(
            &mut self,
            method: &str,
            params: serde_json::Value,
        ) -> std::result::Result<serde_json::Value, runtime::HostError> {
            if method == "log" {
                return Ok(serde_json::Value::Null);
            }
            host::dispatch(&self.conn, &self.ctx, method, &params)
        }
    }

    fn call_plugin(
        conn: &std::rc::Rc<Connection>,
        dir: &Path,
        id: &str,
        request: serde_json::Value,
    ) -> serde_json::Value {
        let (bytes, plugin) = ready(conn, dir, id).unwrap();
        let host = DbHost {
            conn: conn.clone(),
            ctx: host::Context {
                plugin_id: id.into(),
                permissions: plugin.granted.clone(),
                today: chrono::NaiveDate::from_ymd_opt(2026, 12, 20).unwrap(),
                category_names: HashMap::new(),
            },
        };
        runtime::call(&bytes, &request, Box::new(host), runtime::Limits::default()).unwrap()
    }

    fn request(
        kind: &str,
        target: &str,
        action: Option<&str>,
        payload: serde_json::Value,
        values: serde_json::Value,
        state: serde_json::Value,
    ) -> serde_json::Value {
        json!({
            "kind": kind, "target": target, "action": action, "payload": payload,
            "values": values, "state": state,
            "context": { "locale": "de", "today": "2026-12-20", "appVersion": "0.7.0" }
        })
    }

    #[test]
    fn builtin_plugins_run_against_the_database() {
        let (_db, conn) = test_conn();
        let conn = std::rc::Rc::new(conn);
        let dir = tempfile::tempdir().unwrap();
        for p in list(&conn, dir.path()).unwrap() {
            enable(&conn, dir.path(), &p.manifest.id, &p.manifest.permissions).unwrap();
        }
        // Verleihen: Eintrag speichern, landet verschlüsselt in plugin_data.
        let null = serde_json::Value::Null;
        let page = call_plugin(
            &conn,
            dir.path(),
            "verleihen",
            request(
                "render",
                "page:main",
                None,
                null.clone(),
                json!({}),
                null.clone(),
            ),
        );
        assert!(page["ui"].is_array());
        let saved = call_plugin(
            &conn,
            dir.path(),
            "verleihen",
            request(
                "action",
                "page:main",
                Some("save"),
                json!("new"),
                json!({"person": "Anna", "kind": "lent", "amount": 2500, "date": "2026-12-01"}),
                json!({"dialog": "new"}),
            ),
        );
        assert_eq!(saved["toast"]["tone"], "ok", "{saved}");
        let (bytes, keys) = host::usage(&conn, "verleihen").unwrap();
        assert!(bytes > 0 && keys >= 2);
        let widget = call_plugin(
            &conn,
            dir.path(),
            "verleihen",
            request(
                "render",
                "widget:summary",
                None,
                null.clone(),
                json!({}),
                null.clone(),
            ),
        );
        assert!(widget.to_string().contains("2500"), "{widget}");
        // Monatsabschluss liest den Bericht über die Rechte reports und budgets.
        let month = call_plugin(
            &conn,
            dir.path(),
            "monatsabschluss",
            request(
                "render",
                "page:main",
                None,
                null.clone(),
                json!({}),
                null.clone(),
            ),
        );
        assert!(month["ui"].is_array(), "{month}");
        assert!(month.get("error").is_none());
        // Ohne Recht keine Daten: Verleihen darf keine Berichte lesen.
        let ctx = host::Context {
            plugin_id: "verleihen".into(),
            permissions: vec!["storage".into()],
            today: chrono::NaiveDate::from_ymd_opt(2026, 12, 20).unwrap(),
            category_names: HashMap::new(),
        };
        let denied = host::dispatch(
            &conn,
            &ctx,
            "reports.get",
            &json!({"kind": "month", "key": "2026-12"}),
        );
        assert_eq!(denied.unwrap_err().code, "permission");
    }

    /// Ersetzt den Abschnitt `finora:manifest` (hängt einen neuen an, alter wird umbenannt).
    pub fn replace_manifest(wasm: &[u8], json: &[u8]) -> Vec<u8> {
        let mut out = wasm.to_vec();
        // Alten Abschnittsnamen unschädlich machen: erstes Vorkommen umbenennen.
        let needle = manifest::SECTION.as_bytes();
        if let Some(pos) = out.windows(needle.len()).position(|w| w == needle) {
            out[pos] = b'x';
        }
        let mut payload = vec![needle.len() as u8];
        payload.extend_from_slice(needle);
        payload.extend_from_slice(json);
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
}
