//! Konten: Girokonto, Tagesgeld, Kreditkarte, Bargeld, PayPal, Depot …
//!
//! Der Kontostand ergibt sich aus Anfangssaldo plus Summe aller Buchungen.

use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};

use super::{clean, iban_valid, new_id, normalize_iban, now};
use crate::error::{FinoraError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
    Giro,
    Savings,
    CreditCard,
    Cash,
    Paypal,
    Depot,
    Other,
}

impl AccountKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Giro => "giro",
            Self::Savings => "savings",
            Self::CreditCard => "credit_card",
            Self::Cash => "cash",
            Self::Paypal => "paypal",
            Self::Depot => "depot",
            Self::Other => "other",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "giro" => Self::Giro,
            "savings" => Self::Savings,
            "credit_card" => Self::CreditCard,
            "cash" => Self::Cash,
            "paypal" => Self::Paypal,
            "depot" => Self::Depot,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: String,
    pub name: String,
    pub kind: AccountKind,
    pub institution: Option<String>,
    pub iban: Option<String>,
    pub currency: String,
    pub opening_balance: i64,
    pub color: Option<String>,
    pub archived: bool,
    /// Dispo- bzw. Kreditrahmen in Cent (positiv), falls eingetragen.
    pub overdraft_limit: Option<i64>,
    /// Aktueller Kontostand in Cent.
    pub balance: i64,
    pub transaction_count: i64,
    /// Datum der letzten Buchung.
    pub last_booking: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountInput {
    /// Leer = neues Konto anlegen.
    pub id: Option<String>,
    pub name: String,
    pub kind: Option<AccountKind>,
    pub institution: Option<String>,
    pub iban: Option<String>,
    pub currency: Option<String>,
    pub color: Option<String>,
    pub archived: Option<bool>,
    /// Nur beim Anlegen: aktueller Kontostand in Cent (wird zum Anfangssaldo).
    pub opening_balance: Option<i64>,
    /// Dispo-Rahmen in Cent. `None` = unverändert, `0` = keiner.
    pub overdraft_limit: Option<i64>,
}

const SELECT: &str = "
    SELECT a.id, a.name, a.kind, a.institution, a.iban, a.currency, a.opening_balance,
           a.color, a.archived, a.created_at, a.overdraft_limit,
           a.opening_balance + COALESCE(SUM(t.amount), 0),
           COUNT(t.id),
           MAX(t.booking_date)
    FROM accounts a
    LEFT JOIN transactions t ON t.account_id = a.id AND t.deleted_at IS NULL
    WHERE a.deleted_at IS NULL";

fn from_row(r: &Row<'_>) -> rusqlite::Result<Account> {
    Ok(Account {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: AccountKind::parse(&r.get::<_, String>(2)?),
        institution: r.get(3)?,
        iban: r.get(4)?,
        currency: r.get(5)?,
        opening_balance: r.get(6)?,
        color: r.get(7)?,
        archived: r.get::<_, i64>(8)? != 0,
        created_at: r.get(9)?,
        overdraft_limit: r.get(10)?,
        balance: r.get(11)?,
        transaction_count: r.get(12)?,
        last_booking: r.get(13)?,
    })
}

pub fn list(conn: &Connection) -> Result<Vec<Account>> {
    let mut stmt = conn.prepare(&format!(
        "{SELECT} GROUP BY a.id ORDER BY a.archived, a.sort_order, a.created_at"
    ))?;
    let rows = stmt
        .query_map([], from_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn get(conn: &Connection, id: &str) -> Result<Account> {
    conn.query_row(
        &format!("{SELECT} AND a.id = ?1 GROUP BY a.id"),
        params![id],
        from_row,
    )
    .optional()?
    .ok_or(FinoraError::NotFound)
}

/// Sucht ein Konto anhand der IBAN (z. B. „Auftragskonto“ in einer CSV-Datei).
pub fn find_by_iban(conn: &Connection, iban: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT id FROM accounts WHERE iban = ?1 AND deleted_at IS NULL ORDER BY archived LIMIT 1",
            params![iban],
            |r| r.get(0),
        )
        .optional()?)
}

