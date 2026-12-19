//! Tresor: Einrichten, Entsperren, Sperren und Zurücksetzen der verschlüsselten Datenbank.
//!
//! Die Systemanmeldung (Windows Hello / Touch ID) prüft `commands.rs` vorher;
//! hier geht es nur um Schlüssel und Datenbank, damit sich alles ohne Fenster testen lässt.

use std::fs;

use chrono::Utc;
use data_encoding::HEXLOWER;
use serde_json::json;
use zeroize::Zeroizing;

use crate::config::AuthMode;
use crate::crypto;
use crate::db;
use crate::error::{FinoraError, Result};
use crate::logbook::Level;
use crate::state::AppState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VaultState {
    NeedsSetup,
    Locked,
    Unlocked,
}

impl VaultState {
    pub fn as_str(self) -> &'static str {
        match self {
            VaultState::NeedsSetup => "needs_setup",
            VaultState::Locked => "locked",
            VaultState::Unlocked => "unlocked",
        }
    }
}

pub fn state(app: &AppState) -> VaultState {
    if app.is_unlocked() {
        VaultState::Unlocked
    } else if app.is_set_up() {
        VaultState::Locked
    } else {
        VaultState::NeedsSetup
    }
}

/// Legt eine neue, verschlüsselte Datenbank an und gibt den Wiederherstellungsschlüssel zurück.
pub fn create(app: &AppState, auth_mode: AuthMode) -> Result<Zeroizing<String>> {
    if app.is_set_up() {
        return Err(FinoraError::AlreadySetUp);
    }
    fs::create_dir_all(&app.paths.data_dir)?;
    let key = crypto::generate_key()?;
    app.keystore.store_key(&key)?;

    let conn = match db::open(&app.paths.db, &key) {
        Ok(conn) => conn,
        Err(e) => {
            // Halb angelegten Zustand aufräumen, damit die Einrichtung wiederholt werden kann.
            let _ = app.keystore.delete_key();
            remove_db_files(app);
            return Err(e);
        }
    };
    let mut device_id = [0u8; 16];
    getrandom::fill(&mut device_id)
        .map_err(|e| FinoraError::Other(format!("Zufallsgenerator nicht verfügbar: {e}")))?;
    db::set_meta(&conn, "created_at", &Utc::now().to_rfc3339())?;
    db::set_meta(&conn, "created_with_version", env!("CARGO_PKG_VERSION"))?;
    db::set_meta(&conn, "device_id", &HEXLOWER.encode(&device_id))?;

    app.update_config(|c| c.auth_mode = auth_mode)?;
    app.install_connection(conn);
    app.log(
        Level::Info,
        "security",
        "security.vault_created",
        json!({ "authMode": auth_mode, "keystore": app.keystore.kind() }),
    );
    Ok(crypto::encode_recovery(&key))
}

/// Entsperrt mit dem Schlüssel aus dem Schlüsselspeicher des Systems.
pub fn unlock_with_keystore(app: &AppState, method: &str) -> Result<()> {
    match state(app) {
        VaultState::NeedsSetup => return Err(FinoraError::NotSetUp),
        VaultState::Unlocked => return Ok(()),
        VaultState::Locked => {}
    }
    let key = app.keystore.load_key()?.ok_or(FinoraError::KeyMissing)?;
    let conn = db::open(&app.paths.db, &key)?;
    app.install_connection(conn);
    app.log(
        Level::Info,
        "security",
        "security.unlocked",
        json!({ "method": method }),
    );
    Ok(())
}

/// Entsperrt mit dem Wiederherstellungsschlüssel und legt den Schlüssel wieder im
/// Schlüsselspeicher ab (z. B. nach einer Neuinstallation des Systems).
pub fn unlock_with_recovery(app: &AppState, code: &str) -> Result<()> {
    match state(app) {
        VaultState::NeedsSetup => return Err(FinoraError::NotSetUp),
        VaultState::Unlocked => return Ok(()),
        VaultState::Locked => {}
    }
    let key = crypto::decode_recovery(code)?;
    let conn = db::open(&app.paths.db, &key)?;
    let restored = app.keystore.store_key(&key).is_ok();
    app.install_connection(conn);
    app.log(
        Level::Warn,
        "security",
        "security.unlocked_recovery",
        json!({ "keystoreRestored": restored }),
    );
    Ok(())
}

/// Sperrt: Datenbank schließen, Schlüssel verlässt den Speicher.
pub fn lock(app: &AppState, reason: &str) {
    if app.is_unlocked() {
        app.log(
            Level::Info,
            "security",
            "security.locked",
            json!({ "reason": reason }),
        );
        app.close_db();
    }
}

