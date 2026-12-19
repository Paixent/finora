//! macOS: Touch ID bzw. Mac-Passwort über das LocalAuthentication-Framework.
//!
//! Wir nutzen `LAPolicyDeviceOwnerAuthentication`: Touch ID, wenn vorhanden,
//! sonst (oder nach Fehlversuchen) das Mac-Passwort.

use std::sync::mpsc;
use std::time::Duration;

use block2::RcBlock;
use objc2::runtime::Bool;
use objc2_foundation::{NSError, NSString};
use objc2_local_authentication::{LAContext, LAPolicy};

use super::AuthInfo;
use crate::error::{FinoraError, Result};

// Fehlercodes aus LAError.h
const LA_ERROR_USER_CANCEL: isize = -2;
const LA_ERROR_SYSTEM_CANCEL: isize = -4;
const LA_ERROR_APP_CANCEL: isize = -9;
const LA_ERROR_PASSCODE_NOT_SET: isize = -5;

pub fn availability() -> AuthInfo {
    // SAFETY: Reine Abfragen auf einem frisch erzeugten Kontext.
    unsafe {
        let ctx = LAContext::new();
        match ctx.canEvaluatePolicy_error(LAPolicy::DeviceOwnerAuthentication) {
            Ok(()) => {
                let biometrics = ctx
                    .canEvaluatePolicy_error(LAPolicy::DeviceOwnerAuthenticationWithBiometrics)
                    .is_ok();
                AuthInfo {
                    method: if biometrics {
                        "touch_id"
                    } else {
                        "macos_password"
                    },
                    available: true,
                    detail: None,
                }
            }
            Err(err) => AuthInfo {
                method: "touch_id",
                available: false,
                detail: Some(if err.code() == LA_ERROR_PASSCODE_NOT_SET {
                    "Auf diesem Mac ist kein Passwort gesetzt".to_string()
                } else {
                    err.localizedDescription().to_string()
                }),
            },
        }
    }
}

pub fn verify(_window: &tauri::WebviewWindow, reason: &str) -> Result<()> {
    let (tx, rx) = mpsc::channel::<std::result::Result<(), (isize, String)>>();
    let reply = RcBlock::new(move |success: Bool, error: *mut NSError| {
        let outcome = if success.as_bool() {
            Ok(())
        } else if error.is_null() {
            Err((0, String::from("Unbekannter Fehler")))
        } else {
            // SAFETY: LocalAuthentication übergibt einen gültigen NSError, solange der Block läuft.
            let err = unsafe { &*error };
            Err((err.code(), err.localizedDescription().to_string()))
        };
        let _ = tx.send(outcome);
    });

    // SAFETY: Kontext und Block leben bis zur Antwort (wir warten unten darauf).
    let ctx = unsafe { LAContext::new() };
    let reason = NSString::from_str(reason);
    unsafe {
        ctx.evaluatePolicy_localizedReason_reply(
            LAPolicy::DeviceOwnerAuthentication,
            &reason,
            &reply,
        );
    }

    // Großzügiges Zeitlimit, damit die App nie für immer hängt.
    match rx.recv_timeout(Duration::from_secs(300)) {
        Ok(Ok(())) => Ok(()),
        Ok(Err((code, _)))
            if code == LA_ERROR_USER_CANCEL
                || code == LA_ERROR_SYSTEM_CANCEL
                || code == LA_ERROR_APP_CANCEL =>
        {
            Err(FinoraError::AuthCanceled)
        }
        Ok(Err((code, msg))) if code == LA_ERROR_PASSCODE_NOT_SET => {
            Err(FinoraError::AuthUnavailable(msg))
        }
        Ok(Err((_, msg))) => Err(FinoraError::AuthFailed(msg)),
        Err(_) => {
            unsafe { ctx.invalidate() };
            Err(FinoraError::AuthFailed(
                "Zeitüberschreitung bei der Anmeldung".into(),
            ))
        }
    }
}
