//! Befehle für Themes, Sprachdateien und den Marketplace.
//!
//! Themes und Sprachen brauchen die Datenbank nicht (der Sperrbildschirm nutzt sie
//! schon). Nur das Erzeugen per KI liest die KI-Einstellungen und damit die
//! Datenbank; dabei gehen keine persönlichen Daten an die KI, nur die Beschreibung
//! des Nutzers bzw. die englischen Oberflächentexte.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use tauri::{AppHandle, Emitter, Manager};
use zeroize::Zeroizing;

use super::blocking;
use crate::ai::providers;
use crate::ai::settings::{self, AiSettings};
use crate::config::Config;
use crate::error::{FinoraError, Result};
use crate::extensions::marketplace::{self, Item, Kind};
use crate::extensions::themes::{self, Entry, Theme};
use crate::extensions::{ext, locales};
use crate::logbook::Level;
use crate::plugins;
use crate::state::AppState;

fn log(app: &AppHandle, level: Level, action: &str, details: Value) {
    app.state::<AppState>()
        .log(level, "extensions", action, details);
}

fn dirs(app: &AppHandle) -> (PathBuf, PathBuf, PathBuf) {
    let p = &app.state::<AppState>().paths;
    (p.themes.clone(), p.locales.clone(), p.plugins.clone())
}

/// Liest eine Datei, die der Nutzer im Öffnen-Dialog gewählt hat.
fn read_file(path: &str, max: usize) -> Result<Vec<u8>> {
    let p = Path::new(path);
    let size = fs::metadata(p)?.len();
    if size > max as u64 {
        return Err(ext("too_large", format!("{size} Bytes")));
    }
    Ok(fs::read(p)?)
}

/// Ziel im Speichern-Dialog: absoluter Pfad mit der erwarteten Endung.
pub(crate) fn save_path(path: &str, extension: &str) -> Result<PathBuf> {
    let p = PathBuf::from(path);
    let ok = p
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(extension));
    if !p.is_absolute() || !ok {
        return Err(FinoraError::Invalid("path"));
    }
    Ok(p)
}

fn reason(e: &FinoraError) -> &'static str {
    match e {
        FinoraError::Ai(r, _) | FinoraError::Extension(r, _) => r,
        other => other.code(),
    }
}

// ---------- Themes ----------

#[tauri::command]
pub async fn themes_list(app: AppHandle) -> Result<Vec<Entry>> {
    let (dir, _, _) = dirs(&app);
    blocking(move || Ok(themes::list(&dir))).await
}

/// Geprüftes Theme für die Vorschau, noch nicht installiert.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemePreview {
    pub theme: Theme,
    /// Was beim Prüfen wegfiel, z. B. `light.akzent`
    pub dropped: Vec<String>,
    /// Bereinigte Datei, so wie sie gespeichert würde
    pub json: String,
    /// Version, die schon installiert ist (gleiche Kennung)
    pub installed: Option<String>,
}

fn preview(dir: &Path, bytes: &[u8]) -> Result<ThemePreview> {
    let c = themes::check(bytes)?;
    if themes::is_builtin(&c.theme.id) {
        return Err(ext("builtin", c.theme.id.clone()));
    }
    Ok(ThemePreview {
        json: String::from_utf8_lossy(&c.theme.to_json()?).into_owned(),
        installed: themes::installed_version(dir, &c.theme.id),
        theme: c.theme,
        dropped: c.dropped,
    })
}

/// Prüft eingefügten Text (z. B. die Antwort einer KI aus dem Kopier-Prompt).
#[tauri::command]
pub async fn theme_check(app: AppHandle, text: String) -> Result<ThemePreview> {
    let (dir, _, _) = dirs(&app);
    blocking(move || preview(&dir, text.as_bytes())).await
}

/// Prüft eine Datei aus dem Öffnen-Dialog.
#[tauri::command]
pub async fn theme_check_file(app: AppHandle, path: String) -> Result<ThemePreview> {
    let (dir, _, _) = dirs(&app);
    blocking(move || preview(&dir, &read_file(&path, themes::MAX_SIZE)?)).await
}

