//! Finora – Finance Tracker
//!
//! Rust-Kern der Desktop-App: verschlüsselte Datenbank, Anmeldung über das
//! Betriebssystem, Logbuch und automatische Updates.

mod auth;
mod commands;
mod config;
mod crypto;
mod db;
mod error;
mod keystore;
mod logbook;
mod state;
mod updater;
mod vault;

use tauri::Manager;

use crate::state::{AppState, Paths};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Muss als erstes Plugin registriert werden: ein zweiter Start holt das offene Fenster nach vorn.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let data_dir = app.path().app_local_data_dir()?;
            std::fs::create_dir_all(&data_dir)?;
            let state = AppState::new(Paths::new(data_dir));
            state.record_start(&app.package_info().version.to_string());
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_status,
            commands::setup_vault,
            commands::unlock,
            commands::unlock_with_recovery,
            commands::lock,
            commands::reset_vault,
            commands::get_config,
            commands::set_config,
            commands::security_info,
            commands::logbook_query,
            commands::logbook_categories,
            commands::logbook_export,
            commands::save_recovery_file,
            commands::log_event,
            commands::check_for_updates,
        ])
        .run(tauri::generate_context!())
        .expect("Finora konnte nicht gestartet werden");
}
