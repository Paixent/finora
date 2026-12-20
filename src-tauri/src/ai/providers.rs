//! Anbindung der KI-Anbieter. Jede Anfrage besteht aus der festen Anweisung
//! (`SYSTEM_PROMPT`) und einer Nachricht mit den anonymisierten Buchungen; die
//! Antwort ist JSON im Format von [`Answer`].

use std::time::Duration;

use anthropic::types::beta::messages::{
    BetaEffortLevel, BetaFallbacksParam, BetaJsonOutputFormat, BetaMessageParam, BetaOutputConfig,
    BetaStopReason, MessageCreateParams,
};
use anthropic::{ApiErrorKind, CallError};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::claude_code;
use super::settings::{AiSettings, Provider};
use super::suggest::{Answer, SYSTEM_PROMPT, answer_schema, parse_answer};
use crate::error::{FinoraError, Result};

const USER_AGENT: &str = concat!("Finora/", env!("CARGO_PKG_VERSION"));
/// Antworten auf 60 Posten sind kurz; großzügig, falls das Modell vorher nachdenkt.
const MAX_TOKENS: i64 = 16_000;
/// Übersetzungen und Themes sind länger.
const LONG_MAX_TOKENS: i64 = 32_000;

fn ai(reason: &'static str, msg: impl Into<String>) -> FinoraError {
    FinoraError::Ai(reason, msg.into())
}

/// Stellt eine Anfrage an den eingestellten Anbieter.
pub async fn ask(
    settings: &AiSettings,
    key: Option<Zeroizing<String>>,
    model: &str,
    payload: &str,
) -> Result<Answer> {
    let provider = settings.provider;
    let need_key = || {
        key.clone().filter(|k| !k.is_empty()).ok_or_else(|| {
            ai(
                "no_key",
                format!("kein API-Schlüssel für {}", provider.as_str()),
            )
        })
    };
    match provider {
        Provider::Claude => claude(&need_key()?, model, payload).await,
        _ => parse_answer(
            &complete(
                settings,
                key,
                model,
                SYSTEM_PROMPT,
                payload,
                &answer_schema(),
            )
            .await?,
        ),
    }
}

/// Allgemeine Anfrage mit JSON-Antwort nach `schema` (für Themes und Übersetzungen).
/// Gibt den Antworttext zurück; das Prüfen übernimmt der Aufrufer.
pub async fn complete(
    settings: &AiSettings,
    key: Option<Zeroizing<String>>,
    model: &str,
    system: &str,
    payload: &str,
    schema: &Value,
) -> Result<String> {
    let provider = settings.provider;
    let need_key = || {
        key.clone().filter(|k| !k.is_empty()).ok_or_else(|| {
            ai(
                "no_key",
                format!("kein API-Schlüssel für {}", provider.as_str()),
            )
        })
    };
    match provider {
        Provider::Claude => claude_json(&need_key()?, model, system, payload, schema).await,
        Provider::Openai => {
            chat_completions(
                "https://api.openai.com/v1/chat/completions",
                &need_key()?,
                model,
                system,
                payload,
                json!({
                    "type": "json_schema",
                    "json_schema": { "name": "answer", "strict": true, "schema": schema }
                }),
            )
            .await
        }
        Provider::Mistral => {
            chat_completions(
                "https://api.mistral.ai/v1/chat/completions",
                &need_key()?,
                model,
                system,
                payload,
                json!({ "type": "json_object" }),
            )
            .await
        }
        Provider::Gemini => gemini(&need_key()?, model, system, payload, schema).await,
        Provider::Ollama => ollama(&settings.ollama_url, model, system, payload, schema).await,
        Provider::ClaudeCode => {
            let path = settings.claude_code_path.clone();
            let model = model.to_string();
            let system = system.to_string();
            let payload = payload.to_string();
            let schema = schema.clone();
            tauri::async_runtime::spawn_blocking(move || {
                claude_code::run_with_schema(&path, &model, &system, &payload, &schema)
            })
            .await
            .map_err(|e| ai("cli_failed", e.to_string()))?
        }
    }
}

// ---------- Claude (offizielle Rust-Bibliothek von Anthropic) ----------

/// Modelle, für die Anthropic eine automatische Ausweichlösung anbietet, falls das
/// Modell eine Anfrage ablehnt (dann antwortet ein anderes Claude-Modell).
fn supports_fallback(model: &str) -> bool {
    ["claude-opus-5", "claude-sonnet-5-5", "claude-fable-5"]
        .iter()
        .any(|p| model.starts_with(p))
}

