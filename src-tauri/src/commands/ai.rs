//! Befehle für den KI-Modus: Einstellungen, Verbindungstest, Vorschau, Senden, Übernehmen.

use std::time::Instant;

use serde::Serialize;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use zeroize::Zeroizing;

use super::blocking;
use crate::ai::claude_code;
use crate::ai::providers;
use crate::ai::settings::{self, AiSettings, AiSettingsView, Provider};
use crate::ai::suggest::{self, ApplyInput, ApplyResult, PrepareInput, Preview, Suggestion};
use crate::error::{FinoraError, Result};
use crate::logbook::Level;
use crate::state::AppState;

async fn db<T: Send + 'static>(
    app: &AppHandle,
    f: impl FnOnce(&rusqlite::Connection) -> Result<T> + Send + 'static,
) -> Result<T> {
    let app = app.clone();
    blocking(move || app.state::<AppState>().with_db(f)).await
}

fn log(app: &AppHandle, level: Level, action: &str, details: serde_json::Value) {
    app.state::<AppState>().log(level, "ai", action, details);
}

fn reason(e: &FinoraError) -> &'static str {
    match e {
        FinoraError::Ai(r, _) => r,
        other => other.code(),
    }
}

#[tauri::command]
pub async fn ai_settings(app: AppHandle) -> Result<AiSettingsView> {
    db(&app, settings::view).await
}

#[tauri::command]
pub async fn ai_settings_save(app: AppHandle, settings: AiSettings) -> Result<AiSettingsView> {
    let (changed, view) = db(&app, move |c| {
        let before = settings::load(c)?;
        let saved = settings::save(c, settings)?;
        Ok((saved.changed_fields(&before), settings::view(c)?))
    })
    .await?;
    if !changed.is_empty() {
        log(
            &app,
            Level::Info,
            "ai.settings_changed",
            json!({ "fields": changed, "enabled": view.settings.enabled, "provider": view.settings.provider }),
        );
    }
    Ok(view)
}