fn install_theme(app: &AppHandle, bytes: &[u8], source: &str) -> Result<Theme> {
    let (dir, _, _) = dirs(app);
    let previous = themes::installed_version(&dir, &themes::check(bytes)?.theme.id);
    let theme = themes::install(&dir, bytes)?.theme;
    log(
        app,
        Level::Info,
        "theme.installed",
        json!({ "id": theme.id, "version": theme.version, "previous": previous, "source": source }),
    );
    Ok(theme)
}

/// Installiert ein geprüftes Theme. `source`: `file`, `text` oder `ai`.
#[tauri::command]
pub async fn theme_install(app: AppHandle, text: String, source: String) -> Result<Theme> {
    let source = match source.as_str() {
        "file" | "ai" => source,
        _ => "text".into(),
    };
    blocking(move || install_theme(&app, text.as_bytes(), &source)).await
}

/// Entfernt ein installiertes Theme und nimmt es aus dem Stapel.
#[tauri::command]
pub async fn theme_remove(app: AppHandle, id: String) -> Result<Config> {
    let (dir, _, _) = dirs(&app);
    let id2 = id.clone();
    // Den Namen fürs Logbuch merken, danach ist die Datei weg.
    let name = blocking(move || {
        let name = themes::list(&dir)
            .into_iter()
            .find(|e| e.theme.id == id2)
            .map(|e| e.theme.name);
        themes::remove(&dir, &id2).map(|()| name)
    })
    .await?;
    let state = app.state::<AppState>();
    let config = state.update_config(|c| {
        c.themes.retain(|t| *t != id);
        c.sanitize();
    })?;
    log(
        &app,
        Level::Info,
        "theme.removed",
        json!({ "id": id, "name": name }),
    );
    Ok(config)
}

/// Speichert ein Theme als Datei (Pfad aus dem Speichern-Dialog).
#[tauri::command]
pub async fn theme_export(app: AppHandle, id: String, path: String) -> Result<()> {
    let target = save_path(&path, "json")?;
    let (dir, _, _) = dirs(&app);
    let id2 = id.clone();
    blocking(move || {
        let bytes = themes::file(&dir, &id2)?;
        fs::write(&target, bytes)?;
        Ok(())
    })
    .await?;
    log(&app, Level::Info, "theme.exported", json!({ "id": id }));
    Ok(())
}

/// Anweisung für die KI bzw. den Kopier-Prompt.
fn theme_instructions(language: &str) -> String {
    format!(
        "You design colour themes for Finora, a personal finance desktop app. \
         The user describes the look they want. Create a theme that matches it, \
         looks calm and professional and is easy to read.\n\n{}\n\n\
         Write \"name\" (at most 3 words) and \"description\" (one short sentence) in the language with the code \"{language}\". \
         Choose a short lowercase \"id\" with hyphens that describes the theme. \
         For a full app theme set all keys in \"light\" and \"dark\". If the user only asks about exports (PDF/Excel), \
         leave \"light\" and \"dark\" empty and fill \"export\".",
        themes::format_help()
    )
}

fn base_theme(dir: &Path, base: Option<&str>) -> Option<Value> {
    let id = base?;
    let entry = themes::list(dir).into_iter().find(|e| e.theme.id == id)?;
    serde_json::to_value(entry.theme).ok()
}

/// Kopier-Prompt: Text für einen KI-Chat; die Antwort fügt der Nutzer wieder ein.
#[tauri::command]
pub async fn theme_prompt(
    app: AppHandle,
    description: String,
    base: Option<String>,
    language: String,
) -> Result<String> {
    let (dir, _, _) = dirs(&app);
    blocking(move || {
        let mut out = theme_instructions(&language);
        if let Some(b) = base_theme(&dir, base.as_deref()) {
            out.push_str(&format!(
                "\n\nStart from this existing theme and change it as requested (use a new id):\n{}",
                serde_json::to_string_pretty(&b)?
            ));
        }
        out.push_str(&format!(
            "\n\nThe user's wish:\n{}\n\nAnswer only with the complete theme file as JSON, without any other text.",
            description.trim()
        ));
        Ok(out)
    })
    .await
}

fn pair_list(keys: &[&str]) -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "key": { "type": "string", "enum": keys },
                "value": { "type": "string" }
            },
            "required": ["key", "value"],
            "additionalProperties": false
        }
    })
}

