//! Import von Kontoauszügen (CSV): Vorschau mit Duplikaterkennung, dann Übernahme.
//!
//! Ablauf: `preview` liest die Datei, erkennt das Format, ordnet sie einem Konto zu
//! und markiert jede Zeile (neu, schon vorhanden, vielleicht doppelt, vorgemerkt).
//! Die Vorschau bleibt im Speicher, bis `commit` sie übernimmt. Dabei wird die
//! Duplikaterkennung mit dem dann aktuellen Datenstand wiederholt.
//!
//! Duplikate:
//! - **sicher:** gleiche Kennung der Bank, oder gleicher Fingerabdruck (Datum, Betrag,
//!   Empfänger, Verwendungszweck). Mehrere gleiche Buchungen in einer Datei zählen
//!   einzeln: kommt eine Buchung zweimal vor und ist einmal vorhanden, wird eine neu angelegt.
//! - **vielleicht:** gleicher Betrag, höchstens 3 Tage Abstand und ähnlicher Empfänger
//!   oder eine von Hand eingetragene Buchung. Diese übernimmt Finora nur, wenn man sie anhakt.

pub mod csv;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use chrono::{Days, NaiveDate};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use self::csv::{Format, ImportRow, Mapping, RowError};
use crate::error::{FinoraError, Result};
use crate::ledger::rules::{Candidate, Matcher};
use crate::ledger::transactions::{CategorySource, fingerprint};
use crate::ledger::{accounts, fold, new_id, now};

