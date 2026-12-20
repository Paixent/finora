//! Gemeinsamer Zustand der App: Pfade, Einstellungen und die (entsperrte) Datenbank.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Mutex, MutexGuard};

use rusqlite::Connection;
use serde_json::{Value, json};

use crate::ai::suggest::Pending as PendingAi;
use crate::config::Config;
use crate::error::{FinoraError, Result};
use crate::import::PendingImport;
use crate::keystore::Keystore;
use crate::logbook::{self, Entry, Level};

#[derive(Debug, Clone)]
pub struct Paths {
    pub data_dir: PathBuf,
    pub db: PathBuf,
    pub config: PathBuf,
    pub pending_log: PathBuf,
    /// Installierte Themes (`<id>.json`)
    pub themes: PathBuf,
    /// Installierte Sprachen (`<code>.json`)
    pub locales: PathBuf,
    /// Installierte Plugins (`<id>.wasm`)
    pub plugins: PathBuf,
}

impl Paths {
    pub fn new(data_dir: PathBuf) -> Self {
        Self {
            db: data_dir.join("finora.db"),
            config: data_dir.join("config.json"),
            pending_log: data_dir.join("pending-log.jsonl"),
            themes: data_dir.join("themes"),
            locales: data_dir.join("locales"),
            plugins: data_dir.join("plugins"),
            data_dir,
        }
    }
}

pub struct AppState {
    pub paths: Paths,
    pub keystore: Keystore,
    pub config: Mutex<Config>,
    db: Mutex<Option<Connection>>,
    /// Läuft gerade eine Update-Prüfung?
    pub updating: AtomicBool,
    /// Import-Vorschau, die auf Bestätigung wartet (wird beim Sperren verworfen).
    pub pending_import: Mutex<Option<PendingImport>>,
    /// KI-Anfrage, deren Vorschau gezeigt wurde und die auf „Senden“ wartet.
    pub pending_ai: Mutex<Option<PendingAi>>,
    /// Dateien, die Finora in dieser Sitzung exportiert hat; nur diese darf
    /// die Oberfläche öffnen oder im Ordner zeigen lassen.
    pub exported: Mutex<Vec<PathBuf>>,
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // Ein Absturz in einem anderen Thread soll die App nicht dauerhaft blockieren.
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl AppState {
    pub fn new(paths: Paths) -> Self {
        let config = Config::load(&paths.config);
        Self {
            keystore: Keystore::new(&paths.data_dir),
            config: Mutex::new(config),
            db: Mutex::new(None),
            updating: AtomicBool::new(false),
            pending_import: Mutex::new(None),
            pending_ai: Mutex::new(None),
            exported: Mutex::new(Vec::new()),
            paths,
        }
    }

    pub fn config(&self) -> Config {
        lock(&self.config).clone()
    }

    /// Ändert die Einstellungen und speichert sie sofort.
    pub fn update_config(&self, f: impl FnOnce(&mut Config)) -> Result<Config> {
        let mut guard = lock(&self.config);
        let mut next = guard.clone();
        f(&mut next);
        next.save(&self.paths.config)?;
        *guard = next.clone();
        Ok(next)
    }

    pub fn is_set_up(&self) -> bool {
        self.paths.db.exists()
    }

    pub fn is_unlocked(&self) -> bool {
        lock(&self.db).is_some()
    }

    /// Führt `f` mit der entsperrten Datenbank aus.
    pub fn with_db<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let guard = lock(&self.db);
        match guard.as_ref() {
            Some(conn) => f(conn),
            None => Err(FinoraError::Locked),
        }
    }

    /// Übernimmt eine geöffnete Datenbank und schreibt wartende Logbuch-Einträge hinein.
    pub fn install_connection(&self, conn: Connection) {
        match logbook::pending_drain(&self.paths.pending_log) {
            Ok(pending) => {
                for entry in pending {
                    if let Err(e) = logbook::insert(&conn, &entry) {
                        eprintln!("Logbuch: wartender Eintrag nicht übernommen: {e}");
                    }
                }
            }
            Err(e) => eprintln!("Logbuch: Warteschlange nicht lesbar: {e}"),
        }
        *lock(&self.db) = Some(conn);
    }

    /// Schließt die Datenbank (Sperren). Gibt zurück, ob sie offen war.
    pub fn close_db(&self) -> bool {
        lock(&self.pending_import).take();
        lock(&self.pending_ai).take();
        lock(&self.db).take().is_some()
    }

    /// Merkt sich eine Import-Vorschau (ersetzt eine ältere).
    pub fn set_pending_import(&self, pending: PendingImport) {
        *lock(&self.pending_import) = Some(pending);
    }

    /// Holt die Import-Vorschau mit dieser ID, falls sie noch aktuell ist.
    pub fn pending_import(&self, id: &str) -> Option<PendingImport> {
        lock(&self.pending_import)
            .as_ref()
            .filter(|p| p.id == id)
            .cloned()
    }

    pub fn clear_pending_import(&self) {
        lock(&self.pending_import).take();
    }

    /// Merkt sich eine KI-Vorschau (ersetzt eine ältere).
    pub fn set_pending_ai(&self, pending: PendingAi) {
        *lock(&self.pending_ai) = Some(pending);
    }

    /// Holt die KI-Vorschau mit dieser ID, falls sie noch aktuell ist.
    pub fn pending_ai(&self, id: &str) -> Option<PendingAi> {
        lock(&self.pending_ai)
            .as_ref()
            .filter(|p| p.id == id)
            .cloned()
    }

    pub fn clear_pending_ai(&self) {
        lock(&self.pending_ai).take();
    }

    /// Schreibt einen Logbuch-Eintrag. Ist die Datenbank gesperrt, landet er in
    /// der Warteschlange. Fehler beim Protokollieren brechen nie die eigentliche Aktion ab.
    pub fn log(&self, level: Level, category: &str, action: &str, details: Value) {
        let entry = Entry::new(level, category, action, details);
        let guard = lock(&self.db);
        let result = match guard.as_ref() {
            Some(conn) => logbook::insert(conn, &entry).map(|_| ()),
            None => logbook::pending_append(&self.paths.pending_log, &entry),
        };
        if let Err(e) = result {
            eprintln!("Logbuch: Eintrag {action} nicht gespeichert: {e}");
        }
    }

    /// Beim Start: Version merken und ein Update als installiert protokollieren.
    pub fn record_start(&self, version: &str) {
        let previous = self.config().last_version;
        match previous.as_deref() {
            Some(prev) if prev != version => self.log(
                Level::Info,
                "update",
                "update.installed",
                json!({ "from": prev, "to": version }),
            ),
            _ => {}
        }
        self.log(
            Level::Info,
            "app",
            "app.started",
            json!({ "version": version }),
        );
        if previous.as_deref() != Some(version) {
            let v = version.to_string();
            if let Err(e) = self.update_config(|c| c.last_version = Some(v)) {
                eprintln!("Einstellungen: Version nicht gespeichert: {e}");
            }
        }
    }
}
