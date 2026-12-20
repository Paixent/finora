# Marketplace

Unter *Erweiterungen → Marketplace* installierst du Themes, Sprachen und Plugins mit einem Klick. Die Einträge kommen aus der offiziellen Finora-Liste und aus GitHub-Repositories, die du selbst als Quelle hinzufügst.

## Für Nutzer

Finora verbindet sich erst mit GitHub, wenn du auf **Liste laden** klickst. Danach siehst du alle Einträge, kannst nach Art filtern und suchen. Ist etwas schon installiert, zeigt Finora die Version, und gibt es eine neuere, steht dort **Auf v… aktualisieren**. Braucht ein Eintrag eine neuere Version von Finora, steht das statt des Knopfs da.

- **Themes** stehen danach unter *Themes*. Mit **Aktivieren** legst du ein Theme gleich oben auf den Stapel.
- **Sprachen** stehen danach unter *Sprachen* und in den Einstellungen zur Auswahl, **Verwenden** schaltet sofort um.
- **Plugins** sind nach dem Installieren aus. Finora zeigt gleich, welche Rechte ein Plugin haben möchte, und schaltet es erst ein, wenn du zustimmst. Mehr dazu in [PLUGINS.md](PLUGINS.md).

### Datenschutz und Sicherheit

- Finora lädt nur von GitHub herunter (`raw.githubusercontent.com`, `github.com` und die Download-Server für Release-Anhänge), nur über HTTPS und folgt keinen Weiterleitungen zu anderen Adressen.
- Es schickt nichts über dich oder deine Finanzen. Wie jede Website sieht GitHub dabei deine IP-Adresse.
- Jede Datei wird mit ihrer SHA-256-Prüfsumme aus der Liste verglichen. Passt sie nicht, installiert Finora nichts.
- Danach prüft Finora die Datei wie jede andere Erweiterung: Ein Theme darf nur Farben, Abstände und Schriften festlegen, eine Sprachdatei nur Texte mit den richtigen Platzhaltern, und ein Plugin läuft in der Sandbox.
- Einträge aus eigenen Quellen tragen den Hinweis **Aus besitzer/name**. Format und Prüfsumme prüft Finora auch hier, den Inhalt hat aber niemand begutachtet. Füge nur Quellen hinzu, denen du vertraust.

### Eigene Quellen

Unter *Quellen* trägst du ein GitHub-Repository ein, als `besitzer/name` oder als Link (`https://github.com/besitzer/name`). Bis zu 20 Quellen sind möglich. Lässt sich eine Quelle nicht laden, zeigt Finora den Grund und lädt die anderen trotzdem.

## Für Anbieter

### Eine eigene Liste anbieten

Eine Quelle ist ein öffentliches GitHub-Repository mit einer Datei `finora-marketplace.json` im obersten Ordner des Hauptzweigs. Finora lädt sie von

```
https://raw.githubusercontent.com/<besitzer>/<name>/HEAD/finora-marketplace.json
```

Beispiel mit einem Theme, einer Sprache und einem Plugin:

```json
{
  "type": "finora-marketplace",
  "format": 1,
  "name": "Annas Erweiterungen",
  "items": [
    {
      "kind": "theme",
      "id": "sand",
      "version": "1.0.0",
      "name": { "de": "Sand", "en": "Sand" },
      "description": { "de": "Warmes Beige mit dunkelgrünen Akzenten.", "en": "Warm beige with dark green accents." },
      "author": "Anna",
      "url": "https://raw.githubusercontent.com/anna/finora-extras/main/themes/sand.json",
      "sha256": "3f5c…64 Hex-Zeichen…",
      "size": 912,
      "minAppVersion": "0.7.0",
      "colors": ["#2f6b4f", "#f6f1e7", "#fffdf8"]
    },
    {
      "kind": "language",
      "id": "fr",
      "version": "1.2.0",
      "name": "Français",
      "description": { "de": "Französisch, vollständig.", "en": "French, complete." },
      "author": "Anna",
      "url": "https://raw.githubusercontent.com/anna/finora-extras/main/locales/fr.json",
      "sha256": "…",
      "size": 98304
    },
    {
      "kind": "plugin",
      "id": "zinsrechner",
      "version": "0.3.0",
      "name": { "de": "Zinsrechner", "en": "Interest calculator" },
      "author": "Anna",
      "repo": "anna/finora-zinsrechner",
      "url": "https://github.com/anna/finora-zinsrechner/releases/download/v0.3.0/zinsrechner.wasm",
      "sha256": "…",
      "size": 241664,
      "minAppVersion": "0.7.0",
      "permissions": ["accounts", "reports"]
    }
  ]
}
```

| Feld | Pflicht | Bedeutung |
|---|---|---|
| `kind` | ja | `theme`, `language` oder `plugin` |
| `id` | ja | Kennung des Themes oder Plugins (2–40 Zeichen: `a–z`, `0–9`, `-`), bei Sprachen das Kürzel (`fr`, `pt-br`). Muss zur Datei passen, sonst bricht Finora die Installation ab. |
| `version` | ja | `1.2.3`. Ist sie höher als die installierte, bietet Finora ein Update an. |
| `name` | ja | Text oder Objekt mit Sprachcodes (`{ "de": …, "en": … }`), höchstens 60 Zeichen |
| `description` | nein | wie `name`, höchstens 400 Zeichen |
| `author` | nein | höchstens 80 Zeichen |
| `repo` | nein | Repository der Erweiterung (`besitzer/name`), Finora verlinkt es |
| `url` | ja | Adresse der Datei, nur `https://` auf GitHub (siehe oben) |
| `sha256` | ja | SHA-256-Prüfsumme der Datei als Hex |
| `size` | nein | Größe in Bytes, nur zur Anzeige |
| `minAppVersion` | nein | Mindestversion von Finora |
| `colors` | nein | bis zu 12 Vorschaufarben eines Themes (`#rrggbb`) |
| `permissions` | nein | Rechte eines Plugins zur Anzeige (`accounts`, `categories`, `transactions`, `reports`, `budgets`). Entscheidend sind beim Einschalten die Rechte in der Datei selbst. |

Ungültige Einträge überspringt Finora, ohne den Rest der Liste zu verwerfen. Eine Liste darf höchstens 2 MB groß sein und 500 Einträge haben. Die Dateien selbst dürfen so groß sein wie bei der Installation von Hand: Themes 256 KB, Sprachen 2 MB, Plugins 8 MB.

### Prüfsumme berechnen

```bash
sha256sum sand.json              # Linux
shasum -a 256 sand.json          # macOS
Get-FileHash sand.json           # Windows (PowerShell); Groß- oder Kleinschreibung ist egal
```

Ändert sich eine Datei, ändert sich die Prüfsumme. Trage sie bei jedem Update neu ein und erhöhe `version`. Für Plugins empfiehlt sich ein Release-Anhang je Version, damit die Adresse zur Prüfsumme passt, auch während du schon an der nächsten Version arbeitest.

### In die offizielle Liste

Die offizielle Liste liegt in diesem Repository unter [`marketplace/`](../marketplace). Die Themes darin liegen als Datei unter `marketplace/themes/<id>.json`, `index.json` entsteht daraus mit

```bash
npm run marketplace                   # index.json neu schreiben
node scripts/marketplace.mjs --check  # nur prüfen, ob index.json aktuell ist
```

`npm test` und die Rust-Tests prüfen bei jedem Lauf, dass Liste, Prüfsummen und Dateien zusammenpassen. Vorschläge für die offizielle Liste gehen per Pull Request oder Issue.
