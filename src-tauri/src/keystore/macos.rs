//! macOS: Schlüsselbund (Keychain), Eintrag „io.github.paixent.finora / database-key“.
//!
//! Hinweis: Da Finora nicht mit einem Apple-Entwicklerzertifikat signiert ist,
//! fragt macOS nach einem Update eventuell einmal nach dem Mac-Passwort, bevor
//! die neue Version den Schlüsselbund-Eintrag lesen darf („Immer erlauben“).

use std::path::Path;

use security_framework::passwords::{
    delete_generic_password, get_generic_password, set_generic_password,
};
use zeroize::Zeroizing;

use super::{ACCOUNT, SERVICE};
use crate::error::{FinoraError, Result};

pub const KIND: &str = "macos_keychain";

/// `errSecItemNotFound`
const ITEM_NOT_FOUND: i32 = -25300;
/// `errSecUserCanceled`
const USER_CANCELED: i32 = -128;

pub fn store(_dir: &Path, secret: &[u8]) -> Result<()> {
    set_generic_password(SERVICE, ACCOUNT, secret)
        .map_err(|e| FinoraError::Keystore(format!("Speichern fehlgeschlagen: {e}")))
}

pub fn load(_dir: &Path) -> Result<Option<Zeroizing<Vec<u8>>>> {
    match get_generic_password(SERVICE, ACCOUNT) {
        Ok(bytes) => Ok(Some(Zeroizing::new(bytes))),
        Err(e) if e.code() == ITEM_NOT_FOUND => Ok(None),
        Err(e) if e.code() == USER_CANCELED => Err(FinoraError::AuthCanceled),
        Err(e) => Err(FinoraError::Keystore(format!("Lesen fehlgeschlagen: {e}"))),
    }
}

pub fn delete(_dir: &Path) -> Result<()> {
    match delete_generic_password(SERVICE, ACCOUNT) {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ITEM_NOT_FOUND => Ok(()),
        Err(e) => Err(FinoraError::Keystore(format!(
            "Löschen fehlgeschlagen: {e}"
        ))),
    }
}
