//! Finora – Finance Tracker
//!
//! Rust-Kern der Desktop-App: verschlüsselte Datenbank, Anmeldung über das
//! Betriebssystem, Logbuch, automatische Updates, Konten, Buchungen, Kategorien,
//! Regeln, Import von Kontoauszügen, Zuordnung per KI, Verträge und Ratenkäufe,
//! Budgets, Warnungen und Prognosen, Berichte, Themes, Sprachdateien, Plugins
//! (WebAssembly-Sandbox) und Marketplace.

mod ai;
mod auth;
mod commands;
mod config;
mod crypto;
mod db;
mod error;
mod export;
mod extensions;
mod import;
mod keystore;
mod ledger;
mod logbook;
mod plugins;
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
            commands::ledger::accounts_list,
            commands::ledger::account_save,
            commands::ledger::account_set_balance,
            commands::ledger::account_delete,
            commands::ledger::categories_list,
            commands::ledger::category_save,
            commands::ledger::category_reset_name,
            commands::ledger::category_delete,
            commands::ledger::rules_list,
            commands::ledger::rule_save,
            commands::ledger::rule_delete,
            commands::ledger::rule_test,
            commands::ledger::rules_apply,
            commands::ledger::transactions_query,
            commands::ledger::transaction_save,
            commands::ledger::transactions_set_category,
            commands::ledger::transaction_delete,
            commands::ledger::overview,
            commands::ledger::import_preview,
            commands::ledger::import_commit,
            commands::ledger::imports_history,
            commands::ledger::import_undo,
            commands::ai::ai_settings,
            commands::ai::ai_settings_save,
            commands::ai::ai_key_save,
            commands::ai::ai_probe,
            commands::ai::ai_test,
            commands::ai::ai_prepare,
            commands::ai::ai_run,
            commands::ai::ai_apply,
            commands::commitments::contracts_list,
            commands::commitments::contract_save,
            commands::commitments::contract_delete,
            commands::commitments::recurring_suggestions,
            commands::commitments::recurring_dismiss,
            commands::commitments::recurring_reset,
            commands::commitments::plans_list,
            commands::commitments::plan_save,
            commands::commitments::plan_delete,
            commands::commitments::commitments_summary,
            commands::planning::budgets_list,
            commands::planning::budget_suggestions,
            commands::planning::budget_save,
            commands::planning::budget_delete,
            commands::planning::forecast,
            commands::planning::alerts_list,
            commands::planning::alert_dismiss,
            commands::planning::alerts_reset,
            commands::wealth::goals_list,
            commands::wealth::goal_save,
            commands::wealth::goal_delete,
            commands::wealth::goal_entry_save,
            commands::wealth::goal_entry_delete,
            commands::wealth::net_worth,
            commands::wealth::retirement_get,
            commands::wealth::retirement_save,
            commands::reports::report_get,
            commands::reports::report_export,
            commands::reports::export_open,
            commands::reports::export_reveal,
            commands::extensions::themes_list,
            commands::extensions::theme_check,
            commands::extensions::theme_check_file,
            commands::extensions::theme_install,
            commands::extensions::theme_remove,
            commands::extensions::theme_export,
            commands::extensions::theme_prompt,
            commands::extensions::theme_generate,
            commands::extensions::locales_list,
            commands::extensions::locale_check_file,
            commands::extensions::locale_install_file,
            commands::extensions::locale_check,
            commands::extensions::locale_install,
            commands::extensions::locale_remove,
            commands::extensions::locale_export,
            commands::extensions::locale_prompt,
            commands::extensions::locale_generate,
            commands::extensions::marketplace_load,
            commands::extensions::marketplace_install,
            commands::plugins::plugins_list,
            commands::plugins::plugin_enable,
            commands::plugins::plugin_disable,
            commands::plugins::plugin_install_file,
            commands::plugins::plugin_remove,
            commands::plugins::plugin_clear_data,
            commands::plugins::plugin_export_data,
            commands::plugins::plugin_call,
        ])
        .run(tauri::generate_context!())
        .expect("Finora konnte nicht gestartet werden");
}