#[tauri::command]
pub async fn ai_key_save(
    app: AppHandle,
    provider: Provider,
    key: Option<String>,
) -> Result<AiSettingsView> {
    let key = key.map(Zeroizing::new);
    let removed = key.as_deref().is_none_or(|k| k.trim().is_empty());
    let view = db(&app, move |c| {
        settings::set_key(c, provider, key.as_deref().map(String::as_str))?;
        settings::view(c)
    })
    .await?;
    log(
        &app,
        Level::Info,
        if removed {
            "ai.key_removed"
        } else {
            "ai.key_saved"
        },
        json!({ "provider": provider }),
    );
    Ok(view)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeResult {
    pub available: bool,
    /// z. B. Version und Pfad von Claude Code
    pub detail: Option<String>,
    /// Installierte Modelle (Ollama)
    pub models: Vec<String>,
}

/// Prüft ohne Anfrage an ein Modell, ob ein Anbieter erreichbar ist.
#[tauri::command]
pub async fn ai_probe(app: AppHandle, provider: Provider) -> Result<ProbeResult> {
    let s = db(&app, settings::load).await?;
    match provider {
        Provider::Ollama => {
            let models = providers::ollama_models(&s.ollama_url).await?;
            Ok(ProbeResult {
                available: true,
                detail: None,
                models,
            })
        }
        Provider::ClaudeCode => {
            let path = s.claude_code_path.clone();
            let p = blocking(move || claude_code::probe(&path)).await?;
            Ok(ProbeResult {
                available: true,
                detail: Some(format!("{} · {}", p.version, p.path)),
                models: Vec::new(),
            })
        }
        _ => {
            let has_key = db(&app, move |c| Ok(settings::key(c, provider)?.is_some())).await?;
            Ok(ProbeResult {
                available: has_key,
                detail: None,
                models: Vec::new(),
            })
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestResult {
    pub provider: Provider,
    pub model: String,
    pub duration_ms: u128,
    /// Hat die KI die Beispielbuchung richtig zugeordnet?
    pub correct: bool,
}

/// Erfundene Beispielbuchung für den Verbindungstest (keine echten Daten).
const TEST_PAYLOAD: &str = r#"{
  "categories": [
    { "id": "c1", "name": "Lebensmittel", "kind": "expense" },
    { "id": "c2", "name": "Gehalt", "kind": "income" }
  ],
  "transactions": [
    { "item": 1, "counterparty": "REWE Markt GmbH", "purpose": "Kartenzahlung", "amount": -23.45 }
  ]
}"#;

async fn load_for(
    app: &AppHandle,
    provider: Option<Provider>,
) -> Result<(AiSettings, Option<Zeroizing<String>>)> {
    db(app, move |c| {
        let mut s = settings::load(c)?;
        if let Some(p) = provider {
            s.provider = p;
        }
        let key = if s.provider.needs_key() {
            settings::key(c, s.provider)?
        } else {
            None
        };
        Ok((s, key))
    })
    .await
}

#[tauri::command]
pub async fn ai_test(app: AppHandle) -> Result<TestResult> {
    let (s, key) = load_for(&app, None).await?;
    let model = s.model(s.provider);
    let start = Instant::now();
    match providers::ask(&s, key, &model, TEST_PAYLOAD).await {
        Ok(answer) => {
            let correct = answer
                .suggestions
                .iter()
                .any(|a| a.item == 1 && a.category.trim() == "c1");
            let result = TestResult {
                provider: s.provider,
                model,
                duration_ms: start.elapsed().as_millis(),
                correct,
            };
            log(
                &app,
                Level::Info,
                "ai.tested",
                json!({ "provider": result.provider, "model": result.model, "ok": true }),
            );
            Ok(result)
        }
        Err(e) => {
            log(
                &app,
                Level::Warn,
                "ai.tested",
                json!({ "provider": s.provider, "model": model, "ok": false, "reason": reason(&e) }),
            );
            Err(e)
        }
    }
}

/// Baut die Vorschau: was genau an die KI ginge.
#[tauri::command]
pub async fn ai_prepare(app: AppHandle, input: PrepareInput) -> Result<Preview> {
    let (preview, pending) = db(&app, move |c| {
        let s = settings::load(c)?;
        if s.provider.needs_key() && settings::key(c, s.provider)?.is_none() {
            return Err(FinoraError::Ai("no_key", s.provider.as_str().into()));
        }
        suggest::prepare(c, &s, &input)
    })
    .await?;
    app.state::<AppState>().set_pending_ai(pending);
    Ok(preview)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunResult {
    pub suggestions: Vec<Suggestion>,
    /// Anfragen, die fehlgeschlagen sind (ihre Posten haben keinen Vorschlag)
    pub failed: usize,
    pub requests: usize,
    /// Grund des ersten Fehlers, falls einer auftrat
    pub error: Option<FinoraError>,
    pub duration_ms: u128,
}

#[derive(Clone, Serialize)]
struct Progress {
    done: usize,
    total: usize,
}

/// Sendet die gezeigte Vorschau und prüft die Antworten.
#[tauri::command]
pub async fn ai_run(app: AppHandle, id: String) -> Result<RunResult> {
    let pending = app
        .state::<AppState>()
        .pending_ai(&id)
        .ok_or(FinoraError::Ai(
            "expired",
            "Vorschau ist nicht mehr aktuell".into(),
        ))?;
    let (s, key) = load_for(&app, Some(pending.provider)).await?;
    let start = Instant::now();
    let total = pending.payloads.len();
    let mut answers = Vec::new();
    let mut failed = 0;
    let mut first_error = None;
    for (i, payload) in pending.payloads.iter().enumerate() {
        let _ = app.emit("ai-progress", Progress { done: i, total });
        match providers::ask(&s, key.clone(), &pending.model, payload).await {
            Ok(a) => answers.extend(a.suggestions),
            Err(e) => {
                failed += 1;
                // Ohne gültigen Schlüssel o. Ä. lohnt der Rest nicht.
                let stop = matches!(
                    reason(&e),
                    "auth" | "no_key" | "quota" | "model" | "cli_missing" | "unreachable"
                );
                first_error.get_or_insert(e);
                if stop {
                    failed += total - i - 1;
                    break;
                }
            }
        }
    }
    let _ = app.emit("ai-progress", Progress { done: total, total });
    let duration_ms = start.elapsed().as_millis();
    if failed == total {
        let e = first_error.unwrap_or(FinoraError::Ai("response", String::new()));
        log(
            &app,
            Level::Warn,
            "ai.failed",
            json!({ "provider": pending.provider, "model": pending.model, "reason": reason(&e) }),
        );
        return Err(e);
    }
    let suggestions = suggest::interpret(&pending, &answers);
    log(
        &app,
        Level::Info,
        "ai.request",
        json!({
            "provider": pending.provider,
            "model": pending.model,
            "items": suggestions.len(),
            "transactions": suggestions.iter().map(|s| s.ids.len()).sum::<usize>(),
            "requests": total,
            "failed": failed,
        }),
    );
    app.state::<AppState>().clear_pending_ai();
    Ok(RunResult {
        suggestions,
        failed,
        requests: total,
        error: first_error,
        duration_ms,
    })
}

#[tauri::command]
pub async fn ai_apply(app: AppHandle, input: ApplyInput) -> Result<ApplyResult> {
    let result = db(&app, move |c| suggest::apply(c, input)).await?;
    log(
        &app,
        Level::Info,
        "ai.applied",
        json!({ "transactions": result.transactions, "rules": result.rules, "byRules": result.by_rules }),
    );
    Ok(result)
}
