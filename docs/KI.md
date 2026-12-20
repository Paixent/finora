# Kategorien per KI

Finora ordnet Buchungen zuerst mit Regeln zu. Was keine Regel erkennt, kann auf Wunsch eine KI vorschlagen. Das ist **ausgeschaltet**, bis du es in den Einstellungen unter **KI-Zuordnung** einschaltest, und es wird nie etwas gesendet, ohne dass du es vorher gesehen und bestätigt hast.

## So läuft es ab

1. **Mit KI zuordnen** klicken: auf der Übersicht (beim Hinweis auf Buchungen ohne Kategorie), in den Umsätzen oder nach einem Import.
2. **Vorschau:** Finora fasst gleiche Buchungen zusammen (z. B. dreimal „Kino am Markt“ wird ein Posten), ersetzt private Angaben durch Platzhalter und zeigt eine Tabelle mit genau dem, was die KI zu sehen bekommt. Unter **Genaue Anfrage anzeigen** steht die Anfrage wörtlich.
3. **Senden:** Erst jetzt geht die Anfrage an den gewählten Anbieter. Bei vielen Posten in mehreren Teilen (höchstens 60 Posten pro Anfrage, 300 pro Durchgang).
4. **Prüfen:** Zu jedem Posten gibt es einen Vorschlag mit Sicherheit (sicher, wahrscheinlich, unsicher). Du kannst jede Kategorie ändern oder den Posten abwählen. Unsichere Vorschläge sind anfangs abgewählt.
5. **Regeln:** Erkennt die KI ein Muster (meist den Händlernamen), schlägt sie eine Regel vor, z. B. „Empfänger enthält ‚kino am markt‘“. Finora prüft den Vorschlag vorher an deinen Buchungen und bietet nur Regeln an, die auch wirklich passen. Regeln für Zahlungen an Privatpersonen gibt es nicht.
6. **Übernehmen:** Die Buchungen bekommen die Kategorie, neue Regeln gelten ab sofort auch für künftige Importe. Per KI zugeordnete Buchungen tragen in den Umsätzen ein kleines Zauberstab-Symbol.

Finora ändert dabei nur Buchungen **ohne** Kategorie. Von Hand gesetzte Kategorien und solche aus Regeln bleiben, wie sie sind. Jede Anfrage und jede Übernahme steht im Logbuch (Bereich „KI“).

## Anbieter

