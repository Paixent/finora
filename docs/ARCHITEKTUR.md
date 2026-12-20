# Architektur

```
┌──────────────────────────── Finora (ein Prozess) ────────────────────────────┐
│                                                                              │
│  Oberfläche (Svelte 5, TypeScript)          Rust-Kern (Tauri 2)              │
│  src/                                       src-tauri/src/                   │
│  ├─ routes/  Übersicht, Umsätze,     IPC    ├─ commands/    Befehle          │
│  │   Konten, Kategorien, Verträge,  ◄────►  ├─ vault.rs     Einrichten/Sperre│
│  │   Budgets, Prognose, Sparziele,          ├─ auth/        Hello, Touch ID  │
│  │   Vermögen, Berichte, Import …           ├─ export/      PDF (Typst),     │
│  │                                          │               Excel            │
│  ├─ lib/components/  Dialoge,               ├─ keystore/    Schlüsselspeicher│
│  │   Seitenleiste, Update-Leiste            ├─ db/          SQLCipher + Schema│
│  ├─ lib/ledger.svelte.ts  Konten,           ├─ ledger/      Konten, Buchungen,│
│  │   Kategorien, Geld- und Datumsformat     │   Kategorien, Regeln, Verträge │
│  ├─ lib/ledger/defaults.json  Standard-     ├─ import/      CSV lesen,       │
│  │   Kategorien und -Regeln (auch für Rust) │               Duplikate        │
│  ├─ lib/ai.svelte.ts, components/ai/        ├─ ai/          KI: Anbieter,    │
│  │   KI-Einstellungen, Vorschau, Prüfliste  │   Anonymisierung, Vorschläge   │
│  ├─ lib/i18n/  Sprachdateien                ├─ extensions/  Themes, Sprachen,│
│  ├─ lib/themes.svelte.ts  Theme-Stapel      │   Marketplace                  │
│  ├─ components/extensions/  Erweiterungen   ├─ plugins/     WASM-Sandbox,    │
│  ├─ components/plugin/  Plugin-Bausteine    │   Rechte, Speicher             │
│  └─ app.css   Grundstil                     ├─ logbook.rs   Logbuch          │
│                                             ├─ updater.rs   Auto-Update      │
│                                             └─ config.rs    Einstellungen    │
└──────────────────────────────────────────────────────────────────────────────┘
          │ Windows Hello / Touch ID     │ Credential Manager / Keychain
          ▼                              ▼
     Betriebssystem                 finora.db (verschlüsselt)
```

## Grundsätze

- **Local-first:** Alles liegt lokal. Netzwerk nur für Updates, für den Marketplace (erst nach Klick auf „Liste laden“) und, wenn eingeschaltet und bestätigt, für die KI (später: Bankabruf).
- **Der Rust-Kern ist die einzige Stelle mit Zugriff auf Daten und Schlüssel.** Die Oberfläche bekommt nur, was sie anzeigen muss.
- **Alles wird protokolliert** (`logbook.rs`). Einträge speichern einen Aktionsschlüssel wie `security.unlocked` und Details als JSON; den Text erzeugt die Oberfläche in der gewählten Sprache (`src/lib/describe.ts`).
- **Texte nie im Code:** Alle Texte stehen in `src/lib/i18n/locales/*.json`. Englisch ist die Basis, ein Test prüft, dass jede Sprache alle Schlüssel und Platzhalter hat.
- **Themes sind CSS-Variablen.** Theme-Dateien werden nach Priorität überlagert; Teil-Themes setzen nur einzelne Variablen (siehe unten).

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

## Verträge, Abos und Ratenkäufe

