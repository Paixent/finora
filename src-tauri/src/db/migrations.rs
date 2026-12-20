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
    // 2: Konten, Buchungen, Kategorien, Regeln, Importe.
    // Aufzählungswerte (Kontoart usw.) prüft der Rust-Kern, nicht die Datenbank,
    // damit neue Werte keine Migration brauchen. Beträge in Cent.
    r#"
    CREATE TABLE accounts (
        id              TEXT PRIMARY KEY,
        name            TEXT NOT NULL,
        kind            TEXT NOT NULL,
        institution     TEXT,
        iban            TEXT,
        currency        TEXT NOT NULL DEFAULT 'EUR',
        opening_balance INTEGER NOT NULL DEFAULT 0,
        color           TEXT,
        sort_order      INTEGER NOT NULL DEFAULT 0,
        archived        INTEGER NOT NULL DEFAULT 0,
        created_at      TEXT NOT NULL,
        updated_at      TEXT NOT NULL,
        deleted_at      TEXT
    );

    CREATE TABLE categories (
        id          TEXT PRIMARY KEY,
        parent_id   TEXT REFERENCES categories (id),
        builtin_key TEXT,
        name        TEXT,
        kind        TEXT NOT NULL,
        color       TEXT,
        sort_order  INTEGER NOT NULL DEFAULT 0,
        created_at  TEXT NOT NULL,
        updated_at  TEXT NOT NULL,
        deleted_at  TEXT
    );

    CREATE TABLE rules (
        id          TEXT PRIMARY KEY,
        category_id TEXT NOT NULL REFERENCES categories (id),
        field       TEXT NOT NULL,
        operator    TEXT NOT NULL,
        pattern     TEXT NOT NULL,
        direction   TEXT,
        amount_min  INTEGER,
        amount_max  INTEGER,
        priority    INTEGER NOT NULL DEFAULT 0,
        enabled     INTEGER NOT NULL DEFAULT 1,
        builtin     INTEGER NOT NULL DEFAULT 0,
        created_at  TEXT NOT NULL,
        updated_at  TEXT NOT NULL,
        deleted_at  TEXT
    );

    CREATE TABLE imports (
        id         TEXT PRIMARY KEY,
        account_id TEXT NOT NULL REFERENCES accounts (id),
        format     TEXT NOT NULL,
        file_name  TEXT,
        file_hash  TEXT NOT NULL,
        imported   INTEGER NOT NULL DEFAULT 0,
        duplicates INTEGER NOT NULL DEFAULT 0,
        skipped    INTEGER NOT NULL DEFAULT 0,
        date_from  TEXT,
        date_to    TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        deleted_at TEXT
    );

    CREATE TABLE transactions (
        id                TEXT PRIMARY KEY,
        account_id        TEXT NOT NULL REFERENCES accounts (id),
        booking_date      TEXT NOT NULL,
        value_date        TEXT,
        amount            INTEGER NOT NULL,
        currency          TEXT NOT NULL DEFAULT 'EUR',
        counterparty      TEXT,
        counterparty_iban TEXT,
        counterparty_bic  TEXT,
        purpose           TEXT,
        booking_text      TEXT,
        creditor_id       TEXT,
        mandate_ref       TEXT,
        end_to_end_ref    TEXT,
        external_id       TEXT,
        category_id       TEXT REFERENCES categories (id),
        category_source   TEXT,
        rule_id           TEXT,
        note              TEXT,
        source            TEXT NOT NULL,
        import_id         TEXT REFERENCES imports (id),
        fingerprint       TEXT NOT NULL DEFAULT '',
        created_at        TEXT NOT NULL,
        updated_at        TEXT NOT NULL,
        deleted_at        TEXT
    );
    CREATE INDEX idx_tx_account_date ON transactions (account_id, booking_date);
    CREATE INDEX idx_tx_date ON transactions (booking_date);
    CREATE INDEX idx_tx_category ON transactions (category_id);
    CREATE INDEX idx_tx_fingerprint ON transactions (account_id, fingerprint);
    CREATE INDEX idx_tx_import ON transactions (import_id);
    CREATE INDEX idx_categories_parent ON categories (parent_id);
    CREATE INDEX idx_rules_category ON rules (category_id);
    "#,
    // 3: Verträge und Abos, Ratenkäufe, ignorierte Vorschläge für wiederkehrende Zahlungen.
    r#"
    CREATE TABLE contracts (
        id             TEXT PRIMARY KEY,
        name           TEXT NOT NULL,
        kind           TEXT NOT NULL,
        account_id     TEXT REFERENCES accounts (id),
        category_id    TEXT REFERENCES categories (id),
        amount         INTEGER NOT NULL,
        interval       TEXT NOT NULL,
        next_date      TEXT,
        match_pattern  TEXT,
        term_end       TEXT,
        notice_value   INTEGER,
        notice_unit    TEXT,
        renewal_months INTEGER,
        note           TEXT,
        ended_at       TEXT,
        created_at     TEXT NOT NULL,
        updated_at     TEXT NOT NULL,
        deleted_at     TEXT
    );

    CREATE TABLE plans (
        id           TEXT PRIMARY KEY,
        name         TEXT NOT NULL,
        kind         TEXT NOT NULL,
        provider     TEXT,
        account_id   TEXT REFERENCES accounts (id),
        category_id  TEXT REFERENCES categories (id),
        principal    INTEGER,
        installment  INTEGER NOT NULL,
        count        INTEGER NOT NULL,
        final_amount INTEGER,
        first_date   TEXT NOT NULL,
        interval     TEXT NOT NULL,
        paid_off_at  TEXT,
        note         TEXT,
        created_at   TEXT NOT NULL,
        updated_at   TEXT NOT NULL,
        deleted_at   TEXT
    );

    CREATE TABLE recurring_dismissed (
        key        TEXT PRIMARY KEY,
        created_at TEXT NOT NULL
    );
    "#,
    // 4: Budgets je Kategorie, Dispo-Rahmen der Konten, ausgeblendete Warnungen.
    r#"
    ALTER TABLE accounts ADD COLUMN overdraft_limit INTEGER;

    CREATE TABLE budgets (
        id          TEXT PRIMARY KEY,
        category_id TEXT NOT NULL REFERENCES categories (id),
        amount      INTEGER NOT NULL,
        created_at  TEXT NOT NULL,
        updated_at  TEXT NOT NULL,
        deleted_at  TEXT
    );
    CREATE INDEX idx_budgets_category ON budgets (category_id);

    CREATE TABLE alerts_dismissed (
        key        TEXT PRIMARY KEY,
        created_at TEXT NOT NULL
    );
    "#,
    // 5: Sparziele und Rücklagentöpfe mit Ein- und Auszahlungen, Monatsstände der
    // Konten für den Verlauf des Vermögens.
    r#"
    CREATE TABLE goals (
        id            TEXT PRIMARY KEY,
        name          TEXT NOT NULL,
        kind          TEXT NOT NULL,
        target_amount INTEGER,
        target_date   TEXT,
        monthly       INTEGER,
        account_id    TEXT REFERENCES accounts (id),
        note          TEXT,
        done_at       TEXT,
        created_at    TEXT NOT NULL,
        updated_at    TEXT NOT NULL,
        deleted_at    TEXT
    );

    CREATE TABLE goal_entries (
        id         TEXT PRIMARY KEY,
        goal_id    TEXT NOT NULL REFERENCES goals (id),
        date       TEXT NOT NULL,
        amount     INTEGER NOT NULL,
        note       TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        deleted_at TEXT
    );
    CREATE INDEX idx_goal_entries_goal ON goal_entries (goal_id, date);

    CREATE TABLE balance_snapshots (
        month      TEXT NOT NULL,
        account_id TEXT NOT NULL REFERENCES accounts (id),
        balance    INTEGER NOT NULL,
        updated_at TEXT NOT NULL,
        PRIMARY KEY (month, account_id)
    );
    "#,
    // 6: Plugins: Freigaben (an, Rechte, Prüfsumme der Datei) und eigene Daten je Plugin.
    r#"
    CREATE TABLE plugins (
        id         TEXT PRIMARY KEY,
        enabled    INTEGER NOT NULL DEFAULT 0,
        granted    TEXT NOT NULL DEFAULT '[]',
        sha256     TEXT,
        version    TEXT,
        created_at TEXT NOT NULL,
        updated_at TEXT NOT NULL
    );

    CREATE TABLE plugin_data (
        plugin_id  TEXT NOT NULL,
        key        TEXT NOT NULL,
        value      TEXT NOT NULL,
        updated_at TEXT NOT NULL,
        PRIMARY KEY (plugin_id, key)
    );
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