/// Antwortformat der KI: Listen statt Objekten mit freien Schlüsseln, weil nicht
/// jeder Anbieter solche Schemas unterstützt.
fn theme_schema() -> Value {
    let app = pair_list(&themes::APP_KEYS);
    let export = pair_list(&themes::EXPORT_KEYS);
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "string" },
            "name": { "type": "string" },
            "description": { "type": "string" },
            "light": app,
            "dark": app,
            "export": export,
            "pdf": export,
            "excel": export
        },
        "required": ["id", "name", "description", "light", "dark", "export", "pdf", "excel"],
        "additionalProperties": false
    })
}

/// Baut aus der Antwort der KI eine Theme-Datei.
fn theme_from_answer(answer: &str, language: &str) -> Result<Vec<u8>> {
    let v = crate::extensions::lenient_json(answer.as_bytes())?;
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").trim();
    let mut theme = Map::new();
    theme.insert("type".into(), json!("finora-theme"));
    theme.insert("format".into(), json!(1));
    let id: String = text("id")
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let id = id.trim_matches('-').chars().take(40).collect::<String>();
    theme.insert(
        "id".into(),
        json!(if id.len() >= 2 { id } else { "ki-theme".into() }),
    );
    theme.insert("name".into(), json!({ language: text("name") }));
    if !text("description").is_empty() {
        theme.insert(
            "description".into(),
            json!({ language: text("description") }),
        );
    }
    theme.insert("author".into(), json!("KI"));
    theme.insert("version".into(), json!("1.0.0"));
    for area in themes::AREAS {
        let mut values = Map::new();
        match v.get(area) {
            // Liste aus {key, value} (Schema) …
            Some(Value::Array(pairs)) => {
                for p in pairs {
                    if let (Some(k), Some(val)) = (
                        p.get("key").and_then(Value::as_str),
                        p.get("value").and_then(Value::as_str),
                    ) {
                        values.insert(k.to_string(), json!(val));
                    }
                }
            }
            // … oder ein Objekt, falls der Anbieter das Schema nicht kennt.
            Some(Value::Object(o)) => values.extend(o.clone()),
            _ => {}
        }
        if !values.is_empty() {
            theme.insert(area.into(), Value::Object(values));
        }
    }
    Ok(serde_json::to_vec(&Value::Object(theme))?)
}

async fn ai_setup(app: &AppHandle) -> Result<(AiSettings, Option<Zeroizing<String>>)> {
    let app = app.clone();
    blocking(move || {
        app.state::<AppState>().with_db(|c| {
            let s = settings::load(c)?;
            let key = if s.provider.needs_key() {
                settings::key(c, s.provider)?
            } else {
                None
            };
            if s.provider.needs_key() && key.is_none() {
                return Err(FinoraError::Ai("no_key", s.provider.as_str().into()));
            }
            Ok((s, key))
        })
    })
    .await
}

/// Erzeugt ein Theme mit der eingestellten KI. Gibt nur eine Vorschau zurück.
#[tauri::command]
pub async fn theme_generate(
    app: AppHandle,
    description: String,
    base: Option<String>,
    language: String,
) -> Result<ThemePreview> {
    let description = description.trim().to_string();
    if description.is_empty() || description.chars().count() > 2000 {
        return Err(FinoraError::Invalid("description"));
    }
    let language = if crate::extensions::valid_lang(&language) {
        language
    } else {
        "en".into()
    };
    let (s, key) = ai_setup(&app).await?;
    let model = s.model(s.provider);
    let (dir, _, _) = dirs(&app);
    let base_json = {
        let dir = dir.clone();
        let base = base.clone();
        blocking(move || Ok(base_theme(&dir, base.as_deref()))).await?
    };
    let payload = serde_json::to_string_pretty(&json!({
        "wish": description,
        "baseTheme": base_json,
    }))?;
    let result = providers::complete(
        &s,
        key,
        &model,
        &theme_instructions(&language),
        &payload,
        &theme_schema(),
    )
    .await
    .and_then(|answer| {
        let bytes = theme_from_answer(&answer, &language)?;
        preview(&dir, &bytes)
    });
    match &result {
        Ok(p) => log(
            &app,
            Level::Info,
            "theme.generated",
            json!({ "provider": s.provider, "model": model, "id": p.theme.id }),
        ),
        Err(e) => log(
            &app,
            Level::Warn,
            "theme.generated",
            json!({ "provider": s.provider, "model": model, "reason": reason(e) }),
        ),
    }
    result
}

