//! Befehle für Plugins: Liste, Ein-/Ausschalten mit Rechten, Installieren, Aufrufen.

use std::collections::HashMap;
use std::fs;

use rusqlite::Connection;
use serde::Deserialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::blocking;
use super::extensions::save_path;
use crate::error::{FinoraError, Result};
use crate::logbook::Level;
use crate::plugins::host::{self, Context};
use crate::plugins::runtime::{self, Host, HostError, Limits};
use crate::plugins::{self, Installed, Plugin};
use crate::state::AppState;

/// Höchstens so viele Logbuch-Einträge darf ein Plugin je Aufruf schreiben.
const MAX_LOGS: usize = 5;

fn log(app: &AppHandle, level: Level, action: &str, details: Value) {
    app.state::<AppState>()
        .log(level, "plugins", action, details);
}

async fn db<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(&Connection, &std::path::Path) -> Result<T> + Send + 'static,
) -> Result<T> {
    let app = app.clone();
    blocking(move || {
        let state = app.state::<AppState>();
        let dir = state.paths.plugins.clone();
        state.with_db(|c| f(c, &dir))
    })
    .await
}

fn reason(e: &FinoraError) -> &'static str {
    match e {
        FinoraError::Extension(r, _) => r,
        other => other.code(),
    }
}

#[tauri::command]
pub async fn plugins_list(app: AppHandle) -> Result<Vec<Plugin>> {
    db(&app, plugins::list).await
}

/// Schaltet ein Plugin ein. `permissions` sind die Rechte, die der Nutzer im Dialog bestätigt hat.
#[tauri::command]
pub async fn plugin_enable(app: AppHandle, id: String, permissions: Vec<String>) -> Result<Plugin> {
    let id2 = id.clone();
    let p = db(&app, move |c, dir| {
        plugins::enable(c, dir, &id2, &permissions)
    })
    .await?;
    log(
        &app,
        Level::Info,
        "plugin.enabled",
        json!({ "id": id, "version": p.manifest.version, "permissions": p.granted }),
    );
    Ok(p)
}

#[tauri::command]
pub async fn plugin_disable(app: AppHandle, id: String) -> Result<Plugin> {
    let id2 = id.clone();
    let p = db(&app, move |c, dir| plugins::disable(c, dir, &id2)).await?;
    log(&app, Level::Info, "plugin.disabled", json!({ "id": id }));
    Ok(p)
}

/// Installiert ein Plugin aus einer `.wasm`-Datei (Pfad aus dem Öffnen-Dialog).
#[tauri::command]
pub async fn plugin_install_file(app: AppHandle, path: String) -> Result<Installed> {
    let result = db(&app, move |c, dir| {
        let size = fs::metadata(&path)?.len();
        if size > plugins::MAX_SIZE as u64 {
            return Err(crate::extensions::ext("too_large", format!("{size} Bytes")));
        }
        plugins::install(c, dir, &fs::read(&path)?)
    })
    .await;
    match &result {
        Ok(i) => log(
            &app,
            Level::Info,
            "plugin.installed",
            json!({
                "id": i.plugin.manifest.id,
                "version": i.plugin.manifest.version,
                "previous": i.previous,
                "permissions": i.plugin.manifest.permissions,
                "source": "file",
            }),
        ),
        Err(e) => log(
            &app,
            Level::Warn,
            "plugin.install_failed",
            json!({ "reason": reason(e), "source": "file" }),
        ),
    }
    result
}

#[tauri::command]
pub async fn plugin_remove(app: AppHandle, id: String, delete_data: bool) -> Result<()> {
    let id2 = id.clone();
    // Den Namen fürs Logbuch merken, danach ist die Datei weg.
    let name = db(&app, move |c, dir| {
        let name = plugins::installed_name(dir, &id2);
        plugins::remove(c, dir, &id2, delete_data).map(|()| name)
    })
    .await?;
    log(
        &app,
        Level::Info,
        "plugin.removed",
        json!({ "id": id, "name": name, "dataDeleted": delete_data }),
    );
    Ok(())
}

/// Löscht die eigenen Daten eines Plugins.
#[tauri::command]
pub async fn plugin_clear_data(app: AppHandle, id: String) -> Result<Plugin> {
    let id2 = id.clone();
    let (count, p) = db(&app, move |c, dir| {
        let p = plugins::get(c, dir, &id2)?;
        let n = host::clear(c, &id2)?;
        Ok((n, plugins::get(c, dir, &p.manifest.id)?))
    })
    .await?;
    log(
        &app,
        Level::Info,
        "plugin.data_cleared",
        json!({ "id": id, "entries": count }),
    );
    Ok(p)
}

