# Entwicklung

## Voraussetzungen

- [Node.js](https://nodejs.org) 22 oder neuer
- [Rust](https://rustup.rs) (stable, mindestens 1.94.1)
- Systempakete laut [Tauri-Voraussetzungen](https://v2.tauri.app/start/prerequisites/)
  - Windows: Microsoft C++ Build Tools, WebView2 (in Windows 10/11 enthalten), Perl (z. B. Strawberry Perl, für die mitgebaute OpenSSL von SQLCipher)
  - macOS: Xcode Command Line Tools
  - Linux (nur zum Entwickeln): `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev`

## Starten

```bash
npm install
npm run tauri dev
```

Beim ersten Mal baut Cargo SQLCipher und OpenSSL mit; das dauert einige Minuten.

### Nur die Oberfläche im Browser

```bash
npm run dev
```

Ohne Tauri springt eine Attrappe des Rust-Kerns ein (`src/lib/mock.ts`). Über URL-Parameter lassen sich Zustände ansehen, z. B.

- `http://localhost:1420/?state=needs_setup&platform=windows`
- `http://localhost:1420/?state=locked&platform=macos&mode=dark`
- `http://localhost:1420/logbuch?state=unlocked&lang=en`
- `http://localhost:1420/?state=unlocked&demo=1` (Beispielkonten und drei Monate Buchungen, `src/lib/mock-ledger.ts`)
- `http://localhost:1420/vertraege?state=unlocked&demo=1` (Verträge, erkannte Abos und Ratenkäufe; die Attrappe `src/lib/mock-commitments.ts` rechnet vereinfacht wie der Rust-Kern)
- `http://localhost:1420/budgets?state=unlocked&demo=1` und `/prognose?…` (Budgets, Hinweise und Prognose aus `src/lib/mock-planning.ts`, ebenfalls vereinfacht)
- `http://localhost:1420/sparziele?state=unlocked&demo=1` und `/vermoegen?…` (`&ansicht=rente` für den Altersvorsorge-Rechner; Töpfe, Depotverlauf und Rentenplan aus `src/lib/mock-wealth.ts`)
- `http://localhost:1420/berichte?state=unlocked&demo=1` (`&jahr=2026` für den Jahresbericht, `&monat=2026-11` für einen bestimmten Monat; `src/lib/mock-reports.ts` rechnet aus den Beispielbuchungen, Export schreibt im Browser keine Datei)
- `http://localhost:1420/?state=unlocked&demo=1&ai=claude` (KI-Zuordnung eingeschaltet; die Attrappe `src/lib/mock-ai.ts` sendet nichts, sondern antwortet mit festen Vorschlägen. Statt `claude` geht jeder Anbieter: `claude_code`, `openai`, `gemini`, `mistral`, `ollama`)
- `&auth=off` (Systemanmeldung nicht verfügbar), `&update=available` (Update simulieren), `&theme=schwarz-weiss`

## Prüfen und testen

```bash
npm run check          # Svelte- und TypeScript-Typen
npm test               # Sprachdateien (auch KI-Texte), Kategorienamen, Versionsnummern, Updater-Konfiguration
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test             # Verschlüsselung, Logbuch, Tresor, Konten, Regeln, CSV-Formate, Duplikate, KI (Anonymisierung, Vorschläge, Fehler), Berichte, PDF und Excel
```

Beispiel-Exporte mit einem Jahr Testdaten (Monat und Jahr, Deutsch und Englisch, PDF und Excel) schreibt ein eigener Test in einen Ordner:

```bash
cd src-tauri
FINORA_EXPORT_OUT=/tmp/finora-exporte cargo test --lib write_samples -- --ignored
```

Die GitHub Action **CI** führt das bei jedem Push aus und baut auf `main` zusätzlich Test-Installer für Windows und macOS (unter *Actions* → Lauf → *Artifacts*, ohne Update-Signatur).

## Aufbau

```
finora/
├─ src/                    Oberfläche (SvelteKit als Single-Page-App)
│  ├─ routes/              Seiten: Übersicht, umsaetze/, konten/, kategorien/, vertraege/, budgets/, prognose/, sparziele/, vermoegen/, berichte/, import/, logbuch/, einstellungen/
│  ├─ lib/components/      Einrichtung, Sperre, Seitenleiste, Update-Leiste, ⓘ-Erklärung, Dialog, Linien- und Säulendiagramm
│  ├─ lib/components/ledger/  Dialoge für Buchung, Konto, Kategorie, Regel; Betrag, Kategorie-Auswahl
│  ├─ lib/components/contracts/  Dialoge für Verträge und Ratenkäufe
│  ├─ lib/components/planning/   Dialog für Budgets
│  ├─ lib/components/wealth/     Dialoge für Sparziele und Ein-/Auszahlungen
│  ├─ lib/components/ai/   KI-Einstellungen und Dialog (Vorschau, Prüfliste)
│  ├─ lib/ledger/defaults.json  Standard-Kategorien und -Regeln
│  ├─ lib/ledger.svelte.ts Konten und Kategorien für alle Seiten, Geld- und Datumsformat
│  ├─ lib/i18n/locales/    Sprachdateien (en.json ist die Basis)
│  ├─ lib/api.ts           Aufrufe an den Rust-Kern
│  ├─ lib/export.ts        Texte, Formate und Theme-Farben für PDF- und Excel-Exporte
│  └─ app.css              Themes und Grundstil
├─ src-tauri/              Rust-Kern (siehe docs/ARCHITEKTUR.md)
│  ├─ src/export/report.typ  Typst-Vorlage für PDF-Berichte
│  ├─ fonts/               Schrift für PDF-Berichte (SIL Open Font License)
│  ├─ tauri.conf.json      App-, Installer- und Updater-Konfiguration
│  └─ capabilities/        Rechte der Oberfläche
├─ scripts/                Versionsnummer setzen, Tests
├─ design/                 Quelldatei des App-Icons
└─ .github/workflows/      CI und Release
```

## Eine neue Sprache hinzufügen

1. `src/lib/i18n/locales/en.json` kopieren, z. B. nach `fr.json`.
2. Alle Werte übersetzen, die Platzhalter in `{geschweiften Klammern}` unverändert lassen. Schlüssel mit `.one` am Ende sind die Einzahl (für `count = 1`), z. B. `tx.count.one` = „{count} Buchung“.
3. In `src/lib/i18n/index.svelte.ts` importieren und in `locales` eintragen.
4. `npm test` prüft, ob nichts fehlt.

## App-Icon ändern

`design/finora-icon.svg` bearbeiten, als 1024×1024-PNG exportieren und `npx tauri icon design/finora-icon-1024.png -o src-tauri/icons` ausführen.
