//! Befehle für Konten, Buchungen, Kategorien, Regeln und Importe.
//!
//! Alle laufen im Hintergrund (nicht im UI-Thread). Protokolliert wird erst nach
//! der Datenbankarbeit, weil das Logbuch dieselbe Verbindung braucht.

use rusqlite::Connection;
use serde_json::json;
use tauri::{AppHandle, Manager};

use super::blocking;
use crate::error::{FinoraError, Result};
use crate::import::{self, ImportRecord, ImportResult, Preview, PreviewRequest};
use crate::ledger::accounts::{self, Account, AccountInput};
use crate::ledger::categories::{self, Category, CategoryInput, DeleteResult};
use crate::ledger::networth;
use crate::ledger::overview::{self, Overview};
use crate::ledger::rules::{self, Rule, RuleInput, RuleTest};
use crate::ledger::transactions::{self, Transaction, TxFilter, TxInput, TxPage};
use crate::logbook::Level;
use crate::state::AppState;

/// Führt `f` mit der entsperrten Datenbank im Hintergrund aus.
async fn db<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(&Connection) -> Result<T> + Send + 'static,
) -> Result<T> {
    let app = app.clone();
    blocking(move || app.state::<AppState>().with_db(f)).await
}

fn log(app: &AppHandle, category: &str, action: &str, details: serde_json::Value) {
    app.state::<AppState>()
        .log(Level::Info, category, action, details);
}

// ---------- Konten ----------

#[tauri::command]
pub async fn accounts_list(app: AppHandle) -> Result<Vec<Account>> {
    db(&app, accounts::list).await
}

#[tauri::command]
pub async fn account_save(app: AppHandle, input: AccountInput) -> Result<Account> {
    let created = input.id.as_deref().is_none_or(str::is_empty);
    let acc = db(&app, move |c| accounts::save(c, input)).await?;
    log(
        &app,
        "accounts",
        if created {
            "account.created"
        } else {
            "account.updated"
        },
        json!({ "name": acc.name, "kind": acc.kind }),
    );
    Ok(acc)
}

#[tauri::command]
pub async fn account_set_balance(app: AppHandle, id: String, balance: i64) -> Result<Account> {
    let acc = db(&app, move |c| {
        let acc = accounts::set_balance(c, &id, balance)?;
        // Depotwerte für den Vermögensverlauf merken
        let today = chrono::Local::now().date_naive();
        networth::remember(c, std::slice::from_ref(&acc), today)?;
        Ok(acc)
    })
    .await?;
    log(
        &app,
        "accounts",
        "account.balance_set",
        json!({ "name": acc.name }),
    );
    Ok(acc)
}

#[tauri::command]
pub async fn account_delete(app: AppHandle, id: String) -> Result<usize> {
    let (name, removed) = db(&app, move |c| {
        let name = accounts::get(c, &id)?.name;
        Ok((name, accounts::delete(c, &id)?))
    })
    .await?;
    app.state::<AppState>().log(
        Level::Warn,
        "accounts",
        "account.deleted",
        json!({ "name": name, "transactions": removed }),
    );
    Ok(removed)
}

// ---------- Kategorien ----------

#[tauri::command]
pub async fn categories_list(app: AppHandle) -> Result<Vec<Category>> {
    db(&app, categories::list).await
}

#[tauri::command]
pub async fn category_save(app: AppHandle, input: CategoryInput) -> Result<Category> {
    let created = input.id.as_deref().is_none_or(str::is_empty);
    let cat = db(&app, move |c| categories::save(c, input)).await?;
    log(
        &app,
        "categories",
        if created {
            "category.created"
        } else {
            "category.updated"
        },
        json!({ "id": cat.id, "name": cat.name, "key": cat.builtin_key }),
    );
    Ok(cat)
}

#[tauri::command]
pub async fn category_reset_name(app: AppHandle, id: String) -> Result<Category> {
    db(&app, move |c| categories::reset_name(c, &id)).await
}

#[tauri::command]
pub async fn category_delete(app: AppHandle, id: String) -> Result<DeleteResult> {
    let (cat, result) = db(&app, move |c| {
        let cat = categories::get(c, &id)?;
        Ok((cat, categories::delete(c, &id)?))
    })
    .await?;
    log(
        &app,
        "categories",
        "category.deleted",
        json!({ "name": cat.name, "key": cat.builtin_key, "transactions": result.transactions, "rules": result.rules }),
    );
    Ok(result)
}

// ---------- Regeln ----------

#[tauri::command]
pub async fn rules_list(app: AppHandle) -> Result<Vec<Rule>> {
    db(&app, rules::list).await
}

