//! Anmeldung über das Betriebssystem: Windows Hello bzw. Touch ID / Mac-Passwort.
//!
//! Die Funktionen hier blockieren, bis der Nutzer reagiert hat. Sie dürfen deshalb
//! nur aus einem Hintergrund-Thread aufgerufen werden (siehe `commands.rs`).

use serde::Serialize;

use crate::error::Result;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(windows, target_os = "macos")))]
mod none;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
use macos as platform;
#[cfg(not(any(windows, target_os = "macos")))]
use none as platform;
#[cfg(windows)]
use windows as platform;

/// Welche Systemanmeldung es gibt und ob sie gerade nutzbar ist.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthInfo {
    /// `windows_hello`, `touch_id`, `macos_password` oder `none`
    pub method: &'static str,
    pub available: bool,
    /// Grund, falls nicht verfügbar (technischer Text, z. B. „nicht eingerichtet“).
    pub detail: Option<String>,
}

pub fn availability() -> AuthInfo {
    platform::availability()
}

/// Fragt den Nutzer nach Windows Hello bzw. Touch ID. `reason` ist der Text im Systemdialog.
pub fn verify(window: &tauri::WebviewWindow, reason: &str) -> Result<()> {
    platform::verify(window, reason)
}
