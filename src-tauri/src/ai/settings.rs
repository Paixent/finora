//! KI-Einstellungen. Sie liegen in der verschlüsselten Datenbank (Tabelle `meta`),
//! weil API-Schlüssel und die Liste privater Namen dazugehören.

use std::collections::BTreeMap;

use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::db::{get_meta, set_meta};
use crate::error::{FinoraError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    /// Claude über die API von Anthropic (eigener API-Schlüssel)
    Claude,
    /// Claude Code im Terminal (nutzt die Anmeldung bzw. das Abo von Claude Code)
    ClaudeCode,
    /// ChatGPT-Modelle über die API von OpenAI
    Openai,
    Gemini,
    Mistral,
    /// Lokale Modelle über Ollama: nichts verlässt den Rechner
    Ollama,
}

impl Provider {
    pub const ALL: [Provider; 6] = [
        Self::Claude,
        Self::ClaudeCode,
        Self::Openai,
        Self::Gemini,
        Self::Mistral,
        Self::Ollama,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::ClaudeCode => "claude_code",
            Self::Openai => "openai",
            Self::Gemini => "gemini",
            Self::Mistral => "mistral",
            Self::Ollama => "ollama",
        }
    }

    /// Modell, wenn der Nutzer keines einträgt. Leer = Standard des Programms bzw.
    /// (bei Ollama) das erste installierte Modell.
    pub fn default_model(self) -> &'static str {
        match self {
            Self::Claude => "claude-opus-5-5",
            Self::ClaudeCode => "",
            Self::Openai => "gpt-6-luna",
            Self::Gemini => "gemini-3.6-flash",
            Self::Mistral => "mistral-large-latest",
            Self::Ollama => "",
        }
    }

    /// Braucht der Anbieter einen API-Schlüssel?
    pub fn needs_key(self) -> bool {
        matches!(
            self,
            Self::Claude | Self::Openai | Self::Gemini | Self::Mistral
        )
    }

    fn key_name(self) -> String {
        format!("ai_key_{}", self.as_str())
    }
}

pub const DEFAULT_OLLAMA_URL: &str = "http://127.0.0.1:11434";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AiSettings {
    /// KI-Modus an: Buchungen ohne Kategorie können per KI zugeordnet werden.
    pub enabled: bool,
    pub provider: Provider,
    /// Gewähltes Modell je Anbieter (fehlt oder leer = Standard).
    pub models: BTreeMap<Provider, String>,
    pub ollama_url: String,
    /// Pfad zu `claude`, falls die automatische Suche ihn nicht findet.
    pub claude_code_path: String,
    /// Beträge mitsenden (hilft der KI, z. B. Gehalt von Erstattung zu unterscheiden).
    pub send_amounts: bool,
    /// Empfänger, die wie Namen von Privatpersonen aussehen, durch `[Person]` ersetzen.
    pub hide_people: bool,
    /// Namen, die immer ersetzt werden (z. B. der eigene Name, Familie).
    pub private_names: Vec<String>,
    /// Eigene Zuordnungen als Beispiele mitsenden, damit die KI daraus lernt.
    pub learn: bool,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            provider: Provider::Claude,
            models: BTreeMap::new(),
            ollama_url: DEFAULT_OLLAMA_URL.into(),
            claude_code_path: String::new(),
            send_amounts: true,
            hide_people: true,
            private_names: Vec::new(),
            learn: true,
        }
    }
}

impl AiSettings {
    pub fn model(&self, provider: Provider) -> String {
        self.models
            .get(&provider)
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| provider.default_model().to_string())
    }

    /// Bereinigt Eingaben (Leerzeichen, leere Namen, doppelte Namen).
    fn cleaned(mut self) -> Result<Self> {
        self.ollama_url = self.ollama_url.trim().trim_end_matches('/').to_string();
        if self.ollama_url.is_empty() {
            self.ollama_url = DEFAULT_OLLAMA_URL.into();
        }
        if !(self.ollama_url.starts_with("http://") || self.ollama_url.starts_with("https://")) {
            return Err(FinoraError::Invalid("ollama_url"));
        }
        self.claude_code_path = self.claude_code_path.trim().to_string();
        let mut names: Vec<String> = Vec::new();
        for n in self.private_names {
            let n = n.trim().to_string();
            if !n.is_empty() && !names.iter().any(|m| m.eq_ignore_ascii_case(&n)) {
                names.push(n);
            }
        }
        self.private_names = names;
        self.models.retain(|_, m| !m.trim().is_empty());
        for m in self.models.values_mut() {
            *m = m.trim().to_string();
        }
        Ok(self)
    }

    /// Namen der Felder, die sich gegenüber `other` unterscheiden (für das Logbuch).
    pub fn changed_fields(&self, other: &AiSettings) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.enabled != other.enabled {
            out.push("enabled");
        }
        if self.provider != other.provider {
            out.push("provider");
        }
        if self.models != other.models {
            out.push("models");
        }
        if self.ollama_url != other.ollama_url {
            out.push("ollamaUrl");
        }
        if self.claude_code_path != other.claude_code_path {
            out.push("claudeCodePath");
        }
        if self.send_amounts != other.send_amounts {
            out.push("sendAmounts");
        }
        if self.hide_people != other.hide_people {
            out.push("hidePeople");
        }
        if self.private_names != other.private_names {
            out.push("privateNames");
        }
        if self.learn != other.learn {
            out.push("learn");
        }
        out
    }
}