// ---------- Sprachen ----------

/// Installierte Sprachen mit allen Texten (für die Oberfläche beim Start).
#[tauri::command]
pub async fn locales_list(app: AppHandle) -> Result<Vec<locales::Locale>> {
    let (_, dir, _) = dirs(&app);
    blocking(move || Ok(locales::list(&dir))).await
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocaleSummary {
    pub code: String,
    pub name: String,
    pub version: Option<String>,
    pub translated: usize,
    pub total: usize,
    pub report: locales::Report,
    pub previous: Option<String>,
}

fn install_locale(
    app: &AppHandle,
    bytes: &[u8],
    code: Option<&str>,
    source: &str,
) -> Result<locales::Locale> {
    let (_, dir, _) = dirs(app);
    let checked = locales::check(bytes, code)?;
    let previous = locales::installed_version(&dir, &checked.locale.code);
    let installed = locales::install(&dir, bytes, code)?;
    log(
        app,
        Level::Info,
        "locale.installed",
        json!({
            "code": installed.locale.code,
            "version": installed.locale.version,
            "previous": previous,
            "translated": installed.locale.translated,
            "total": installed.locale.total,
            "source": source,
        }),
    );
    Ok(installed.locale)
}

fn summary(c: locales::Checked, previous: Option<String>) -> LocaleSummary {
    LocaleSummary {
        code: c.locale.code,
        name: c.locale.name,
        version: c.locale.version,
        translated: c.locale.translated,
        total: c.locale.total,
        report: c.report,
        previous,
    }
}

/// Prüft eine Sprachdatei aus dem Öffnen-Dialog (Vorschau vor dem Installieren).
#[tauri::command]
pub async fn locale_check_file(app: AppHandle, path: String) -> Result<LocaleSummary> {
    let (_, dir, _) = dirs(&app);
    blocking(move || {
        let bytes = read_file(&path, locales::MAX_SIZE)?;
        let code = Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| crate::extensions::valid_lang(s))
            .map(str::to_string);
        let c = locales::check(&bytes, None).or_else(|e| match &code {
            Some(code) => locales::check(&bytes, Some(code)),
            None => Err(e),
        })?;
        if locales::BUILTIN.contains(&c.locale.code.as_str()) {
            return Err(ext("builtin", c.locale.code.clone()));
        }
        let previous = locales::installed_version(&dir, &c.locale.code);
        Ok(summary(c, previous))
    })
    .await
}

/// Installiert eine Sprachdatei. Ohne `meta.code` gilt der Dateiname.
#[tauri::command]
pub async fn locale_install_file(app: AppHandle, path: String) -> Result<locales::Locale> {
    blocking(move || {
        let bytes = read_file(&path, locales::MAX_SIZE)?;
        let from_name = Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| crate::extensions::valid_lang(s))
            .map(str::to_string);
        let code = match locales::check(&bytes, None) {
            Ok(_) => None,
            Err(_) => from_name,
        };
        install_locale(&app, &bytes, code.as_deref(), "file")
    })
    .await
}

/// Prüft eingefügten Text (Antwort aus dem Kopier-Prompt).
#[tauri::command]
pub async fn locale_check(app: AppHandle, text: String, code: String) -> Result<LocaleSummary> {
    let (_, dir, _) = dirs(&app);
    blocking(move || {
        let c = locales::check(text.as_bytes(), Some(&code))?;
        if locales::BUILTIN.contains(&c.locale.code.as_str()) {
            return Err(ext("builtin", c.locale.code.clone()));
        }
        let previous = locales::installed_version(&dir, &c.locale.code);
        Ok(summary(c, previous))
    })
    .await
}

#[tauri::command]
pub async fn locale_install(app: AppHandle, text: String, code: String) -> Result<locales::Locale> {
    blocking(move || install_locale(&app, text.as_bytes(), Some(&code), "text")).await
}