async fn claude(key: &str, model: &str, payload: &str) -> Result<Answer> {
    let client = anthropic::Client::builder()
        .api_key(key)
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|e| ai("request", e.to_string()))?;
    let mut params = MessageCreateParams::new(model, [BetaMessageParam::user(payload)], MAX_TOKENS)
        .system(SYSTEM_PROMPT)
        // Zuordnen ist eine einfache Aufgabe: wenig Nachdenken genügt und spart Kosten.
        .output_config(BetaOutputConfig::new().effort(BetaEffortLevel::Low));
    if supports_fallback(model) {
        params = params
            .add_beta("server-side-fallback-2026-07-01")
            .fallbacks(BetaFallbacksParam::Default);
    }
    let reply = client
        .beta()
        .messages()
        .parse::<Answer>(params)
        .await
        .map_err(claude_error)?;
    reply.parsed_output.map_err(|e| {
        let text = e.to_string();
        if text.contains("refused") {
            ai("refused", text)
        } else {
            ai("response", text)
        }
    })
}

/// Claude mit freiem JSON-Schema (ohne festen Rust-Typ).
async fn claude_json(
    key: &str,
    model: &str,
    system: &str,
    payload: &str,
    schema: &Value,
) -> Result<String> {
    let client = anthropic::Client::builder()
        .api_key(key)
        .timeout(Duration::from_secs(300))
        .build()
        .map_err(|e| ai("request", e.to_string()))?;
    let mut params =
        MessageCreateParams::new(model, [BetaMessageParam::user(payload)], LONG_MAX_TOKENS)
            .system(system)
            .output_config(
                BetaOutputConfig::new()
                    .effort(BetaEffortLevel::Low)
                    .format(BetaJsonOutputFormat::new(schema.clone())),
            );
    if supports_fallback(model) {
        params = params
            .add_beta("server-side-fallback-2026-07-01")
            .fallbacks(BetaFallbacksParam::Default);
    }
    let reply = client
        .beta()
        .messages()
        .create(params)
        .await
        .map_err(claude_error)?;
    match reply.stop_reason {
        Some(BetaStopReason::MaxTokens) => {
            return Err(ai("response", "Antwort abgeschnitten (max_tokens)"));
        }
        Some(ref r) if format!("{r:?}").to_lowercase().contains("refusal") => {
            return Err(ai("refused", "refusal"));
        }
        _ => {}
    }
    let text = reply.text();
    if text.trim().is_empty() {
        return Err(ai("response", "leere Antwort"));
    }
    Ok(text)
}

fn claude_error(e: CallError) -> FinoraError {
    let msg = e.to_string();
    match &e {
        CallError::Api(api) => match api.kind() {
            ApiErrorKind::Authentication | ApiErrorKind::PermissionDenied => ai("auth", msg),
            ApiErrorKind::RateLimit => ai("rate_limit", msg),
            ApiErrorKind::PaymentRequired => ai("quota", msg),
            ApiErrorKind::NotFound => ai("model", msg),
            ApiErrorKind::Overloaded
            | ApiErrorKind::ServiceUnavailable
            | ApiErrorKind::InternalServerError
            | ApiErrorKind::GatewayTimeout => ai("server", msg),
            _ => ai("request", msg),
        },
        CallError::Timeout(_) => ai("timeout", msg),
        CallError::Connection(_) => ai("unreachable", msg),
        _ => ai("request", msg),
    }
}

// ---------- HTTP-Anbieter ----------

fn http(timeout: Duration) -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(timeout)
        .connect_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| ai("request", e.to_string()))
}

fn send_error(e: reqwest::Error) -> FinoraError {
    if e.is_timeout() {
        ai("timeout", e.to_string())
    } else {
        ai("unreachable", e.to_string())
    }
}

/// Fehlermeldung aus der Antwort eines Anbieters (`{"error": {"message": …}}`).
fn error_message(body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let msg = v["error"]["message"]
        .as_str()
        .or_else(|| v["error"].as_str())
        .or_else(|| v["message"].as_str())
        .unwrap_or(body);
    msg.chars().take(500).collect()
}

/// Ordnet einen HTTP-Fehler einem Grund zu.
fn status_error(status: u16, body: &str) -> FinoraError {
    let msg = format!("HTTP {status}: {}", error_message(body));
    let lower = msg.to_lowercase();
    match status {
        401 | 403 => ai("auth", msg),
        400 if lower.contains("api key") || lower.contains("api_key") => ai("auth", msg),
        402 => ai("quota", msg),
        429 if lower.contains("quota") || lower.contains("billing") => ai("quota", msg),
        429 => ai("rate_limit", msg),
        404 => ai("model", msg),
        500..=599 => ai("server", msg),
        _ => ai("request", msg),
    }
}

async fn post_json(
    client: &reqwest::Client,
    url: &str,
    headers: &[(&str, &str)],
    body: &Value,
) -> Result<Value> {
    let mut req = client
        .post(url)
        .header("content-type", "application/json")
        .body(serde_json::to_vec(body)?);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let res = req.send().await.map_err(send_error)?;
    let status = res.status().as_u16();
    let text = res.text().await.map_err(send_error)?;
    if !(200..300).contains(&status) {
        return Err(status_error(status, &text));
    }
    serde_json::from_str(&text).map_err(|e| ai("response", e.to_string()))
}

