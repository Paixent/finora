//! Windows Hello über `UserConsentVerifier`.
//!
//! Der Dialog wird über `IUserConsentVerifierInterop` an das Finora-Fenster
//! gebunden, damit er im Vordergrund erscheint (Gesicht, Fingerabdruck oder PIN).

use windows::Security::Credentials::UI::{
    UserConsentVerificationResult, UserConsentVerifier, UserConsentVerifierAvailability,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::IUserConsentVerifierInterop;
use windows::core::{HSTRING, factory};
use windows_future::IAsyncOperation;

use super::AuthInfo;
use crate::error::{FinoraError, Result};

fn describe_availability(a: UserConsentVerifierAvailability) -> &'static str {
    match a {
        UserConsentVerifierAvailability::DeviceNotPresent => "Kein Windows-Hello-Gerät gefunden",
        UserConsentVerifierAvailability::NotConfiguredForUser => {
            "Windows Hello ist für dieses Benutzerkonto nicht eingerichtet"
        }
        UserConsentVerifierAvailability::DisabledByPolicy => {
            "Windows Hello ist durch eine Richtlinie deaktiviert"
        }
        UserConsentVerifierAvailability::DeviceBusy => "Das Windows-Hello-Gerät ist gerade belegt",
        _ => "Windows Hello ist nicht verfügbar",
    }
}

pub fn availability() -> AuthInfo {
    let result = UserConsentVerifier::CheckAvailabilityAsync().and_then(|op| op.join());
    match result {
        Ok(UserConsentVerifierAvailability::Available) => AuthInfo {
            method: "windows_hello",
            available: true,
            detail: None,
        },
        Ok(other) => AuthInfo {
            method: "windows_hello",
            available: false,
            detail: Some(describe_availability(other).into()),
        },
        Err(e) => AuthInfo {
            method: "windows_hello",
            available: false,
            detail: Some(format!("Windows Hello konnte nicht geprüft werden: {e}")),
        },
    }
}

pub fn verify(window: &tauri::WebviewWindow, reason: &str) -> Result<()> {
    let hwnd = window
        .hwnd()
        .map_err(|e| FinoraError::AuthFailed(format!("Fensterhandle nicht verfügbar: {e}")))?;
    let hwnd = HWND(hwnd.0 as _);
    let message = HSTRING::from(reason);

    let interop = factory::<UserConsentVerifier, IUserConsentVerifierInterop>()
        .map_err(|e| FinoraError::AuthFailed(format!("Windows Hello nicht ansprechbar: {e}")))?;
    // SAFETY: `hwnd` gehört zum Finora-Hauptfenster und lebt während des Dialogs.
    let operation: IAsyncOperation<UserConsentVerificationResult> = unsafe {
        interop.RequestVerificationForWindowAsync(hwnd, &message)
    }
    .map_err(|e| FinoraError::AuthFailed(format!("Dialog konnte nicht geöffnet werden: {e}")))?;
    let result = operation
        .join()
        .map_err(|e| FinoraError::AuthFailed(format!("Keine Antwort von Windows Hello: {e}")))?;

    match result {
        UserConsentVerificationResult::Verified => Ok(()),
        UserConsentVerificationResult::Canceled => Err(FinoraError::AuthCanceled),
        UserConsentVerificationResult::DeviceNotPresent => Err(FinoraError::AuthUnavailable(
            "Kein Windows-Hello-Gerät gefunden".into(),
        )),
        UserConsentVerificationResult::NotConfiguredForUser => Err(FinoraError::AuthUnavailable(
            "Windows Hello ist für dieses Benutzerkonto nicht eingerichtet".into(),
        )),
        UserConsentVerificationResult::DisabledByPolicy => Err(FinoraError::AuthUnavailable(
            "Windows Hello ist durch eine Richtlinie deaktiviert".into(),
        )),
        UserConsentVerificationResult::DeviceBusy => Err(FinoraError::AuthFailed(
            "Das Windows-Hello-Gerät ist gerade belegt".into(),
        )),
        UserConsentVerificationResult::RetriesExhausted => {
            Err(FinoraError::AuthFailed("Zu viele Fehlversuche".into()))
        }
        _ => Err(FinoraError::AuthFailed(
            "Unbekanntes Ergebnis von Windows Hello".into(),
        )),
    }
}
