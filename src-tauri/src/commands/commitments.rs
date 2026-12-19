//! Befehle für Verträge, Abos, Ratenkäufe und die Erkennung wiederkehrender Zahlungen.

use chrono::NaiveDate;
use rusqlite::Connection;
use serde_json::json;
use tauri::{AppHandle, Manager};

use super::blocking;
use crate::error::Result;
use crate::ledger::commitments::{self, Summary};
use crate::ledger::contracts::{self, Contract, ContractInput};
use crate::ledger::plans::{self, Plan, PlanInput};
use crate::ledger::recurring::{self, Suggestion};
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
        .log(level, "contracts", action, details);
}

#[tauri::command]
pub async fn contracts_list(app: AppHandle) -> Result<Vec<Contract>> {
    db(&app, contracts::list).await
}

#[tauri::command]
pub async fn contract_save(
    app: AppHandle,
    input: ContractInput,
    dismiss: Option<String>,
) -> Result<Contract> {
    let created = input.id.as_deref().is_none_or(str::is_empty);
    let c = db(&app, move |conn, today| {
        let c = contracts::save(conn, input, today)?;
        // Aus einem Vorschlag übernommen: Vorschlag nicht mehr anzeigen.
        if let Some(key) = dismiss {
            recurring::dismiss(conn, &key)?;
        }
        Ok(c)
    })
    .await?;
    log(
        &app,
        Level::Info,
        if created {
            "contract.created"
        } else {
            "contract.updated"
        },
        json!({ "name": c.name, "kind": c.kind, "amount": c.amount, "interval": c.interval }),
    );
    Ok(c)
}

#[tauri::command]
pub async fn contract_delete(app: AppHandle, id: String) -> Result<()> {
    let name = db(&app, move |conn, today| {
        let name = contracts::get(conn, &id, today)?.name;
        contracts::delete(conn, &id)?;
        Ok(name)
    })
    .await?;
    log(
        &app,
        Level::Warn,
        "contract.deleted",
        json!({ "name": name }),
    );
    Ok(())
}

#[tauri::command]
pub async fn recurring_suggestions(app: AppHandle) -> Result<Vec<Suggestion>> {
    db(&app, recurring::suggestions).await
}

#[tauri::command]
pub async fn recurring_dismiss(app: AppHandle, key: String, name: String) -> Result<()> {
    db(&app, move |conn, _| recurring::dismiss(conn, &key)).await?;
    log(
        &app,
        Level::Info,
        "contract.suggestion_dismissed",
        json!({ "name": name }),
    );
    Ok(())
}

#[tauri::command]
pub async fn recurring_reset(app: AppHandle) -> Result<usize> {
    let n = db(&app, |conn, _| recurring::reset_dismissed(conn)).await?;
    if n > 0 {
        log(
            &app,
            Level::Info,
            "contract.suggestions_reset",
            json!({ "count": n }),
        );
    }
    Ok(n)
}

#[tauri::command]
pub async fn plans_list(app: AppHandle) -> Result<Vec<Plan>> {
    db(&app, plans::list).await
}

#[tauri::command]
pub async fn plan_save(app: AppHandle, input: PlanInput) -> Result<Plan> {
    let created = input.id.as_deref().is_none_or(str::is_empty);
    let p = db(&app, move |conn, today| plans::save(conn, input, today)).await?;
    log(
        &app,
        Level::Info,
        if created {
            "plan.created"
        } else {
            "plan.updated"
        },
        json!({ "name": p.name, "kind": p.kind, "total": p.total, "count": p.count }),
    );
    Ok(p)
}

#[tauri::command]
pub async fn plan_delete(app: AppHandle, id: String) -> Result<()> {
    let name = db(&app, move |conn, today| {
        let name = plans::get(conn, &id, today)?.name;
        plans::delete(conn, &id)?;
        Ok(name)
    })
    .await?;
    log(&app, Level::Warn, "plan.deleted", json!({ "name": name }));
    Ok(())
}

#[tauri::command]
pub async fn commitments_summary(app: AppHandle) -> Result<Summary> {
    db(&app, commitments::summary).await
}
