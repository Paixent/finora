# Sicherheit

Finora verwaltet sensible Daten. Diese Seite beschreibt ehrlich, was Finora schützt und was nicht.

## Wo die Daten liegen

Alles liegt lokal im Datenordner von Finora:

| System | Ordner |
|---|---|
| Windows | `%LOCALAPPDATA%\io.github.paixent.finora\` |
| macOS | `~/Library/Application Support/io.github.paixent.finora/` |

| Datei | Inhalt | Verschlüsselt |
|---|---|---|
| `finora.db` (+ `-wal`, `-shm`) | alle Finanzdaten und das Logbuch | ja, komplett (SQLCipher, AES-256) |
| `config.json` | Sprache, Aussehen, Update- und Sperr-Einstellungen | nein, enthält keine persönlichen Daten |
| `pending-log.jsonl` | Logbuch-Einträge aus der Zeit vor dem Entsperren (z. B. „Update installiert“) | nein, enthält keine persönlichen Daten; wird beim Entsperren übernommen und gelöscht |
| `themes/`, `locales/`, `plugins/` | installierte Themes, Sprachen und Plugin-Dateien | nein, enthalten keine persönlichen Daten. Was ein Plugin speichert, liegt verschlüsselt in `finora.db`. |

### Importierte Dateien

- Finora liest eine CSV-Datei nur, wenn du sie auswählst oder hineinziehst, und kopiert ihren Inhalt in die verschlüsselte Datenbank. Die Datei selbst bleibt, wo sie war, und wird nicht verändert. Lösch sie danach, wenn du sie nicht mehr brauchst: Bank-Exporte sind unverschlüsselt.
- Die Vorschau eines Imports liegt nur im Arbeitsspeicher und wird beim Sperren verworfen.
- Das Logbuch nennt Dateinamen, Kontonamen sowie Datum und Betrag einzelner Buchungen. Ein exportiertes Logbuch (CSV/JSON) ist unverschlüsselt, behandle es wie einen Kontoauszug.

### KI-Zuordnung

- Sie ist ausgeschaltet, bis du sie einschaltest. Ohne deine Bestätigung in der Vorschau wird nichts gesendet; die Vorschau zeigt die Anfrage wörtlich.
- Gesendet werden nur Empfänger, Verwendungszweck, Buchungstext, ein typischer Betrag (abschaltbar) und die Kategorienamen. IBANs, Konto-, Kunden- und Kartennummern, E-Mail-Adressen und erkannte Namen von Privatpersonen ersetzt Finora vorher durch Platzhalter, eigene Einträge unter „Private Namen“ ebenso. Kontonamen, Kontostände, Datum und Notizen werden nie gesendet. Details: [KI.md](KI.md).
- Die Namenserkennung ist eine Heuristik und kann Namen übersehen. Wer sicher gehen will, trägt Namen unter „Private Namen“ ein oder nimmt Ollama, das lokal läuft.
- API-Schlüssel liegen verschlüsselt in `finora.db` (nicht in `config.json`). Die Oberfläche bekommt nur die letzten vier Zeichen zu sehen.
- Claude Code läuft mit abgeschalteten Werkzeugen (`--tools ""`), ohne gespeicherte Sitzung, ohne MCP-Server und im temporären Ordner des Systems. Es kann so nichts auf dem Computer lesen, ändern oder ausführen.
- Antworten der KI übernimmt Finora nicht blind: Kategorien müssen aus deiner Liste stammen, Regeln werden vorher an den echten Buchungen geprüft, und übernommen wird nur, was du in der Prüfliste bestätigst.

### Erweiterungen

- **Themes** dürfen nur Farben (als Hex-Wert), Ecken und Schriftnamen festlegen. Finora übernimmt nur bekannte Schlüssel mit geprüften Werten; CSS, Bilder oder Adressen aus dem Netz kommen so nie in die App.
- **Sprachdateien** enthalten nur Texte. Finora zeigt sie als Text an, nie als HTML.
- **Plugins** laufen als WebAssembly in einer Sandbox ([wasmi](https://github.com/wasmi-labs/wasmi)). Sie können nicht ins Internet, keine Dateien lesen oder schreiben, keine Programme starten und haben keine Uhr und keinen Zufall. Sie zeichnen ihre Oberfläche nicht selbst, sondern beschreiben sie als JSON; Finora setzt daraus fertige Bausteine zusammen, ohne Links nach außen, Bilder oder HTML. Was ein Plugin von deinen Daten sieht, entscheidest du beim Einschalten; IBANs, BICs, Mandats- und Gläubiger-IDs bekommt es nie. Rechenzeit und Speicher sind pro Aufruf begrenzt. Ändert sich eine Plugin-Datei außerhalb von Finora, bleibt das Plugin aus, bis du es erneut freigibst. Details: [PLUGINS.md](PLUGINS.md).
- **Marketplace:** Finora verbindet sich erst mit GitHub, wenn du die Liste lädst, lädt nur per HTTPS von GitHub und installiert nur Dateien, deren SHA-256-Prüfsumme zur Liste passt. Die Prüfsumme schützt vor beschädigten oder unterwegs veränderten Dateien, nicht vor einer Quelle, die selbst Unsinn anbietet. Einträge aus eigenen Quellen sind deshalb markiert. Details: [MARKETPLACE.md](MARKETPLACE.md).
- Was ein Plugin mit freigegebenen Daten anzeigt, kann falsch sein, wie bei jedem Programm. Hinausschicken kann es sie nicht.

## Der Schlüssel

- Beim Einrichten erzeugt Finora einen zufälligen 256-Bit-Schlüssel.
- Er liegt im Schlüsselspeicher des Betriebssystems:
  - **Windows:** Anmeldeinformationsverwaltung (Eintrag `io.github.paixent.finora/database-key`), intern per DPAPI an dein Windows-Konto gebunden.
  - **macOS:** Schlüsselbund (Dienst `io.github.paixent.finora`, Konto `database-key`).
- Zusätzlich bekommst du ihn einmalig als **Wiederherstellungsschlüssel** (11 Fünfergruppen mit Prüfsumme). Damit öffnest du die Datenbank, wenn der Schlüssel im System verloren geht.
- Beim Sperren schließt Finora die Datenbank; der Schlüssel wird im Arbeitsspeicher überschrieben.

## Entsperren

- **Windows Hello** (Gesicht, Fingerabdruck oder PIN) bzw. **Touch ID / Mac-Passwort**.
- Ist die Systemanmeldung nicht eingerichtet, kann man beim Einrichten bewusst ohne sie fortfahren. Dann schützt nur das Benutzerkonto des Betriebssystems den Schlüssel.
- Jeder Versuch, auch fehlgeschlagene, steht im Logbuch.

### Was das schützt

- Jemand kopiert die Datei `finora.db` (z. B. vom Laptop, aus einem Backup oder einer Cloud): ohne Schlüssel unlesbar.
- Jemand sitzt kurz an deinem entsperrten Computer: Finora ist gesperrt oder sperrt sich nach der eingestellten Zeit; zum Öffnen braucht es Windows Hello bzw. Touch ID.
- Ein manipuliertes Update: Finora installiert nur Update-Pakete, die mit dem privaten Schlüssel des Projekts signiert sind.

### Was das nicht schützt

- **Schadsoftware, die unter deinem Benutzerkonto läuft.** Sie könnte den Schlüssel aus dem Schlüsselspeicher lesen. Windows Hello und Touch ID sind in Phase 1 eine Bestätigung vor dem Öffnen, keine kryptografische Bindung. Geplant ist, unter Windows den Schlüssel zusätzlich an ein Windows-Hello-Schlüsselpaar zu binden.
- Wer deinen Wiederherstellungsschlüssel **und** die Datenbankdatei hat, kann die Daten lesen.

## Hinweise zu macOS

Finora ist nur „ad hoc“ signiert (kein Apple-Entwicklerkonto). Nach einem Update fragt macOS deshalb eventuell einmal nach dem Mac-Passwort, bevor die neue Version den Schlüsselbund-Eintrag lesen darf. Dann **Immer erlauben** wählen.

## Updates

- Quelle: `https://github.com/Paixent/finora/releases/latest/download/latest.json`
- Jedes Paket ist mit Minisign signiert; der öffentliche Schlüssel ist in die App eingebaut (`src-tauri/tauri.conf.json`).
- Der private Schlüssel liegt nur als GitHub-Secret vor und ist nicht im Repository.

## Sicherheitsprobleme melden

Bitte nicht öffentlich als Issue, sondern über die Funktion „Report a vulnerability“ im Reiter *Security* des Repositorys.
