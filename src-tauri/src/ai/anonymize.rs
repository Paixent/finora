//! Anonymisierung, bevor Buchungen an eine KI gehen.
//!
//! Ersetzt werden IBANs (`[IBAN]`), E-Mail-Adressen (`[E-MAIL]`), lange Nummern wie
//! Kunden-, Vertrags- oder Kartennummern (`[NR]`) und Namen von Privatpersonen
//! (`[Person]`). Lieber zu viel als zu wenig: Firmen- und Händlernamen bleiben
//! stehen, weil die KI sie zum Zuordnen braucht.

use std::collections::HashSet;

use crate::ledger::fold;

pub const IBAN: &str = "[IBAN]";
pub const EMAIL: &str = "[E-MAIL]";
pub const NUMBER: &str = "[NR]";
pub const PERSON: &str = "[Person]";

/// Wörter, an denen man Firmen, Händler und Behörden erkennt (in der Vergleichsform `fold`).
const BUSINESS: &[&str] = &[
    "gmbh",
    "ag",
    "kg",
    "ohg",
    "gbr",
    "ug",
    "se",
    "ev",
    "e.v",
    "eg",
    "mbh",
    "co",
    "kgaa",
    "ltd",
    "limited",
    "inc",
    "llc",
    "plc",
    "corp",
    "sa",
    "sarl",
    "sas",
    "bv",
    "nv",
    "ab",
    "oy",
    "spa",
    "srl",
    "gmbh&co",
    "bank",
    "sparkasse",
    "volksbank",
    "raiffeisenbank",
    "kasse",
    "krankenkasse",
    "versicherung",
    "versicherungen",
    "markt",
    "supermarkt",
    "shop",
    "store",
    "stores",
    "online",
    "service",
    "services",
    "payments",
    "payment",
    "pay",
    "europe",
    "deutschland",
    "germany",
    "international",
    "holding",
    "group",
    "gruppe",
    "stadtwerke",
    "stadt",
    "gemeinde",
    "amt",
    "finanzamt",
    "kreis",
    "landkreis",
    "verlag",
    "verein",
    "club",
    "apotheke",
    "praxis",
    "klinik",
    "klinikum",
    "hotel",
    "restaurant",
    "cafe",
    "bar",
    "bistro",
    "baeckerei",
    "metzgerei",
    "tankstelle",
    "station",
    "energie",
    "energy",
    "strom",
    "telekom",
    "mobile",
    "media",
    "studio",
    "center",
    "zentrum",
    "schule",
    "universitaet",
    "hochschule",
    "kita",
    "rundfunk",
    "beitragsservice",
    "vertrieb",
    "handel",
    "logistik",
    "gastro",
    "systems",
    "solutions",
    "consulting",
    "partner",
    "werke",
    "fitness",
    "gym",
    "kiosk",
    "lotto",
    "parken",
    "parkhaus",
    "ticket",
    "tickets",
    "reisen",
    "travel",
    "airlines",
    "airline",
    "verkehrsbetriebe",
    "dienst",
    "dienste",
    "werkstatt",
    "autohaus",
    "versand",
    "druck",
    "immobilien",
    "hausverwaltung",
    "verwaltung",
    "genossenschaft",
    "stiftung",
    "kirche",
    "pfarramt",
    "foundation",
    "trust",
];

/// Teile von Namen, die allein nichts verraten (Adelsprädikate, Titel).
const NAME_PARTICLES: &[&str] = &[
    "von", "van", "de", "der", "den", "zu", "dr", "dr.", "prof", "prof.",
];

/// Prüft, ob ein Empfänger wie der Name einer Privatperson aussieht.
///
/// `has_creditor_id`: Buchungen mit Gläubiger-ID kommen von Firmen (SEPA-Lastschrift).
pub fn looks_like_person(name: &str, has_creditor_id: bool) -> bool {
    if has_creditor_id || name.chars().any(|c| c.is_ascii_digit()) {
        return false;
    }
    let tokens: Vec<&str> = name
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect();
    if !(2..=4).contains(&tokens.len()) {
        return false;
    }
    let mut real_words = 0;
    for token in &tokens {
        let folded = fold(token);
        let bare = folded.trim_end_matches('.');
        if BUSINESS.contains(&bare) || BUSINESS.contains(&folded.as_str()) {
            return false;
        }
        if !token
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, '-' | '\'' | '.'))
        {
            return false;
        }
        if NAME_PARTICLES.contains(&folded.as_str()) || bare.chars().count() == 1 {
            continue;
        }
        real_words += 1;
    }
    real_words >= 2
}

/// Die Namensteile einer Person, die im Text ersetzt werden (Vergleichsform, ab 3 Zeichen).
pub fn name_tokens(name: &str) -> Vec<String> {
    words(name)
        .into_iter()
        .map(|(a, b)| fold(&name[a..b]))
        .filter(|w| w.chars().count() >= 3 && !NAME_PARTICLES.contains(&w.as_str()))
        .collect()
}

