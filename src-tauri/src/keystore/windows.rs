//! Windows: Anmeldeinformationsverwaltung (Credential Manager).
//! Der Eintrag heißt „io.github.paixent.finora/database-key“ und ist an das
//! Windows-Benutzerkonto gebunden (intern per DPAPI verschlüsselt).

use std::path::Path;

use windows::Win32::Foundation::{ERROR_NOT_FOUND, FILETIME};
use windows::Win32::Security::Credentials::{
    CRED_FLAGS, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
    CredReadW, CredWriteW,
};
use windows::core::{HSTRING, PWSTR};
use zeroize::Zeroizing;

use super::{ACCOUNT, SERVICE};
use crate::error::{FinoraError, Result};

pub const KIND: &str = "windows_credential_manager";

fn target() -> String {
    format!("{SERVICE}/{ACCOUNT}")
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn is_not_found(e: &windows::core::Error) -> bool {
    e.code() == ERROR_NOT_FOUND.to_hresult()
}

pub fn store(_dir: &Path, secret: &[u8]) -> Result<()> {
    let mut target = wide(&target());
    let mut user = wide("Finora");
    let mut comment = wide("Schlüssel der verschlüsselten Finora-Datenbank. Nicht löschen.");
    let mut blob = Zeroizing::new(secret.to_vec());
    let cred = CREDENTIALW {
        Flags: CRED_FLAGS(0),
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        Comment: PWSTR(comment.as_mut_ptr()),
        LastWritten: FILETIME::default(),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        AttributeCount: 0,
        Attributes: std::ptr::null_mut(),
        TargetAlias: PWSTR::null(),
        UserName: PWSTR(user.as_mut_ptr()),
    };
    // SAFETY: Alle Zeiger zeigen auf Puffer, die bis zum Ende des Aufrufs leben.
    unsafe { CredWriteW(&cred, 0) }
        .map_err(|e| FinoraError::Keystore(format!("Speichern fehlgeschlagen: {e}")))
}

pub fn load(_dir: &Path) -> Result<Option<Zeroizing<Vec<u8>>>> {
    let target = HSTRING::from(target());
    let mut pcred: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: `pcred` wird von Windows befüllt und unten mit `CredFree` freigegeben.
    match unsafe { CredReadW(&target, CRED_TYPE_GENERIC, None, &mut pcred) } {
        Ok(()) => {
            let data = unsafe {
                let cred = &*pcred;
                let slice = if cred.CredentialBlob.is_null() {
                    &[][..]
                } else {
                    std::slice::from_raw_parts(
                        cred.CredentialBlob,
                        cred.CredentialBlobSize as usize,
                    )
                };
                let copy = Zeroizing::new(slice.to_vec());
                CredFree(pcred as *const core::ffi::c_void);
                copy
            };
            Ok(Some(data))
        }
        Err(e) if is_not_found(&e) => Ok(None),
        Err(e) => Err(FinoraError::Keystore(format!("Lesen fehlgeschlagen: {e}"))),
    }
}

pub fn delete(_dir: &Path) -> Result<()> {
    let target = HSTRING::from(target());
    match unsafe { CredDeleteW(&target, CRED_TYPE_GENERIC, None) } {
        Ok(()) => Ok(()),
        Err(e) if is_not_found(&e) => Ok(()),
        Err(e) => Err(FinoraError::Keystore(format!(
            "Löschen fehlgeschlagen: {e}"
        ))),
    }
}