/// Entfernt eine installierte Sprache. War sie eingestellt, gilt wieder die Sprache des Systems.
#[tauri::command]
pub async fn locale_remove(app: AppHandle, code: String) -> Result<Config> {
    let (_, dir, _) = dirs(&app);
    let c2 = code.clone();
    let name = blocking(move || {
        let name = locales::list(&dir)
            .into_iter()
            .find(|l| l.code == c2)
            .map(|l| l.name);
        locales::remove(&dir, &c2).map(|()| name)
    })
    .await?;
    let config = app.state::<AppState>().update_config(|c| {
        if c.language.as_deref() == Some(code.as_str()) {
            c.language = None;
        }
    })?;
    log(
        &app,
        Level::Info,
        "locale.removed",
        json!({ "code": code, "name": name }),
    );
    Ok(config)
}

/// Speichert eine Sprache als Datei. `en` liefert die englische Vorlage für Übersetzer.
#[tauri::command]
pub async fn locale_export(app: AppHandle, code: String, path: String) -> Result<()> {
    let target = save_path(&path, "json")?;
    let (_, dir, _) = dirs(&app);
    let c2 = code.clone();
    blocking(move || {
        let bytes = if c2 == "en" {
            let mut dict = locales::base().clone();
            dict.insert("meta.code".into(), "en".into());
            let mut out = serde_json::to_vec_pretty(&dict)?;
            out.push(b'\n');
            out
        } else {
            locales::list(&dir)
                .into_iter()
                .find(|l| l.code == c2)
                .ok_or(FinoraError::NotFound)?
                .to_json()?
        };
        fs::write(&target, bytes)?;
        Ok(())
    })
    .await?;
    log(
        &app,
        Level::Info,
        "locale.exported",
        json!({ "code": code }),
    );
    Ok(())
}

fn check_target(code: &str, name: &str) -> Result<()> {
    if !crate::extensions::valid_lang(code) {
        return Err(ext("locale_code", code.to_string()));
    }
    if locales::BUILTIN.contains(&code) {
        return Err(ext("builtin", code.to_string()));
    }
    let n = name.trim().chars().count();
    if n == 0 || n > 40 {
        return Err(ext("locale_name", name.to_string()));
    }
    Ok(())
}

fn locale_instructions(code: &str, name: &str) -> String {
    format!(
        "You translate the user interface of Finora, a personal finance desktop app for private households, \
         from English into {name} (language code \"{code}\").\n\
         Rules:\n\
         - Keep placeholders in curly braces like {{count}} or {{name}} exactly as they are. Never translate or drop them.\n\
         - Write short, natural UI text as a native speaker would expect it in a banking app. Use the usual financial terms.\n\
         - Keys ending in \".one\" are the singular variant of the key without it.\n\
         - Keep line breaks (\\n), punctuation style and Markdown-like formatting.\n\
         - Brand names (Finora, Sparkasse, Trade Republic, Claude, Windows Hello, Touch ID) stay unchanged."
    )
}

/// Texte für die Übersetzung (ohne `meta.*`).
fn source_texts() -> Vec<(String, String)> {
    locales::base()
        .iter()
        .filter(|(k, _)| !k.starts_with("meta."))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// Kopier-Prompt für eine neue Sprache: Anweisung und alle englischen Texte.
#[tauri::command]
pub fn locale_prompt(code: String, name: String) -> Result<String> {
    check_target(&code, &name)?;
    let texts: BTreeMap<String, String> = source_texts().into_iter().collect();
    Ok(format!(
        "{}\n\nTranslate every value of the following JSON object. Keep all keys unchanged. \
         Add the key \"meta.language\" with the name of the language in itself (e.g. \"Français\") \
         and \"meta.code\" with \"{code}\". Answer only with the complete JSON object, without any other text. \
         If your answer gets cut off, I will ask you to continue.\n\n{}",
        locale_instructions(&code, name.trim()),
        serde_json::to_string_pretty(&texts)?
    ))
}

fn translation_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "translations": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "key": { "type": "string" },
                        "text": { "type": "string" }
                    },
                    "required": ["key", "text"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["translations"],
        "additionalProperties": false
    })
}

