//! Ablage des Datenbankschlüssels im Schlüsselspeicher des Betriebssystems.
//!
//! - Windows: Anmeldeinformationsverwaltung (Credential Manager, intern per DPAPI geschützt)
//! - macOS: Schlüsselbund (Keychain)
//! - andere Systeme: Datei im App-Ordner (nur für Entwicklung und Tests gedacht)

use std::path::{Path, PathBuf};

use zeroize::Zeroizing;

use crate::crypto::{self, DbKey};
use crate::error::Result;

#[cfg(not(any(windows, target_os = "macos")))]
mod file;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(not(any(windows, target_os = "macos")))]
use file as platform;
#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(windows)]
use windows as platform;

/// Dienstname im Schlüsselspeicher.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub const SERVICE: &str = "io.github.paixent.finora";
/// Eintrag für den Datenbankschlüssel.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub const ACCOUNT: &str = "database-key";

/// Zugriff auf den Schlüsselspeicher. Der Ordner wird nur von der Datei-Variante genutzt.
#[derive(Debug, Clone)]
pub struct Keystore {
    #[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
    dir: PathBuf,
}

impl Keystore {
    pub fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
        }
    }

    /// Name des Speichers für Anzeige und Logbuch.
    pub fn kind(&self) -> &'static str {
        platform::KIND
    }

    pub fn store_key(&self, key: &DbKey) -> Result<()> {
        let hex = crypto::key_to_hex(key);
        platform::store(&self.dir, hex.as_bytes())
    }

    /// Liefert `None`, wenn kein Schlüssel gespeichert ist.
    pub fn load_key(&self) -> Result<Option<DbKey>> {
        match platform::load(&self.dir)? {
            None => Ok(None),
            Some(bytes) => {
                let text = Zeroizing::new(String::from_utf8_lossy(&bytes).into_owned());
                crypto::key_from_hex(&text).map(Some)
            }
        }
    }

    pub fn delete_key(&self) -> Result<()> {
        platform::delete(&self.dir)
    }
}

#[cfg(all(test, not(any(windows, target_os = "macos"))))]
mod tests {
    use super::*;

    #[test]
    fn store_load_delete() {
        let dir = tempfile::tempdir().unwrap();
        let ks = Keystore::new(dir.path());
        assert!(ks.load_key().unwrap().is_none());
        let key = crypto::generate_key().unwrap();
        ks.store_key(&key).unwrap();
        assert_eq!(*ks.load_key().unwrap().unwrap(), *key);
        ks.delete_key().unwrap();
        assert!(ks.load_key().unwrap().is_none());
    }
}