/// Speichert die eigenen Daten eines Plugins als JSON-Datei.
#[tauri::command]
pub async fn plugin_export_data(app: AppHandle, id: String, path: String) -> Result<usize> {
    let target = save_path(&path, "json")?;
    let id2 = id.clone();
    let count = db(&app, move |c, dir| {
        let p = plugins::get(c, dir, &id2)?;
        let data = host::export(c, &id2)?;
        let n = data.len();
        let doc = json!({
            "plugin": p.manifest.id,
            "version": p.manifest.version,
            "exportedAt": crate::ledger::now(),
            "data": data,
        });
        let mut bytes = serde_json::to_vec_pretty(&doc)?;
        bytes.push(b'\n');
        fs::write(&target, bytes)?;
        Ok(n)
    })
    .await?;
    log(
        &app,
        Level::Info,
        "plugin.data_exported",
        json!({ "id": id, "entries": count }),
    );
    Ok(count)
}

/// Anfrage der Oberfläche an ein Plugin.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CallInput {
    pub id: String,
    /// `render` oder `action`
    pub kind: String,
    /// `page:<id>` oder `widget:<id>`
    pub target: String,
    #[serde(default)]
    pub action: Option<String>,
    #[serde(default)]
    pub payload: Value,
    #[serde(default)]
    pub values: Value,
    #[serde(default)]
    pub state: Value,
    pub locale: String,
    /// Kategorienamen in der Sprache der Oberfläche; gehen nur an Plugins mit passendem Recht.
    #[serde(default)]
    pub category_names: HashMap<String, String>,
}

/// Verbindet das Plugin mit der Datenbank. Jede Abfrage prüft die Rechte.
struct AppHost {
    app: AppHandle,
    ctx: Context,
    logs: usize,
}

impl Host for AppHost {
    fn call(&mut self, method: &str, params: Value) -> std::result::Result<Value, HostError> {
        if method == "log" {
            self.logs += 1;
            if self.logs > MAX_LOGS {
                return Err(HostError::new("limit", "zu viele Logbuch-Einträge"));
            }
            let message: String = params
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("")
                .chars()
                .filter(|c| !c.is_control())
                .take(300)
                .collect();
            self.app.state::<AppState>().log(
                Level::Info,
                "plugins",
                "plugin.message",
                json!({ "id": self.ctx.plugin_id, "message": message }),
            );
            return Ok(Value::Null);
        }
        let state = self.app.state::<AppState>();
        state
            .with_db(|c| Ok(host::dispatch(c, &self.ctx, method, &params)))
            .unwrap_or_else(|e| Err(HostError::new("unavailable", e.to_string())))
    }
}

fn valid_target(target: &str, plugin: &Plugin) -> bool {
    if let Some(page) = target.strip_prefix("page:") {
        plugin.manifest.pages.iter().any(|v| v.id == page)
    } else if let Some(widget) = target.strip_prefix("widget:") {
        plugin.manifest.widgets.iter().any(|v| v.id == widget)
    } else {
        false
    }
}

/// Ruft ein Plugin auf (Seite oder Widget zeichnen, Aktion ausführen) und gibt seine
/// Antwort zurück: Titel, Bausteine der Oberfläche, Zustand, Hinweis.
#[tauri::command]
pub async fn plugin_call(app: AppHandle, input: CallInput) -> Result<Value> {
    let version = app.package_info().version.to_string();
    let id = input.id.clone();
    let app2 = app.clone();
    let result = blocking(move || {
        let state = app2.state::<AppState>();
        let dir = state.paths.plugins.clone();
        let (wasm, plugin) = state.with_db(|c| plugins::ready(c, &dir, &input.id))?;
        if !matches!(input.kind.as_str(), "render" | "action")
            || !valid_target(&input.target, &plugin)
        {
            return Err(FinoraError::Invalid("plugin_target"));
        }
        let today = chrono::Local::now().date_naive();
        let names = plugins::names_for(&plugin, input.category_names);
        let request = json!({
            "kind": input.kind,
            "target": input.target,
            "action": input.action,
            "payload": input.payload,
            "values": input.values,
            "state": input.state,
            "context": {
                "locale": input.locale,
                "today": today.format("%Y-%m-%d").to_string(),
                "appVersion": version,
            },
        });
        let host = AppHost {
            app: app2.clone(),
            ctx: Context {
                plugin_id: plugin.manifest.id.clone(),
                permissions: plugin.granted.clone(),
                today,
                category_names: names,
            },
            logs: 0,
        };
        let reply = runtime::call(&wasm, &request, Box::new(host), Limits::default())?;
        if !reply.is_object() {
            return Err(crate::extensions::ext(
                "plugin_response",
                "Antwort ist kein Objekt",
            ));
        }
        Ok(reply)
    })
    .await;
    if let Err(e) = &result
        && matches!(e, FinoraError::Extension(..))
    {
        log(
            &app,
            Level::Warn,
            "plugin.failed",
            json!({ "id": id, "reason": reason(e) }),
        );
    }
    result
}