/// Bereiche (Byte-Positionen) der Wörter aus Buchstaben in `s`.
fn words(s: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in s.char_indices() {
        if c.is_alphabetic() {
            start.get_or_insert(i);
        } else if let Some(st) = start.take() {
            out.push((st, i));
        }
    }
    if let Some(st) = start {
        out.push((st, s.len()));
    }
    out
}

pub struct Anonymizer {
    /// Namensteile (Vergleichsform), die überall ersetzt werden.
    names: HashSet<String>,
}

impl Anonymizer {
    /// `private_names`: vom Nutzer gepflegte Liste (z. B. der eigene Name).
    pub fn new(private_names: &[String]) -> Self {
        let mut names = HashSet::new();
        for n in private_names {
            names.extend(name_tokens(n));
        }
        Self { names }
    }

    /// Merkt sich die Namensteile einer erkannten Person.
    pub fn add_person(&mut self, name: &str) {
        self.names.extend(name_tokens(name));
    }

    /// Ist der Text (z. B. ein Empfänger) ganz oder teilweise ein bekannter Name?
    pub fn contains_name(&self, s: &str) -> bool {
        words(s)
            .into_iter()
            .any(|(a, b)| self.names.contains(&fold(&s[a..b])))
    }

    /// Ersetzt alle privaten Angaben in einem Text.
    pub fn text(&self, s: &str) -> String {
        let s = replace_ibans(s);
        let s = replace_tokens(&s);
        let s = self.replace_names(&s);
        collapse(&s)
    }

    fn replace_names(&self, s: &str) -> String {
        if self.names.is_empty() {
            return s.to_string();
        }
        let mut out = String::with_capacity(s.len());
        let mut last = 0;
        for (a, b) in words(s) {
            if self.names.contains(&fold(&s[a..b])) {
                out.push_str(&s[last..a]);
                out.push_str(PERSON);
                last = b;
            }
        }
        out.push_str(&s[last..]);
        out
    }
}

