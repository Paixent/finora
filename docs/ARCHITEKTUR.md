# Architektur

```
┌──────────────────────────── Finora (ein Prozess) ────────────────────────────┐
│                                                                              │
│  Oberfläche (Svelte 5, TypeScript)          Rust-Kern (Tauri 2)              │
│  src/                                       src-tauri/src/                   │
│  ├─ routes/  Übersicht, Umsätze,     IPC    ├─ commands/    Befehle          │
│  │   Konten, Kategorien, Import,    ◄────►  ├─ vault.rs     Einrichten/Sperre│
│  │   Logbuch, Einstellungen                 ├─ auth/        Hello, Touch ID  │
│  ├─ lib/components/  Dialoge,               ├─ keystore/    Schlüsselspeicher│
│  │   Seitenleiste, Update-Leiste            ├─ db/          SQLCipher + Schema│
│  ├─ lib/ledger.svelte.ts  Konten,           ├─ ledger/      Konten, Buchungen,│
│  │   Kategorien, Geld- und Datumsformat     │               Kategorien, Regeln│
│  ├─ lib/ledger/defaults.json  Standard-     ├─ import/      CSV lesen,       │
│  │   Kategorien und -Regeln (auch für Rust) │               Duplikate        │
│  ├─ lib/ai.svelte.ts, components/ai/        ├─ ai/          KI: Anbieter,    │
│  │   KI-Einstellungen, Vorschau, Prüfliste  │   Anonymisierung, Vorschläge   │
│  ├─ lib/i18n/  Sprachdateien                ├─ logbook.rs   Logbuch          │
│  └─ app.css   Themes (CSS-Variablen)        ├─ updater.rs   Auto-Update      │
│                                             └─ config.rs    Einstellungen    │
└──────────────────────────────────────────────────────────────────────────────┘
          │ Windows Hello / Touch ID     │ Credential Manager / Keychain
          ▼                              ▼
     Betriebssystem                 finora.db (verschlüsselt)
```

## Grundsätze

- **Local-first:** Alles liegt lokal. Netzwerk nur für Updates und, wenn eingeschaltet und bestätigt, für die KI-Zuordnung (später: Bankabruf).
- **Der Rust-Kern ist die einzige Stelle mit Zugriff auf Daten und Schlüssel.** Die Oberfläche bekommt nur, was sie anzeigen muss.
- **Alles wird protokolliert** (`logbook.rs`). Einträge speichern einen Aktionsschlüssel wie `security.unlocked` und Details als JSON; den Text erzeugt die Oberfläche in der gewählten Sprache (`src/lib/describe.ts`).
- **Texte nie im Code:** Alle Texte stehen in `src/lib/i18n/locales/*.json`. Englisch ist die Basis, ein Test prüft, dass jede Sprache alle Schlüssel und Platzhalter hat.
- **Themes sind CSS-Variablen** (`src/app.css`). Später werden Theme-Dateien importiert und nach Priorität überlagert; Teil-Themes setzen nur einzelne Variablen.

## Ablauf beim Start

1. Rust lädt `config.json`, protokolliert „App gestartet“ (in die Warteschlange, da noch gesperrt) und erkennt ein frisch installiertes Update am Versionswechsel.
2. Die Oberfläche fragt den Zustand ab: `needs_setup`, `locked` oder `unlocked`.
3. Parallel startet die Update-Prüfung (`check_for_updates`). Fortschritt kommt als Ereignis `finora://update`.
4. Beim Entsperren: Windows Hello / Touch ID → Schlüssel aus dem Schlüsselspeicher → Datenbank öffnen → Schema-Migrationen → wartende Logbuch-Einträge übernehmen.

## Datenbank

- `db/migrations.rs` enthält nummerierte Migrationen; die erreichte Stufe steht in `PRAGMA user_version`. Bestehende Migrationen werden nie geändert.
- Vorbereitung für Sync (Raspberry Pi, Android): Fachdaten-Tabellen bekommen zufällige Text-IDs, `created_at`, `updated_at` und `deleted_at` statt fortlaufender Nummern. Jede Datenbank hat eine zufällige `device_id` in `meta`.

## Konten, Buchungen, Kategorien

- **Beträge sind ganze Cent** (`i64`), Daten `YYYY-MM-DD`, Zeitstempel RFC 3339 in UTC. Keine Fließkommazahlen für Geld.
- **Saldo** = Anfangsbestand des Kontos + Summe seiner Buchungen. „Kontostand korrigieren“ ändert nur den Anfangsbestand.
- **Standard-Kategorien und -Regeln** stehen in `src/lib/ledger/defaults.json`. Rust bindet die Datei beim Kompilieren ein und legt sie beim ersten Entsperren an (Merker `seeded_defaults` in `meta`). Ihre IDs sind fest (`b-<schlüssel>`, Regeln `b-rule-…`), Namen kommen aus den Sprachdateien (`category.<schlüssel>`), bis man sie umbenennt. Neue Standard-Einträge nur anhängen, Schlüssel nie umbenennen.
- **Kategorien** haben eine Ebene Unterkategorien. Die Art (Ausgabe, Einnahme, Umbuchung) erbt die Unterkategorie von der Hauptkategorie. Umbuchungen zählen nicht in Monatssummen.
- **Regeln** (`ledger/rules.rs`): Vergleich auf „gefaltetem“ Text (klein, ä→ae, ß→ss, Leerraum zusammengefasst). Reihenfolge: eigene vor mitgelieferten, Priorität, Genauigkeit (IBAN > ist genau > beginnt mit > enthält), längeres Muster. Buchungen an eine eigene IBAN werden zu Umbuchungen. Regeln überschreiben nie eine von Hand gesetzte Kategorie (`category_source = 'manual'`).

