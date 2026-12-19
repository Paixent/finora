//! Befehle für Sparziele, Rücklagen, Nettovermögen und den Altersvorsorge-Rechner.

use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::json;
use tauri::{AppHandle, Manager};

use super::blocking;
use crate::error::Result;
use crate::ledger::goals::{self, EntryInput, Goal, GoalInput, Goals};
use crate::ledger::networth::{self, NetWorth};
use crate::ledger::retirement::{self, Retirement, RetirementInput};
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

fn log(app: &AppHandle, action: &str, details: serde_json::Value) {
    app.state::<AppState>()
        .log(Level::Info, "wealth", action, details);
}

#[tauri::command]
pub async fn goals_list(app: AppHandle) -> Result<Goals> {
    db(&app, goals::list).await
}

#[tauri::command]
pub async fn goal_save(app: AppHandle, input: GoalInput) -> Result<Goal> {
    let created = input.id.as_deref().is_none_or(str::is_empty);
    let g = db(&app, move |conn, today| goals::save(conn, input, today)).await?;
    log(
        &app,
        if created {
            "goal.created"
        } else {
            "goal.saved"
        },
        json!({ "name": g.name, "kind": g.kind.as_str() }),
    );
    Ok(g)
}

#[tauri::command]
pub async fn goal_delete(app: AppHandle, id: String) -> Result<()> {
    let name = db(&app, move |conn, today| {
        let name = goals::get(conn, &id, today)?.name;
        goals::delete(conn, &id)?;
        Ok(name)
    })
    .await?;
    log(&app, "goal.deleted", json!({ "name": name }));
    Ok(())
}

#[tauri::command]
pub async fn goal_entry_save(app: AppHandle, input: EntryInput) -> Result<Goal> {
    let amount = input.amount;
    let g = db(&app, move |conn, today| {
        goals::save_entry(conn, input, today)
    })
    .await?;
    log(
        &app,
        "goal.entry",
        json!({ "name": g.name, "amount": amount }),
    );
    Ok(g)
}

#[tauri::command]
pub async fn goal_entry_delete(app: AppHandle, id: String) -> Result<Goal> {
    let g = db(&app, move |conn, today| {
        goals::delete_entry(conn, &id, today)
    })
    .await?;
    log(&app, "goal.entry_deleted", json!({ "name": g.name }));
    Ok(g)
}

#[tauri::command]
pub async fn net_worth(app: AppHandle) -> Result<NetWorth> {
    db(&app, networth::net_worth).await
}

#[tauri::command]
pub async fn retirement_get(app: AppHandle) -> Result<Retirement> {
    db(&app, retirement::get).await
}

#[tauri::command]
pub async fn retirement_save(app: AppHandle, input: RetirementInput) -> Result<Retirement> {
    let r = db(&app, move |conn, today| {
        retirement::save(conn, input, today)
    })
    .await?;
    log(&app, "retirement.saved", json!({}));
    Ok(r)
}