#[tauri::command]
pub async fn rule_save(app: AppHandle, input: RuleInput) -> Result<Rule> {
    let created = input.id.as_deref().is_none_or(str::is_empty);
    let rule = db(&app, move |c| rules::save(c, input)).await?;
    log(
        &app,
        "categories",
        if created {
            "rule.created"
        } else {
            "rule.updated"
        },
        json!({ "field": rule.field, "category": rule.category_id }),
    );
    Ok(rule)
}

#[tauri::command]
pub async fn rule_delete(app: AppHandle, id: String) -> Result<()> {
    db(&app, move |c| rules::delete(c, &id)).await?;
    log(&app, "categories", "rule.deleted", json!({}));
    Ok(())
}

#[tauri::command]
pub async fn rule_test(app: AppHandle, input: RuleInput) -> Result<RuleTest> {
    db(&app, move |c| rules::test(c, input)).await
}

/// Regeln auf alle offenen Buchungen anwenden.
#[tauri::command]
pub async fn rules_apply(app: AppHandle) -> Result<usize> {
    let changed = db(&app, rules::apply).await?;
    log(
        &app,
        "categories",
        "rules.applied",
        json!({ "changed": changed }),
    );
    Ok(changed)
}

// ---------- Buchungen ----------

#[tauri::command]
pub async fn transactions_query(app: AppHandle, filter: TxFilter) -> Result<TxPage> {
    db(&app, move |c| transactions::query(c, &filter)).await
}

#[tauri::command]
pub async fn transaction_save(app: AppHandle, input: TxInput) -> Result<Transaction> {
    let created = input.id.as_deref().is_none_or(str::is_empty);
    let tx = db(&app, move |c| transactions::save_manual(c, input)).await?;
    log(
        &app,
        "transactions",
        if created {
            "transaction.created"
        } else {
            "transaction.updated"
        },
        json!({ "date": tx.booking_date, "amount": tx.amount }),
    );
    Ok(tx)
}

#[tauri::command]
pub async fn transactions_set_category(
    app: AppHandle,
    ids: Vec<String>,
    category_id: Option<String>,
) -> Result<usize> {
    let changed = db(&app, move |c| {
        transactions::set_category(c, &ids, category_id)
    })
    .await?;
    log(
        &app,
        "transactions",
        "transaction.categorized",
        json!({ "count": changed }),
    );
    Ok(changed)
}

#[tauri::command]
pub async fn transaction_delete(app: AppHandle, id: String) -> Result<()> {
    let tx = db(&app, move |c| {
        let tx = transactions::get(c, &id)?;
        transactions::delete(c, &id)?;
        Ok(tx)
    })
    .await?;
    log(
        &app,
        "transactions",
        "transaction.deleted",
        json!({ "date": tx.booking_date, "amount": tx.amount }),
    );
    Ok(())
}

#[tauri::command]
pub async fn overview(app: AppHandle, month: String) -> Result<Overview> {
    db(&app, move |c| overview::summary(c, &month)).await
}

// ---------- Import ----------

#[tauri::command]
pub async fn import_preview(app: AppHandle, request: PreviewRequest) -> Result<Preview> {
    let (preview, pending) = db(&app, move |c| import::preview(c, &request)).await?;
    app.state::<AppState>().set_pending_import(pending);
    Ok(preview)
}

#[tauri::command]
pub async fn import_commit(
    app: AppHandle,
    preview_id: String,
    account_id: String,
    selected: Vec<usize>,
) -> Result<ImportResult> {
    let state = app.state::<AppState>();
    let pending = state
        .pending_import(&preview_id)
        .ok_or(FinoraError::ImportFormat("expired"))?;
    let meta = (pending.file_name.clone(), pending.format);
    let acc_id = account_id.clone();
    let (result, account) = db(&app, move |c| {
        let result = import::commit(c, &pending, &account_id, &selected)?;
        Ok((result, accounts::get(c, &account_id)?.name))
    })
    .await?;
    state.clear_pending_import();
    log(
        &app,
        "import",
        "import.completed",
        json!({
            "file": meta.0,
            "format": meta.1,
            "account": account,
            "accountId": acc_id,
            "imported": result.imported,
            "duplicates": result.duplicates,
            "skipped": result.skipped,
            "categorized": result.categorized,
        }),
    );
    Ok(result)
}

#[tauri::command]
pub async fn imports_history(app: AppHandle) -> Result<Vec<ImportRecord>> {
    db(&app, import::history).await
}

#[tauri::command]
pub async fn import_undo(app: AppHandle, id: String) -> Result<usize> {
    let removed = db(&app, move |c| import::undo(c, &id)).await?;
    app.state::<AppState>().log(
        Level::Warn,
        "import",
        "import.undone",
        json!({ "removed": removed }),
    );
    Ok(removed)
}
