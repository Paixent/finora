//! Einstellungen, die schon vor dem Entsperren gebraucht werden (Sprache, Aussehen,
//! Updates, Sperre). Sie liegen unverschlüsselt in `config.json` und enthalten
//! bewusst keine persönlichen oder finanziellen Daten.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthMode {
    /// Entsperren mit Windows Hello bzw. Touch ID / Mac-Passwort.
    System,
    /// Kein Systemdialog: Schutz nur über das Benutzerkonto des Betriebssystems.
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Appearance {
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    /// Sprachcode (`de`, `en`); `None` = Sprache des Systems.
    pub language: Option<String>,
    pub appearance: Appearance,
    /// Kennung des obersten aktiven Themes (für ältere Versionen; gilt `themes`).
    pub theme: String,
    /// Aktive Themes, oberstes zuerst. Ein Theme überlagert alle darunter.
    pub themes: Vec<String>,
    /// Zusätzliche Marketplace-Quellen (GitHub-Repositories `owner/name`).
    pub marketplace_sources: Vec<String>,
    /// Updates beim Start automatisch herunterladen und installieren.
    pub auto_update: bool,
    /// Nach so vielen Minuten ohne Eingabe sperren; 0 = nie.
    pub auto_lock_minutes: u32,
    pub auth_mode: AuthMode,
    /// Zuletzt gestartete Version (intern, um installierte Updates zu protokollieren).
    pub last_version: Option<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            language: None,
            appearance: Appearance::System,
            theme: "finora-rot".into(),
            themes: vec!["finora-rot".into()],
            marketplace_sources: Vec::new(),
            auto_update: true,
            auto_lock_minutes: 10,
            auth_mode: AuthMode::System,
            last_version: None,
        }
    }
}

impl Config {
    /// Lädt die Datei; fehlt sie oder ist sie kaputt, gelten die Standardwerte.
    pub fn load(path: &Path) -> Self {
        let Some(raw) = fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        else {
            return Self::default();
        };
        let mut config: Config = serde_json::from_value(raw.clone()).unwrap_or_default();
        // Dateien von Finora 0.6 und älter kennen nur ein Theme.
        if raw.get("themes").is_none() {
            config.themes = vec![config.theme.clone()];
        }
        config.sanitize();
        config
    }

    /// Bereinigt Listen: gültige Kennungen, keine Doppelten, begrenzte Länge.
    pub fn sanitize(&mut self) {
        let mut themes: Vec<String> = Vec::new();
        for t in &self.themes {
            if crate::extensions::valid_id(t) && !themes.contains(t) {
                themes.push(t.clone());
            }
        }
        themes.truncate(20);
        self.themes = themes;
        self.theme = self
            .themes
            .first()
            .cloned()
            .unwrap_or_else(|| "finora-rot".into());
        let mut sources: Vec<String> = Vec::new();
        for s in &self.marketplace_sources {
            if let Some(repo) = crate::extensions::marketplace::normalize_repo(s)
                && !sources.iter().any(|x| x.eq_ignore_ascii_case(&repo))
                && !repo.eq_ignore_ascii_case(crate::extensions::marketplace::OFFICIAL)
            {
                sources.push(repo);
            }
        }
        sources.truncate(crate::extensions::marketplace::MAX_SOURCES);
        self.marketplace_sources = sources;
    }

    /// Schreibt atomar (erst temporäre Datei, dann umbenennen).
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Namen der Felder, die sich gegenüber `other` unterscheiden (für das Logbuch).
    pub fn changed_fields(&self, other: &Config) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.language != other.language {
            out.push("language");
        }
        if self.appearance != other.appearance {
            out.push("appearance");
        }
        if self.themes != other.themes {
            out.push("themes");
        }
        if self.marketplace_sources != other.marketplace_sources {
            out.push("marketplaceSources");
        }
        if self.auto_update != other.auto_update {
            out.push("autoUpdate");
        }
        if self.auto_lock_minutes != other.auto_lock_minutes {
            out.push("autoLockMinutes");
        }
        if self.auth_mode != other.auth_mode {
            out.push("authMode");
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_missing_or_broken() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        assert_eq!(Config::load(&p), Config::default());
        fs::write(&p, "{ kaputt").unwrap();
        assert_eq!(Config::load(&p), Config::default());
    }

    #[test]
    fn roundtrip_and_partial_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub").join("config.json");
        let c = Config {
            language: Some("en".into()),
            auto_lock_minutes: 5,
            ..Default::default()
        };
        c.save(&p).unwrap();
        assert_eq!(Config::load(&p), c);
        // Ältere Dateien ohne neue Felder bekommen Standardwerte.
        fs::write(&p, r#"{"language":"de"}"#).unwrap();
        let loaded = Config::load(&p);
        assert_eq!(loaded.language.as_deref(), Some("de"));
        assert!(loaded.auto_update);
    }

    #[test]
    fn old_single_theme_becomes_stack() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r#"{"theme":"schwarz-weiss"}"#).unwrap();
        let c = Config::load(&p);
        assert_eq!(c.themes, vec!["schwarz-weiss"]);
        fs::write(
            &p,
            r#"{"themes":["ozean","ozean","../x","finora-rot"],"marketplaceSources":["https://github.com/a/b","a/b","Paixent/finora","x"]}"#,
        )
        .unwrap();
        let c = Config::load(&p);
        assert_eq!(c.themes, vec!["ozean", "finora-rot"]);
        assert_eq!(c.theme, "ozean");
        assert_eq!(c.marketplace_sources, vec!["a/b"]);
        // Leerer Stapel bleibt leer (dann gilt nur der Grundstil).
        fs::write(&p, r#"{"themes":[]}"#).unwrap();
        assert!(Config::load(&p).themes.is_empty());
    }

    #[test]
    fn detects_changes() {
        let a = Config::default();
        let mut b = a.clone();
        b.auto_update = false;
        b.appearance = Appearance::Dark;
        assert_eq!(b.changed_fields(&a), vec!["appearance", "autoUpdate"]);
    }
}