/// Ersetzt IBANs, auch in Vierergruppen geschrieben (`DE89 3704 0044 …`).
pub fn replace_ibans(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if let Some(end) = iban_at(&chars, i) {
            out.push_str(IBAN);
            i = end;
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Ende einer IBAN, die bei `i` beginnt.
fn iban_at(c: &[char], i: usize) -> Option<usize> {
    if i > 0 && c[i - 1].is_alphanumeric() {
        return None;
    }
    let head = c.get(i..i + 4)?;
    if !(head[0].is_ascii_uppercase()
        && head[1].is_ascii_uppercase()
        && head[2].is_ascii_digit()
        && head[3].is_ascii_digit())
    {
        return None;
    }
    // Ohne Leerzeichen: ein Block aus 15 bis 34 Zeichen.
    let mut j = i;
    while j < c.len() && c[j].is_ascii_alphanumeric() {
        j += 1;
    }
    if (15..=34).contains(&(j - i)) {
        return Some(j);
    }
    if j - i != 4 {
        return None;
    }
    // In Vierergruppen: volle Gruppen, dann höchstens eine kürzere aus Ziffern.
    let mut count = 4;
    let mut end = j;
    loop {
        if c.get(end) != Some(&' ') {
            break;
        }
        let mut k = end + 1;
        while k < c.len() && c[k].is_ascii_alphanumeric() && k - end - 1 < 5 {
            k += 1;
        }
        let len = k - end - 1;
        let boundary = c.get(k).is_none_or(|ch| !ch.is_alphanumeric());
        if len == 4 && boundary {
            count += 4;
            end = k;
        } else if (1..4).contains(&len)
            && boundary
            && c[end + 1..k].iter().all(char::is_ascii_digit)
        {
            count += len;
            end = k;
            break;
        } else {
            break;
        }
        if count >= 34 {
            break;
        }
    }
    (15..=34).contains(&count).then_some(end)
}

/// Wortweise: E-Mail-Adressen und Wörter mit mindestens fünf Ziffern; dazu Folgen
/// reiner Zahlengruppen mit zusammen mindestens acht Ziffern (Karten-, Telefonnummern).
fn replace_tokens(s: &str) -> String {
    let parts: Vec<&str> = s.split(' ').collect();
    let digits = |t: &str| t.chars().filter(char::is_ascii_digit).count();
    let pure = |t: &str| !t.is_empty() && t.chars().all(|c| c.is_ascii_digit());
    let mut out: Vec<String> = Vec::with_capacity(parts.len());
    let mut i = 0;
    while i < parts.len() {
        let t = parts[i];
        if pure(t) {
            let mut j = i;
            let mut sum = 0;
            while j < parts.len() && pure(parts[j]) {
                sum += digits(parts[j]);
                j += 1;
            }
            if sum >= 8 || (i..j).any(|k| digits(parts[k]) >= 5) {
                out.push(NUMBER.into());
                i = j;
                continue;
            }
        }
        if t.contains('@') && t.split('@').nth(1).is_some_and(|d| d.contains('.')) {
            out.push(EMAIL.into());
        } else if digits(t) >= 5 && !looks_like_date(t) && !looks_like_amount(t) {
            out.push(NUMBER.into());
        } else {
            out.push(t.into());
        }
        i += 1;
    }
    out.join(" ")
}

/// Datum wie `19.12.2026`, `12/2026` oder `2026-12-19` (das bleibt stehen).
fn looks_like_date(t: &str) -> bool {
    let t = t.trim_matches(|c: char| !c.is_ascii_digit());
    let parts: Vec<&str> = t.split(['.', '/', '-']).collect();
    if !parts
        .iter()
        .all(|p| !p.is_empty() && p.len() <= 4 && p.chars().all(|c| c.is_ascii_digit()))
    {
        return false;
    }
    let n = |p: &str| p.parse::<u32>().unwrap_or(0);
    let year = |p: &str| p.len() == 4 || p.len() == 2;
    match parts.as_slice() {
        [m, y] => (1..=12).contains(&n(m)) && year(y),
        [y, m, d] if y.len() == 4 => (1..=12).contains(&n(m)) && (1..=31).contains(&n(d)),
        [d, m, y] => (1..=31).contains(&n(d)) && (1..=12).contains(&n(m)) && year(y),
        _ => false,
    }
}

/// Betrag wie `1.234,56` oder `1234.56` (bleibt stehen).
fn looks_like_amount(t: &str) -> bool {
    let t = t.trim_matches(|c: char| !c.is_ascii_digit());
    if !t
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == ',')
    {
        return false;
    }
    match t.rfind(['.', ',']) {
        Some(pos) => {
            let int_digits = t[..pos].chars().filter(char::is_ascii_digit).count();
            t.len() - pos - 1 == 2 && int_digits <= 7
        }
        None => false,
    }
}

/// Fasst gleiche Platzhalter direkt hintereinander zusammen und räumt Leerraum auf.
fn collapse(s: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for part in s.split_whitespace() {
        let placeholder = part.starts_with('[') && part.ends_with(']');
        if placeholder && out.last() == Some(&part) {
            continue;
        }
        // „[Person], [Person]“ → „[Person]“
        if placeholder
            && let Some(prev) = out.last()
            && prev.trim_end_matches(',') == part
        {
            out.pop();
        }
        out.push(part);
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ibans() {
        assert_eq!(
            replace_ibans("an DE89370400440532013000 danke"),
            "an [IBAN] danke"
        );
        assert_eq!(
            replace_ibans("IBAN: DE89 3704 0044 0532 0130 00 Miete"),
            "IBAN: [IBAN] Miete"
        );
        assert_eq!(replace_ibans("DE12 Test"), "DE12 Test");
        assert_eq!(
            replace_ibans("ABCDE89370400440532013000"),
            "ABCDE89370400440532013000"
        );
    }

    #[test]
    fn numbers_and_mail() {
        let a = Anonymizer::new(&[]);
        assert_eq!(
            a.text("Kundennr. 1234567 Rechnung"),
            "Kundennr. [NR] Rechnung"
        );
        assert_eq!(a.text("Karte 1234 5678 9012 3456 REWE"), "Karte [NR] REWE");
        assert_eq!(
            a.text("Schreib an max@example.org bitte"),
            "Schreib an [E-MAIL] bitte"
        );
        assert_eq!(a.text("EREF+RE2026120001 SVWZ+Miete"), "[NR] SVWZ+Miete");
        // Kurze Zahlen, Datumsangaben und Beträge bleiben.
        assert_eq!(a.text("Abo 12/2026 9,99 EUR"), "Abo 12/2026 9,99 EUR");
        assert_eq!(
            a.text("vom 19.12.2026 bzw. 2026-12-19"),
            "vom 19.12.2026 bzw. 2026-12-19"
        );
        assert_eq!(a.text("Rate 1.234,56 EUR"), "Rate 1.234,56 EUR");
    }

    #[test]
    fn people() {
        assert!(looks_like_person("Max Mustermann", false));
        assert!(looks_like_person("MUSTERMANN, MAX", false));
        assert!(looks_like_person("Dr. Erika von Musterfrau", false));
        assert!(!looks_like_person("Max Mustermann", true));
        assert!(!looks_like_person("REWE Markt GmbH", false));
        assert!(!looks_like_person("Amazon Payments Europe", false));
        assert!(!looks_like_person("Netflix", false));
        assert!(!looks_like_person("Shell 1234", false));
        assert!(!looks_like_person("Stadtwerke München", false));
    }

    #[test]
    fn names_in_text() {
        let mut a = Anonymizer::new(&["Denise Beispiel".to_string()]);
        a.add_person("MUSTERMANN, MAX");
        assert_eq!(
            a.text("Miete Dezember Max Mustermann und Denise"),
            "Miete Dezember [Person] und [Person]"
        );
        assert_eq!(a.text("Geschenk für beispiel"), "Geschenk für [Person]");
        assert!(a.contains_name("Fam. Mustermann"));
        assert!(!a.contains_name("REWE"));
        // Kurze Namensteile werden nicht ersetzt.
        let b = Anonymizer::new(&["Al Bo".to_string()]);
        assert_eq!(b.text("Albert und Bob"), "Albert und Bob");
    }
}