fn parse_translations(answer: &str) -> Result<Vec<(String, String)>> {
    let v = crate::extensions::lenient_json(answer.as_bytes())?;
    let list = v
        .get("translations")
        .and_then(Value::as_array)
        .ok_or_else(|| FinoraError::Ai("response", "translations fehlt".into()))?;
    Ok(list
        .iter()
        .filter_map(|t| {
            Some((
                t.get("key")?.as_str()?.to_string(),
                t.get("text")?.as_str()?.to_string(),
            ))
        })
        .collect())
}

#[derive(Clone, Serialize)]
struct Progress {
    done: usize,
    total: usize,
}

/// Wie viele Texte je Anfrage an die KI gehen.
const CHUNK: usize = 150;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GenerateLocale {
    pub code: String,
    /// Name der Sprache in ihr selbst, z. B. „Français“
    pub name: String,
}

/// Übersetzt die Oberfläche mit der eingestellten KI und installiert das Ergebnis.
/// Fortschritt kommt als Ereignis `locale-progress`. Fehlende Texte bleiben englisch.
#[tauri::command]
pub async fn locale_generate(app: AppHandle, input: GenerateLocale) -> Result<LocaleSummary> {
    let name = input.name.trim().to_string();
    let code = input.code.trim().to_lowercase();
    check_target(&code, &name)?;
    let (s, key) = ai_setup(&app).await?;
    let model = s.model(s.provider);
    let system = locale_instructions(&code, &name);
    let texts = source_texts();
    let chunks: Vec<&[(String, String)]> = texts.chunks(CHUNK).collect();
    let total = chunks.len();
    let mut dict: Map<String, Value> = Map::new();
    let mut failed = 0;
    let mut first_error = None;
    for (i, chunk) in chunks.iter().enumerate() {
        let _ = app.emit("locale-progress", Progress { done: i, total });
        let strings: Vec<Value> = chunk
            .iter()
            .map(|(k, v)| json!({ "key": k, "text": v }))
            .collect();
        let payload = serde_json::to_string(&json!({
            "targetLanguage": name,
            "code": code,
            "strings": strings,
        }))?;
        let result = providers::complete(
            &s,
            key.clone(),
            &model,
            &system,
            &payload,
            &translation_schema(),
        )
        .await
        .and_then(|a| parse_translations(&a));
        match result {
            Ok(pairs) => {
                for (k, t) in pairs {
                    if chunk.iter().any(|(ck, _)| *ck == k) {
                        dict.insert(k, Value::String(t));
                    }
                }
            }
            Err(e) => {
                failed += 1;
                let stop = matches!(
                    reason(&e),
                    "auth" | "no_key" | "quota" | "model" | "cli_missing" | "unreachable"
                );
                first_error.get_or_insert(e);
                if stop {
                    break;
                }
            }
        }
    }
    let _ = app.emit("locale-progress", Progress { done: total, total });
    if dict.len() < 10 {
        let e = first_error.unwrap_or(FinoraError::Ai("response", String::new()));
        log(
            &app,
            Level::Warn,
            "locale.generated",
            json!({ "code": code, "name": name, "provider": s.provider, "model": model, "reason": reason(&e) }),
        );
        return Err(e);
    }
    dict.insert("meta.language".into(), json!(name));
    dict.insert("meta.code".into(), json!(code));
    dict.insert("meta.version".into(), json!("1.0.0"));
    dict.insert("meta.author".into(), json!(format!("KI ({model})")));
    let bytes = serde_json::to_vec(&Value::Object(dict))?;
    let (_, dir, _) = dirs(&app);
    let previous = locales::installed_version(&dir, &code);
    let checked = blocking({
        let dir = dir.clone();
        let code = code.clone();
        move || locales::install(&dir, &bytes, Some(&code))
    })
    .await?;
    log(
        &app,
        Level::Info,
        "locale.generated",
        json!({
            "code": code,
            "name": name,
            "provider": s.provider,
            "model": model,
            "translated": checked.locale.translated,
            "total": checked.locale.total,
            "failedRequests": failed,
        }),
    );
    Ok(summary(checked, previous))
}