/// Was die Oberfläche zu sehen bekommt: Einstellungen und je Anbieter nur das Ende
/// des gespeicherten Schlüssels, nie den Schlüssel selbst.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiSettingsView {
    pub settings: AiSettings,
    pub keys: BTreeMap<Provider, String>,
    pub default_models: BTreeMap<Provider, &'static str>,
}

const SETTINGS_KEY: &str = "ai_settings";

pub fn load(conn: &Connection) -> Result<AiSettings> {
    Ok(get_meta(conn, SETTINGS_KEY)?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default())
}

pub fn save(conn: &Connection, settings: AiSettings) -> Result<AiSettings> {
    let settings = settings.cleaned()?;
    set_meta(conn, SETTINGS_KEY, &serde_json::to_string(&settings)?)?;
    Ok(settings)
}

pub fn key(conn: &Connection, provider: Provider) -> Result<Option<Zeroizing<String>>> {
    Ok(get_meta(conn, &provider.key_name())?
        .filter(|k| !k.is_empty())
        .map(Zeroizing::new))
}

/// Speichert (oder mit `None` löscht) den API-Schlüssel eines Anbieters.
pub fn set_key(conn: &Connection, provider: Provider, key: Option<&str>) -> Result<()> {
    if !provider.needs_key() {
        return Err(FinoraError::Invalid("provider"));
    }
    match key.map(str::trim).filter(|k| !k.is_empty()) {
        Some(k) => {
            if k.chars().any(|c| c.is_whitespace() || c.is_control()) || k.len() > 400 {
                return Err(FinoraError::Invalid("key"));
            }
            set_meta(conn, &provider.key_name(), k)
        }
        None => {
            conn.execute(
                "DELETE FROM meta WHERE key = ?1",
                params![provider.key_name()],
            )?;
            Ok(())
        }
    }
}

/// Letzte vier Zeichen, z. B. `…x7Qa`.
fn hint(key: &str) -> String {
    let tail: String = key
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("…{tail}")
}

pub fn view(conn: &Connection) -> Result<AiSettingsView> {
    let mut keys = BTreeMap::new();
    for p in Provider::ALL.into_iter().filter(|p| p.needs_key()) {
        if let Some(k) = key(conn, p)? {
            keys.insert(p, hint(&k));
        }
    }
    Ok(AiSettingsView {
        settings: load(conn)?,
        keys,
        default_models: Provider::ALL
            .into_iter()
            .map(|p| (p, p.default_model()))
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_conn;

    #[test]
    fn settings_roundtrip_and_cleanup() {
        let (_dir, conn) = test_conn();
        assert_eq!(load(&conn).unwrap(), AiSettings::default());
        let mut s = AiSettings {
            enabled: true,
            provider: Provider::Ollama,
            ollama_url: " http://localhost:11434/ ".into(),
            private_names: vec![
                " Max Mustermann ".into(),
                "".into(),
                "max mustermann".into(),
            ],
            ..Default::default()
        };
        s.models.insert(Provider::Ollama, " llama3.2 ".into());
        s.models.insert(Provider::Openai, "  ".into());
        let saved = save(&conn, s).unwrap();
        assert_eq!(saved.ollama_url, "http://localhost:11434");
        assert_eq!(saved.private_names, vec!["Max Mustermann"]);
        assert_eq!(saved.model(Provider::Ollama), "llama3.2");
        assert_eq!(saved.model(Provider::Openai), "gpt-6-luna");
        assert_eq!(load(&conn).unwrap(), saved);

        let bad = AiSettings {
            ollama_url: "ftp://x".into(),
            ..Default::default()
        };
        assert!(matches!(
            save(&conn, bad),
            Err(FinoraError::Invalid("ollama_url"))
        ));
    }

    #[test]
    fn keys_are_never_shown() {
        let (_dir, conn) = test_conn();
        set_key(&conn, Provider::Claude, Some(" sk-ant-geheim-1234 ")).unwrap();
        assert_eq!(
            key(&conn, Provider::Claude).unwrap().unwrap().as_str(),
            "sk-ant-geheim-1234"
        );
        let v = view(&conn).unwrap();
        assert_eq!(
            v.keys.get(&Provider::Claude).map(String::as_str),
            Some("…1234")
        );
        assert!(!serde_json::to_string(&v).unwrap().contains("geheim"));
        set_key(&conn, Provider::Claude, None).unwrap();
        assert!(key(&conn, Provider::Claude).unwrap().is_none());
        assert!(set_key(&conn, Provider::Ollama, Some("x")).is_err());
        assert!(set_key(&conn, Provider::Openai, Some("a b")).is_err());
    }
}
