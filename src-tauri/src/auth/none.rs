//! Fallback für Systeme ohne unterstützte Systemanmeldung (z. B. Linux in der Entwicklung).

use super::AuthInfo;
use crate::error::{FinoraError, Result};

pub fn availability() -> AuthInfo {
    AuthInfo {
        method: "none",
        available: false,
        detail: Some("Auf diesem System wird keine Systemanmeldung unterstützt".into()),
    }
}

pub fn verify(_window: &tauri::WebviewWindow, _reason: &str) -> Result<()> {
    Err(FinoraError::AuthUnavailable(
        "Auf diesem System wird keine Systemanmeldung unterstützt".into(),
    ))
}