/// OpenAI und Mistral (gleiches Format „Chat Completions“).
async fn chat_completions(
    url: &str,
    key: &str,
    model: &str,
    system: &str,
    payload: &str,
    response_format: Value,
) -> Result<String> {
    let client = http(Duration::from_secs(300))?;
    let auth = format!("Bearer {key}");
    let body = json!({
        "model": model,
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": payload }
        ],
        "response_format": response_format
    });
    let v = post_json(&client, url, &[("authorization", &auth)], &body).await?;
    let msg = &v["choices"][0]["message"];
    if let Some(refusal) = msg["refusal"].as_str() {
        return Err(ai("refused", refusal.to_string()));
    }
    if v["choices"][0]["finish_reason"] == "length" {
        return Err(ai(
            "response",
            "Antwort abgeschnitten (finish_reason length)",
        ));
    }
    msg["content"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| ai("response", "leere Antwort"))
}

async fn gemini(
    key: &str,
    model: &str,
    system: &str,
    payload: &str,
    schema: &Value,
) -> Result<String> {
    let client = http(Duration::from_secs(300))?;
    let url = format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
        model.trim_start_matches("models/")
    );
    let body = |with_schema: bool| {
        let mut config = json!({ "responseMimeType": "application/json" });
        if with_schema {
            config["responseJsonSchema"] = schema.clone();
        }
        json!({
            "systemInstruction": { "parts": [{ "text": system }] },
            "contents": [{ "role": "user", "parts": [{ "text": payload }] }],
            "generationConfig": config
        })
    };
    let headers = [("x-goog-api-key", key)];
    let v = match post_json(&client, &url, &headers, &body(true)).await {
        // Ältere Modelle kennen das Schema-Feld nicht: dann nur JSON verlangen.
        Err(FinoraError::Ai("request", m)) if m.contains("responseJsonSchema") => {
            post_json(&client, &url, &headers, &body(false)).await?
        }
        other => other?,
    };
    if let Some(reason) = v["promptFeedback"]["blockReason"].as_str() {
        return Err(ai("refused", reason.to_string()));
    }
    let cand = &v["candidates"][0];
    if cand["finishReason"] == "SAFETY" {
        return Err(ai("refused", "SAFETY"));
    }
    let text: String = cand["content"]["parts"]
        .as_array()
        .map(|parts| parts.iter().filter_map(|p| p["text"].as_str()).collect())
        .unwrap_or_default();
    if text.trim().is_empty() {
        return Err(ai("response", "leere Antwort"));
    }
    Ok(text)
}

/// Installierte Ollama-Modelle (`/api/tags`).
pub async fn ollama_models(base: &str) -> Result<Vec<String>> {
    let client = http(Duration::from_secs(10))?;
    let res = client
        .get(format!("{base}/api/tags"))
        .send()
        .await
        .map_err(send_error)?;
    let status = res.status().as_u16();
    let text = res.text().await.map_err(send_error)?;
    if status != 200 {
        return Err(status_error(status, &text));
    }
    let v: Value = serde_json::from_str(&text).map_err(|e| ai("response", e.to_string()))?;
    Ok(v["models"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| m["name"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default())
}

async fn ollama(
    base: &str,
    model: &str,
    system: &str,
    payload: &str,
    schema: &Value,
) -> Result<String> {
    let model = if model.is_empty() {
        ollama_models(base)
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| ai("model", "in Ollama ist kein Modell installiert"))?
    } else {
        model.to_string()
    };
    // Lokale Modelle können auf schwächeren Rechnern lange brauchen.
    let client = http(Duration::from_secs(600))?;
    let body = json!({
        "model": model,
        "stream": false,
        "format": schema,
        "options": { "temperature": 0 },
        "messages": [
            { "role": "system", "content": system },
            { "role": "user", "content": payload }
        ]
    });
    let v = post_json(&client, &format!("{base}/api/chat"), &[], &body).await?;
    v["message"]["content"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| ai("response", "leere Antwort"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_http_errors() {
        let reason = |s, b| match status_error(s, b) {
            FinoraError::Ai(r, _) => r,
            _ => "",
        };
        assert_eq!(reason(401, "{}"), "auth");
        assert_eq!(
            reason(400, r#"{"error":{"message":"API key not valid"}}"#),
            "auth"
        );
        assert_eq!(
            reason(
                429,
                r#"{"error":{"message":"You exceeded your current quota"}}"#
            ),
            "quota"
        );
        assert_eq!(reason(429, "{}"), "rate_limit");
        assert_eq!(reason(404, "{}"), "model");
        assert_eq!(reason(503, "{}"), "server");
        assert_eq!(
            error_message(r#"{"error":"model 'x' not found"}"#),
            "model 'x' not found"
        );
    }

    #[test]
    fn fallback_only_where_offered() {
        assert!(supports_fallback("claude-opus-5-5"));
        assert!(supports_fallback("claude-sonnet-5-5"));
        assert!(!supports_fallback("claude-haiku-5-5"));
        assert!(!supports_fallback("claude-opus-4-8"));
    }
}
