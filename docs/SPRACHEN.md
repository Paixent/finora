# Sprachen

Finora bringt Deutsch und Englisch mit. Jede weitere Sprache ist eine Datei, die du unter *Erweiterungen → Sprachen* hinzufügst: aus dem [Marketplace](MARKETPLACE.md), als Datei von jemand anderem oder selbst übersetzt, per KI oder von Hand.

Englisch ist die Grundsprache. Fehlt in einer Sprachdatei ein Text, zeigt Finora an dieser Stelle den englischen. Eine Übersetzung muss also nicht vollständig sein, um nützlich zu sein, und nach einem Update von Finora fehlen höchstens die neuen Texte.

## Eine Sprache hinzufügen

*Erweiterungen → Sprachen → Sprache hinzufügen*. Gib den Namen der Sprache in ihr selbst ein (z. B. „Français“) und ein Kürzel (z. B. `fr`). Für häufige Sprachen schlägt Finora beides vor. Dann gibt es zwei Wege:

- **Per KI übersetzen**, wenn unter *Einstellungen → KI-Kategorisierung* eine KI eingerichtet ist. Finora schickt die Texte der Oberfläche in Paketen zu je 150 an die KI, zeigt den Fortschritt und installiert das Ergebnis direkt. An die KI gehen nur die Texte der Oberfläche, nie deine Daten. Schlägt ein Paket fehl, bleiben diese Texte englisch; bei fehlendem Guthaben oder falschem Schlüssel bricht Finora ab und schreibt den Grund ins Logbuch.
- **Prompt kopieren** und in einen KI-Chat deiner Wahl einfügen. Der Prompt enthält alle Texte und die Anleitung. Weil er lang ist (rund 1.600 Texte), braucht der Chat ein Modell mit großem Kontext. Die Antwort fügst du wieder ein und prüfst sie.

Vor dem Installieren zeigt Finora, wie viele Texte übersetzt sind, wie viele fehlen und welche fehlerhafte Platzhalter haben. Danach kannst du die Sprache sofort verwenden oder später unter *Einstellungen → Sprache* auswählen.

Eine Sprachdatei, die du schon hast, installierst du mit *Datei importieren*. Ist dieselbe Sprache schon installiert, ersetzt die neue Datei die alte.

## Dateiformat

Eine Sprachdatei ist ein JSON-Objekt aus Schlüsseln und Texten, höchstens 2 MB groß:

```json
{
  "meta.language": "Français",
  "meta.code": "fr",
  "meta.version": "1.0.0",
  "meta.author": "Dein Name",
  "nav.overview": "Aperçu",
  "nav.transactions": "Opérations",
  "logbook.count": "{shown} entrées sur {total}",
  "tx.count": "{count} opérations",
  "tx.count.one": "{count} opération"
}
```

| Schlüssel | Bedeutung |
|---|---|
| `meta.language` | Name der Sprache in ihr selbst, so steht sie in der Auswahl. Pflicht. |
| `meta.code` | Kürzel, siehe unten. Pflicht, außer der Dateiname ist schon das Kürzel (`fr.json`). |
| `meta.version` | Version der Übersetzung, z. B. `1.2.0`. Daran erkennt der Marketplace Updates. |
| `meta.author` | Wer übersetzt hat, höchstens 80 Zeichen. |

Alle anderen Schlüssel kommen aus der englischen Datei. Am einfachsten startest du mit der Vorlage: *Erweiterungen → Sprachen → Englisch → Englische Vorlage für Übersetzer speichern*. Jede installierte Sprache lässt sich dort auch wieder als Datei speichern, etwa um sie weiterzugeben.

### Regeln

- **Kürzel:** zwei oder drei Kleinbuchstaben nach ISO 639, optional mit Region oder Schrift dahinter: `fr`, `pt-br`, `zh-hant`. Groß- und Kleinschreibung und `_` statt `-` gleicht Finora an. `de` und `en` sind belegt.
- **Platzhalter** in geschweiften Klammern (`{count}`, `{name}`, `{percent}`) müssen genau wie im Englischen vorkommen, die Reihenfolge darf sich ändern. Sonst erscheint dieser Text auf Englisch, damit nie ein falscher Wert angezeigt wird.
- **Einzahl:** Für `count = 1` nutzt Finora `<schlüssel>.one`, wenn es ihn gibt, sonst den normalen Text. Sprachen mit mehr Pluralformen nehmen für alles außer 1 den normalen Text.
- **Unbekannte Schlüssel** ignoriert Finora und zählt sie nur. Leere Texte gelten als fehlend.
- Mindestens 10 Texte, sonst lehnt Finora die Datei ab.
- Beträge, Datumsangaben und Zahlen formatiert Finora selbst nach der Sprache. In den Texten stehen dafür nur Platzhalter.

## Plugins

Plugins bringen ihre Texte selbst mit, in einer `texts.json` mit einem Abschnitt je Sprache. Fehlt deine Sprache dort, zeigt das Plugin Englisch. Wie das geht, steht in [PLUGINS.md](PLUGINS.md#eigene-texte).

## Teilen

Eine fertige Übersetzung kannst du über den Marketplace anbieten: entweder als Vorschlag für die offizielle Liste oder in einer eigenen Quelle auf GitHub. Wie, steht in [MARKETPLACE.md](MARKETPLACE.md).