## Import

- `import/csv.rs` dekodiert (UTF-8, UTF-16, Windows-1252/ISO-8859-15), erkennt Trennzeichen, Kopfzeile und Format (Sparkasse CSV-CAMT/MT940, Trade Republic, sonst allgemein) und liefert Zeilen mit Cent-Beträgen. Für das allgemeine Format kann die Oberfläche eine Spaltenzuordnung (`Mapping`) mitschicken.
- `import/mod.rs` vergleicht mit dem Bestand: Fingerabdruck = SHA-256 über Datum, Betrag, Empfänger und Zweck (normalisiert); bei Trade Republic zusätzlich die Transaktions-ID. Gleiche Buchungen in einer Datei werden mitgezählt, nicht zusammengelegt. „Mögliche Duplikate“ sind gleicher Betrag, ±3 Tage und ähnlicher Empfänger oder manuell erfasst.
- Die Vorschau liegt bis zum Import im Speicher (`AppState::pending_import`) und wird beim Sperren verworfen. `import_commit` prüft die Zeilen erneut, falls sich der Bestand inzwischen geändert hat.
- Gelöschte Buchungen behalten ihren Fingerabdruck, damit sie beim nächsten Import nicht zurückkommen. „Import rückgängig“ und „Konto löschen“ leeren ihn.
- Die Befehle für Konten, Buchungen und Import sind `async` und laufen mit `spawn_blocking`, damit große Dateien die Oberfläche nicht blockieren. Ins Logbuch wird erst nach dem Datenbankzugriff geschrieben.

## KI-Zuordnung

- `ai/settings.rs`: Einstellungen (`ai_settings` als JSON) und API-Schlüssel (`ai_key_<anbieter>`) liegen in der Tabelle `meta` der verschlüsselten Datenbank, nicht in `config.json`.
- `ai/anonymize.rs`: ersetzt IBANs, lange Nummern, E-Mail-Adressen und Namen von Privatpersonen durch Platzhalter. Daten und Beträge im Text bleiben.
- `ai/suggest.rs`: `prepare` sammelt Buchungen ohne Kategorie, fasst gleiche zusammen (gleicher Empfänger, Zweck ohne Ziffern, gleiche Richtung), anonymisiert sie und baut die Anfragen (höchstens 60 Posten je Anfrage, 300 je Durchgang, Kategorien als Kurz-IDs `c1…`). Die Vorschau liegt bis zum Senden in `AppState::pending_ai`. `interpret` prüft die Antwort gegen die echten Buchungen; vorgeschlagene Regeln müssen auf alle Buchungen des Postens passen. `apply` setzt `category_source = 'ai'` nur bei Buchungen ohne Kategorie und wendet danach die Regeln an. Regeln überschreiben weder `manual` noch `ai`.
- `ai/providers.rs`: Claude über die offizielle Rust-Bibliothek `anthropic` (strukturierte Ausgabe, Aufwand „low“, serverseitiger Ersatz bei Ablehnungen), OpenAI und Mistral über Chat Completions, Gemini über `generateContent`, Ollama über `/api/chat`, jeweils mit JSON-Schema der Antwort. HTTP-Fehler werden auf Gründe wie `auth`, `quota`, `model` abgebildet (`FinoraError::Ai`), die Oberfläche übersetzt sie.
- `ai/claude_code.rs`: startet `claude -p --output-format json --tools "" --no-session-persistence` mit der Anfrage auf stdin und liest `structured_output`.
- Fortschritt bei mehreren Teilen kommt als Ereignis `ai-progress`. Das Logbuch nennt Anbieter, Modell und Anzahl, nie Inhalte.

## Updates

- `tauri-plugin-updater` liest `latest.json` aus dem neuesten GitHub Release.
- Windows: NSIS-Installer im Modus „nur für diesen Benutzer“, Update läuft ohne Administratorrechte mit kleinem Fortschrittsfenster und startet Finora neu.
- macOS: Das `.app`-Paket wird ersetzt, danach startet Finora neu.
- In Entwicklungs-Builds sind Updates aus (sonst würde die Release-Version die Testversion überschreiben). Zum Testen: Umgebungsvariable `FINORA_DEV_UPDATER=1`.

## Plattformcode

| Bereich | Windows | macOS | andere (nur Entwicklung) |
|---|---|---|---|
| Anmeldung | `UserConsentVerifier` über `IUserConsentVerifierInterop` (an das Fenster gebunden) | `LAContext` mit `DeviceOwnerAuthentication` | keine |
| Schlüssel | Credential Manager (`CredWriteW`/`CredReadW`) | Keychain (`security-framework`) | Datei im Datenordner |
