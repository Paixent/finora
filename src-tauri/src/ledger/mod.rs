//! Fachdaten: Konten, Buchungen, Kategorien, Regeln, Verträge, Ratenkäufe,
//! Budgets, Warnungen, Prognosen, Sparziele, Vermögen, Altersvorsorge und Berichte.
//!
//! Beträge sind ganze Cent (`i64`), negativ = Ausgabe. Datumswerte sind Text im
//! Format `YYYY-MM-DD`, Zeitstempel RFC 3339 in UTC. Alle Tabellen sind für
//! späteren Sync vorbereitet: zufällige Text-IDs, `updated_at`, weiches Löschen.

pub mod accounts;
pub mod alerts;
pub mod budgets;
pub mod categories;
pub mod commitments;
pub mod contracts;
pub mod forecast;
pub mod goals;
pub mod networth;
pub mod overview;
pub mod plans;
pub mod recurring;
pub mod reports;
pub mod retirement;
pub mod rules;
pub mod transactions;

use chrono::{SecondsFormat, Utc};
use data_encoding::HEXLOWER;

use crate::error::{FinoraError, Result};

/// Zufällige ID (128 Bit, hex).
pub fn new_id() -> Result<String> {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes)
        .map_err(|e| FinoraError::Other(format!("Zufallsgenerator nicht verfügbar: {e}")))?;
    Ok(HEXLOWER.encode(&bytes))
}

pub fn now() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true)
}

/// Leere oder nur aus Leerzeichen bestehende Texte werden zu `None`.
pub fn clean(s: Option<String>) -> Option<String> {
    s.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// IBAN ohne Leerzeichen, in Großbuchstaben. `None`, wenn leer.
pub fn normalize_iban(s: &str) -> Option<String> {
    let out: String = s
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    (!out.is_empty()).then_some(out)
}

/// Prüft eine IBAN mit dem Prüfziffernverfahren (Modulo 97).
pub fn iban_valid(iban: &str) -> bool {
    let iban = iban.as_bytes();
    if !(15..=34).contains(&iban.len())
        || !iban[..2].iter().all(u8::is_ascii_uppercase)
        || !iban[2..4].iter().all(u8::is_ascii_digit)
        || !iban.iter().all(u8::is_ascii_alphanumeric)
    {
        return false;
    }
    let rearranged = iban[4..].iter().chain(&iban[..4]);
    let mut rem: u32 = 0;
    for &c in rearranged {
        let v = if c.is_ascii_digit() {
            u32::from(c - b'0')
        } else {
            u32::from(c.to_ascii_uppercase() - b'A') + 10
        };
        rem = if v >= 10 {
            (rem * 100 + v) % 97
        } else {
            (rem * 10 + v) % 97
        };
    }
    rem == 1
}

/// Vergleichsform für Texte: klein, Umlaute ausgeschrieben, Leerraum zusammengefasst.
/// So findet die Regel „kontoführung“ auch „KONTOFUEHRUNG“.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for c in s.chars().flat_map(char::to_lowercase) {
        if c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if space {
            out.push(' ');
            space = false;
        }
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            _ => out.push(c),
        }
    }
    out
}

/// Prüft ein Datum `YYYY-MM-DD`.
pub fn valid_date(s: &str) -> bool {
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iban_check() {
        assert!(iban_valid("DE89370400440532013000"));
        assert!(iban_valid("DE02120300000000202051"));
        assert!(!iban_valid("DE89370400440532013001"));
        assert!(!iban_valid("DE8937"));
        assert_eq!(
            normalize_iban(" de89 3704 0044 0532 0130 00 ").as_deref(),
            Some("DE89370400440532013000")
        );
        assert_eq!(normalize_iban("  "), None);
    }

    #[test]
    fn folding() {
        assert_eq!(fold("  KONTOFÜHRUNG   Entgelt "), "kontofuehrung entgelt");
        assert_eq!(fold("Straße"), "strasse");
        assert_eq!(fold(""), "");
    }

    #[test]
    fn ids_are_unique() {
        let a = new_id().unwrap();
        let b = new_id().unwrap();
        assert_eq!(a.len(), 32);
        assert_ne!(a, b);
    }
}
