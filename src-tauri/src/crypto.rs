//! Schlüsselerzeugung und Wiederherstellungsschlüssel.
//!
//! Die Datenbank wird mit einem zufälligen 256-Bit-Schlüssel verschlüsselt.
//! Der Wiederherstellungsschlüssel ist genau dieser Schlüssel plus eine kurze
//! Prüfsumme, lesbar kodiert (Base32, Fünfergruppen). Mit ihm lässt sich die
//! Datenbank auch öffnen, wenn der Schlüsselspeicher des Systems verloren geht
//! (z. B. nach einer Neuinstallation von Windows).

use data_encoding::{BASE32_NOPAD, HEXLOWER};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::error::{FinoraError, Result};

pub const KEY_LEN: usize = 32;
const CHECKSUM_LEN: usize = 2;
const GROUP_LEN: usize = 5;

/// Ein Datenbankschlüssel, der beim Verlassen des Gültigkeitsbereichs überschrieben wird.
pub type DbKey = Zeroizing<[u8; KEY_LEN]>;

pub fn generate_key() -> Result<DbKey> {
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    getrandom::fill(key.as_mut())
        .map_err(|e| FinoraError::Other(format!("Zufallsgenerator nicht verfügbar: {e}")))?;
    Ok(key)
}

/// Schlüssel als Hex-Text, wie ihn SQLCipher für `PRAGMA key = "x'…'"` erwartet.
pub fn key_to_hex(key: &[u8; KEY_LEN]) -> Zeroizing<String> {
    Zeroizing::new(HEXLOWER.encode(key))
}

pub fn key_from_hex(hex: &str) -> Result<DbKey> {
    let bytes = Zeroizing::new(
        HEXLOWER
            .decode(hex.trim().as_bytes())
            .map_err(|_| FinoraError::Keystore("Gespeicherter Schlüssel ist beschädigt".into()))?,
    );
    to_key(&bytes)
        .ok_or_else(|| FinoraError::Keystore("Gespeicherter Schlüssel hat falsche Länge".into()))
}

fn to_key(bytes: &[u8]) -> Option<DbKey> {
    if bytes.len() != KEY_LEN {
        return None;
    }
    let mut key = Zeroizing::new([0u8; KEY_LEN]);
    key.copy_from_slice(bytes);
    Some(key)
}

fn checksum(key: &[u8; KEY_LEN]) -> [u8; CHECKSUM_LEN] {
    let digest = Sha256::digest(key);
    [digest[0], digest[1]]
}

/// Erzeugt den lesbaren Wiederherstellungsschlüssel, z. B. `ABCDE-FGHIJ-…` (11 Gruppen).
pub fn encode_recovery(key: &[u8; KEY_LEN]) -> Zeroizing<String> {
    let mut payload = Zeroizing::new(Vec::with_capacity(KEY_LEN + CHECKSUM_LEN));
    payload.extend_from_slice(key);
    payload.extend_from_slice(&checksum(key));
    let plain = Zeroizing::new(BASE32_NOPAD.encode(&payload));
    let groups: Vec<&str> = plain
        .as_bytes()
        .chunks(GROUP_LEN)
        .map(|c| std::str::from_utf8(c).unwrap_or_default())
        .collect();
    Zeroizing::new(groups.join("-"))
}

/// Liest einen eingegebenen Wiederherstellungsschlüssel. Leerzeichen, Bindestriche
/// und Kleinschreibung sind egal; leicht verwechselbare Zeichen (0/O, 1/I, 8/B) werden korrigiert.
pub fn decode_recovery(input: &str) -> Result<DbKey> {
    let cleaned: Zeroizing<String> = Zeroizing::new(
        input
            .chars()
            .filter(|c| !c.is_whitespace() && *c != '-')
            .map(|c| match c.to_ascii_uppercase() {
                '0' => 'O',
                '1' => 'I',
                '8' => 'B',
                other => other,
            })
            .collect(),
    );
    let payload = Zeroizing::new(
        BASE32_NOPAD
            .decode(cleaned.as_bytes())
            .map_err(|_| FinoraError::RecoveryFormat)?,
    );
    if payload.len() != KEY_LEN + CHECKSUM_LEN {
        return Err(FinoraError::RecoveryFormat);
    }
    let key = to_key(&payload[..KEY_LEN]).ok_or(FinoraError::RecoveryFormat)?;
    if payload[KEY_LEN..] != checksum(&key) {
        return Err(FinoraError::RecoveryFormat);
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generated_keys_are_random() {
        let a = generate_key().unwrap();
        let b = generate_key().unwrap();
        assert_ne!(*a, *b);
    }

    #[test]
    fn hex_roundtrip() {
        let key = generate_key().unwrap();
        let hex = key_to_hex(&key);
        assert_eq!(hex.len(), 64);
        assert_eq!(*key_from_hex(&hex).unwrap(), *key);
    }

    #[test]
    fn recovery_roundtrip_and_format() {
        let key = generate_key().unwrap();
        let code = encode_recovery(&key);
        assert_eq!(code.split('-').count(), 11);
        assert_eq!(*decode_recovery(&code).unwrap(), *key);
    }

    #[test]
    fn recovery_is_forgiving_about_formatting() {
        let key = generate_key().unwrap();
        let code = encode_recovery(&key);
        let messy = format!("  {} ", code.to_lowercase().replace('-', " "));
        assert_eq!(*decode_recovery(&messy).unwrap(), *key);
    }

    #[test]
    fn recovery_detects_typos() {
        let key = generate_key().unwrap();
        let code = encode_recovery(&key).to_string();
        // Ein Zeichen in der Mitte vertauschen.
        let mut chars: Vec<char> = code.chars().collect();
        chars[3] = if chars[3] == 'A' { 'C' } else { 'A' };
        let broken: String = chars.into_iter().collect();
        assert!(matches!(
            decode_recovery(&broken),
            Err(FinoraError::RecoveryFormat)
        ));
        assert!(matches!(
            decode_recovery("ABC"),
            Err(FinoraError::RecoveryFormat)
        ));
    }
}