/// Neu beginnen, wenn kein Schlüssel mehr vorhanden ist. Die alte Datenbank wird
/// nicht gelöscht, sondern umbenannt (`finora-backup-<Zeit>.db`).
pub fn reset(app: &AppState) -> Result<String> {
    if app.is_unlocked() {
        return Err(FinoraError::Other(
            "Zum Zurücksetzen muss Finora gesperrt sein".into(),
        ));
    }
    if !app.is_set_up() {
        return Err(FinoraError::NotSetUp);
    }
    let stamp = Utc::now().format("%Y%m%d-%H%M%S");
    let backup_name = format!("finora-backup-{stamp}.db");
    let backup = app.paths.data_dir.join(&backup_name);
    fs::rename(&app.paths.db, &backup)?;
    for suffix in ["-wal", "-shm"] {
        let from = with_suffix(&app.paths.db, suffix);
        if from.exists() {
            let _ = fs::rename(&from, with_suffix(&backup, suffix));
        }
    }
    app.keystore.delete_key()?;
    app.log(
        Level::Warn,
        "security",
        "security.vault_reset",
        json!({ "backup": backup_name }),
    );
    Ok(backup_name)
}

fn with_suffix(path: &std::path::Path, suffix: &str) -> std::path::PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    s.into()
}

fn remove_db_files(app: &AppState) {
    let _ = fs::remove_file(&app.paths.db);
    for suffix in ["-wal", "-shm"] {
        let _ = fs::remove_file(with_suffix(&app.paths.db, suffix));
    }
}

#[cfg(all(test, not(any(windows, target_os = "macos"))))]
mod tests {
    use super::*;
    use crate::logbook::{self, Filter};
    use crate::state::Paths;

    fn app() -> (tempfile::TempDir, AppState) {
        let dir = tempfile::tempdir().unwrap();
        let state = AppState::new(Paths::new(dir.path().join("data")));
        (dir, state)
    }

    fn actions(app: &AppState) -> Vec<String> {
        app.with_db(|c| logbook::query_all(c, &Filter::default()))
            .unwrap()
            .into_iter()
            .map(|e| e.action)
            .collect()
    }

    #[test]
    fn full_lifecycle() {
        let (_d, app) = app();
        app.record_start("0.1.0");
        assert_eq!(state(&app), VaultState::NeedsSetup);
        assert!(matches!(
            unlock_with_keystore(&app, "none"),
            Err(FinoraError::NotSetUp)
        ));

        let recovery = create(&app, AuthMode::None).unwrap();
        assert_eq!(state(&app), VaultState::Unlocked);
        assert!(matches!(
            create(&app, AuthMode::None),
            Err(FinoraError::AlreadySetUp)
        ));

        lock(&app, "manual");
        assert_eq!(state(&app), VaultState::Locked);
        app.log(
            Level::Warn,
            "security",
            "security.unlock_failed",
            json!({ "reason": "auth_canceled" }),
        );

        unlock_with_keystore(&app, "none").unwrap();
        assert_eq!(state(&app), VaultState::Unlocked);
        let acts = actions(&app);
        assert_eq!(
            acts,
            vec![
                "app.started",
                "security.vault_created",
                "security.locked",
                "security.unlock_failed",
                "security.unlocked"
            ],
            "Einträge vor dem Entsperren werden übernommen"
        );

        // Schlüssel geht verloren (z. B. Windows neu installiert) → Wiederherstellung.
        lock(&app, "manual");
        app.keystore.delete_key().unwrap();
        assert!(matches!(
            unlock_with_keystore(&app, "none"),
            Err(FinoraError::KeyMissing)
        ));
        assert!(matches!(
            unlock_with_recovery(&app, "AAAAA-BBBBB"),
            Err(FinoraError::RecoveryFormat)
        ));
        let wrong = crypto::encode_recovery(&crypto::generate_key().unwrap());
        assert!(matches!(
            unlock_with_recovery(&app, &wrong),
            Err(FinoraError::KeyInvalid)
        ));
        unlock_with_recovery(&app, &recovery).unwrap();
        lock(&app, "manual");
        unlock_with_keystore(&app, "none").expect("Schlüssel wurde wiederhergestellt");
    }

    #[test]
    fn reset_keeps_backup() {
        let (_d, app) = app();
        create(&app, AuthMode::None).unwrap();
        assert!(reset(&app).is_err(), "nur im gesperrten Zustand");
        lock(&app, "manual");
        let backup = reset(&app).unwrap();
        assert!(app.paths.data_dir.join(&backup).exists());
        assert_eq!(state(&app), VaultState::NeedsSetup);
        assert!(app.keystore.load_key().unwrap().is_none());
        // Danach lässt sich neu einrichten.
        create(&app, AuthMode::None).unwrap();
        assert!(actions(&app).contains(&"security.vault_reset".to_string()));
    }

    #[test]
    fn records_installed_update() {
        let (_d, app) = app();
        app.record_start("0.1.0");
        create(&app, AuthMode::None).unwrap();
        lock(&app, "manual");
        app.record_start("0.2.0");
        unlock_with_keystore(&app, "none").unwrap();
        let acts = actions(&app);
        assert!(acts.contains(&"update.installed".to_string()));
        assert_eq!(app.config().last_version.as_deref(), Some("0.2.0"));
    }
}
