//! CSV-Dateien lesen: Zeichensatz, Trennzeichen, Kopfzeile und Bankformat erkennen
//! und die Zeilen in Buchungen übersetzen.
//!
//! Spalten werden über ihre Namen gefunden, nicht über ihre Position. So
//! funktionieren auch leicht geänderte Exporte der Banken weiter.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::error::{FinoraError, Result};
use crate::ledger::{fold, normalize_iban};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    /// Sparkasse Online-Banking „CSV-CAMT-Format“
    SparkasseCamt,
    /// Sparkasse Online-Banking „CSV-MT940-Format“
    SparkasseMt940,
    /// Trade Republic „Transaktionsexport“ (CSV)
    TradeRepublic,
    /// Beliebige Bank, Spalten per Zuordnung
    Generic,
}

impl Format {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SparkasseCamt => "sparkasse_camt",
            Self::SparkasseMt940 => "sparkasse_mt940",
            Self::TradeRepublic => "trade_republic",
            Self::Generic => "generic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DateOrder {
    /// 31.12.2026
    #[default]
    Dmy,
    /// 2026-12-31
    Ymd,
    /// 12/31/2026
    Mdy,
}

/// Welche Spalte (0-basiert) was enthält.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Mapping {
    pub delimiter: String,
    /// Zeile (0-basiert) mit den Spaltennamen
    pub header_row: usize,
    pub date: Option<usize>,
    pub value_date: Option<usize>,
    /// Betrag mit Vorzeichen
    pub amount: Option<usize>,
    /// Alternativ: Ausgaben (Soll) und Einnahmen (Haben) in getrennten Spalten
    pub debit: Option<usize>,
    pub credit: Option<usize>,
    pub counterparty: Option<usize>,
    pub iban: Option<usize>,
    pub bic: Option<usize>,
    pub purpose: Option<usize>,
    pub booking_text: Option<usize>,
    pub currency: Option<usize>,
    pub creditor_id: Option<usize>,
    pub mandate_ref: Option<usize>,
    pub end_to_end_ref: Option<usize>,
    /// Sparkasse „Info“: „Umsatz vorgemerkt“ = noch nicht gebucht
    pub status: Option<usize>,
    /// Eindeutige Kennung der Bank (z. B. Trade Republic)
    pub external_id: Option<usize>,
    /// Eigenes Konto („Auftragskonto“)
    pub account: Option<usize>,
    pub fee: Option<usize>,
    pub tax: Option<usize>,
    pub date_order: DateOrder,
    pub decimal_comma: bool,
}

