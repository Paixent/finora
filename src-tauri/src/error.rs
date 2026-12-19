//! Einheitlicher Fehlertyp für den Rust-Kern.
//!
//! Fehler gehen als `{ code, message }` an die Oberfläche. Der `code` ist stabil
//! und wird dort übersetzt, `message` enthält technische Details für das Logbuch.

use serde::{Serialize, Serializer};

#[derive(Debug, thiserror::Error)]
// Manche Varianten entstehen nur unter Windows/macOS.
#[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
pub enum FinoraError {
    #[error("Der Tresor ist bereits eingerichtet")]
    AlreadySetUp,
    #[error("Der Tresor ist noch nicht eingerichtet")]
    NotSetUp,
    #[error("Der Tresor ist gesperrt")]
    Locked,
    #[error("Die Anmeldung wurde abgebrochen")]
    AuthCanceled,
    #[error("Die Anmeldung ist fehlgeschlagen: {0}")]
    AuthFailed(String),
    #[error("Die Systemanmeldung ist nicht verfügbar: {0}")]
    AuthUnavailable(String),
    #[error("Der Schlüssel wurde im Schlüsselspeicher des Systems nicht gefunden")]
    KeyMissing,
    #[error("Der Schlüssel passt nicht zur Datenbank")]
    KeyInvalid,
    #[error("Der Wiederherstellungsschlüssel hat ein ungültiges Format")]
    RecoveryFormat,
    #[error("Schlüsselspeicher: {0}")]
    Keystore(String),
    #[error("Datenbank: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("Datei: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Update: {0}")]
    Update(String),
    #[error("{0}")]
    Other(String),
}

impl FinoraError {
    /// Stabiler Code, den die Oberfläche übersetzt.
    pub fn code(&self) -> &'static str {
        match self {
            Self::AlreadySetUp => "already_set_up",
            Self::NotSetUp => "not_set_up",
            Self::Locked => "locked",
            Self::AuthCanceled => "auth_canceled",
            Self::AuthFailed(_) => "auth_failed",
            Self::AuthUnavailable(_) => "auth_unavailable",
            Self::KeyMissing => "key_missing",
            Self::KeyInvalid => "key_invalid",
            Self::RecoveryFormat => "recovery_format",
            Self::Keystore(_) => "keystore",
            Self::Database(_) => "database",
            Self::Io(_) => "io",
            Self::Json(_) => "json",
            Self::Update(_) => "update",
            Self::Other(_) => "other",
        }
    }
}

impl Serialize for FinoraError {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut s = serializer.serialize_struct("FinoraError", 2)?;
        s.serialize_field("code", self.code())?;
        s.serialize_field("message", &self.to_string())?;
        s.end()
    }
}

pub type Result<T> = std::result::Result<T, FinoraError>;