| Anbieter | Was du brauchst | Kosten | Daten verlassen den Computer |
|---|---|---|---|
| **Claude (API von Anthropic)** | API-Schlüssel aus der [Claude Console](https://platform.claude.com/settings/keys) | nach Verbrauch | ja, an Anthropic |
| **Claude Code** | [Claude Code](https://claude.com/claude-code) installiert und einmal im Terminal mit `claude` angemeldet | über dein Claude-Abo bzw. deine Anmeldung | ja, an Anthropic |
| **ChatGPT (API von OpenAI)** | API-Schlüssel von [platform.openai.com](https://platform.openai.com/api-keys) | nach Verbrauch | ja, an OpenAI |
| **Gemini (Google)** | API-Schlüssel aus [Google AI Studio](https://aistudio.google.com/apikey) | kostenloses Kontingent, dann nach Verbrauch | ja, an Google |
| **Mistral** | API-Schlüssel aus der [Mistral Console](https://console.mistral.ai/api-keys) | nach Verbrauch | ja, an Mistral |
| **Ollama (lokal)** | [Ollama](https://ollama.com) mit einem installierten Modell, z. B. `ollama pull qwen3:8b` | keine | **nein**, alles bleibt auf deinem Computer |

**Modelle:** Ohne eigene Angabe nimmt Finora für Claude `claude-opus-5-5`, für ChatGPT `gpt-6-luna`, für Gemini `gemini-3.6-flash` und für Mistral `mistral-large-latest`. Bei Claude Code entscheidet Claude Code selbst, bei Ollama nimmt Finora das erste installierte Modell. Im Feld **Modell** kannst du jedes andere Modell des Anbieters eintragen, z. B. ein günstigeres.

**Claude und Ablehnungen:** Lehnt ein Claude-Modell eine Anfrage aus Sicherheitsgründen ab, beantwortet Anthropic sie automatisch mit einem passenden anderen Modell („server-side fallback“). Finora schaltet das für die Modelle ein, die es anbieten (Claude Opus 5 und 5.5, Sonnet 5.5 und die Fable-5-Modelle). Lehnt auch das andere Modell ab, oder nutzt du ein Modell ohne diese Möglichkeit, zeigt Finora eine Fehlermeldung.

**Verbindung testen** schickt eine erfundene Beispielbuchung („REWE“) und zeigt, ob die Antwort stimmt und wie lange sie gedauert hat. Echte Daten gehen dabei nicht raus.

**Claude Code** wird mit abgeschalteten Werkzeugen gestartet (`claude -p --tools ""`): Es darf nichts auf deinem Computer lesen, ändern oder ausführen, sondern nur die Anfrage beantworten. Finora sucht das Programm in den üblichen Ordnern; liegt es woanders, trag den Pfad in den Einstellungen ein.

## Was gesendet wird

Für jeden Posten:

- Empfänger bzw. Absender
- Verwendungszweck und Buchungstext (z. B. „KARTENZAHLUNG“)
- typischer Betrag in Euro oder, wenn **Beträge mitsenden** aus ist, nur „Eingang“ oder „Ausgang“
- wie oft der Posten vorkommt

Dazu die Liste deiner Kategorien (Namen und Art) und, wenn **Aus eigenen Zuordnungen lernen** an ist, bis zu 40 Buchungen, die du selbst zugeordnet hast, als Beispiele. Die Beispiele werden genauso anonymisiert.

**Nicht gesendet** werden: IBANs, Kontonamen, Kontostände, Buchungsdaten, Notizen, Gläubiger-IDs und Mandatsreferenzen.

### Anonymisierung

Bevor etwas den Computer verlässt, ersetzt Finora:

| Was | Platzhalter |
|---|---|
| IBANs (auch mit Leerzeichen) | `[IBAN]` |
| Zahlen ab fünf Ziffern (Kunden-, Karten-, Vertrags- und Rechnungsnummern) | `[NR]` |
| E-Mail-Adressen | `[E-MAIL]` |
| Namen von Privatpersonen als Empfänger oder Absender | `[Person 1]`, `[Person 2]`, … |
| diese Namen und die unter **Private Namen** eingetragenen auch im Verwendungszweck | `[Person]` |

Daten und Beträge im Verwendungszweck (z. B. „28.11.2026“ oder „12,99“) bleiben stehen, weil sie keine Person verraten. Firmen und Händler bleiben ebenfalls stehen, denn ohne „REWE“ oder „Netflix“ kann keine KI zuordnen.

Ob ein Empfänger eine Privatperson ist, erkennt Finora an der Form des Namens (zwei bis vier Wörter, keine Firmenbegriffe wie GmbH, Markt, Versicherung, keine Gläubiger-ID). Das trifft nicht immer. Trag deshalb unter **Private Namen** ein, was nie gesendet werden soll, z. B. deinen eigenen Namen, Familie oder Vermieter (ein Name pro Zeile). Die Vorschau zeigt vor jedem Senden, was ersetzt wurde.

## Themes und Sprachen per KI

Dieselbe KI kann auch ein Theme nach deiner Beschreibung entwerfen oder Finora in eine neue Sprache übersetzen (unter *Erweiterungen*). Dabei gehen keine Finanzdaten hinaus: beim Theme nur deine Beschreibung, das Ausgangs-Theme und die erlaubten Farbnamen, bei einer Sprache nur die Texte der Oberfläche. Das Ergebnis prüft Finora wie jede andere Theme- oder Sprachdatei. Details: [THEMES.md](THEMES.md) und [SPRACHEN.md](SPRACHEN.md).

## Datenschutz beim Anbieter

Was ein Anbieter mit Anfragen macht (wie lange er sie speichert, ob er damit Modelle trainiert), regeln seine Nutzungs- und Datenschutzbedingungen. Lies sie, bevor du einen Anbieter wählst. Besonders bei kostenlosen Stufen (z. B. Gemini ohne hinterlegte Zahlung) dürfen Anfragen oft zur Verbesserung der Dienste genutzt werden. Wer gar nichts aus dem Haus geben will, nimmt **Ollama**.

## Fehler

| Meldung | Was hilft |
|---|---|
| Kein API-Schlüssel gespeichert | Schlüssel in den Einstellungen eintragen |
| Anmeldung abgelehnt | Schlüssel prüfen bzw. bei Claude Code `claude` im Terminal starten und neu anmelden |
| Kein Guthaben / Limit erreicht | Konto beim Anbieter prüfen |
| Modell gibt es nicht | Modellnamen prüfen; bei Ollama `ollama pull <modell>` |
| Nicht erreichbar | Internetverbindung prüfen; bei Ollama, ob es läuft (`ollama serve`) |
| Antwort nicht lesbar | noch einmal versuchen oder ein größeres Modell nehmen |

Schlägt nur ein Teil einer großen Anfrage fehl, zeigt Finora die übrigen Vorschläge trotzdem an.
