# Plugins

Plugins bringen neue Seiten und Bausteine für die Übersicht in Finora. Die ersten beiden kommen mit der App: **Verleihen und Schulden** und **Monatsabschluss**. Weitere Plugins installierst du aus einer Datei oder mit einem Klick aus dem [Marketplace](MARKETPLACE.md).

Der erste Teil dieser Seite erklärt, was ein Plugin darf und was nicht. Der zweite Teil richtet sich an alle, die selbst ein Plugin schreiben wollen.

## Für Nutzer

### Was ein Plugin darf

Jedes Plugin läuft in einer **Sandbox**, einem abgeschlossenen Bereich innerhalb von Finora. Technisch ist ein Plugin eine WebAssembly-Datei (`.wasm`), die Finora mit dem Interpreter [wasmi](https://github.com/wasmi-labs/wasmi) ausführt. Das Plugin bekommt genau zwei Funktionen von Finora: eine, um Daten zu erfragen, und eine, um die Antwort abzuholen. Mehr gibt es nicht. Deshalb kann ein Plugin

- nicht ins Internet,
- keine Dateien auf deinem Computer lesen oder schreiben,
- keine anderen Programme starten,
- nicht auf die Daten anderer Plugins zugreifen,
- nie IBANs, BICs, Mandats- oder Gläubiger-IDs sehen, auch nicht mit allen Rechten,
- weder deinen Datenbankschlüssel noch deine KI-Schlüssel sehen.

Was ein Plugin von deinen Finanzen sieht, legst du beim Einschalten fest:

| Recht | Was das Plugin damit bekommt |
|---|---|
| Eigener Speicher | Eigene Einträge in deiner verschlüsselten Datenbank. Dieses Recht hat jedes Plugin. |
| Konten | Name, Art, Währung und Kontostand deiner Konten, ohne IBAN und BIC |
| Kategorien | Deine Kategorien und Unterkategorien |
| Umsätze | Buchungen mit Datum, Betrag, Gegenseite, Verwendungszweck, Kategorie und Notiz |
| Berichte | Monats- und Jahresauswertungen wie unter *Berichte* |
| Budgets | Deine Budgets und wie viel davon verbraucht ist |

„Verleihen und Schulden“ braucht nur den eigenen Speicher. „Monatsabschluss“ liest zusätzlich Berichte und Budgets.

### Einschalten, ausschalten, entfernen

Unter *Erweiterungen → Plugins* siehst du alle Plugins mit ihren Rechten. Ein neues Plugin ist zuerst aus. Beim Einschalten zeigt Finora, welche Rechte es haben möchte, und erst nach deiner Bestätigung läuft es. Eingeschaltete Plugins erscheinen in der Seitenleiste, ihre Bausteine auf der Übersicht.

- **Update eines Plugins:** Braucht die neue Version keine weiteren Rechte, bleibt das Plugin an. Will sie mehr, ruht das Plugin mit einem Hinweis, bis du die neuen Rechte bestätigst.
- **Datei von außen verändert:** Finora merkt sich die Prüfsumme jeder Plugin-Datei. Wurde die Datei im Datenordner ausgetauscht, ohne dass du es über Finora installiert hast, schaltet Finora das Plugin ab, bis du es noch einmal freigibst.
- **Daten:** Jedes Plugin zeigt, wie viel es gespeichert hat. Du kannst die Daten als JSON exportieren oder löschen. Beim Deinstallieren entscheidest du, ob die Daten bleiben (dann sind sie nach einer Neuinstallation wieder da) oder mit gelöscht werden.
- **Grenzen:** Ein Aufruf darf höchstens einen festen Rechenaufwand und 64 MB Arbeitsspeicher verbrauchen. Ein Plugin, das hängt, wird abgebrochen, ohne Finora zu blockieren.

Jede dieser Aktionen steht im Logbuch, ebenso Fehler eines Plugins und Meldungen, die ein Plugin selbst ins Logbuch schreibt (höchstens fünf pro Aufruf).

## Für Entwickler

Ein Plugin ist eine Rust-Bibliothek, die zu `wasm32-unknown-unknown` gebaut wird. Finora schickt ihr eine Anfrage als JSON und bekommt eine Oberfläche als JSON zurück, die es im Stil der App zeichnet. HTML, CSS oder JavaScript gibt es nicht. Dafür sieht jedes Plugin aus wie der Rest von Finora, in jedem Theme, hell und dunkel.

Die mitgelieferten Plugins unter [`plugins/`](../plugins) sind vollständige Beispiele. Das SDK liegt in [`plugins/sdk`](../plugins/sdk).

### Aufbau

```
mein-plugin/
├── Cargo.toml
├── manifest.json
├── texts.json      # optional: Texte in mehreren Sprachen
└── src/lib.rs
```

`Cargo.toml`:

```toml
[package]
name = "mein-plugin"
version = "1.0.0"
edition = "2024"

[lib]
crate-type = ["cdylib", "rlib"]

[dependencies]
finora-plugin-sdk = { git = "https://github.com/Paixent/finora" }
serde = { version = "1", features = ["derive"] }
serde_json = "1"

[profile.release]
opt-level = "s"
lto = true
panic = "abort"
strip = true
```

`manifest.json`:

```json
{
  "type": "finora-plugin",
  "format": 1,
  "id": "mein-plugin",
  "name": { "de": "Mein Plugin", "en": "My plugin" },
  "description": { "de": "Was es tut, in einem Satz.", "en": "What it does, in one sentence." },
  "author": "Dein Name",
  "version": "1.0.0",
  "api": 1,
  "minAppVersion": "0.7.0",
  "permissions": ["reports"],
  "pages": [{ "id": "main", "title": { "de": "Mein Plugin", "en": "My plugin" }, "icon": "chart" }],
  "widgets": [{ "id": "summary", "title": { "de": "Kurz notiert", "en": "In short" }, "icon": "chart" }],
  "homepage": "https://github.com/dein-name/mein-plugin"
}
```

- `id`: 2 bis 40 Kleinbuchstaben, Ziffern und Bindestriche. Sie ist zugleich der Dateiname (`mein-plugin.wasm`).
- `name`, `description`, Seiten- und Bausteintitel: ein Text oder ein Objekt mit Sprachcodes. Fehlt die eingestellte Sprache, nimmt Finora Englisch, dann den ersten Eintrag.
- `permissions`: beliebig viele aus `accounts`, `categories`, `transactions`, `reports`, `budgets`. Den eigenen Speicher (`storage`) hat jedes Plugin.
- `pages` erscheinen in der Seitenleiste, `widgets` als Baustein auf der Übersicht. Mindestens eins von beiden muss es geben.
- `icon`: `puzzle`, `swap`, `wallet`, `calendar`, `gauge`, `trend`, `target`, `layers`, `chart`, `list`, `tag`, `bell`, `check`, `file`, `bank`, `wand` oder `users`.
- `homepage` muss mit `https://` beginnen. Links zu `github.com` zeigt Finora als „Quellcode“ an.

`src/lib.rs`:

```rust
use finora_plugin_sdk::{Request, Response, host, ui};

fn handle(req: Request) -> Result<Response, String> {
    let month = finora_plugin_sdk::date::month_of(&req.context.today);
    let report = host::call("reports.get", serde_json::json!({ "kind": "month", "key": month }))
        .map_err(|e| e.message)?;
    let net = report["totals"]["net"].as_i64().unwrap_or(0);
    Ok(Response::new(vec![ui::stats(vec![ui::stat("Übrig", ui::money_signed(net))])]))
}

finora_plugin_sdk::plugin!(include_bytes!("../manifest.json"), handle);
```

Das Makro `plugin!` legt die Beschreibung als eigenen Abschnitt `finora:manifest` in die `.wasm`-Datei und exportiert die Funktionen, die Finora aufruft. Gebaut wird mit:

```bash
rustup target add wasm32-unknown-unknown
cargo build --release --target wasm32-unknown-unknown
```

Die Datei `target/wasm32-unknown-unknown/release/mein_plugin.wasm` benennst du in `mein-plugin.wasm` um und installierst sie unter *Erweiterungen → Plugins → Aus Datei installieren*.

### Anfrage und Antwort

Finora fragt das Plugin jedes Mal, wenn eine Seite oder ein Baustein angezeigt wird (`kind: "render"`), und bei jedem Klick auf eine Schaltfläche oder beim Absenden eines Formulars (`kind: "action"`). Für jeden Aufruf startet Finora eine frische Instanz. Was ein Plugin sich merken will, gehört deshalb in den Speicher oder in `state`.

| Feld | Inhalt |
|---|---|
| `target` | `page:<id>` oder `widget:<id>` aus der Beschreibung |
| `action`, `payload` | Name der Aktion und der Wert, den die Schaltfläche mitgibt |
| `values` | Formularfelder: Beträge in Cent, Zahlen als Zahl, Kästchen als `true`/`false`, sonst Text |
| `state` | Was das Plugin in der letzten Antwort als `state` zurückgegeben hat |
| `context` | `locale` (Sprache), `today` (heutiges Datum, Plugins haben keine Uhr) und `appVersion` |

Die Antwort (`Response`) enthält die Oberfläche (`ui`), optional einen Titel, einen neuen `state`, eine kurze Meldung (`toast` mit Ton `ok`, `warn` oder `danger`) und `navigate`, um auf eine andere Seite des Plugins zu wechseln. Gibt die Funktion `Err(text)` zurück, zeigt Finora den Text als Fehler an und schreibt ihn ins Logbuch.

### Bausteine der Oberfläche

Alle Bausteine erzeugt das Modul `ui` des SDK. Texte in Bausteinen können einfache Zeichenketten sein oder Werte, die Finora passend zur Sprache formatiert: `ui::money(cent)`, `ui::money_signed(cent)`, `ui::date("2026-12-20")`, `ui::month("2026-12")`, `ui::percent(0.25)`, `ui::number(3.5)`, `ui::strong(...)` und `ui::parts(vec![...])` für zusammengesetzte Texte.

| Baustein | Wofür |
|---|---|
| `heading`, `text`, `notice` | Überschrift, Absatz, farbige Hinweisbox |
| `empty` | Leerer Zustand mit Erklärung und Schaltflächen |
| `stats` | Kacheln mit Kennzahlen, optional mit Ton und Zusatz |
| `section`, `columns`, `divider` | Karte mit Titel, zwei Spalten, Trennlinie |
| `list` | Einträge mit Titel, Untertitel, Wert und Schaltflächen |
| `table` | Tabelle, Spalten links- oder rechtsbündig |
| `progress`, `bars` | Fortschrittsbalken (z. B. Budget) und Betragsbalken |
| `buttons` | Schaltflächen: Aktion, Seitenwechsel, Hauptaktion, gefährliche Aktion mit Rückfrage |
| `form` | Formular mit Feldern `text`, `textarea`, `money`, `number`, `date`, `month`, `select`, `checkbox` |
| `dialog` | Dialog über der Seite |

Felder mit `required: true` prüft Finora vor dem Absenden. Beträge tippt der Nutzer im gewohnten Format („12,50“), das Plugin bekommt Cent.

### Eigene Texte

Mit `text::Texts` und einer `texts.json` (Sprachcode → Schlüssel → Text) bekommt ein Plugin seine Texte in der Sprache der App. `tx.t("key")`, `tx.f("key", &[("name", "Anna")])` für Platzhalter und `tx.count("key", n)` für Einzahl und Mehrzahl (`key.one`, Platzhalter `{n}`). Fehlt eine Sprache, gilt Englisch.

### Finora abfragen

`host::call(methode, parameter)` gibt JSON zurück oder einen Fehler mit `code` und `message`. Ohne das passende Recht antwortet Finora mit `code: "permission"`.

| Methode | Recht | Parameter | Ergebnis |
|---|---|---|---|
| `storage.get` / `set` / `delete` | – | `key`, bei `set` auch `value` | Wert unter dem Schlüssel |
| `storage.list` / `entries` | – | `prefix` | Schlüssel bzw. Schlüssel mit Werten |
| `accounts.list` | `accounts` | – | Konten mit `id`, `name`, `kind`, `currency`, `balance` (Cent), `archived`, `overdraftLimit` |
| `categories.list` | `categories` | – | Kategorien mit `id`, `name` (in der Sprache der App), `parentId`, `kind`, `color` |
| `transactions.query` | `transactions` | `from`, `to` (`YYYY-MM-DD`), `accountId`, `categoryId`, `search`, `limit` (bis 500), `offset` | `items`, `total`, `income`, `expense` |
| `reports.get` | `reports` | `kind` (`month` oder `year`), `key` (`2026-11` oder `2026`) | Bericht wie unter *Berichte* |
| `budgets.list` | `budgets` | `month` (`YYYY-MM`, sonst der aktuelle) | Budgets mit Verbrauch und Ampel |

Für den Speicher gibt es bequemere Funktionen im Modul `storage` (`get`, `set`, `delete`, `keys`, `entries`, `next_id`). Ein Wert darf bis zu 1 MB groß sein, alle Daten eines Plugins zusammen bis zu 16 MB in 10.000 Schlüsseln. `host::log("…")` schreibt eine Zeile ins Logbuch.

### Testen

Plugins lassen sich ohne Finora testen: `host::mock` beantwortet Aufrufe im Test, und `finora_plugin_sdk::run` führt eine Anfrage als JSON aus. Die Tests in `plugins/verleihen` und `plugins/monatsabschluss` zeigen, wie das aussieht. Im Browser-Modus von Finora (`npm run dev`) laufen die mitgelieferten Plugins sogar als echte WebAssembly-Dateien, siehe [ENTWICKLUNG.md](ENTWICKLUNG.md).

### Grenzen pro Aufruf

| Grenze | Wert |
|---|---|
| Rechenaufwand | 2 Milliarden Schritte („fuel“), danach Abbruch |
| Arbeitsspeicher | 64 MB |
| Anfrage und Antwort | je 4 MB |
| Aufrufe an Finora | 2.000 |
| Dateigröße | 8 MB |

Erlaubt sind nur die Importe `finora.host_call` und `finora.host_result`. Eine Datei, die etwas anderes importiert (etwa WASI für Dateien oder Uhrzeit), lehnt Finora schon beim Installieren ab.

### Veröffentlichen

Lege die `.wasm`-Datei als Release-Anhang in dein GitHub-Repository und trage sie in eine `finora-marketplace.json` ein. Wie das geht, steht in [MARKETPLACE.md](MARKETPLACE.md). Finora installiert nur Dateien, deren SHA-256-Prüfsumme zur Liste passt.

Plugins für Finora sind eigenständige Programme. Wenn du Code aus diesem Repository übernimmst, gilt für diesen Teil die AGPL-3.0.