/// IBANs aller eigenen Konten (für das Erkennen von Umbuchungen).
pub fn own_ibans(conn: &Connection) -> Result<Vec<(String, String)>> {
    let mut stmt = conn
        .prepare("SELECT id, iban FROM accounts WHERE iban IS NOT NULL AND deleted_at IS NULL")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn validate(input: &AccountInput) -> Result<(String, Option<String>, String)> {
    let name = input.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 80 {
        return Err(FinoraError::Invalid("name"));
    }
    let iban = input.iban.as_deref().and_then(normalize_iban);
    if let Some(iban) = &iban
        && !iban_valid(iban)
    {
        return Err(FinoraError::Invalid("iban"));
    }
    let currency = input
        .currency
        .as_deref()
        .map(|c| c.trim().to_ascii_uppercase())
        .filter(|c| !c.is_empty())
        .unwrap_or_else(|| "EUR".into());
    if currency.len() != 3 || !currency.chars().all(|c| c.is_ascii_uppercase()) {
        return Err(FinoraError::Invalid("currency"));
    }
    if input
        .overdraft_limit
        .is_some_and(|l| !(0..=100_000_000_000).contains(&l))
    {
        return Err(FinoraError::Invalid("overdraft"));
    }
    Ok((name, iban, currency))
}

/// Legt ein Konto an oder ändert es.
pub fn save(conn: &Connection, input: AccountInput) -> Result<Account> {
    let (name, iban, currency) = validate(&input)?;
    let kind = input.kind.unwrap_or(AccountKind::Giro);
    let institution = clean(input.institution);
    let color = clean(input.color);
    let ts = now();
    match input.id.as_deref().filter(|s| !s.is_empty()) {
        Some(id) => {
            let changed = conn.execute(
                "UPDATE accounts SET name = ?2, kind = ?3, institution = ?4, iban = ?5,
                        currency = ?6, color = ?7, archived = COALESCE(?8, archived), updated_at = ?9,
                        overdraft_limit = CASE WHEN ?10 IS NULL THEN overdraft_limit
                                               WHEN ?10 = 0 THEN NULL ELSE ?10 END
                 WHERE id = ?1 AND deleted_at IS NULL",
                params![
                    id,
                    name,
                    kind.as_str(),
                    institution,
                    iban,
                    currency,
                    color,
                    input.archived.map(i64::from),
                    ts,
                    input.overdraft_limit
                ],
            )?;
            if changed == 0 {
                return Err(FinoraError::NotFound);
            }
            get(conn, id)
        }
        None => {
            let id = new_id()?;
            let order: i64 = conn.query_row(
                "SELECT COALESCE(MAX(sort_order), 0) + 1 FROM accounts",
                [],
                |r| r.get(0),
            )?;
            conn.execute(
                "INSERT INTO accounts (id, name, kind, institution, iban, currency, opening_balance,
                                       color, sort_order, archived, created_at, updated_at, overdraft_limit)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, ?10, ?10, ?11)",
                params![
                    id,
                    name,
                    kind.as_str(),
                    institution,
                    iban,
                    currency,
                    input.opening_balance.unwrap_or(0),
                    color,
                    order,
                    ts,
                    input.overdraft_limit.filter(|l| *l > 0)
                ],
            )?;
            get(conn, &id)
        }
    }
}

/// Setzt den Anfangssaldo so, dass der aktuelle Kontostand `balance` ergibt.
pub fn set_balance(conn: &Connection, id: &str, balance: i64) -> Result<Account> {
    let sum: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount), 0) FROM transactions WHERE account_id = ?1 AND deleted_at IS NULL",
        params![id],
        |r| r.get(0),
    )?;
    let changed = conn.execute(
        "UPDATE accounts SET opening_balance = ?2, updated_at = ?3 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, balance - sum, now()],
    )?;
    if changed == 0 {
        return Err(FinoraError::NotFound);
    }
    get(conn, id)
}

