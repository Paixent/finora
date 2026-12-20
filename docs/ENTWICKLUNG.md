# Entwicklung

## Voraussetzungen

- [Node.js](https://nodejs.org) 22 oder neuer
- [Rust](https://rustup.rs) (stable, mindestens 1.94.1) mit dem Ziel für WebAssembly: `rustup target add wasm32-unknown-unknown`
- Systempakete laut [Tauri-Voraussetzungen](https://v2.tauri.app/start/prerequisites/)
  - Windows: Microsoft C++ Build Tools, WebView2 (in Windows 10/11 enthalten), Perl (z. B. Strawberry Perl, für die mitgebaute OpenSSL von SQLCipher)
  - macOS: Xcode Command Line Tools
  - Linux (nur zum Entwickeln): `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev`

## Starten

```bash
npm install
npm run tauri dev
```

Beim ersten Mal baut Cargo SQLCipher und OpenSSL mit; das dauert einige Minuten. Vor dem Start baut `npm run plugins:build` die mitgelieferten Plugins aus `plugins/` zu WebAssembly und legt sie nach `src-tauri/bundled-plugins/`, wo der Rust-Kern sie einbindet. Ohne diese Dateien bricht `cargo build` mit einem Hinweis ab; einmal `npm run plugins:build` genügt.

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
- `http://localhost:1420/erweiterungen?state=unlocked&demo=1&tab=themes` (`themes`, `languages`, `plugins` oder `marketplace`; die Attrappe `src/lib/mock-extensions.ts` hat ein installiertes Theme, eine Beispiel-Liste für den Marketplace und prüft eingefügte Themes wie der Rust-Kern)
- `http://localhost:1420/plugin?state=unlocked&demo=1&id=verleihen&page=main` (Seite eines Plugins). Die Attrappe führt die echten Plugin-Dateien aus `src-tauri/bundled-plugins/` im Browser aus, `npm run plugins:build` muss also einmal gelaufen sein. Mit `demo=1` legen die Plugins Beispieldaten an, `&plugins=on` schaltet sie ohne Beispielkonten ein.
- `&auth=off` (Systemanmeldung nicht verfügbar), `&update=available` (Update simulieren), `&themes=ozean,schwarz-weiss` (Theme-Stapel, das erste liegt oben)

## Prüfen und testen

```bash
npm run check          # Svelte- und TypeScript-Typen
npm test               # Sprachdateien (auch KI-, Erweiterungs- und Logbuch-Texte), Kategorienamen, Versionsnummern, Updater-Konfiguration, Marketplace-Liste und Themes
cd src-tauri
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test             # Verschlüsselung, Logbuch, Tresor, Konten, Regeln, CSV-Formate, Duplikate, KI (Anonymisierung, Vorschläge, Fehler), Berichte, PDF und Excel, Themes, Sprachen, Marketplace, Plugin-Sandbox
cd ../plugins
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test             # SDK und die mitgelieferten Plugins (laufen dabei nativ, mit einer Attrappe von Finora)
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
│  ├─ routes/              Seiten: Übersicht, umsaetze/, konten/, kategorien/, vertraege/, budgets/, prognose/, sparziele/, vermoegen/, berichte/, import/, logbuch/, einstellungen/, erweiterungen/, plugin/
│  ├─ lib/components/      Einrichtung, Sperre, Seitenleiste, Update-Leiste, ⓘ-Erklärung, Dialog, Linien- und Säulendiagramm
│  ├─ lib/components/ledger/  Dialoge für Buchung, Konto, Kategorie, Regel; Betrag, Kategorie-Auswahl
│  ├─ lib/components/contracts/  Dialoge für Verträge und Ratenkäufe
│  ├─ lib/components/planning/   Dialog für Budgets
│  ├─ lib/components/wealth/     Dialoge für Sparziele und Ein-/Auszahlungen
│  ├─ lib/components/ai/   KI-Einstellungen und Dialog (Vorschau, Prüfliste)
│  ├─ lib/components/extensions/  Themes, Sprachen, Plugins und Marketplace unter Erweiterungen, Dialoge zum Erstellen
│  ├─ lib/components/plugin/      zeichnet die Oberfläche eines Plugins (Bausteine aus JSON)
│  ├─ lib/themes/          mitgelieferte Themes (finora-rot.json ist die Grundlage)
│  ├─ lib/themes.svelte.ts Theme-Stapel, abgeleitete Farben, Farben für Exporte
│  ├─ lib/extensions.svelte.ts  installierte Plugins für Seitenleiste und Übersicht
│  ├─ lib/ledger/defaults.json  Standard-Kategorien und -Regeln
│  ├─ lib/ledger.svelte.ts Konten und Kategorien für alle Seiten, Geld- und Datumsformat
│  ├─ lib/i18n/locales/    Sprachdateien (en.json ist die Basis)
│  ├─ lib/api.ts           Aufrufe an den Rust-Kern
│  ├─ lib/export.ts        Texte, Formate und Theme-Farben für PDF- und Excel-Exporte
│  └─ app.css              Grundstil (Farben von Finora Rot als Rückfall)
├─ src-tauri/              Rust-Kern (siehe docs/ARCHITEKTUR.md)
│  ├─ src/export/report.typ  Typst-Vorlage für PDF-Berichte
│  ├─ fonts/               Schrift für PDF-Berichte (SIL Open Font License)
│  ├─ tauri.conf.json      App-, Installer- und Updater-Konfiguration
│  └─ capabilities/        Rechte der Oberfläche
├─ plugins/                Plugin-SDK (sdk/) und die mitgelieferten Plugins verleihen/ und monatsabschluss/
├─ marketplace/            offizielle Marketplace-Liste (index.json) und ihre Themes
├─ scripts/                Versionsnummer setzen, Plugins bauen, Marketplace-Liste schreiben, Tests
├─ design/                 Quelldatei des App-Icons
└─ .github/workflows/      CI und Release
```

## Texte und Sprachen

Neue Texte kommen immer in `src/lib/i18n/locales/en.json` und `de.json`; `npm test` meldet fehlende Schlüssel, falsche Platzhalter und Fehlergründe aus dem Rust-Kern ohne Text. Weitere Sprachen werden nicht mehr in die App eingebaut, sondern als Datei installiert, siehe [SPRACHEN.md](SPRACHEN.md).

## Themes und Plugins

- Neue mitgelieferte Themes: JSON-Datei in `src/lib/themes/` und in `src-tauri/src/extensions/themes.rs` (`BUILTIN`) eintragen. Format: [THEMES.md](THEMES.md).
- Themes für den Marketplace: Datei in `marketplace/themes/`, dann `npm run marketplace`. Siehe [MARKETPLACE.md](MARKETPLACE.md).
- Plugins: [PLUGINS.md](PLUGINS.md). Ein neues mitgeliefertes Plugin kommt in `plugins/`, in `plugins/Cargo.toml`, in `scripts/build-plugins.mjs`, in `src-tauri/build.rs` und in `src-tauri/src/plugins/mod.rs` (`BUILTIN`).

## App-Icon ändern

`design/finora-icon.svg` bearbeiten, als 1024×1024-PNG exportieren und `npx tauri icon design/finora-icon-1024.png -o src-tauri/icons` ausführen.