/// Größte Datei, die Finora einliest (Kontoauszüge sind viel kleiner).
const MAX_BYTES: u64 = 25 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RowStatus {
    New,
    Duplicate,
    Possible,
    Pending,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Match {
    pub booking_date: String,
    pub amount: i64,
    pub counterparty: Option<String>,
    pub manual: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRow {
    pub index: usize,
    pub line: u64,
    pub booking_date: String,
    pub amount: i64,
    pub currency: String,
    pub counterparty: Option<String>,
    pub purpose: Option<String>,
    pub booking_text: Option<String>,
    pub status: RowStatus,
    /// Vorgeschlagene Kategorie (Regel oder Umbuchung)
    pub category_id: Option<String>,
    /// Bei „vielleicht doppelt“: die vorhandene Buchung
    pub matches: Option<Match>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Counts {
    pub new: usize,
    pub duplicate: usize,
    pub possible: usize,
    pub pending: usize,
    pub errors: usize,
    pub zero: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviousImport {
    pub created_at: String,
    pub imported: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub id: String,
    pub file_name: String,
    pub format: Format,
    pub mapping: Mapping,
    pub columns: Vec<String>,
    pub sample: Vec<Vec<String>>,
    pub account_iban: Option<String>,
    /// Konto, das zur IBAN in der Datei passt
    pub matched_account_id: Option<String>,
    /// Konto, für das Duplikate geprüft wurden
    pub account_id: Option<String>,
    pub previous_import: Option<PreviousImport>,
    pub rows: Vec<PreviewRow>,
    pub errors: Vec<RowError>,
    pub counts: Counts,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewRequest {
    pub path: String,
    #[serde(default)]
    pub account_id: Option<String>,
    /// Eigene Spaltenzuordnung (nur für „andere Bank“)
    #[serde(default)]
    pub mapping: Option<Mapping>,
}

/// Was zwischen Vorschau und Übernahme im Speicher bleibt.
#[derive(Debug, Clone)]
pub struct PendingImport {
    pub id: String,
    pub file_name: String,
    pub file_hash: String,
    pub format: Format,
    pub rows: Vec<ImportRow>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportResult {
    pub import_id: String,
    pub imported: usize,
    pub duplicates: usize,
    pub skipped: usize,
    pub categorized: usize,
}

fn date(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

fn squash(s: Option<&str>) -> String {
    fold(s.unwrap_or(""))
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn similar(a: Option<&str>, b: Option<&str>) -> bool {
    let (a, b) = (squash(a), squash(b));
    if a.len() < 3 || b.len() < 3 {
        return false;
    }
    a == b || a.contains(&b) || b.contains(&a) || a.chars().take(8).eq(b.chars().take(8))
}

struct Existing {
    booking_date: NaiveDate,
    amount: i64,
    counterparty: Option<String>,
    manual: bool,
    fingerprint: String,
    deleted: bool,
}

/// Ordnet jede Zeile ein. `rows` sind die Buchungen der Datei in Dateireihenfolge.
fn classify(
    conn: &Connection,
    account_id: &str,
    rows: &[ImportRow],
) -> Result<Vec<(RowStatus, Option<Match>)>> {
    let Some(min) = rows.iter().map(|r| r.booking_date).min() else {
        return Ok(Vec::new());
    };
    let max = rows.iter().map(|r| r.booking_date).max().unwrap_or(min);
    let from = date(min.checked_sub_days(Days::new(3)).unwrap_or(min));
    let to = date(max.checked_add_days(Days::new(3)).unwrap_or(max));

    // Gelöschte Buchungen mit Fingerabdruck zählen mit: was man gelöscht hat, soll nicht zurückkommen.
    let mut stmt = conn.prepare(
        "SELECT booking_date, amount, counterparty, source, fingerprint, deleted_at IS NOT NULL
         FROM transactions
         WHERE account_id = ?1 AND booking_date BETWEEN ?2 AND ?3
           AND (deleted_at IS NULL OR fingerprint <> '')
         ORDER BY booking_date, created_at",
    )?;
    let existing: Vec<Existing> = stmt
        .query_map(params![account_id, from, to], |r| {
            let d: String = r.get(0)?;
            Ok(Existing {
                booking_date: NaiveDate::parse_from_str(&d, "%Y-%m-%d").unwrap_or(min),
                amount: r.get(1)?,
                counterparty: r.get(2)?,
                manual: r.get::<_, String>(3)? == "manual",
                fingerprint: r.get(4)?,
                deleted: r.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let external: HashSet<String> = {
        let mut stmt = conn.prepare(
            "SELECT external_id FROM transactions WHERE account_id = ?1 AND external_id IS NOT NULL
               AND (deleted_at IS NULL OR fingerprint <> '')",
        )?;
        stmt.query_map(params![account_id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?
    };

    let mut by_fp: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, e) in existing.iter().enumerate() {
        if !e.fingerprint.is_empty() {
            by_fp.entry(e.fingerprint.as_str()).or_default().push(i);
        }
    }
    let mut used = vec![false; existing.len()];
    let mut seen_external = HashSet::new();
    let mut out = Vec::with_capacity(rows.len());

    // Erst alle sicheren Duplikate, damit „vielleicht“ keine vorhandene Buchung doppelt belegt.
    let mut status: Vec<Option<RowStatus>> = vec![None; rows.len()];
    for (k, row) in rows.iter().enumerate() {
        if row.pending {
            status[k] = Some(RowStatus::Pending);
            continue;
        }
        if let Some(ext) = &row.external_id
            && (external.contains(ext) || !seen_external.insert(ext.clone()))
        {
            status[k] = Some(RowStatus::Duplicate);
            continue;
        }
        let fp = fingerprint(
            &date(row.booking_date),
            row.amount,
            row.counterparty.as_deref(),
            row.purpose.as_deref(),
        );
        if let Some(candidates) = by_fp.get(fp.as_str())
            && let Some(&i) = candidates.iter().find(|&&i| !used[i])
        {
            used[i] = true;
            status[k] = Some(RowStatus::Duplicate);
        }
    }
    for (k, row) in rows.iter().enumerate() {
        if let Some(s) = status[k] {
            out.push((s, None));
            continue;
        }
        let near = existing.iter().enumerate().find(|(i, e)| {
            !used[*i]
                && !e.deleted
                && e.amount == row.amount
                && (e.booking_date - row.booking_date).num_days().abs() <= 3
                && (e.manual || similar(e.counterparty.as_deref(), row.counterparty.as_deref()))
        });
        match near {
            Some((i, e)) => {
                used[i] = true;
                out.push((
                    RowStatus::Possible,
                    Some(Match {
                        booking_date: date(e.booking_date),
                        amount: e.amount,
                        counterparty: e.counterparty.clone(),
                        manual: e.manual,
                    }),
                ));
            }
            None => out.push((RowStatus::New, None)),
        }
    }
    Ok(out)
}

fn file_hash(bytes: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(bytes))
}

/// Liest die Datei und erstellt die Vorschau.
pub fn preview(conn: &Connection, req: &PreviewRequest) -> Result<(Preview, PendingImport)> {
    let path = Path::new(&req.path);
    let meta = fs::metadata(path)?;
    if meta.len() > MAX_BYTES {
        return Err(FinoraError::ImportFormat("too_large"));
    }
    let bytes = fs::read(path)?;
    let lower = req.path.to_ascii_lowercase();
    if lower.ends_with(".pdf") || bytes.starts_with(b"%PDF") {
        return Err(FinoraError::ImportFormat("pdf_not_yet"));
    }
    let hash = file_hash(&bytes);
    let parsed = csv::parse(&csv::decode(&bytes), req.mapping.clone())?;
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    let matched_account_id = match &parsed.account_iban {
        Some(iban) => accounts::find_by_iban(conn, iban)?,
        None => None,
    };
    let account_id = req
        .account_id
        .clone()
        .filter(|s| !s.is_empty())
        .or_else(|| matched_account_id.clone());
    if let Some(id) = &account_id {
        accounts::get(conn, id).map_err(|_| FinoraError::Invalid("account"))?;
    }

    let statuses = match &account_id {
        Some(id) => classify(conn, id, &parsed.rows)?,
        None => parsed
            .rows
            .iter()
            .map(|r| {
                let s = if r.pending {
                    RowStatus::Pending
                } else {
                    RowStatus::New
                };
                (s, None)
            })
            .collect(),
    };
    let matcher = Matcher::load(conn)?;
    let acc = account_id.clone().unwrap_or_default();
    let mut counts = Counts {
        errors: parsed.errors.len(),
        zero: parsed.zero,
        ..Default::default()
    };
    let rows: Vec<PreviewRow> = parsed
        .rows
        .iter()
        .zip(statuses)
        .enumerate()
        .map(|(index, (r, (status, matches)))| {
            match status {
                RowStatus::New => counts.new += 1,
                RowStatus::Duplicate => counts.duplicate += 1,
                RowStatus::Possible => counts.possible += 1,
                RowStatus::Pending => counts.pending += 1,
            }
            let category_id = matcher
                .categorize(&candidate(&acc, r))
                .map(|h| h.category_id);
            PreviewRow {
                index,
                line: r.line,
                booking_date: date(r.booking_date),
                amount: r.amount,
                currency: r.currency.clone(),
                counterparty: r.counterparty.clone(),
                purpose: r.purpose.clone(),
                booking_text: r.booking_text.clone(),
                status,
                category_id,
                matches,
            }
        })
        .collect();

    let previous_import = match &account_id {
        Some(id) => conn
            .query_row(
                "SELECT created_at, imported FROM imports
                 WHERE account_id = ?1 AND file_hash = ?2 AND deleted_at IS NULL
                 ORDER BY created_at DESC LIMIT 1",
                params![id, hash],
                |r| {
                    Ok(PreviousImport {
                        created_at: r.get(0)?,
                        imported: r.get(1)?,
                    })
                },
            )
            .optional()?,
        None => None,
    };

    let pending = PendingImport {
        id: new_id()?,
        file_name: file_name.clone(),
        file_hash: hash,
        format: parsed.format,
        rows: parsed.rows.clone(),
    };
    let preview = Preview {
        id: pending.id.clone(),
        file_name,
        format: parsed.format,
        mapping: parsed.mapping,
        columns: parsed.columns,
        sample: parsed.sample,
        account_iban: parsed.account_iban,
        matched_account_id,
        account_id,
        previous_import,
        date_from: parsed.rows.iter().map(|r| r.booking_date).min().map(date),
        date_to: parsed.rows.iter().map(|r| r.booking_date).max().map(date),
        rows,
        errors: parsed.errors,
        counts,
    };
    Ok((preview, pending))
}

fn candidate<'a>(account_id: &'a str, r: &'a ImportRow) -> Candidate<'a> {
    Candidate {
        account_id,
        counterparty: r.counterparty.as_deref(),
        purpose: r.purpose.as_deref(),
        booking_text: r.booking_text.as_deref(),
        iban: r.iban.as_deref(),
        amount: r.amount,
    }
}

/// Übernimmt die ausgewählten Zeilen (`selected` = Indizes aus der Vorschau).
/// Sichere Duplikate und vorgemerkte Umsätze werden nie übernommen.
pub fn commit(
    conn: &Connection,
    pending: &PendingImport,
    account_id: &str,
    selected: &[usize],
) -> Result<ImportResult> {
    accounts::get(conn, account_id).map_err(|_| FinoraError::Invalid("account"))?;
    let statuses = classify(conn, account_id, &pending.rows)?;
    let selected: HashSet<usize> = selected.iter().copied().collect();
    let matcher = Matcher::load(conn)?;

    let tx = conn.unchecked_transaction()?;
    let ts = now();
    let import_id = new_id()?;
    tx.execute(
        "INSERT INTO imports (id, account_id, format, file_name, file_hash, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![
            import_id,
            account_id,
            pending.format.as_str(),
            pending.file_name,
            pending.file_hash,
            ts
        ],
    )?;

    let mut result = ImportResult {
        import_id: import_id.clone(),
        imported: 0,
        duplicates: 0,
        skipped: 0,
        categorized: 0,
    };
    let mut first: Option<NaiveDate> = None;
    let mut last: Option<NaiveDate> = None;
    for (index, (row, (status, _))) in pending.rows.iter().zip(statuses).enumerate() {
        match status {
            RowStatus::Duplicate => {
                result.duplicates += 1;
                continue;
            }
            RowStatus::Pending => {
                result.skipped += 1;
                continue;
            }
            RowStatus::New | RowStatus::Possible if !selected.contains(&index) => {
                result.skipped += 1;
                continue;
            }
            _ => {}
        }
        let hit = matcher.categorize(&candidate(account_id, row));
        if hit.is_some() {
            result.categorized += 1;
        }
        let booking = date(row.booking_date);
        tx.execute(
            "INSERT INTO transactions (
                 id, account_id, booking_date, value_date, amount, currency, counterparty,
                 counterparty_iban, counterparty_bic, purpose, booking_text, creditor_id, mandate_ref,
                 end_to_end_ref, external_id, category_id, category_source, rule_id, source,
                 import_id, fingerprint, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18,
                     'csv', ?19, ?20, ?21, ?21)",
            params![
                new_id()?,
                account_id,
                booking,
                row.value_date.map(date),
                row.amount,
                row.currency,
                row.counterparty,
                row.iban,
                row.bic,
                row.purpose,
                row.booking_text,
                row.creditor_id,
                row.mandate_ref,
                row.end_to_end_ref,
                row.external_id,
                hit.as_ref().map(|h| h.category_id.clone()),
                hit.as_ref().map(|_| CategorySource::Rule.as_str()),
                hit.as_ref().and_then(|h| h.rule_id.clone()),
                import_id,
                fingerprint(
                    &booking,
                    row.amount,
                    row.counterparty.as_deref(),
                    row.purpose.as_deref()
                ),
                ts
            ],
        )?;
        result.imported += 1;
        first = Some(first.map_or(row.booking_date, |d| d.min(row.booking_date)));
        last = Some(last.map_or(row.booking_date, |d| d.max(row.booking_date)));
    }
    tx.execute(
        "UPDATE imports SET imported = ?2, duplicates = ?3, skipped = ?4, date_from = ?5, date_to = ?6
         WHERE id = ?1",
        params![
            import_id,
            result.imported as i64,
            result.duplicates as i64,
            result.skipped as i64,
            first.map(date),
            last.map(date)
        ],
    )?;
    tx.commit()?;
    Ok(result)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportRecord {
    pub id: String,
    pub account_id: String,
    pub format: String,
    pub file_name: Option<String>,
    pub imported: i64,
    pub duplicates: i64,
    pub skipped: i64,
    pub date_from: Option<String>,
    pub date_to: Option<String>,
    pub created_at: String,
    /// Rückgängig gemacht am
    pub undone_at: Option<String>,
}

/// Die letzten Importe (auch rückgängig gemachte), neueste zuerst.
pub fn history(conn: &Connection) -> Result<Vec<ImportRecord>> {
    let mut stmt = conn.prepare(
        "SELECT i.id, i.account_id, i.format, i.file_name, i.imported, i.duplicates, i.skipped,
                i.date_from, i.date_to, i.created_at, i.deleted_at
         FROM imports i JOIN accounts a ON a.id = i.account_id AND a.deleted_at IS NULL
         ORDER BY i.created_at DESC LIMIT 50",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(ImportRecord {
                id: r.get(0)?,
                account_id: r.get(1)?,
                format: r.get(2)?,
                file_name: r.get(3)?,
                imported: r.get(4)?,
                duplicates: r.get(5)?,
                skipped: r.get(6)?,
                date_from: r.get(7)?,
                date_to: r.get(8)?,
                created_at: r.get(9)?,
                undone_at: r.get(10)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Macht einen Import rückgängig: seine Buchungen verschwinden und können
/// danach erneut importiert werden. Gibt die Zahl der entfernten Buchungen zurück.
pub fn undo(conn: &Connection, import_id: &str) -> Result<usize> {
    let tx = conn.unchecked_transaction()?;
    let ts = now();
    let changed = tx.execute(
        "UPDATE imports SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![import_id, ts],
    )?;
    if changed == 0 {
        return Err(FinoraError::NotFound);
    }
    let removed = tx.execute(
        "UPDATE transactions SET deleted_at = COALESCE(deleted_at, ?2), updated_at = ?2, fingerprint = ''
         WHERE import_id = ?1",
        params![import_id, ts],
    )?;
    tx.commit()?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::csv::tests::{SPARKASSE_CAMT, cp1252};
    use super::*;
    use crate::ledger::accounts::AccountInput;
    use crate::ledger::transactions::{self, TxFilter, TxInput};

    fn write(dir: &tempfile::TempDir, name: &str, bytes: &[u8]) -> String {
        let p = dir.path().join(name);
        fs::write(&p, bytes).unwrap();
        p.to_string_lossy().into_owned()
    }

    fn req(path: &str, account: Option<&str>) -> PreviewRequest {
        PreviewRequest {
            path: path.into(),
            account_id: account.map(Into::into),
            mapping: None,
        }
    }

    fn all_new(p: &Preview) -> Vec<usize> {
        p.rows
            .iter()
            .filter(|r| r.status == RowStatus::New)
            .map(|r| r.index)
            .collect()
    }

    #[test]
    fn sparkasse_roundtrip_with_duplicates_and_undo() {
        let (dir, conn) = crate::db::test_conn();
        let giro = accounts::save(
            &conn,
            AccountInput {
                name: "Sparkasse Giro".into(),
                iban: Some("DE89370400440532013000".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let path = write(&dir, "umsaetze.csv", &cp1252(SPARKASSE_CAMT));

        // Konto wird über das Auftragskonto erkannt.
        let (p, pending) = preview(&conn, &req(&path, None)).unwrap();
        assert_eq!(p.format, Format::SparkasseCamt);
        assert_eq!(p.matched_account_id.as_deref(), Some(giro.id.as_str()));
        assert_eq!(p.account_id.as_deref(), Some(giro.id.as_str()));
        assert_eq!(p.counts.new, 3);
        assert_eq!(p.counts.pending, 1);
        assert!(p.previous_import.is_none());
        let cat = |i: usize| p.rows[i].category_id.as_deref();
        assert_eq!(cat(0), Some("b-subscriptions"));
        assert_eq!(cat(1), Some("b-groceries"));
        assert_eq!(cat(2), Some("b-salary"));

        let r = commit(&conn, &pending, &giro.id, &all_new(&p)).unwrap();
        assert_eq!(
            (r.imported, r.duplicates, r.skipped, r.categorized),
            (3, 0, 1, 3)
        );
        assert_eq!(
            accounts::get(&conn, &giro.id).unwrap().balance,
            285_000 - 1299 - 4567
        );

        // Dieselbe Datei nochmal: alles schon da.
        let (p2, pending2) = preview(&conn, &req(&path, Some(&giro.id))).unwrap();
        assert_eq!(p2.counts.duplicate, 3);
        assert_eq!(p2.counts.new, 0);
        assert!(p2.previous_import.is_some());
        let r2 = commit(&conn, &pending2, &giro.id, &[0, 1, 2]).unwrap();
        assert_eq!(r2.imported, 0, "Duplikate werden nie übernommen");

        // Rückgängig machen, dann geht es wieder.
        assert_eq!(undo(&conn, &r.import_id).unwrap(), 3);
        assert_eq!(accounts::get(&conn, &giro.id).unwrap().balance, 0);
        let (p3, _) = preview(&conn, &req(&path, Some(&giro.id))).unwrap();
        assert_eq!(p3.counts.new, 3);
        let h = history(&conn).unwrap();
        assert_eq!(h.len(), 2);
        assert!(h.iter().any(|i| i.undone_at.is_some()));
        assert!(matches!(
            undo(&conn, &r.import_id),
            Err(FinoraError::NotFound)
        ));
    }

    #[test]
    fn overlapping_files_and_repeated_rows() {
        let (dir, conn) = crate::db::test_conn();
        let acc = accounts::save(
            &conn,
            AccountInput {
                name: "Giro".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let head = "Buchungstag;Empfänger;Verwendungszweck;Betrag\n";
        let coffee = "05.12.2026;Café Kranz;Kartenzahlung;-3,50\n";
        let first = format!("{head}{coffee}06.12.2026;Kino;Ticket;-12,00\n");
        // Zweite Datei überlappt und enthält den Kaffee zweimal (zwei echte Käufe).
        let second = format!("{head}{coffee}{coffee}07.12.2026;Bus;Ticket;-2,90\n");
        let p1 = write(&dir, "a.csv", first.as_bytes());
        let p2 = write(&dir, "b.csv", second.as_bytes());

        let (pv, pend) = preview(&conn, &req(&p1, Some(&acc.id))).unwrap();
        commit(&conn, &pend, &acc.id, &all_new(&pv)).unwrap();
        let (pv, pend) = preview(&conn, &req(&p2, Some(&acc.id))).unwrap();
        let statuses: Vec<RowStatus> = pv.rows.iter().map(|r| r.status).collect();
        assert_eq!(
            statuses,
            vec![RowStatus::Duplicate, RowStatus::New, RowStatus::New]
        );
        commit(&conn, &pend, &acc.id, &all_new(&pv)).unwrap();
        assert_eq!(
            transactions::query(&conn, &TxFilter::default())
                .unwrap()
                .total,
            4
        );
    }

    #[test]
    fn possible_duplicates_of_manual_entries() {
        let (dir, conn) = crate::db::test_conn();
        let acc = accounts::save(
            &conn,
            AccountInput {
                name: "Giro".into(),
                ..Default::default()
            },
        )
        .unwrap();
        // Von Hand eingetragen, bevor der Kontoauszug kam.
        transactions::save_manual(
            &conn,
            TxInput {
                account_id: acc.id.clone(),
                booking_date: "2026-12-04".into(),
                amount: -6_000,
                counterparty: Some("Werkstatt".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let csv = "Datum;Name;Zweck;Betrag\n06.12.2026;Autohaus Meyer GmbH;Rechnung 77;-60,00\n06.12.2026;Autohaus Meyer GmbH;Rechnung 78;-60,00\n";
        let path = write(&dir, "c.csv", csv.as_bytes());
        let (pv, pend) = preview(&conn, &req(&path, Some(&acc.id))).unwrap();
        assert_eq!(pv.rows[0].status, RowStatus::Possible);
        assert!(pv.rows[0].matches.as_ref().unwrap().manual);
        assert_eq!(
            pv.rows[1].status,
            RowStatus::New,
            "vorhandene Buchung nur einmal belegt"
        );

        // Ohne Haken wird die mögliche Dublette übersprungen.
        let r = commit(&conn, &pend, &acc.id, &all_new(&pv)).unwrap();
        assert_eq!((r.imported, r.skipped), (1, 1));
    }

    #[test]
    fn deleted_transactions_stay_deleted_and_pdf_is_reported() {
        let (dir, conn) = crate::db::test_conn();
        let acc = accounts::save(
            &conn,
            AccountInput {
                name: "Giro".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let path = write(&dir, "d.csv", "Datum;Betrag\n01.12.2026;-1,00\n".as_bytes());
        let (pv, pend) = preview(&conn, &req(&path, Some(&acc.id))).unwrap();
        commit(&conn, &pend, &acc.id, &all_new(&pv)).unwrap();
        let id = transactions::query(&conn, &TxFilter::default())
            .unwrap()
            .items[0]
            .id
            .clone();
        transactions::delete(&conn, &id).unwrap();
        let (pv, _) = preview(&conn, &req(&path, Some(&acc.id))).unwrap();
        assert_eq!(pv.rows[0].status, RowStatus::Duplicate);

        let pdf = write(&dir, "auszug.pdf", b"%PDF-1.7 ...");
        assert!(matches!(
            preview(&conn, &req(&pdf, None)),
            Err(FinoraError::ImportFormat("pdf_not_yet"))
        ));
    }

    #[test]
    fn transfers_between_own_accounts() {
        let (dir, conn) = crate::db::test_conn();
        let giro = accounts::save(
            &conn,
            AccountInput {
                name: "Giro".into(),
                iban: Some("DE89370400440532013000".into()),
                ..Default::default()
            },
        )
        .unwrap();
        accounts::save(
            &conn,
            AccountInput {
                name: "Tagesgeld".into(),
                iban: Some("DE02120300000000202051".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let csv =
            "Datum;Empfänger;IBAN;Betrag\n01.12.2026;Ich;DE02 1203 0000 0000 2020 51;-500,00\n";
        let path = write(&dir, "e.csv", csv.as_bytes());
        let (pv, _) = preview(&conn, &req(&path, Some(&giro.id))).unwrap();
        assert_eq!(pv.rows[0].category_id.as_deref(), Some("b-transfer"));
    }
}