// ---------- Marketplace ----------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketItem {
    #[serde(flatten)]
    pub item: Item,
    /// Installierte Version (oder mitgelieferte)
    pub installed: Option<String>,
    /// Neuere Version verfügbar
    pub update: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketSource {
    pub repo: String,
    pub name: Option<String>,
    pub official: bool,
    pub items: Vec<MarketItem>,
    pub error: Option<String>,
}

fn installed_version(app: &AppHandle, kind: Kind, id: &str) -> Option<String> {
    let (themes_dir, locales_dir, plugins_dir) = dirs(app);
    match kind {
        Kind::Theme => themes::installed_version(&themes_dir, id),
        Kind::Language => {
            if locales::BUILTIN.contains(&id) {
                Some(env!("CARGO_PKG_VERSION").into())
            } else {
                locales::installed_version(&locales_dir, id)
            }
        }
        Kind::Plugin => plugins::installed_version(&plugins_dir, id),
    }
}

/// Lädt die offizielle Liste und die eigenen Quellen aus den Einstellungen.
#[tauri::command]
pub async fn marketplace_load(app: AppHandle) -> Result<Vec<MarketSource>> {
    let mut repos = vec![marketplace::OFFICIAL.to_string()];
    repos.extend(app.state::<AppState>().config().marketplace_sources);
    let handles: Vec<_> = repos
        .iter()
        .map(|r| {
            let r = r.clone();
            tauri::async_runtime::spawn(async move { marketplace::load(&r).await })
        })
        .collect();
    let mut sources = Vec::new();
    for (repo, h) in repos.iter().zip(handles) {
        let source = h.await.map_err(|e| FinoraError::Other(e.to_string()))?;
        let official = repo.eq_ignore_ascii_case(marketplace::OFFICIAL);
        let app2 = app.clone();
        let items = blocking(move || {
            Ok(source
                .items
                .into_iter()
                .map(|item| {
                    let installed = installed_version(&app2, item.kind, &item.id);
                    let update = installed
                        .as_deref()
                        .is_some_and(|v| plugins::is_newer(&item.version, v));
                    MarketItem {
                        item,
                        installed,
                        update,
                    }
                })
                .collect())
        })
        .await?;
        sources.push(MarketSource {
            repo: source.repo,
            name: source.name,
            official,
            items,
            error: source.error,
        });
    }
    let failed: Vec<&str> = sources
        .iter()
        .filter(|s| s.error.is_some())
        .map(|s| s.repo.as_str())
        .collect();
    log(
        &app,
        if failed.is_empty() {
            Level::Info
        } else {
            Level::Warn
        },
        "marketplace.loaded",
        json!({
            "sources": sources.len(),
            "items": sources.iter().map(|s| s.items.len()).sum::<usize>(),
            "failed": failed,
        }),
    );
    Ok(sources)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketInstalled {
    pub kind: Kind,
    pub id: String,
    pub version: String,
    pub previous: Option<String>,
    /// Bei Plugins: Zustand nach der Installation (aus, bis die Rechte bestätigt sind)
    pub plugin: Option<plugins::Plugin>,
}

/// Installiert oder aktualisiert einen Eintrag. Die Liste wird dafür neu geladen,
/// damit nur Einträge installiert werden, die die Quelle wirklich anbietet.
#[tauri::command]
pub async fn marketplace_install(
    app: AppHandle,
    source: String,
    kind: Kind,
    id: String,
) -> Result<MarketInstalled> {
    let config = app.state::<AppState>().config();
    let known = source.eq_ignore_ascii_case(marketplace::OFFICIAL)
        || config
            .marketplace_sources
            .iter()
            .any(|s| s.eq_ignore_ascii_case(&source));
    if !known {
        return Err(ext("not_found", source));
    }
    let loaded = marketplace::load(&source).await;
    if let Some(e) = loaded.error {
        return Err(FinoraError::Extension("marketplace_format", e));
    }
    let item = loaded
        .items
        .into_iter()
        .find(|i| i.kind == kind && i.id == id)
        .ok_or_else(|| ext("not_found", id.clone()))?;
    let result = async {
        let bytes = marketplace::download(&item).await?;
        let previous = installed_version(&app, kind, &item.id);
        let app2 = app.clone();
        let item2 = item.clone();
        let plugin = blocking(move || -> Result<Option<plugins::Plugin>> {
            let (themes_dir, locales_dir, plugins_dir) = dirs(&app2);
            match item2.kind {
                Kind::Theme => {
                    // Erst prüfen, dann schreiben: ein falsch beschriftetes Theme
                    // darf kein anderes installiertes Theme überschreiben.
                    if themes::check(&bytes)?.theme.id != item2.id {
                        return Err(ext("marketplace_format", "Kennung passt nicht"));
                    }
                    themes::install(&themes_dir, &bytes)?;
                    Ok(None)
                }
                Kind::Language => {
                    locales::install(&locales_dir, &bytes, Some(&item2.id))?;
                    Ok(None)
                }
                Kind::Plugin => {
                    let m = plugins::manifest::read(&bytes)?;
                    if m.id != item2.id {
                        return Err(ext("marketplace_format", "Kennung passt nicht"));
                    }
                    let installed = app2
                        .state::<AppState>()
                        .with_db(|c| plugins::install(c, &plugins_dir, &bytes))?;
                    Ok(Some(installed.plugin))
                }
            }
        })
        .await?;
        Ok::<_, FinoraError>(MarketInstalled {
            kind,
            id: item.id.clone(),
            version: item.version.clone(),
            previous,
            plugin,
        })
    }
    .await;
    match &result {
        Ok(r) => log(
            &app,
            Level::Info,
            "marketplace.installed",
            json!({
                "kind": kind.as_str(),
                "id": r.id,
                "version": r.version,
                "previous": r.previous,
                "source": source,
            }),
        ),
        Err(e) => log(
            &app,
            Level::Warn,
            "marketplace.failed",
            json!({ "kind": kind.as_str(), "id": id, "source": source, "reason": reason(e) }),
        ),
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ai_answer_becomes_valid_theme() {
        let answer = r##"{"id":"Mein Meer!","name":"Meer","description":"Blau und ruhig",
            "light":[{"key":"accent","value":"#0b5cad"},{"key":"bg","value":"#f4f8fb"}],
            "dark":[],"export":[{"key":"chart-1","value":"#0b5cad"}],"pdf":[],"excel":[]}"##;
        let bytes = theme_from_answer(answer, "de").unwrap();
        let c = themes::check(&bytes).unwrap();
        assert_eq!(c.theme.id, "mein-meer");
        assert_eq!(c.theme.name.get("de"), "Meer");
        assert_eq!(c.theme.light["accent"], "#0b5cad");
        assert!(c.theme.dark.is_empty());
        assert_eq!(c.theme.export["chart-1"], "#0b5cad");
    }

    #[test]
    fn ai_answer_with_objects_is_accepted() {
        let answer = r##"Hier ist es: {"id":"x","name":"Nacht","description":"",
            "dark":{"accent":"#7aa2ff"}}"##;
        let c = themes::check(&theme_from_answer(answer, "en").unwrap()).unwrap();
        assert_eq!(c.theme.id, "ki-theme");
        assert_eq!(c.theme.dark["accent"], "#7aa2ff");
    }

    #[test]
    fn translations_are_parsed() {
        let pairs =
            parse_translations(r#"{"translations":[{"key":"a","text":"b"},{"key":1}]}"#).unwrap();
        assert_eq!(pairs, vec![("a".to_string(), "b".to_string())]);
        assert!(parse_translations("{}").is_err());
    }

    #[test]
    fn locale_prompt_contains_all_texts_but_no_meta() {
        let p = locale_prompt("fr".into(), "Français".into()).unwrap();
        assert!(p.contains("\"common.save\""));
        assert!(!p.contains("\"meta.language\": \"English\""));
        assert!(locale_prompt("de".into(), "Deutsch".into()).is_err());
        assert!(locale_prompt("fr".into(), " ".into()).is_err());
    }

    #[test]
    fn save_path_needs_absolute_json() {
        assert!(save_path("theme.json", "json").is_err());
        assert!(save_path("/tmp/theme.txt", "json").is_err());
        assert!(save_path("/tmp/theme.JSON", "json").is_ok());
    }
}