- Tabellen `contracts`, `plans` und `recurring_dismissed` (Migration 3). Gespeichert wird nur, was man einträgt; alles Abgeleitete (letzte Zahlung, aktueller Preis, nächste Fälligkeit, Kündigungsfrist, bezahlte Raten) rechnet der Kern bei jeder Abfrage neu aus. So bleibt nichts veraltet, wenn Umsätze dazukommen oder gelöscht werden.
- `ledger/recurring.rs`: Erkennung. Buchungen der letzten 15 Monate (ohne Umbuchungen und Bargeld) werden nach Empfänger (gefaltet, ohne Ziffern) und Richtung gruppiert und nach Betragsstufen geteilt (Preiserhöhungen bis etwa 25 % bleiben zusammen, 0,99 € und 9,99 € bei Apple nicht). Rhythmus = Median der Abstände (wöchentlich bis jährlich), mindestens drei Viertel der Abstände müssen passen, eine ausgelassene Zahlung ist erlaubt. Liegt die letzte Zahlung mehr als anderthalb Rhythmen zurück, gilt die Zahlung als beendet. Vorschläge haben einen festen Schlüssel `in|out` + Empfänger + Rhythmus; ausgeblendete stehen in `recurring_dismissed`. Vorschläge, die schon zu einem Vertrag passen, erscheinen nicht.
- `ledger/contracts.rs`: Ein Vertrag findet seine Buchungen über „Erkennen an“ (gefalteter Text in Empfänger oder Zweck), gleiche Richtung und höchstens dreifach abweichenden Betrag. Daraus: letzte Zahlung, Preis vorher, Zahlungen im letzten Jahr, nächste Fälligkeit (Monate werden vom Startdatum gezählt, damit der 31. nicht zum 28. wird). Kündigungsfrist: Mindestlaufzeit, bei automatischer Verlängerung so oft verlängert, bis sie in der Zukunft liegt, minus Frist in Tagen, Wochen oder Monaten.
- `ledger/plans.rs`: Ratenplan aus erster Rate, Anzahl, Rhythmus und optional anderer Schlussrate. Eine Rate gilt als bezahlt, sobald ihr Termin erreicht ist; „vorzeitig abbezahlt“ schließt den Plan. Zinsen = Summe der Raten − Kaufpreis.
- `ledger/commitments.rs`: Zusammenfassung für Übersicht und Vertragsseite: Fixkosten und feste Einnahmen pro Monat, Raten pro Monat, Restschuld, Fälligkeiten der nächsten 30 Tage, Kündigungsfristen in den nächsten 60 Tagen, Preiserhöhungen der letzten 60 Tage.
- Löschen eines Kontos löst die Verknüpfung (Verträge bleiben), Löschen einer Kategorie hängt Verträge und Raten an die übergeordnete Kategorie.

## Budgets, Hinweise und Prognose

- Migration 4: Spalte `accounts.overdraft_limit` (Dispo-Rahmen in Cent, `NULL` = keiner), Tabellen `budgets` (eine Zeile je Kategorie, Betrag pro Monat) und `alerts_dismissed` (ausgeblendete Hinweise nach Schlüssel). Wie bei Verträgen wird nur gespeichert, was man einträgt; Verbrauch, Durchschnitt, Hinweise und Prognose rechnet der Kern bei jeder Abfrage neu.
- `ledger/budgets.rs`: Ausgaben je Kategorie im Monat (nur Kategorien der Art `expense`, Unterkategorien zusätzlich bei der Oberkategorie, Erstattungen mindern), Ampel ab 80 % gelb und über 100 % rot, Anteil des vergangenen Monats für den Strich „Heute“. Durchschnitt und Vorschläge aus den bis zu drei vollen Monaten davor (`forecast::full_months`: ein Monat zählt, wenn die Daten spätestens am 5. beginnen). Löschen einer Kategorie gibt ihr Budget an die Oberkategorie weiter, falls diese keins hat.
- `ledger/forecast.rs`: Startwert = Stand aller Konten außer Depots. Verträge und Raten zählen an ihren Terminen; der Rest ist der Monatsdurchschnitt ohne Umbuchungen minus der festen Zahlungen, die in diesen Monaten schon gebucht wurden. Im laufenden Monat zählt nur der Rest ab morgen. „Was wäre wenn“-Szenarien kommen von der Oberfläche mit und werden nicht gespeichert; die Antwort enthält den Stand mit und ohne Szenarien. `account_lows` rechnet je Girokonto Tag für Tag die festen Zahlungen der nächsten 30 Tage (Verträge und Raten ohne Konto zählen beim Girokonto mit den meisten Buchungen).
- `ledger/alerts.rs`: sammelt Hinweise aus `account_lows`, Budgets, Kündigungsfristen und Preiserhöhungen (`commitments::summarize`), ungewöhnlich hohen Abbuchungen (Median beim selben Empfänger, sonst Schnitt der Kategorie) und vermuteten Doppelbuchungen. Jeder Hinweis hat einen festen Schlüssel aus Art, Bezug und Zustand (z. B. `budget|<kategorie>|<monat>|over`), damit ein ausgeblendeter Hinweis nur so lange weg bleibt, wie sich nichts ändert.
- Befehle in `commands/planning.rs`, Logbuch-Kategorie `planning` (Budget gesetzt oder gelöscht, Hinweis ausgeblendet, Hinweise zurückgesetzt).
- Der Verlauf in der Oberfläche (`LineChart.svelte`, auch für Vermögen und Altersvorsorge) ist ein eigenes SVG ohne Diagramm-Bibliothek: eine Hauptlinie, eine graue Vergleichslinie, Null-Linie, Tooltip mit Fadenkreuz, per Pfeiltasten bedienbar (`role="slider"`). Die Tabelle darunter ist die Textfassung. Farben kommen aus `--chart-1` und `--chart-muted` und sind auf Farbsehschwäche und Kontrast geprüft.

