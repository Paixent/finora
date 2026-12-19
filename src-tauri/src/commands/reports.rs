//! Befehle für Monats- und Jahresberichte und ihren Export als PDF oder Excel.

use std::path::PathBuf;

use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::json;
use tauri::{AppHandle, Manager};

use super::blocking;
use crate::error::{FinoraError, Result};
use crate::export::{self, ExportContext, Format};
use crate::ledger::accounts;
use crate::ledger::reports::{self, PeriodKind, Report};
use crate::logbook::Level;
use crate::state::{AppState, lock};

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

async fn db<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(&Connection, NaiveDate) -> Result<T> + Send + 'static,
) -> Result<T> {
    let app = app.clone();
    blocking(move || app.state::<AppState>().with_db(|c| f(c, today()))).await
}

#[tauri::command]
pub async fn report_get(app: AppHandle, kind: PeriodKind, key: String) -> Result<Report> {
    db(&app, move |conn, today| {
        reports::report(conn, kind, &key, today)
    })
    .await
}

/// Erstellt den Bericht als PDF oder Excel und schreibt ihn nach `path`
/// (vom Speichern-Dialog gewählt).
#[tauri::command]
pub async fn report_export(
    app: AppHandle,
    kind: PeriodKind,
    key: String,
    format: Format,
    path: String,
    context: ExportContext,
) -> Result<String> {
    let target = export::check_path(&path, format)?;
    let period = key.clone();
    let bytes = db(&app, move |conn, today| {
        let report = reports::report(conn, kind, &key, today)?;
        let day = today.format("%Y-%m-%d").to_string();
        match format {
            Format::Pdf => export::pdf::report(&report, &context, &day),
            Format::Xlsx => {
                let txs = reports::all_transactions(conn, &report)?;
                let accs = accounts::list(conn)?;
                export::xlsx::report(&report, &txs, &accs, &context, &day)
            }
        }
    })
    .await?;
    let size = bytes.len();
    let file = target.clone();
    blocking(move || std::fs::write(&file, bytes).map_err(FinoraError::from)).await?;
    let state = app.state::<AppState>();
    lock(&state.exported).push(target.clone());
    state.log(
        Level::Info,
        "reports",
        "report.exported",
        json!({ "format": format.extension(), "period": period, "bytes": size }),
    );
    Ok(target.to_string_lossy().into_owned())
}

fn exported(app: &AppHandle, path: &str) -> Result<PathBuf> {
    let p = PathBuf::from(path);
    let state = app.state::<AppState>();
    if lock(&state.exported).contains(&p) {
        Ok(p)
    } else {
        Err(FinoraError::NotFound)
    }
}

/// Öffnet eine gerade exportierte Datei mit dem Standardprogramm.
#[tauri::command]
pub async fn export_open(app: AppHandle, path: String) -> Result<()> {
    let p = exported(&app, &path)?;
    tauri_plugin_opener::open_path(p, None::<&str>).map_err(|e| FinoraError::Other(e.to_string()))
}

/// Zeigt eine gerade exportierte Datei im Explorer bzw. Finder.
#[tauri::command]
pub async fn export_reveal(app: AppHandle, path: String) -> Result<()> {
    let p = exported(&app, &path)?;
    tauri_plugin_opener::reveal_item_in_dir(p).map_err(|e| FinoraError::Other(e.to_string()))
}
