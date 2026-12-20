<p align="center">
  <img src="design/finora-icon-1024.png" width="96" alt="" />
</p>

<h1 align="center">Finora</h1>
<p align="center"><strong>Finance Tracker</strong> – deine Finanzen lokal, verschlüsselt und übersichtlich.</p>

<p align="center">
  <a href="https://github.com/Paixent/finora/releases/latest">Download</a> ·
  <a href="docs/IMPORT.md">Import</a> ·
  <a href="docs/KI.md">KI</a> ·
  <a href="docs/VERTRAEGE.md">Verträge</a> ·
  <a href="docs/PLANUNG.md">Budgets und Prognose</a> ·
  <a href="docs/SPAREN.md">Sparen und Vermögen</a> ·
  <a href="docs/THEMES.md">Themes</a> ·
  <a href="docs/PLUGINS.md">Plugins</a> ·
  <a href="docs/MARKETPLACE.md">Marketplace</a> ·
  <a href="docs/SICHERHEIT.md">Sicherheit</a> ·
  <a href="docs/ARCHITEKTUR.md">Architektur</a> ·
  <a href="docs/ENTWICKLUNG.md">Entwicklung</a>
</p>

---

Finora ist eine Desktop-App für **Windows** und **macOS**. Sie soll Ein- und Ausgaben automatisch von der Bank holen, Kategorien zuordnen und daraus Budgets, Prognosen, Warnungen, Rücklagen und Altersvorsorge berechnen. Alle Daten bleiben auf deinem Computer, in einer verschlüsselten Datenbank.

> **Stand: Phase 6 (Themes, Sprachen, Plugins und Marketplace).** Konten anlegen, Kontoauszüge als CSV importieren (Sparkasse, Trade Republic, andere Banken), Buchungen per Regel oder auf Wunsch per KI Kategorien zuordnen, Abos, Verträge und Ratenkäufe im Blick behalten, Budgets mit Ampel setzen, vor Minus und auffälligen Abbuchungen gewarnt werden, sehen, wie sich das Geld in den nächsten Monaten entwickelt, auf Ziele sparen, das Nettovermögen verfolgen, die Altersvorsorge durchrechnen, Monats- und Jahresberichte als PDF oder Excel speichern, Finora mit Themes, Sprachen und Plugins anpassen und verliehenes Geld im Blick behalten. Der automatische Abruf per FinTS folgt, sobald die Bank-Registrierung bestätigt ist.

## Was Finora heute kann

**Geld im Blick**

