//! Befehle, die die Oberfläche aufrufen kann (`invoke(...)`).

pub mod ai;
pub mod commitments;
pub mod extensions;
pub mod ledger;
pub mod planning;
pub mod plugins;
pub mod reports;
pub mod wealth;

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, State, WebviewWindow};

use crate::auth::{self, AuthInfo};
use crate::config::{AuthMode, Config};
use crate::error::{FinoraError, Result};
use crate::logbook::{self, ExportFormat, Filter, Level, Page};
use crate::state::AppState;
use crate::updater;
use crate::vault;

/// Führt blockierende Arbeit (Systemdialoge, Datenbank öffnen) im Hintergrund aus.
pub(crate) async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| FinoraError::Other(format!("Hintergrundaufgabe abgebrochen: {e}")))?
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// `needs_setup`, `locked` oder `unlocked`
    pub state: &'static str,
    pub auth: AuthInfo,
    pub config: Config,
    pub version: String,
    /// `windows`, `macos` oder `linux`
    pub platform: &'static str,
    pub keystore: &'static str,
    pub data_dir: String,
}

#[tauri::command]
pub async fn app_status(app: AppHandle) -> Result<Status> {
    let auth = blocking(|| Ok(auth::availability())).await?;
    let state = app.state::<AppState>();
    Ok(Status {
        state: vault::state(&state).as_str(),
        auth,
        config: state.config(),
        version: app.package_info().version.to_string(),
        platform: std::env::consts::OS,
        keystore: state.keystore.kind(),
        data_dir: state.paths.data_dir.display().to_string(),
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupResult {
    pub recovery_key: String,
}

/// Richtet den Tresor ein. Mit `use_system_auth` wird vorher Windows Hello bzw. Touch ID abgefragt.
#[tauri::command]
pub async fn setup_vault(
    app: AppHandle,
    window: WebviewWindow,
    reason: String,
    use_system_auth: bool,
) -> Result<SetupResult> {
    blocking(move || {
        let state = app.state::<AppState>();
        let mode = if use_system_auth {
            auth::verify(&window, &reason)?;
            AuthMode::System
        } else {
            AuthMode::None
        };
        let code = vault::create(&state, mode)?;
        Ok(SetupResult {
            recovery_key: code.to_string(),
        })
    })
    .await
}

#[tauri::command]
pub async fn unlock(app: AppHandle, window: WebviewWindow, reason: String) -> Result<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let outcome = (|| {
            let method = match state.config().auth_mode {
                AuthMode::System => {
                    auth::verify(&window, &reason)?;
                    auth::availability().method
                }
                AuthMode::None => "none",
            };
            vault::unlock_with_keystore(&state, method)
        })();
        if let Err(e) = &outcome {
            state.log(
                Level::Warn,
                "security",
                "security.unlock_failed",
                json!({ "reason": e.code() }),
            );
        }
        outcome
    })
    .await
}

#[tauri::command]
pub async fn unlock_with_recovery(app: AppHandle, code: String) -> Result<()> {
    blocking(move || {
        let state = app.state::<AppState>();
        let outcome = vault::unlock_with_recovery(&state, &code);
        if let Err(e) = &outcome {
            state.log(
                Level::Warn,
                "security",
                "security.unlock_failed",
                json!({ "reason": e.code(), "method": "recovery_key" }),
            );
        }
        outcome
    })
    .await
}

#[tauri::command]
pub fn lock(state: State<'_, AppState>, reason: Option<String>) {
    vault::lock(&state, reason.as_deref().unwrap_or("manual"));
}

#[tauri::command]
pub fn reset_vault(state: State<'_, AppState>) -> Result<String> {
    vault::reset(&state)
}

#[tauri::command]
pub fn get_config(state: State<'_, AppState>) -> Config {
    state.config()
}

