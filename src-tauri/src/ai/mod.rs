//! KI-Modus: Buchungen ohne Kategorie per KI zuordnen lassen.
//!
//! Vor jedem Senden werden die Daten anonymisiert ([`anonymize`]) und dem Nutzer
//! genau so gezeigt, wie sie den Rechner verlassen ([`suggest::prepare`]).

pub mod anonymize;
pub mod claude_code;
pub mod providers;
pub mod settings;
pub mod suggest;
