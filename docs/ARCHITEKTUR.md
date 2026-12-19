# Architektur

```
┌──────────────────────────── Finora (ein Prozess) ────────────────────────────┐
│                                                                              │
│  Oberfläche (Svelte 5, TypeScript)          Rust-Kern (Tauri 2)              │
│  src/                                       src-tauri/src/                   │
│  ├─ routes/  Übersicht, Logbuch,     IPC    ├─ commands.rs  Befehle          │
│  │           Einstellungen          ◄────►  ├─ vault.rs     Einrichten/Sperre│
│  ├─ lib/components/  Einrichtung,           ├─ auth/        Hello, Touch ID  │
│  │           Sperre, Update-Leiste          ├─ keystore/    Schlüsselspeicher│
│  ├─ lib/i18n/  Sprachdateien                ├─ db/          SQLCipher + Schema│
│  └─ app.css   Themes (CSS-Variablen)        ├─ logbook.rs   Logbuch          │
│                                             ├─ updater.rs   Auto-Update      │
│                                             └─ config.rs    Einstellungen    │
└──────────────────────────────────────────────────────────────────────────────┘
          │ Windows Hello / Touch ID     │ Credential Manager / Keychain
          ▼                              ▼
     Betriebssystem                 finora.db (verschlüsselt)
```

## Grundsätze

- **Local-first:** Alles liegt lokal. Netzwerk nur für Updates (später: Bankabruf, optionale KI).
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
