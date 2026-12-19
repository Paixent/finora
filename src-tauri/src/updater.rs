//! Automatische Updates aus GitHub Releases.
//!
//! Beim Start fragt die Oberfläche hier nach. Gibt es eine neue Version, wird sie
//! heruntergeladen, ihre Signatur geprüft (öffentlicher Schlüssel in `tauri.conf.json`),
//! installiert und Finora neu gestartet. Den Fortschritt bekommt die Oberfläche
//! über das Ereignis `finora://update`.

use std::sync::atomic::Ordering;

use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::UpdaterExt;

use crate::error::{FinoraError, Result};
use crate::logbook::Level;
use crate::state::AppState;

pub const EVENT: &str = "finora://update";

/// In welchem Schritt ein Fehler passiert ist. Scheitert nur die Suche (z. B. offline),
/// zeigt die Oberfläche keinen Warnhinweis, sondern nur einen Eintrag in den Einstellungen.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    Check,
    Install,
}

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "stage",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum UpdateStatus {
    Checking,
    UpToDate {
        current: String,
    },
    Available {
        version: String,
        current: String,
        notes: Option<String>,
    },
    Downloading {
        version: String,
        downloaded: u64,
        total: Option<u64>,
    },
    Installing {
        version: String,
    },
    Restarting {
        version: String,
    },
    /// Entwicklungs-Build: keine Updates, damit nichts überschrieben wird.
    Disabled,
    Error {
        message: String,
        phase: Phase,
    },
}

fn emit(app: &AppHandle, status: UpdateStatus) {
    let _ = app.emit(EVENT, status);
}

/// Prüft auf Updates und installiert sie auf Wunsch. Läuft nie doppelt.
pub async fn run(app: AppHandle, install: bool) -> Result<()> {
    let state = app.state::<AppState>();
    if state.updating.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let result = run_inner(&app, install).await;
    state.updating.store(false, Ordering::SeqCst);
    match result {
        Ok(()) => Ok(()),
        Err((phase, e)) => {
            emit(
                &app,
                UpdateStatus::Error {
                    message: e.to_string(),
                    phase,
                },
            );
            state.log(
                Level::Warn,
                "update",
                "update.failed",
                json!({ "phase": phase, "error": e.to_string() }),
            );
            Err(e)
        }
    }
}

fn failed(phase: Phase) -> impl FnOnce(tauri_plugin_updater::Error) -> (Phase, FinoraError) {
    move |e| (phase, FinoraError::Update(e.to_string()))
}

async fn run_inner(
    app: &AppHandle,
    install: bool,
) -> std::result::Result<(), (Phase, FinoraError)> {
    let state = app.state::<AppState>();
    if cfg!(debug_assertions) && std::env::var_os("FINORA_DEV_UPDATER").is_none() {
        emit(app, UpdateStatus::Disabled);
        return Ok(());
    }

    emit(app, UpdateStatus::Checking);
    let updater = app.updater().map_err(failed(Phase::Check))?;
    let Some(update) = updater.check().await.map_err(failed(Phase::Check))? else {
        let current = app.package_info().version.to_string();
        state.log(
            Level::Info,
            "update",
            "update.checked",
            json!({ "current": current, "result": "up_to_date" }),
        );
        emit(app, UpdateStatus::UpToDate { current });
        return Ok(());
    };

    let version = update.version.clone();
    let current = update.current_version.clone();
    state.log(
        Level::Info,
        "update",
        "update.available",
        json!({ "from": current, "to": version }),
    );
    emit(
        app,
        UpdateStatus::Available {
            version: version.clone(),
            current: current.clone(),
            notes: update.body.clone(),
        },
    );
    if !install {
        return Ok(());
    }

    let mut downloaded: u64 = 0;
    let mut last_percent: Option<u64> = None;
    let bytes = update
        .download(
            |chunk, total| {
                downloaded += chunk as u64;
                // Nicht bei jedem Datenpaket melden, sonst flackert die Oberfläche.
                let percent = total.map(|t| downloaded * 100 / t.max(1));
                if percent != last_percent
                    || total.is_none() && downloaded % (512 * 1024) < chunk as u64
                {
                    last_percent = percent;
                    emit(
                        app,
                        UpdateStatus::Downloading {
                            version: version.clone(),
                            downloaded,
                            total,
                        },
                    );
                }
            },
            || {},
        )
        .await
        .map_err(failed(Phase::Install))?;

    emit(
        app,
        UpdateStatus::Installing {
            version: version.clone(),
        },
    );
    state.log(
        Level::Info,
        "update",
        "update.installing",
        json!({ "from": current, "to": version }),
    );
    // Datenbank sauber schließen, bevor die App ersetzt wird.
    state.close_db();
    // Unter Windows beendet sich Finora hier selbst; der Installer startet es danach neu.
    update.install(bytes).map_err(failed(Phase::Install))?;
    emit(app, UpdateStatus::Restarting { version });
    app.restart();
}
