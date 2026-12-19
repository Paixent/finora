//! Schema-Migrationen. Jede Migration läuft genau einmal, die aktuelle Stufe steht
//! in `PRAGMA user_version`. Bestehende Migrationen niemals ändern, nur neue anhängen.
//!
//! Vorbereitung für späteren Sync (Raspberry Pi, Android): neue Tabellen mit
//! Fachdaten bekommen eine zufällige Text-ID (`id TEXT PRIMARY KEY`),
//! `created_at`, `updated_at` und `deleted_at` (weiches Löschen) statt
//! fortlaufender Nummern. Das Logbuch ist lokal und davon ausgenommen.

use rusqlite::Connection;

use crate::error::Result;

const MIGRATIONS: &[&str] = &[
    // 1: Grundgerüst
    r#"
    CREATE TABLE meta (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );

    CREATE TABLE settings (
        key        TEXT PRIMARY KEY,
        value      TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );

    CREATE TABLE logbook (
        id       INTEGER PRIMARY KEY AUTOINCREMENT,
        ts       TEXT NOT NULL,
        level    TEXT NOT NULL CHECK (level IN ('info', 'warn', 'error')),
        category TEXT NOT NULL,
        action   TEXT NOT NULL,
        details  TEXT NOT NULL DEFAULT '{}'
    );
    CREATE INDEX idx_logbook_ts ON logbook (ts);
    CREATE INDEX idx_logbook_category ON logbook (category);
    "#,
];

pub const SCHEMA_VERSION: i64 = MIGRATIONS.len() as i64;

pub fn migrate(conn: &Connection) -> Result<()> {
    let current: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let version = index as i64 + 1;
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}