- **Übersicht:** Gesamtsaldo, Einnahmen und Ausgaben des Monats im Vergleich zum Vormonat, Hinweise, der voraussichtliche Stand am Monatsende, Ausgaben nach Kategorie, letzte Buchungen, was in den nächsten 30 Tagen fällig ist.
- **Konten:** Girokonto, Tagesgeld, Kreditkarte, Bargeld, PayPal, Depot. Jedes Konto führt seinen Saldo, archivierte Konten bleiben erhalten. Beim Girokonto kannst du den Dispo-Rahmen eintragen.
- **Umsätze:** Suche nach Name, Zweck, IBAN oder Betrag, Filter nach Konto, Kategorie, Zeitraum und Richtung, mehrere Buchungen auf einmal zuordnen, Bargeld-Ausgaben von Hand erfassen.
- **CSV-Import:** Sparkasse (CSV-CAMT und CSV-MT940), Trade Republic (Beta) und jede andere Bank über eine Spaltenzuordnung. Finora erkennt das Konto an der IBAN, überspringt vorgemerkte Umsätze und zeigt vor dem Import, was neu ist. Jeder Import lässt sich rückgängig machen. Details: [docs/IMPORT.md](docs/IMPORT.md).
- **Duplikaterkennung:** Wer denselben Zeitraum zweimal importiert, bekommt keine doppelten Buchungen. Ähnliche Buchungen (z. B. von Hand erfasst und später importiert) werden zur Prüfung markiert.
- **Kategorien und Regeln:** 44 Kategorien mit Unterkategorien und 84 Regeln für häufige Geschäfte in Deutschland sind dabei. Eigene Regeln prüfen Empfänger, Verwendungszweck oder IBAN, optional mit Richtung und Betragsspanne. Änderst du die Kategorie einer Buchung, bietet Finora gleich eine Regel an. Umbuchungen zwischen eigenen Konten erkennt Finora selbst.
- **Verträge und Abos:** Finora erkennt regelmäßige Zahlungen in deinen Umsätzen (monatlich, vierteljährlich, jährlich und mehr) und schlägt sie als Vertrag vor. Du siehst Fixkosten pro Monat, die nächsten Fälligkeiten, Preiserhöhungen und rechtzeitig vor Ablauf einer Kündigungsfrist eine Erinnerung. Details: [docs/VERTRAEGE.md](docs/VERTRAEGE.md).
- **Ratenkäufe, „Später bezahlen“ und Kredite:** z. B. Klarna oder PayPal in 3 Raten, Finanzierungen mit Zinsen und Schlussrate. Finora zeigt, wie viele Raten bezahlt sind, wann die nächste fällig ist und wie viel insgesamt noch offen ist.
- **Budgets mit Ampel:** ein Monatsbetrag pro Kategorie, grün bis 79 %, gelb ab 80 %, rot darüber, mit Strich für „so viel wäre bis heute normal“. Finora schlägt Beträge aus deinen bisherigen Ausgaben vor.
- **Hinweise:** Warnung, wenn ein Girokonto in den nächsten 30 Tagen ins Minus oder über den Dispo rutscht, bei knappen Budgets, ungewöhnlich hohen und vermutlich doppelten Abbuchungen, Preiserhöhungen und Kündigungsfristen.
- **Prognose und „Was wäre wenn“:** der voraussichtliche Kontostand für 3 bis 24 Monate aus Verträgen, Raten und dem Durchschnitt der letzten Monate. Änderungen wie Gehaltserhöhung oder neuer Ratenkauf lassen sich ausprobieren, ohne etwas zu speichern. Details: [docs/PLANUNG.md](docs/PLANUNG.md).
- **Sparziele und Rücklagen:** Töpfe für Urlaub, ein neues Rad oder Autoreparaturen, mit Zielbetrag, Datum und Sparrate. Finora zeigt, ob die Rate reicht, welche Rate nötig wäre und wie viel auf jedem Konto schon verplant ist. Für den Notgroschen schlägt es drei Monatsausgaben vor.
- **Nettovermögen:** was dir gehört minus Dispo, Kreditkarte und offene Raten, heute und als Verlauf Monat für Monat. Depotwerte merkt sich Finora jeden Monat.
- **Altersvorsorge-Rechner:** Rentenlücke, nötiges Kapital zum Rentenbeginn und nötige Sparrate, in heutiger Kaufkraft und mit deinen eigenen Annahmen zu Rendite und Inflation. Details: [docs/SPAREN.md](docs/SPAREN.md).
- **Berichte:** ein Monat oder ein Jahr auf einen Blick: Einnahmen, Ausgaben, Saldo und Sparquote im Vergleich zum Zeitraum davor, Ausgaben und Einnahmen nach Kategorie (mit Budget), größte Empfänger und Ausgaben, Gespartes und Vermögen.
- **Export als PDF und Excel:** Berichte als gesetztes PDF zum Ablegen und Drucken oder als Excel-Arbeitsmappe mit Formeln, Diagrammen und allen Umsätzen. Beide übernehmen Sprache, Zahlenformat und die Farben des Themes. Details: [docs/BERICHTE.md](docs/BERICHTE.md).
- **KI-Zuordnung (optional):** Was keine Regel erkennt, schlägt eine KI vor: Claude (API oder Claude Code), ChatGPT, Gemini, Mistral oder lokal mit Ollama. Vorher zeigt Finora genau, was gesendet wird; IBANs, Nummern, E-Mail-Adressen und Namen von Privatpersonen ersetzt es durch Platzhalter. Du prüfst jeden Vorschlag, und auf Wunsch entstehen daraus neue Regeln. Details: [docs/KI.md](docs/KI.md).