/// Löscht ein Konto samt Buchungen (weich, für späteren Sync). Gibt die Zahl der Buchungen zurück.
pub fn delete(conn: &Connection, id: &str) -> Result<usize> {
    let tx = conn.unchecked_transaction()?;
    let ts = now();
    let changed = tx.execute(
        "UPDATE accounts SET deleted_at = ?2, updated_at = ?2 WHERE id = ?1 AND deleted_at IS NULL",
        params![id, ts],
    )?;
    if changed == 0 {
        return Err(FinoraError::NotFound);
    }
    let removed = tx.execute(
        "UPDATE transactions SET deleted_at = ?2, updated_at = ?2, fingerprint = ''
         WHERE account_id = ?1 AND deleted_at IS NULL",
        params![id, ts],
    )?;
    tx.execute(
        "UPDATE imports SET deleted_at = ?2, updated_at = ?2 WHERE account_id = ?1 AND deleted_at IS NULL",
        params![id, ts],
    )?;
    super::contracts::unlink_account(&tx, id)?;
    super::goals::unlink_account(&tx, id)?;
    tx.commit()?;
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::transactions::{self, TxInput};

    pub fn input(name: &str) -> AccountInput {
        AccountInput {
            name: name.into(),
            ..Default::default()
        }
    }

    #[test]
    fn create_update_balance_delete() {
        let (_d, conn) = crate::db::test_conn();
        let acc = save(
            &conn,
            AccountInput {
                name: " Girokonto ".into(),
                iban: Some("de89 3704 0044 0532 0130 00".into()),
                opening_balance: Some(10_000),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(acc.name, "Girokonto");
        assert_eq!(acc.iban.as_deref(), Some("DE89370400440532013000"));
        assert_eq!(acc.balance, 10_000);
        assert_eq!(acc.kind, AccountKind::Giro);
        assert_eq!(
            find_by_iban(&conn, "DE89370400440532013000")
                .unwrap()
                .as_deref(),
            Some(acc.id.as_str())
        );

        transactions::save_manual(
            &conn,
            TxInput {
                account_id: acc.id.clone(),
                booking_date: "2026-12-01".into(),
                amount: -2_550,
                counterparty: Some("Bäcker".into()),
                ..Default::default()
            },
        )
        .unwrap();
        let acc = get(&conn, &acc.id).unwrap();
        assert_eq!(acc.balance, 7_450);
        assert_eq!(acc.transaction_count, 1);
        assert_eq!(acc.last_booking.as_deref(), Some("2026-12-01"));

        let acc = set_balance(&conn, &acc.id, 50_000).unwrap();
        assert_eq!(acc.balance, 50_000);
        assert_eq!(acc.opening_balance, 52_550);

        let renamed = save(
            &conn,
            AccountInput {
                id: Some(acc.id.clone()),
                name: "Sparkasse Giro".into(),
                kind: Some(AccountKind::Giro),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(renamed.name, "Sparkasse Giro");
        assert_eq!(renamed.iban, None, "IBAN wurde entfernt");

        assert_eq!(delete(&conn, &acc.id).unwrap(), 1);
        assert!(list(&conn).unwrap().is_empty());
        assert!(matches!(get(&conn, &acc.id), Err(FinoraError::NotFound)));
    }

    #[test]
    fn validates_input() {
        let (_d, conn) = crate::db::test_conn();
        assert!(matches!(
            save(&conn, input("  ")),
            Err(FinoraError::Invalid("name"))
        ));
        let mut bad = input("Konto");
        bad.iban = Some("DE00 1234".into());
        assert!(matches!(
            save(&conn, bad),
            Err(FinoraError::Invalid("iban"))
        ));
        let mut cur = input("Konto");
        cur.currency = Some("Euro".into());
        assert!(matches!(
            save(&conn, cur),
            Err(FinoraError::Invalid("currency"))
        ));
    }
}
