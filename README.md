<p align="center">
  <img src="design/finora-icon-1024.png" width="96" alt="" />
</p>

<h1 align="center">Finora</h1>
<p align="center"><strong>Finance Tracker</strong> – deine Finanzen lokal, verschlüsselt und übersichtlich.</p>

<p align="center">
  <a href="https://github.com/Paixent/finora/releases/latest">Download</a> ·
  <a href="docs/SICHERHEIT.md">Sicherheit</a> ·
  <a href="docs/ARCHITEKTUR.md">Architektur</a> ·
  <a href="docs/ENTWICKLUNG.md">Entwicklung</a>
</p>

---

Finora ist eine Desktop-App für **Windows** und **macOS**. Sie soll Ein- und Ausgaben automatisch von der Bank holen, Kategorien zuordnen und daraus Budgets, Prognosen, Warnungen, Rücklagen und Altersvorsorge berechnen. Alle Daten bleiben auf deinem Computer, in einer verschlüsselten Datenbank.

> **Stand: Phase 1 (Grundgerüst).** Die App lässt sich installieren, ist verschlüsselt, wird mit Windows Hello bzw. Touch ID entsperrt, führt ein Logbuch und aktualisiert sich selbst. Bankanbindung, Kategorien und Auswertungen folgen in den nächsten Phasen.

## Was Finora heute kann

- **Echte Installation:** Installer für Windows (`.exe`) und macOS (`.dmg`), kein Terminal nötig.
- **Automatische Updates:** Beim Start prüft Finora, ob es auf GitHub eine neue Version gibt, lädt sie herunter, prüft die digitale Signatur, installiert sie und startet neu.
- **Verschlüsselte Datenbank:** SQLite mit SQLCipher (AES-256). Ohne Schlüssel ist die Datei nicht lesbar.
- **Entsperren mit Windows Hello oder Touch ID** (auf dem Mac alternativ mit dem Mac-Passwort).
- **Wiederherstellungsschlüssel:** Falls der Schlüssel im System verloren geht, z. B. nach einer Neuinstallation von Windows.
- **Automatische Sperre** nach einstellbarer Zeit ohne Eingabe.
- **Logbuch:** Jede Aktion der App wird protokolliert, ist filterbar und als CSV (Excel) oder JSON exportierbar.
- **Deutsch und Englisch**, hell und dunkel, Themes „Finora Rot“ und „Schwarz-Weiß“.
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
| 2 | Konten und Umsätze: Sparkasse per FinTS, CSV-Import, Bargeld, Duplikaterkennung |
| 3 | Kategorien nach Regeln und optional per KI (mit Anonymisierung) |
| 4 | Ratenkäufe und BNPL, Abos, Budgets, Warnungen, Prognosen |
| 5 | Sparziele, Altersvorsorge, Berichte, PDF- und Excel-Export im Theme-Stil |
| 6 | Themes und Sprachen als Dateien, Plugin-System (Sandbox) und Marketplace |
| später | Trade Republic, Belege mit OCR, Android-App, Sync über einen eigenen Raspberry Pi |

## Für Entwickler

```bash
npm install
npm run tauri dev      # Desktop-App mit Hot Reload
npm run dev            # nur die Oberfläche im Browser (mit Attrappe statt Rust-Kern)
npm test && npm run check
cd src-tauri && cargo test
```

Voraussetzungen, Projektaufbau und Tests stehen in [docs/ENTWICKLUNG.md](docs/ENTWICKLUNG.md), wie eine neue Version veröffentlicht wird in [docs/RELEASES.md](docs/RELEASES.md).

**Technik:** [Tauri 2](https://tauri.app) mit Rust-Kern, Oberfläche in Svelte 5 und TypeScript, Datenbank SQLite/SQLCipher.

## Lizenz

Finora steht unter der [GNU Affero General Public License v3.0](LICENSE). Du darfst den Code nutzen, ändern und weitergeben, solange abgeleitete Versionen (auch als Online-Dienst) ebenfalls quelloffen unter der AGPL bleiben.

---

<sub>English: Finora is a local-first, encrypted personal finance desktop app for Windows and macOS, built with Tauri, Rust and Svelte. The interface is available in German and English. Licensed under AGPL-3.0.</sub>