**Anpassen und erweitern**

- **Themes wie Texture-Packs:** sechs Themes sind dabei, darunter Finora Rot, Schwarz-Weiß und ein druckfreundliches für PDF und Excel. Mehrere lassen sich übereinander legen und sortieren; ein Theme darf nur einen Teil ändern, zum Beispiel nur die Akzentfarbe oder nur die Berichte. Eigene Themes entstehen per KI oder mit einem Prompt für einen beliebigen KI-Chat, mit Vorschau vor dem Installieren. Details: [docs/THEMES.md](docs/THEMES.md).
- **Sprachen als Dateien:** Englisch ist die Grundlage, jede weitere Sprache eine JSON-Datei. Finora übersetzt sich auf Wunsch mit der eingerichteten KI selbst in eine neue Sprache oder gibt dir einen Prompt dafür; fehlende Texte erscheinen auf Englisch. Details: [docs/SPRACHEN.md](docs/SPRACHEN.md).
- **Plugins in einer Sandbox:** Plugins bringen eigene Seiten und Bausteine für die Übersicht. Sie laufen als WebAssembly abgeschottet, ohne Internet und ohne Dateizugriff, sehen nie IBANs und nur die Daten, die du ihnen beim Einschalten erlaubst. Details: [docs/PLUGINS.md](docs/PLUGINS.md).
- **Verleihen und Schulden** (Plugin): wem du Geld geliehen hast und wem du etwas schuldest, pro Person mit Verlauf, Teilrückzahlungen und Fälligkeit. Die offenen Beträge stehen auch auf der Übersicht, Überfälliges ist markiert.
- **Monatsabschluss** (Plugin): jeder Monat kurz zusammengefasst, mit dem, was auffiel (Kategorien, die stark gestiegen sind, überschrittene Budgets, größte Ausgabe, Sparquote), und einer Notiz für den nächsten Monat. Abgeschlossene Monate bleiben mit ihren Zahlen im Verlauf.
- **Marketplace:** Themes, Sprachen und Plugins aus der offiziellen Liste oder aus GitHub-Repositories, die du selbst hinzufügst, mit einem Klick installieren und aktualisieren. Jede Datei wird mit ihrer Prüfsumme verglichen. Details: [docs/MARKETPLACE.md](docs/MARKETPLACE.md).

**Sicherheit und Komfort**

- **Echte Installation:** Installer für Windows (`.exe`) und macOS (`.dmg`), kein Terminal nötig.
- **Automatische Updates:** Beim Start prüft Finora, ob es auf GitHub eine neue Version gibt, lädt sie herunter, prüft die digitale Signatur, installiert sie und startet neu.
- **Verschlüsselte Datenbank:** SQLite mit SQLCipher (AES-256). Ohne Schlüssel ist die Datei nicht lesbar.
- **Entsperren mit Windows Hello oder Touch ID** (auf dem Mac alternativ mit dem Mac-Passwort).
- **Wiederherstellungsschlüssel:** Falls der Schlüssel im System verloren geht, z. B. nach einer Neuinstallation von Windows.
- **Automatische Sperre** nach einstellbarer Zeit ohne Eingabe.
- **Logbuch:** Jede Aktion der App wird protokolliert (auch jeder Import, jede Regeländerung und jede KI-Anfrage), ist filterbar und als CSV (Excel) oder JSON exportierbar.
- **Deutsch und Englisch** mitgeliefert, weitere Sprachen als Datei, hell und dunkel.
- **Erklärungen** (ⓘ) zu jeder Einstellung.

## Installieren

