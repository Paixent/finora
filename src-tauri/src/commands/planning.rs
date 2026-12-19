//! Befehle für Budgets, Warnungen und die Prognose.

use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::json;
use tauri::{AppHandle, Manager};

use super::blocking;
use crate::error::Result;
use crate::ledger::alerts::{self, Alert};
use crate::ledger::budgets::{self, Budget, BudgetInput, BudgetSuggestion};
use crate::ledger::forecast::{self, Forecast, Scenario};
use crate::logbook::Level;
use crate::state::AppState;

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

fn log(app: &AppHandle, level: Level, action: &str, details: serde_json::Value) {
    app.state::<AppState>()
        .log(level, "planning", action, details);
}

#[tauri::command]
pub async fn budgets_list(app: AppHandle, month: String) -> Result<Vec<Budget>> {
    db(&app, move |conn, today| budgets::list(conn, &month, today)).await
}

#[tauri::command]
pub async fn budget_suggestions(app: AppHandle) -> Result<Vec<BudgetSuggestion>> {
    db(&app, budgets::suggestions).await
}

#[tauri::command]
pub async fn budget_save(app: AppHandle, input: BudgetInput) -> Result<Budget> {
    let b = db(&app, move |conn, today| budgets::save(conn, input, today)).await?;
    log(
        &app,
        Level::Info,
        "budget.saved",
        json!({ "category": b.category_id, "amount": b.amount }),
    );
    Ok(b)
}

#[tauri::command]
pub async fn budget_delete(app: AppHandle, id: String) -> Result<()> {
    let category = db(&app, move |conn, today| {
        let category = budgets::get(conn, &id, today)?.category_id;
        budgets::delete(conn, &id)?;
        Ok(category)
    })
    .await?;
    log(
        &app,
        Level::Info,
        "budget.deleted",
        json!({ "category": category }),
    );
    Ok(())
}

#[tauri::command]
pub async fn forecast(app: AppHandle, months: u32, scenarios: Vec<Scenario>) -> Result<Forecast> {
    db(&app, move |conn, today| {
        forecast::forecast(conn, months, &scenarios, today)
    })
    .await
}

#[tauri::command]
pub async fn alerts_list(app: AppHandle) -> Result<Vec<Alert>> {
    db(&app, alerts::list).await
}

#[tauri::command]
pub async fn alert_dismiss(app: AppHandle, key: String) -> Result<()> {
    let kind = key.split('|').next().unwrap_or_default().to_string();
    db(&app, move |conn, _| alerts::dismiss(conn, &key)).await?;
    log(
        &app,
        Level::Info,
        "alert.dismissed",
        json!({ "kind": kind }),
    );
    Ok(())
}

#[tauri::command]
pub async fn alerts_reset(app: AppHandle) -> Result<usize> {
    let n = db(&app, |conn, _| alerts::reset(conn)).await?;
    if n > 0 {
        log(&app, Level::Info, "alert.reset", json!({ "count": n }));
    }
    Ok(n)
}
