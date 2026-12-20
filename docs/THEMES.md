# Themes

Ein Theme legt fest, wie Finora aussieht: Farben, Ecken und Schrift der App und die Farben der PDF- und Excel-Berichte. Sechs Themes sind dabei, weitere gibt es im [Marketplace](MARKETPLACE.md), und eigene erstellst du per KI, mit einem Prompt für einen beliebigen KI-Chat oder von Hand.

## Mehrere Themes übereinander

Themes funktionieren wie Texture-Packs in Spielen. Unter *Erweiterungen → Themes* kannst du mehrere gleichzeitig aktivieren und mit den Pfeilen sortieren. Jedes Theme darf nur einen Teil festlegen:

- **Finora Rot** liegt immer ganz unten und legt alles fest. Was die anderen offenlassen, kommt von hier.
- Ein Theme wie **Ozean** ändert nur die Akzentfarben. Alles andere bleibt, wie es darunter war.
- **Druckfreundlich** ändert nur PDF und Excel. Die App selbst sieht unverändert aus.
- **Eckig** (im Marketplace) ändert nur die Ecken.

Legen zwei aktive Themes denselben Wert fest, gewinnt das obere. Unter *Einstellungen → Theme* wählst du das Haupt-Theme, die ganze Liste verwaltest du unter *Erweiterungen*.

## Ein Theme erstellen

Unter *Erweiterungen → Themes → Theme erstellen* beschreibst du in eigenen Worten, wie es aussehen soll, und wählst optional ein vorhandenes Theme als Ausgangspunkt. Dann gibt es zwei Wege:

- **Von der KI erstellen lassen**, wenn unter *Einstellungen → KI-Kategorisierung* eine KI eingerichtet ist. An die KI gehen nur deine Beschreibung, das Ausgangs-Theme und die Liste der erlaubten Farbnamen, keine Konten, Beträge oder Namen.
- **Prompt kopieren** und in ChatGPT, Claude, Gemini oder einen anderen Chat einfügen. Die Antwort fügst du wieder in Finora ein.

Bevor du installierst, zeigt Finora das Theme als Vorschau, auf Wunsch direkt in der ganzen App. Mit dem Zauberstab an einem Theme legst du eine Variante davon an.

## Dateiformat

Ein Theme ist eine JSON-Datei, höchstens 256 KB groß:

```json
{
  "type": "finora-theme",
  "format": 1,
  "id": "sand",
  "name": { "de": "Sand", "en": "Sand" },
  "description": { "de": "Warmes Beige mit dunkelgrünen Akzenten.", "en": "Warm beige with dark green accents." },
  "author": "Dein Name",
  "version": "1.0.0",
  "light": { "accent": "#2f6b4f", "bg": "#f6f1e7", "surface": "#fffdf8", "radius-m": "14px" },
  "dark": { "accent": "#7cc39f" },
  "export": { "accent": "#2f6b4f" },
  "pdf": { "chart-1": "#2f6b4f" },
  "excel": {}
}
```

- `id`: 2 bis 40 Kleinbuchstaben, Ziffern und Bindestriche. Ein Theme mit derselben `id` ersetzt das installierte.
- `name` und `description`: ein Text oder ein Objekt mit Sprachcodes.
- Die Bereiche `light`, `dark`, `export`, `pdf` und `excel` sind alle optional. Es muss aber mindestens ein Wert gesetzt sein.

### Bereiche

| Bereich | Gilt für |
|---|---|
| `light` | die App im hellen Modus, außerdem die Grundlage für Exporte |
| `dark` | die App im dunklen Modus |
| `export` | PDF und Excel zusammen |
| `pdf`, `excel` | nur dieses Format |

Exporte sind immer hell, weil man sie druckt und weitergibt. Für jede Ebene gilt bei einem PDF erst `light`, dann `export`, dann `pdf`.

### Werte für die App (`light` und `dark`)

| Schlüssel | Wofür |
|---|---|
| `accent`, `accent-strong`, `accent-ink`, `accent-soft` | Akzentfarbe, dunklere Variante (Hover), Schrift auf dem Akzent, heller Hintergrund (aktiver Menüpunkt, Chips) |
| `panel`, `panel-deep`, `panel-ink` | farbige Fläche beim Einrichten und Entsperren |
| `bg`, `surface`, `surface-2` | Fensterhintergrund, Karten, leicht abgesetzte Flächen |
| `ink`, `ink-2`, `ink-3` | Schrift: normal, gedämpft, schwach |
| `line`, `line-strong` | Linien und Rahmen |
| `ok`, `warn`, `warn-soft`, `danger`, `danger-soft` | Ampel- und Warnfarben |
| `focus` | Fokus-Rahmen bei Bedienung mit der Tastatur |
| `chart-1`, `chart-2`, `chart-muted` | Diagramme |
| `radius-s`, `radius-m`, `radius-l` | Ecken in Pixeln, 0 bis 24 |
| `font` | Schriftnamen durch Kommas getrennt, z. B. `"Inter, sans-serif"`. Die Schrift muss auf dem Computer installiert sein. |

Farben sind Hex-Werte (`#2f6b4f`, auch kurz `#2f6`). Finora nimmt auch `--accent` oder `Accent`, so wie man es aus CSS kennt. Unbekannte oder ungültige Einträge ignoriert Finora und zeigt vor dem Installieren an, welche das sind.

Legt ein Theme nur `accent` fest, berechnet Finora `accent-strong`, `accent-soft`, `accent-ink` und die `panel`-Farben selbst aus dem Akzent. Die Schrift auf dem Akzent wird dabei weiß oder fast schwarz, je nachdem, was besser lesbar ist.

### Werte für Exporte (`export`, `pdf`, `excel`)

`accent`, `accent-ink`, `ink`, `ink-2`, `ink-3`, `line`, `surface-2`, `chart-1`, `chart-2`, `ok` und `danger`. Die Bedeutung ist dieselbe wie in der App.

## Sicherheit

Ein Theme enthält nur Werte, keinen Code. Finora prüft jeden Wert (Farben nur als Hex, Ecken nur als Zahl, Schriftnamen nur aus Buchstaben, Ziffern, Leerzeichen und wenigen Satzzeichen), bevor er in die Stilregeln der App gelangt. Ein Theme kann deshalb weder Inhalte nachladen noch die Oberfläche verstecken.

## Teilen

*Als Datei speichern* (Pfeil nach unten an jedem Theme) legt die JSON-Datei ab. Zum Veröffentlichen im Marketplace siehe [MARKETPLACE.md](MARKETPLACE.md).