1. Unter [Releases](https://github.com/Paixent/finora/releases/latest) die passende Datei laden:
   - Windows: `Finora_<version>_x64-setup.exe`
   - macOS (Intel und Apple Silicon): `Finora_<version>_universal.dmg`
2. **Windows:** Setup starten. Erscheint „Der Computer wurde durch Windows geschützt“, auf *Weitere Informationen* → *Trotzdem ausführen* klicken. Finora wird nur für deinen Benutzer installiert, ohne Administratorrechte.
3. **macOS:** DMG öffnen, Finora in „Programme“ ziehen und starten. Meldet macOS, dass die App nicht überprüft werden kann: *Systemeinstellungen → Datenschutz & Sicherheit → Dennoch öffnen*.

Die Warnungen erscheinen, weil Finora nicht mit einem kostenpflichtigen Entwicklerzertifikat signiert ist. Updates installiert Finora danach selbst, ohne diese Warnungen.

## Geplant

| Phase | Inhalt |
|---|---|
| 1 ✅ | Grundgerüst: Installer, Auto-Update, Verschlüsselung, Windows Hello / Touch ID, Logbuch |
| 2 ✅ | Konten und Umsätze: CSV-Import (Sparkasse, Trade Republic, andere Banken), Bargeld, Duplikaterkennung, Kategorien nach Regeln |
| 2b | Sparkasse per FinTS (sobald die Produktregistrierung bei der Deutschen Kreditwirtschaft bestätigt ist) |
| 3 ✅ | Kategorien optional per KI (Claude, Claude Code, ChatGPT, Gemini, Mistral, Ollama) mit Anonymisierung und Vorschau |
| 4a ✅ | Verträge und Abos (automatisch erkannt), Kündigungsfristen, Ratenkäufe, BNPL und Kredite |
| 4b ✅ | Budgets mit Ampel, Warnungen (Dispo, ungewöhnliche Ausgaben, doppelte Abbuchungen), Prognosen und „Was wäre wenn“ |
| 5a ✅ | Sparziele und Rücklagen, Notgroschen, Nettovermögen im Verlauf, Altersvorsorge-Rechner |
| 5b ✅ | Berichte, PDF- und Excel-Export im Theme-Stil |
| 6 ✅ | Themes und Sprachen als Dateien, Plugin-System (Sandbox) mit Verleihen und Monatsabschluss, Marketplace |
| später | Trade-Republic-PDF und pytr, Belege mit OCR, Android-App, Sync über einen eigenen Raspberry Pi |

## Für Entwickler

```bash
npm install
npm run tauri dev      # Desktop-App mit Hot Reload
npm run dev            # nur die Oberfläche im Browser (mit Attrappe statt Rust-Kern, ?demo=1 für Beispieldaten)
npm test && npm run check
cd src-tauri && cargo test
```

Voraussetzungen, Projektaufbau und Tests stehen in [docs/ENTWICKLUNG.md](docs/ENTWICKLUNG.md), wie eine neue Version veröffentlicht wird in [docs/RELEASES.md](docs/RELEASES.md).

**Technik:** [Tauri 2](https://tauri.app) mit Rust-Kern, Oberfläche in Svelte 5 und TypeScript, Datenbank SQLite/SQLCipher, PDF-Satz mit [Typst](https://typst.app), Excel mit [rust_xlsxwriter](https://github.com/jmcnamara/rust_xlsxwriter), Plugins als WebAssembly in [wasmi](https://github.com/wasmi-labs/wasmi).

## Lizenz

Finora steht unter der [GNU Affero General Public License v3.0](LICENSE). Die mitgelieferte Schrift Hanken Grotesk steht unter der [SIL Open Font License](src-tauri/fonts/OFL.txt). Du darfst den Code nutzen, ändern und weitergeben, solange abgeleitete Versionen (auch als Online-Dienst) ebenfalls quelloffen unter der AGPL bleiben.

---

<sub>English: Finora is a local-first, encrypted personal finance desktop app for Windows and macOS, built with Tauri, Rust and Svelte. The interface ships in German and English; more languages, themes and sandboxed WebAssembly plugins can be installed from files or an in-app marketplace. Licensed under AGPL-3.0.</sub>
