//! Verschlüsselte SQLite-Datenbank (SQLCipher, AES-256).
//!
//! Die gesamte Datei inklusive WAL-Journal ist verschlüsselt. Ohne den Schlüssel
//! aus dem Schlüsselspeicher (oder den Wiederherstellungsschlüssel) ist sie nicht lesbar.

mod migrations;

use std::path::Path;

use rusqlite::{Connection, ErrorCode, OptionalExtension, params};
use zeroize::Zeroizing;

use crate::crypto::{self, DbKey};
use crate::error::{FinoraError, Result};

pub use migrations::SCHEMA_VERSION;

/// Öffnet (oder erstellt) die Datenbank mit dem gegebenen Schlüssel und bringt
/// das Schema auf den neuesten Stand.
pub fn open(path: &Path, key: &DbKey) -> Result<Connection> {
    let conn = Connection::open(path)?;
    apply_key(&conn, key)?;
    verify_key(&conn)?;
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA journal_mode = WAL;
         PRAGMA secure_delete = ON;",
    )?;
    migrations::migrate(&conn)?;
    crate::ledger::categories::seed_defaults(&conn)?;
    Ok(conn)
}

/// Verschlüsselte Testdatenbank in einem temporären Ordner.
#[cfg(test)]
pub fn test_conn() -> (tempfile::TempDir, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let key = crypto::generate_key().unwrap();
    let conn = open(&dir.path().join("test.db"), &key).unwrap();
    (dir, conn)
}

fn apply_key(conn: &Connection, key: &DbKey) -> Result<()> {
    let hex = crypto::key_to_hex(key);
    let pragma = Zeroizing::new(format!("PRAGMA key = \"x'{}'\";", hex.as_str()));
    conn.execute_batch(&pragma)?;
    Ok(())
}

/// Erst beim ersten Lesen merkt SQLCipher, ob der Schlüssel passt.
fn verify_key(conn: &Connection) -> Result<()> {
    match conn.query_row("SELECT count(*) FROM sqlite_master", [], |r| {
        r.get::<_, i64>(0)
    }) {
        Ok(_) => Ok(()),
        Err(rusqlite::Error::SqliteFailure(e, _)) if e.code == ErrorCode::NotADatabase => {
            Err(FinoraError::KeyInvalid)
        }
        Err(e) => Err(e.into()),
    }
}

/// SQLCipher-Version, um sicherzugehen, dass wirklich verschlüsselt wird.
pub fn cipher_version(conn: &Connection) -> Result<Option<String>> {
    Ok(conn
        .query_row("PRAGMA cipher_version", [], |r| r.get::<_, String>(0))
        .optional()?)
}

pub fn get_meta(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row("SELECT value FROM meta WHERE key = ?1", params![key], |r| {
            r.get(0)
        })
        .optional()?)
}

pub fn set_meta(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_encrypted_database() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        let key = crypto::generate_key().unwrap();
        {
            let conn = open(&path, &key).unwrap();
            assert!(
                cipher_version(&conn)
                    .unwrap()
                    .is_some_and(|v| !v.is_empty())
            );
            set_meta(&conn, "hallo", "welt").unwrap();
        }
        let raw = std::fs::read(&path).unwrap();
        assert!(
            !raw.starts_with(b"SQLite format 3\0"),
            "Datei darf nicht im Klartext sein"
        );
        assert!(
            !raw.windows(4).any(|w| w == b"welt"),
            "Inhalt darf nicht lesbar sein"
        );

        let conn = open(&path, &key).unwrap();
        assert_eq!(get_meta(&conn, "hallo").unwrap().as_deref(), Some("welt"));
    }

    #[test]
    fn rejects_wrong_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        let key = crypto::generate_key().unwrap();
        drop(open(&path, &key).unwrap());
        let other = crypto::generate_key().unwrap();
        assert!(matches!(open(&path, &other), Err(FinoraError::KeyInvalid)));
    }

    #[test]
    fn migrations_are_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        let key = crypto::generate_key().unwrap();
        drop(open(&path, &key).unwrap());
        let conn = open(&path, &key).unwrap();
        let v: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, SCHEMA_VERSION);
    }
}