/// Eine gelesene Buchung aus der Datei.
#[derive(Debug, Clone, PartialEq)]
pub struct ImportRow {
    /// Zeilennummer in der Datei (1-basiert)
    pub line: u64,
    pub booking_date: NaiveDate,
    pub value_date: Option<NaiveDate>,
    pub amount: i64,
    pub currency: String,
    pub counterparty: Option<String>,
    pub iban: Option<String>,
    pub bic: Option<String>,
    pub purpose: Option<String>,
    pub booking_text: Option<String>,
    pub creditor_id: Option<String>,
    pub mandate_ref: Option<String>,
    pub end_to_end_ref: Option<String>,
    pub external_id: Option<String>,
    pub pending: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RowError {
    pub line: u64,
    /// `date` oder `amount`
    pub reason: &'static str,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct Parsed {
    pub format: Format,
    pub mapping: Mapping,
    pub columns: Vec<String>,
    /// Erste Datenzeilen roh, für die Spaltenzuordnung
    pub sample: Vec<Vec<String>>,
    pub rows: Vec<ImportRow>,
    pub errors: Vec<RowError>,
    /// Zeilen ohne Geldbewegung (z. B. Wertpapier-Einbuchung)
    pub zero: usize,
    /// IBAN des eigenen Kontos, falls die Datei sie enthält
    pub account_iban: Option<String>,
}

// ---------- Zeichensatz ----------

/// Windows-1252 für die Bytes 0x80–0x9F (sonst wie ISO-8859-1).
const CP1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

/// Liest UTF-8 (mit oder ohne BOM), UTF-16 (mit BOM) oder Windows-1252 –
/// Sparkasse exportiert z. B. in Windows-1252/ISO-8859-15.
pub fn decode(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        return String::from_utf8_lossy(rest).into_owned();
    }
    let utf16 = |rest: &[u8], le: bool| {
        let units: Vec<u16> = rest
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| {
                if le {
                    u16::from_le_bytes(pair)
                } else {
                    u16::from_be_bytes(pair)
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    };
    if let Some(rest) = bytes.strip_prefix(b"\xFF\xFE") {
        return utf16(rest, true);
    }
    if let Some(rest) = bytes.strip_prefix(b"\xFE\xFF") {
        return utf16(rest, false);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => bytes
            .iter()
            .map(|&b| match b {
                0x80..=0x9F => CP1252[usize::from(b - 0x80)],
                // Sparkasse exportiert ISO-8859-15, dort ist 0xA4 das Euro-Zeichen
                // (in Windows-1252 das kaum genutzte „¤“).
                0xA4 => '€',
                _ => char::from(b),
            })
            .collect(),
    }
}

// ---------- Werte ----------

/// Datum lesen: `31.12.2026`, `31.12.26`, `2026-12-31`, `12/31/2026`, auch mit Uhrzeit dahinter.
pub fn parse_date(s: &str, order: DateOrder) -> Option<NaiveDate> {
    let s = s.trim();
    let s = s.split(['T', ' ']).next().unwrap_or("");
    let parts: Vec<&str> = s.split(['.', '-', '/']).collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let n = |p: &str| p.parse::<u32>().ok();
    let (y, m, d) = if parts[0].len() == 4 {
        (n(parts[0])?, n(parts[1])?, n(parts[2])?)
    } else {
        match order {
            DateOrder::Mdy => (n(parts[2])?, n(parts[0])?, n(parts[1])?),
            _ => (n(parts[2])?, n(parts[1])?, n(parts[0])?),
        }
    };
    let y = match y {
        0..=99 => 2000 + y,
        1900..=2200 => y,
        _ => return None,
    };
    NaiveDate::from_ymd_opt(i32::try_from(y).ok()?, m, d)
}

/// Betrag lesen und in Cent umrechnen: `-1.234,56`, `1,234.56`, `12,34-`, `(5,00)`, `2756.9800000000`.
pub fn parse_amount(s: &str, decimal_comma: bool) -> Option<i64> {
    let mut t: String = s
        .chars()
        .filter(|c| {
            !c.is_whitespace() && !c.is_alphabetic() && !matches!(c, '€' | '$' | '£' | '\'')
        })
        .collect();
    if t.is_empty() {
        return None;
    }
    let mut negative = false;
    if t.starts_with('(') && t.ends_with(')') {
        negative = true;
        t = t[1..t.len() - 1].to_string();
    }
    if let Some(rest) = t.strip_suffix('-') {
        negative = !negative;
        t = rest.to_string();
    }
    if let Some(rest) = t.strip_prefix('-') {
        negative = !negative;
        t = rest.to_string();
    } else if let Some(rest) = t.strip_prefix('+') {
        t = rest.to_string();
    }
    let (thousands, decimal) = if decimal_comma {
        ('.', ',')
    } else {
        (',', '.')
    };
    let t: String = t.chars().filter(|&c| c != thousands).collect();
    let (int, frac) = match t.split_once(decimal) {
        Some((i, f)) => (i, f),
        None => (t.as_str(), ""),
    };
    if int.is_empty() && frac.is_empty() {
        return None;
    }
    if !int.bytes().all(|b| b.is_ascii_digit()) || !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let int: i64 = if int.is_empty() { 0 } else { int.parse().ok()? };
    // Auf Cent runden (kaufmännisch).
    let digits: Vec<i64> = frac.bytes().map(|b| i64::from(b - b'0')).collect();
    let mut cents = digits.first().copied().unwrap_or(0) * 10 + digits.get(1).copied().unwrap_or(0);
    if digits.get(2).is_some_and(|&d| d >= 5) {
        cents += 1;
    }
    let value = int.checked_mul(100)?.checked_add(cents)?;
    Some(if negative { -value } else { value })
}

// ---------- Erkennung ----------

/// Spaltenname in Vergleichsform: „Kontonummer/IBAN“ → `kontonummeriban`.
fn key(s: &str) -> String {
    fold(s).chars().filter(|c| c.is_alphanumeric()).collect()
}

fn find(headers: &[String], candidates: &[&str]) -> Option<usize> {
    for c in candidates {
        if let Some(i) = headers.iter().position(|h| h == c) {
            return Some(i);
        }
    }
    for c in candidates.iter().filter(|c| c.len() >= 4) {
        if let Some(i) = headers.iter().position(|h| h.starts_with(c)) {
            return Some(i);
        }
    }
    None
}

const DATE_KEYS: &[&str] = &[
    "buchungstag",
    "buchungsdatum",
    "datum",
    "date",
    "bookingdate",
    "transactiondate",
    "buchung",
    "wertstellungsdatum",
];
const AMOUNT_KEYS: &[&str] = &["betrag", "amount", "umsatz", "summe", "value"];
const DEBIT_KEYS: &[&str] = &["soll", "belastung", "ausgang", "debit", "lastschrift"];
const CREDIT_KEYS: &[&str] = &["haben", "gutschrift", "eingang", "credit"];

fn detect_delimiter(text: &str) -> char {
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(40)
        .collect();
    let count = |line: &str, d: char| {
        let mut quoted = false;
        let mut n = 0;
        for c in line.chars() {
            if c == '"' {
                quoted = !quoted;
            } else if c == d && !quoted {
                n += 1;
            }
        }
        n
    };
    let mut best = (';', 0usize, 0usize);
    for d in [';', ',', '\t', '|'] {
        let lines_with = lines.iter().filter(|l| count(l, d) >= 2).count();
        let total: usize = lines.iter().map(|l| count(l, d)).sum();
        if (lines_with, total) > (best.1, best.2) {
            best = (d, lines_with, total);
        }
    }
    best.0
}

fn read_records(text: &str, delimiter: char) -> Result<Vec<(u64, Vec<String>)>> {
    let mut d = [0u8; 4];
    let byte = delimiter.encode_utf8(&mut d).as_bytes();
    if byte.len() != 1 {
        return Err(FinoraError::Invalid("delimiter"));
    }
    let mut reader = ::csv::ReaderBuilder::new()
        .delimiter(byte[0])
        .has_headers(false)
        .flexible(true)
        .trim(::csv::Trim::All)
        .from_reader(text.as_bytes());
    let mut out = Vec::new();
    for rec in reader.records() {
        let rec = rec.map_err(|_| FinoraError::ImportFormat("unreadable"))?;
        let line = rec.position().map_or(0, ::csv::Position::line);
        out.push((line, rec.iter().map(str::to_string).collect()));
    }
    Ok(out)
}

fn detect_header(records: &[(u64, Vec<String>)]) -> usize {
    records
        .iter()
        .take(40)
        .position(|(_, cells)| {
            let keys: Vec<String> = cells.iter().map(|c| key(c)).collect();
            find(&keys, DATE_KEYS).is_some()
                && (find(&keys, AMOUNT_KEYS).is_some()
                    || (find(&keys, DEBIT_KEYS).is_some() && find(&keys, CREDIT_KEYS).is_some()))
        })
        .unwrap_or(0)
}

fn guess(keys: &[String], header_row: usize, delimiter: char) -> (Format, Mapping) {
    let has = |k: &str| keys.iter().any(|h| h == k);
    let f = |c: &[&str]| find(keys, c);
    let base = Mapping {
        delimiter: delimiter.to_string(),
        header_row,
        ..Default::default()
    };

    if has("auftragskonto")
        && has("buchungstag")
        && f(&["beguenstigterzahlungspflichtiger"]).is_some()
    {
        let camt = has("glaeubigerid") || f(&["kontonummeriban"]).is_some();
        let m = Mapping {
            date: f(&["buchungstag"]),
            value_date: f(&["valutadatum"]),
            booking_text: f(&["buchungstext"]),
            purpose: f(&["verwendungszweck"]),
            creditor_id: f(&["glaeubigerid"]),
            mandate_ref: f(&["mandatsreferenz"]),
            end_to_end_ref: f(&["kundenreferenzendtoend", "kundenreferenz"]),
            counterparty: f(&["beguenstigterzahlungspflichtiger"]),
            iban: f(&["kontonummeriban", "kontonummer"]),
            bic: f(&["bicswiftcode", "bic"]),
            amount: f(&["betrag"]),
            currency: f(&["waehrung"]),
            status: f(&["info"]),
            account: f(&["auftragskonto"]),
            date_order: DateOrder::Dmy,
            decimal_comma: true,
            ..base
        };
        let format = if camt {
            Format::SparkasseCamt
        } else {
            Format::SparkasseMt940
        };
        return (format, m);
    }

    if has("datetime") && has("type") && f(&["amount"]).is_some() {
        let m = Mapping {
            date: f(&["date"]),
            amount: f(&["amount"]),
            fee: f(&["fee", "fees"]),
            tax: f(&["tax", "taxes"]),
            currency: f(&["currency"]),
            purpose: f(&["description"]),
            counterparty: f(&["counterpartyname", "name"]),
            iban: f(&["counterpartyiban"]),
            booking_text: f(&["type"]),
            external_id: f(&["transactionid", "id"]),
            date_order: DateOrder::Ymd,
            decimal_comma: false,
            ..base
        };
        return (Format::TradeRepublic, m);
    }

    let amount = f(AMOUNT_KEYS);
    let m = Mapping {
        date: f(DATE_KEYS),
        value_date: f(&["valutadatum", "valuta", "wertstellung", "valuedate"]),
        amount,
        debit: if amount.is_none() {
            f(DEBIT_KEYS)
        } else {
            None
        },
        credit: if amount.is_none() {
            f(CREDIT_KEYS)
        } else {
            None
        },
        counterparty: f(&[
            "beguenstigterzahlungspflichtiger",
            "zahlungsempfaengerin",
            "zahlungsempfaenger",
            "empfaenger",
            "auftraggeberbeguenstigter",
            "auftraggeber",
            "beguenstigter",
            "name",
            "payee",
            "counterparty",
            "gegenkonto",
        ]),
        iban: f(&["kontonummeriban", "iban", "gegenkontoiban", "kontonummer"]),
        bic: f(&["bicswiftcode", "bic"]),
        purpose: f(&[
            "verwendungszweck",
            "beschreibung",
            "description",
            "purpose",
            "reference",
            "memo",
            "betreff",
            "buchungsdetails",
        ]),
        booking_text: f(&[
            "buchungstext",
            "umsatzart",
            "vorgang",
            "transaktionstyp",
            "type",
        ]),
        currency: f(&["waehrung", "currency"]),
        creditor_id: f(&["glaeubigerid"]),
        mandate_ref: f(&["mandatsreferenz"]),
        ..base
    };
    (Format::Generic, m)
}

/// Schätzt Datumsreihenfolge und Dezimaltrennzeichen aus Beispielwerten.
fn guess_number_formats(m: &mut Mapping, data: &[&Vec<String>]) {
    let cell = |row: &Vec<String>, i: Option<usize>| i.and_then(|i| row.get(i)).cloned();
    let mut dmy = 0;
    let mut mdy = 0;
    let mut ymd = 0;
    for row in data.iter().take(200) {
        let Some(d) = cell(row, m.date) else { continue };
        let parts: Vec<&str> = d
            .split(['T', ' '])
            .next()
            .unwrap_or("")
            .split(['.', '-', '/'])
            .collect();
        if parts.len() != 3 {
            continue;
        }
        if parts[0].len() == 4 {
            ymd += 1;
        } else if parts[0].parse::<u32>().is_ok_and(|v| v > 12) {
            dmy += 1;
        } else if parts[1].parse::<u32>().is_ok_and(|v| v > 12) {
            mdy += 1;
        }
    }
    m.date_order = if ymd > dmy + mdy {
        DateOrder::Ymd
    } else if mdy > dmy {
        DateOrder::Mdy
    } else {
        DateOrder::Dmy
    };

    let mut comma = 0;
    let mut point = 0;
    for row in data.iter().take(200) {
        for col in [m.amount, m.debit, m.credit] {
            let Some(v) = cell(row, col) else { continue };
            let v = v.trim();
            if let Some(i) = v.rfind([',', '.']) {
                let after = v.len() - i - 1;
                if after == 3 && !v[..i].contains([',', '.']) {
                    continue; // „1.234“ oder „1,234“: unklar
                }
                if v.as_bytes()[i] == b',' {
                    comma += 1;
                } else {
                    point += 1;
                }
            }
        }
    }
    m.decimal_comma = comma >= point;
}

// ---------- Lesen ----------

/// Liest eine CSV-Datei. Mit `mapping` gilt die Zuordnung des Nutzers (Format „Generic“).
pub fn parse(text: &str, mapping: Option<Mapping>) -> Result<Parsed> {
    let delimiter = mapping
        .as_ref()
        .and_then(|m| m.delimiter.chars().next())
        .unwrap_or_else(|| detect_delimiter(text));
    let records = read_records(text, delimiter)?;
    if records.is_empty() {
        return Err(FinoraError::ImportFormat("empty"));
    }
    let header_row = mapping
        .as_ref()
        .map_or_else(|| detect_header(&records), |m| m.header_row)
        .min(records.len() - 1);
    let columns = records[header_row].1.clone();
    let keys: Vec<String> = columns.iter().map(|c| key(c)).collect();
    let data: Vec<&(u64, Vec<String>)> = records[header_row + 1..]
        .iter()
        .filter(|(_, cells)| cells.iter().any(|c| !c.is_empty()))
        .collect();

    let (format, mapping) = match mapping {
        Some(mut m) => {
            m.delimiter = delimiter.to_string();
            m.header_row = header_row;
            (Format::Generic, m)
        }
        None => {
            let (format, mut m) = guess(&keys, header_row, delimiter);
            if format == Format::Generic {
                let rows: Vec<&Vec<String>> = data.iter().map(|(_, c)| c).collect();
                guess_number_formats(&mut m, &rows);
            }
            (format, m)
        }
    };
    if mapping.date.is_none() {
        return Err(FinoraError::ImportFormat("no_date_column"));
    }
    if mapping.amount.is_none() && mapping.debit.is_none() && mapping.credit.is_none() {
        return Err(FinoraError::ImportFormat("no_amount_column"));
    }

    let m = &mapping;
    let mut rows = Vec::new();
    let mut errors = Vec::new();
    let mut zero = 0;
    let mut account_iban = None;
    for (line, cells) in &data {
        let get = |i: Option<usize>| -> Option<String> {
            i.and_then(|i| cells.get(i))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        let raw_date = get(m.date).unwrap_or_default();
        let Some(booking_date) = parse_date(&raw_date, m.date_order) else {
            errors.push(RowError {
                line: *line,
                reason: "date",
                text: cells.join(" · "),
            });
            continue;
        };
        let num = |i: Option<usize>| get(i).map(|v| parse_amount(&v, m.decimal_comma));
        let amount = if format == Format::TradeRepublic {
            // Geldbewegung = Betrag + Gebühr + Steuer; leere Felder zählen als 0.
            let parts = [num(m.amount), num(m.fee), num(m.tax)];
            if parts.iter().any(|p| matches!(p, Some(None))) {
                None
            } else {
                Some(parts.iter().map(|p| p.flatten().unwrap_or(0)).sum())
            }
        } else if m.amount.is_some() {
            num(m.amount).flatten()
        } else {
            // Getrennte Soll-/Haben-Spalten: Soll ist immer Ausgabe.
            match (num(m.debit), num(m.credit)) {
                (Some(Some(d)), _) if d != 0 => Some(-d.abs()),
                (_, Some(Some(c))) => Some(c.abs()),
                (Some(Some(d)), None) => Some(-d.abs()),
                _ => None,
            }
        };
        let Some(amount) = amount else {
            errors.push(RowError {
                line: *line,
                reason: "amount",
                text: cells.join(" · "),
            });
            continue;
        };
        if amount == 0 {
            zero += 1;
            continue;
        }
        if account_iban.is_none() {
            account_iban = get(m.account).and_then(|a| normalize_iban(&a));
        }
        let pending = get(m.status).is_some_and(|s| fold(&s).contains("vorgemerkt"));
        rows.push(ImportRow {
            line: *line,
            booking_date,
            value_date: get(m.value_date).and_then(|d| parse_date(&d, m.date_order)),
            amount,
            currency: get(m.currency)
                .map(|c| c.to_ascii_uppercase())
                .filter(|c| c.len() == 3)
                .unwrap_or_else(|| "EUR".into()),
            counterparty: get(m.counterparty),
            iban: get(m.iban).and_then(|i| normalize_iban(&i)),
            bic: get(m.bic),
            purpose: get(m.purpose),
            booking_text: get(m.booking_text),
            creditor_id: get(m.creditor_id),
            mandate_ref: get(m.mandate_ref),
            end_to_end_ref: get(m.end_to_end_ref).filter(|r| fold(r) != "notprovided"),
            external_id: get(m.external_id),
            pending,
        });
    }
    if rows.is_empty() && errors.is_empty() && zero == 0 {
        return Err(FinoraError::ImportFormat("no_rows"));
    }
    let sample = data.iter().take(5).map(|(_, c)| c.clone()).collect();
    Ok(Parsed {
        format,
        mapping,
        columns,
        sample,
        rows,
        errors,
        zero,
        account_iban,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Nachbau eines Sparkasse-Exports im CSV-CAMT-Format (Windows-1252, Semikolon, alles in Anführungszeichen).
    pub const SPARKASSE_CAMT: &str = "\"Auftragskonto\";\"Buchungstag\";\"Valutadatum\";\"Buchungstext\";\"Verwendungszweck\";\"Glaeubiger ID\";\"Mandatsreferenz\";\"Kundenreferenz (End-to-End)\";\"Sammlerreferenz\";\"Lastschrift Ursprungsbetrag\";\"Auslagenersatz Ruecklastschrift\";\"Beguenstigter/Zahlungspflichtiger\";\"Kontonummer/IBAN\";\"BIC (SWIFT-Code)\";\"Betrag\";\"Waehrung\";\"Info\"
\"DE89370400440532013000\";\"15.12.26\";\"15.12.26\";\"FOLGELASTSCHRIFT\";\"Netflix Abo 12/2026\";\"DE12ZZZ00000012345\";\"M-123\";\"NOTPROVIDED\";\"\";\"\";\"\";\"NETFLIX INTERNATIONAL B.V.\";\"NL91ABNA0417164300\";\"ABNANL2A\";\"-12,99\";\"EUR\";\"Umsatz gebucht\"
\"DE89370400440532013000\";\"14.12.26\";\"14.12.26\";\"KARTENZAHLUNG\";\"2026-12-13T18:22 Debitk.1 2029-12\";\"\";\"\";\"\";\"\";\"\";\"\";\"REWE Markt GmbH\";\"DE02120300000000202051\";\"BYLADEM1001\";\"-45,67\";\"EUR\";\"Umsatz gebucht\"
\"DE89370400440532013000\";\"01.12.26\";\"01.12.26\";\"LOHN / GEHALT\";\"Gehalt Dezember\";\"\";\"\";\"\";\"\";\"\";\"\";\"Muster GmbH\";\"DE02120300000000202051\";\"BYLADEM1001\";\"2.850,00\";\"EUR\";\"Umsatz gebucht\"
\"DE89370400440532013000\";\"16.12.26\";\"16.12.26\";\"KARTENZAHLUNG\";\"Kaffee\";\"\";\"\";\"\";\"\";\"\";\"\";\"B\u{e4}ckerei M\u{fc}ller\";\"\";\"\";\"-3,20\";\"EUR\";\"Umsatz vorgemerkt\"
";

    pub fn cp1252(s: &str) -> Vec<u8> {
        s.chars()
            .map(|c| match c {
                '€' => 0x80,
                c => u8::try_from(u32::from(c)).expect("nur Latin-1 im Test"),
            })
            .collect()
    }

    #[test]
    fn decodes_charsets() {
        assert_eq!(decode(&cp1252("Bäckerei €")), "Bäckerei €");
        assert_eq!(decode("Bäckerei".as_bytes()), "Bäckerei");
        assert_eq!(decode(b"\xEF\xBB\xBFabc"), "abc");
        assert_eq!(decode(b"\xFF\xFEa\0b\0"), "ab");
        assert_eq!(decode(b"5 \xA4 Geb\xFChr"), "5 € Gebühr", "ISO-8859-15");
    }

    #[test]
    fn dates() {
        let d = |y, m, d| NaiveDate::from_ymd_opt(y, m, d);
        assert_eq!(parse_date("15.12.26", DateOrder::Dmy), d(2026, 12, 15));
        assert_eq!(parse_date("15.12.2026", DateOrder::Dmy), d(2026, 12, 15));
        assert_eq!(parse_date("2026-12-15", DateOrder::Dmy), d(2026, 12, 15));
        assert_eq!(
            parse_date("2026-12-15T10:00:00Z", DateOrder::Ymd),
            d(2026, 12, 15)
        );
        assert_eq!(parse_date("12/15/2026", DateOrder::Mdy), d(2026, 12, 15));
        assert_eq!(parse_date("31.02.2026", DateOrder::Dmy), None);
        assert_eq!(parse_date("Kontostand", DateOrder::Dmy), None);
    }

    #[test]
    fn amounts() {
        assert_eq!(parse_amount("-1.234,56", true), Some(-123_456));
        assert_eq!(parse_amount("1,234.56", false), Some(123_456));
        assert_eq!(parse_amount("12,34-", true), Some(-1234));
        assert_eq!(parse_amount("(5,00)", true), Some(-500));
        assert_eq!(parse_amount("2756.9800000000", false), Some(275_698));
        assert_eq!(parse_amount("-0.005", false), Some(-1));
        assert_eq!(parse_amount("+7", true), Some(700));
        assert_eq!(parse_amount("1 234,5 €", true), Some(123_450));
        assert_eq!(parse_amount("EUR -3,20", true), Some(-320));
        assert_eq!(parse_amount("", true), None);
        assert_eq!(parse_amount("abc", true), None);
        assert_eq!(parse_amount("1,2,3", true), None);
    }

    #[test]
    fn sparkasse_camt() {
        let text = decode(&cp1252(SPARKASSE_CAMT));
        let p = parse(&text, None).unwrap();
        assert_eq!(p.format, Format::SparkasseCamt);
        assert_eq!(p.account_iban.as_deref(), Some("DE89370400440532013000"));
        assert_eq!(p.rows.len(), 4);
        assert!(p.errors.is_empty());
        let netflix = &p.rows[0];
        assert_eq!(netflix.amount, -1299);
        assert_eq!(
            netflix.booking_date,
            NaiveDate::from_ymd_opt(2026, 12, 15).unwrap()
        );
        assert_eq!(
            netflix.counterparty.as_deref(),
            Some("NETFLIX INTERNATIONAL B.V.")
        );
        assert_eq!(netflix.iban.as_deref(), Some("NL91ABNA0417164300"));
        assert_eq!(netflix.creditor_id.as_deref(), Some("DE12ZZZ00000012345"));
        assert_eq!(netflix.end_to_end_ref, None, "NOTPROVIDED wird ignoriert");
        assert_eq!(p.rows[2].amount, 285_000);
        assert!(p.rows[3].pending);
        assert_eq!(p.rows[3].counterparty.as_deref(), Some("Bäckerei Müller"));
    }

    #[test]
    fn sparkasse_mt940() {
        let text = "\"Auftragskonto\";\"Buchungstag\";\"Valutadatum\";\"Buchungstext\";\"Verwendungszweck\";\"Beguenstigter/Zahlungspflichtiger\";\"Kontonummer\";\"BLZ\";\"Betrag\";\"Waehrung\";\"Info\"
\"0532013000\";\"02.12.26\";\"02.12.26\";\"LASTSCHRIFT\";\"Strom Abschlag\";\"Stadtwerke\";\"DE02120300000000202051\";\"BYLADEM1001\";\"-80,00\";\"EUR\";\"Umsatz gebucht\"
";
        let p = parse(text, None).unwrap();
        assert_eq!(p.format, Format::SparkasseMt940);
        assert_eq!(p.rows[0].amount, -8000);
        assert_eq!(p.rows[0].counterparty.as_deref(), Some("Stadtwerke"));
    }

    #[test]
    fn generic_with_preamble_and_split_columns() {
        let text = "Kontoinhaber;Max Muster
Zeitraum;01.12.2026 - 31.12.2026

Datum;Empfänger;Verwendungszweck;Soll;Haben
03.12.2026;Bäcker;Brötchen;2,50;
04.12.2026;Arbeitgeber;Lohn;;1.500,00
Summe;;;2,50;1.500,00
";
        let p = parse(text, None).unwrap();
        assert_eq!(p.format, Format::Generic);
        assert_eq!(p.mapping.header_row, 2, "Leerzeilen zählen nicht");
        assert_eq!(p.columns[1], "Empfänger");
        assert_eq!(p.rows.len(), 2);
        assert_eq!(p.rows[0].amount, -250);
        assert_eq!(p.rows[1].amount, 150_000);
        assert_eq!(p.errors.len(), 1, "Summenzeile ist kein Datum");
        assert_eq!(p.errors[0].reason, "date");
    }

    #[test]
    fn generic_english_comma_separated() {
        let text = "Date,Description,Amount,Currency
12/24/2026,\"Coffee, large\",-4.50,USD
12/01/2026,Salary,\"1,234.00\",USD
";
        let p = parse(text, None).unwrap();
        assert_eq!(p.mapping.delimiter, ",");
        assert_eq!(p.mapping.date_order, DateOrder::Mdy);
        assert!(!p.mapping.decimal_comma);
        assert_eq!(p.rows[0].amount, -450);
        assert_eq!(p.rows[0].purpose.as_deref(), Some("Coffee, large"));
        assert_eq!(p.rows[1].amount, 123_400);
        assert_eq!(p.rows[0].currency, "USD");
    }

    #[test]
    fn user_mapping_overrides_guess() {
        let text = "a;b;c\n2026-12-01;x;1,00\n";
        assert!(matches!(
            parse(text, None),
            Err(FinoraError::ImportFormat("no_date_column"))
        ));
        let p = parse(
            text,
            Some(Mapping {
                delimiter: ";".into(),
                date: Some(0),
                counterparty: Some(1),
                amount: Some(2),
                decimal_comma: true,
                ..Default::default()
            }),
        )
        .unwrap();
        assert_eq!(p.rows[0].amount, 100);
    }

    #[test]
    fn trade_republic_export() {
        let text = "\"datetime\",\"date\",\"account_type\",\"category\",\"type\",\"asset_class\",\"name\",\"symbol\",\"shares\",\"price\",\"amount\",\"fee\",\"tax\",\"currency\",\"original_amount\",\"original_currency\",\"fx_rate\",\"description\",\"transaction_id\",\"counterparty_name\",\"counterparty_iban\",\"payment_reference\",\"mcc_code\"
\"2024-05-15T12:15:59.231683Z\",\"2024-05-15\",\"DEFAULT\",\"CASH\",\"CARD_ORDERING_FEE\",\"\",\"\",\"\",\"\",\"\",\"0.000000\",\"-5.00\",\"\",\"EUR\",\"\",\"\",\"\",\"Trade Republic Card\",\"b3dd87a9-7c92-49f2-8242-defc1fd43740\",\"\",\"\",\"\",\"\"
\"2026-01-19T13:31:47.160Z\",\"2026-01-19\",\"DEFAULT\",\"DELIVERY\",\"FREE_RECEIPT\",\"CRYPTO\",\"Ethereum\",\"ETH\",\"0.0004910000\",\"2756.9800000000\",\"\",\"\",\"\",\"EUR\",\"\",\"\",\"\",\"FREE_RECEIPT ETH\",\"bcb7c513-1342-4c58-a741-b28fe3d87369\",\"\",\"\",\"\",\"\"
\"2026-02-01T08:00:00.000Z\",\"2026-02-01\",\"DEFAULT\",\"CASH\",\"CARD_TRANSACTION\",\"\",\"\",\"\",\"\",\"\",\"-23.40\",\"\",\"\",\"EUR\",\"\",\"\",\"\",\"REWE Berlin\",\"11111111-2222-3333-4444-555555555555\",\"REWE\",\"\",\"\",\"5411\"
";
        let p = parse(text, None).unwrap();
        assert_eq!(p.format, Format::TradeRepublic);
        assert_eq!(p.rows.len(), 2);
        assert_eq!(p.zero, 1, "Einbuchung ohne Geldbewegung");
        assert_eq!(p.rows[0].amount, -500, "Gebühr zählt");
        assert_eq!(
            p.rows[0].external_id.as_deref(),
            Some("b3dd87a9-7c92-49f2-8242-defc1fd43740")
        );
        assert_eq!(p.rows[1].counterparty.as_deref(), Some("REWE"));
        assert_eq!(p.rows[1].booking_text.as_deref(), Some("CARD_TRANSACTION"));
    }

    #[test]
    fn rejects_unusable_files() {
        assert!(matches!(
            parse("", None),
            Err(FinoraError::ImportFormat("empty"))
        ));
        assert!(matches!(
            parse("Datum;Betrag\n", None),
            Err(FinoraError::ImportFormat("no_rows"))
        ));
    }
}