#[tauri::command]
pub fn set_config(state: State<'_, AppState>, config: Config) -> Result<Config> {
    let before = state.config();
    let after = state.update_config(|c| {
        let last_version = c.last_version.clone();
        let auth_mode = c.auth_mode;
        *c = config;
        // Diese Felder ändert nur der Rust-Kern selbst.
        c.last_version = last_version;
        c.auth_mode = auth_mode;
        c.sanitize();
    })?;
    let fields = after.changed_fields(&before);
    if !fields.is_empty() {
        let values: serde_json::Map<String, Value> = {
            let all = serde_json::to_value(&after)?;
            fields
                .iter()
                .filter_map(|f| all.get(*f).map(|v| ((*f).to_string(), v.clone())))
                .collect()
        };
        state.log(
            Level::Info,
            "settings",
            "settings.changed",
            json!({ "fields": fields, "values": values }),
        );
    }
    Ok(after)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityInfo {
    pub cipher: String,
    pub schema_version: i64,
    pub created_at: Option<String>,
    pub created_with_version: Option<String>,
    pub keystore: &'static str,
    pub auth_mode: AuthMode,
}

/// Angaben für den Bereich „Sicherheit“ in den Einstellungen.
#[tauri::command]
pub fn security_info(state: State<'_, AppState>) -> Result<SecurityInfo> {
    let (cipher, created_at, created_with_version) = state.with_db(|c| {
        Ok((
            crate::db::cipher_version(c)?.unwrap_or_default(),
            crate::db::get_meta(c, "created_at")?,
            crate::db::get_meta(c, "created_with_version")?,
        ))
    })?;
    Ok(SecurityInfo {
        cipher,
        schema_version: crate::db::SCHEMA_VERSION,
        created_at,
        created_with_version,
        keystore: state.keystore.kind(),
        auth_mode: state.config().auth_mode,
    })
}

#[tauri::command]
pub fn logbook_query(state: State<'_, AppState>, filter: Filter) -> Result<Page> {
    state.with_db(|c| logbook::query(c, &filter))
}

#[tauri::command]
pub fn logbook_categories(state: State<'_, AppState>) -> Result<Vec<String>> {
    state.with_db(logbook::categories)
}

/// Exportiert das Logbuch an einen Pfad, den der Nutzer im Speichern-Dialog gewählt hat.
#[tauri::command]
pub fn logbook_export(
    state: State<'_, AppState>,
    path: PathBuf,
    format: ExportFormat,
    filter: Filter,
) -> Result<usize> {
    let entries = state.with_db(|c| logbook::query_all(c, &filter))?;
    let text = logbook::render_export(&entries, format)?;
    fs::write(&path, text)?;
    let file = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    state.log(
        Level::Info,
        "logbook",
        "logbook.exported",
        json!({ "count": entries.len(), "format": format, "file": file }),
    );
    Ok(entries.len())
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryFile {
    pub path: PathBuf,
    /// Fertig übersetzter Text, den die Oberfläche zusammenstellt.
    pub contents: String,
}

/// Speichert den Wiederherstellungsschlüssel als Textdatei (Pfad aus dem Speichern-Dialog).
#[tauri::command]
pub fn save_recovery_file(state: State<'_, AppState>, file: RecoveryFile) -> Result<()> {
    fs::write(&file.path, file.contents.as_bytes())?;
    state.log(
        Level::Info,
        "security",
        "security.recovery_key_saved",
        json!({}),
    );
    Ok(())
}

/// Ereignisse aus der Oberfläche (z. B. „Wiederherstellungsschlüssel kopiert“).
#[tauri::command]
pub fn log_event(
    state: State<'_, AppState>,
    level: Level,
    category: String,
    action: String,
    details: Option<Value>,
) {
    state.log(level, &category, &action, details.unwrap_or(Value::Null));
}

/// Startet die Update-Prüfung im Hintergrund; Fortschritt kommt als Ereignis `finora://update`.
#[tauri::command]
pub fn check_for_updates(app: AppHandle, install: Option<bool>) {
    let install = install.unwrap_or_else(|| app.state::<AppState>().config().auto_update);
    tauri::async_runtime::spawn(async move {
        let _ = updater::run(app, install).await;
    });
}