## Sparziele, Vermögen und Altersvorsorge

- Migration 5: Tabellen `goals` (Topf: Art `goal`/`reserve`/`emergency`, Zielbetrag, Datum, geplante Sparrate, Konto, `done_at`), `goal_entries` (Ein- und Auszahlungen ±, von Hand) und `balance_snapshots` (Monatsstand je Konto, Schlüssel Monat + Konto).
- `ledger/goals.rs`: Stand = Summe der Buchungen eines Topfs (nie unter null). Nötige Rate = Rest / Monate bis zum Zielmonat; der laufende Monat zählt mit, solange in ihm noch nichts eingezahlt wurde. Erreicht-Monat aus der geplanten Rate. Stand: `done`, `reached`, `on_track`, `behind`, `open`. Je Konto: Kontostand, verplant (offene Töpfe), frei. Notgroschen-Vorschlag = 3 × durchschnittliche Ausgaben (`forecast::averages`), auf 100 € aufgerundet. Löschen eines Kontos löst die Verknüpfung.
- `ledger/networth.rs`: Besitz = Konten mit Guthaben (auch Depots), Schulden = Konten im Minus + offene Raten (`plans::derive` am Monatsende, ab dem Monat der ersten Rate). Verlauf vom heutigen Stand rückwärts minus spätere Buchungen, höchstens 120 Monate, ab dem ersten Monat mit Daten. Für Depots zählt ein gemerkter Monatsstand (`balance_snapshots`), der beim Öffnen der Seite und beim Korrigieren des Kontostands geschrieben wird. Nur für Depots, weil andere Konten sich verlässlich aus den Buchungen ergeben.
- `ledger/retirement.rs`: Eingaben als JSON in `meta` (`retirement_plan`). Rechnung in heutiger Kaufkraft mit realer Monatsrendite `((1 + r) / (1 + i))^(1/12) − 1`: Lücke = Wunsch − Renten; nötiges Kapital = Barwert der Lücke über die Auszahlungsjahre; erwartetes Kapital = Vermögen verzinst + Endwert der Sparrate; nötige Rate daraus zurückgerechnet. Der Verlauf nach Alter wird Monat für Monat simuliert (je Lebensjahr ein Punkt). Reine Funktion `compute`, getestet mit Nullrendite und bereits begonnener Rente.
- Befehle in `commands/wealth.rs`, Logbuch-Kategorie `wealth`.

## Berichte und Export

- `ledger/reports.rs`: Monats- oder Jahresbericht (`report(kind, key, today)`) mit dem Zeitraum davor zum Vergleich. Umbuchungen (Kategorien der Art `transfer`) zählen nicht. Ausgaben sind alle Abbuchungen, Einnahmen alle Eingänge, beide nach Oberkategorie gruppiert, so dass die Kategorie-Tabellen genau die Gesamtwerte ergeben. Dazu Verlauf je Tag oder Monat, die zehn größten Empfänger und Ausgaben, Anzahl ohne Kategorie, Budgets (nur im Monat), Einzahlungen in Töpfe (`goal_entries`) und Nettovermögen am Ende des Zeitraums (`networth`). Gespeichert wird nichts.
- `export/mod.rs`: Was die Oberfläche beisteuert (`ExportContext`): Texte unter `export.*` aus der Sprachdatei, Zahlen- und Datumsformat aus `Intl`, Kategorienamen und -farben und die Farben des Theme-Stapels für PDF bzw. Excel (`exportColors()` in `src/lib/themes.svelte.ts`). Farben werden auf `#rrggbb` geprüft, fehlende durch Standardwerte ersetzt.
- `export/pdf.rs` + `export/report.typ`: PDF mit [Typst](https://typst.app) als Bibliothek. Vorlage und Schrift (Hanken Grotesk, `src-tauri/fonts/`, SIL Open Font License) sind ins Programm eingebettet; die Vorlage liest nur `data.json` mit fertig formatierten Texten. Dateizugriffe aus der Vorlage gibt es nicht. Diagramm im Monat: Ausgaben aufsummiert gegen den Vormonat, im Jahr Säulen für Einnahmen und Ausgaben je Monat. Vergleichsspalten entfallen, wenn es für den Zeitraum davor keine Daten gibt.
- `export/xlsx.rs`: Excel mit `rust_xlsxwriter`, drei Blätter (Übersicht mit Kennzahlen und Kategorien, Verlauf je Tag oder Monat mit Diagramm, alle Umsätze als Excel-Tabelle mit Summenzeile). Summen, Anteile und Veränderungen sind Formeln mit vorberechnetem Ergebnis, damit auch Programme ohne Neuberechnung (z. B. Vorschauen) die Werte zeigen.
- `commands/reports.rs`: `report_get`, `report_export` (Pfad muss absolut sein und zur Endung passen; die Datei schreibt der Kern), `export_open` und `export_reveal` nur für Dateien, die in dieser Sitzung exportiert wurden. Logbuch-Kategorie `reports`.
- In der Oberfläche zeigt `BarChart.svelte` Säulen für zwei Reihen (`--chart-1`, `--chart-2`, geprüft auf Farbsehschwäche und Kontrast); `LineChart.svelte` kann die Hauptlinie früher enden lassen (laufender Monat bis heute).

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

## Themes, Sprachen, Plugins und Marketplace

Alle Erweiterungen liegen im Datenordner (`themes/`, `locales/`, `plugins/`) und werden vom Kern geprüft, bevor sie dort landen. Format und Regeln für Nutzer und Autoren: [THEMES.md](THEMES.md), [SPRACHEN.md](SPRACHEN.md), [PLUGINS.md](PLUGINS.md), [MARKETPLACE.md](MARKETPLACE.md).

- **Themes** (`extensions/themes.rs`, `src/lib/themes.svelte.ts`): JSON mit den Bereichen `light`, `dark`, `export`, `pdf` und `excel`. Der Kern lässt nur bekannte Schlüssel mit geprüften Werten durch (Farben als Hex, Radien von 0 bis 24 px, Schriftnamen nur aus harmlosen Zeichen), alles andere wird verworfen und angezeigt. Die Reihenfolge der aktiven Themes steht in `config.json` (`themes`, oberstes zuerst); Finora Rot liegt immer unten. Die Oberfläche legt die Ebenen übereinander, leitet je Ebene fehlende Akzent-Varianten (`accent-strong`, `accent-soft`, `panel` …) aus `accent` ab und schreibt das Ergebnis als `<style id="finora-theme">`. Dieselbe Rechnung liefert die Farben für PDF und Excel. Mitgelieferte Themes liegen in `src/lib/themes/`, Rust bindet sie beim Kompilieren ein.
- **Sprachen** (`extensions/locales.rs`): Eine Sprachdatei wird gegen die eingebettete `en.json` geprüft: unbekannte Schlüssel fallen weg, Texte mit anderen Platzhaltern auch. Die Oberfläche lädt installierte Sprachen beim Start nach (`registerLocales`) und fällt pro Schlüssel auf Englisch zurück. Eine neue Sprache per KI entsteht in `commands/extensions.rs` (`locale_generate`): Pakete zu 150 Texten, Antwort als JSON-Schema, Fortschritt als Ereignis `locale-progress`; ein Theme per KI ebenso (`theme_generate`). An die KI gehen nur Texte der Oberfläche bzw. die Beschreibung des Themes.
- **Plugins** (`plugins/`): `manifest.rs` liest das Manifest aus dem Abschnitt `finora:manifest` der `.wasm`-Datei und prüft Kennung, Version, Schnittstelle, Rechte, Seiten und Bausteine. `runtime.rs` führt das Plugin mit [wasmi](https://github.com/wasmi-labs/wasmi) aus: nur die Importe `finora.host_call` und `finora.host_result`, eine frische Instanz pro Aufruf, begrenzt durch Fuel (Rechenschritte), 64 MB Speicher, 4 MB je Nachricht und 2.000 Rückfragen. `host.rs` beantwortet die Rückfragen und prüft dabei die Rechte; IBAN, BIC, Mandats- und Gläubiger-IDs gibt es über keine Methode. `mod.rs` verwaltet Installation, Prüfsummen und Freigaben (Migration 6: Tabellen `plugins` mit `enabled`, `granted`, `sha256`, `version` und `plugin_data` für den Speicher der Plugins, je Wert höchstens 1 MB, je Plugin 16 MB und 10.000 Schlüssel). Mitgelieferte Plugins stecken im Programm (`src-tauri/bundled-plugins/`, gebaut aus `plugins/`). Ein Plugin antwortet mit Bausteinen als JSON, die `src/lib/components/plugin/` im Stil der App zeichnet; Klicks und Formulare gehen als neue Anfrage zurück.
- **Marketplace** (`extensions/marketplace.rs`): lädt die offizielle Liste und die eigenen Quellen parallel, nur per HTTPS von GitHub-Hosts, Weiterleitungen nur innerhalb dieser Hosts, Listen bis 2 MB. Beim Installieren vergleicht der Kern die SHA-256-Prüfsumme, prüft die Datei wie beim Import von Hand und verlangt, dass ihre Kennung zum Eintrag passt.
- Befehle in `commands/extensions.rs` und `commands/plugins.rs`, Logbuch-Kategorien `extensions` und `plugins`.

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
