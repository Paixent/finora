//! Bausteine der Oberfläche. Finora zeichnet sie im Stil der App, mit dem aktiven
//! Theme, in Hell und Dunkel. Ein Plugin kann kein eigenes HTML, CSS oder Skript
//! einschleusen; Texte erscheinen immer als Text.
//!
//! **Inline-Werte** (überall, wo Text steht): ein Text, oder ein Objekt, das Finora
//! in der Sprache des Nutzers formatiert, oder eine Liste davon:
//! [`money`] (Cent), [`date`], [`month`], [`percent`], [`number`], [`strong`].
//!
//! **Töne** (`tone`): `ok`, `warn`, `danger`, `muted`, `accent`.

use serde_json::{Value, json};

/// Betrag in Cent, z. B. `money(-1250)` → „−12,50 €“.
pub fn money(cents: i64) -> Value {
    json!({ "money": cents })
}

/// Betrag mit Vorzeichen auch bei Plus, z. B. „+12,50 €“.
pub fn money_signed(cents: i64) -> Value {
    json!({ "money": cents, "sign": true })
}

/// Datum `YYYY-MM-DD`, z. B. „20. Dez. 2026“.
pub fn date(iso: &str) -> Value {
    json!({ "date": iso })
}

/// Monat `YYYY-MM`, z. B. „November 2026“.
pub fn month(ym: &str) -> Value {
    json!({ "month": ym })
}

/// Prozent, z. B. `percent(12.5)` → „12,5 %“.
pub fn percent(value: f64) -> Value {
    json!({ "percent": value })
}

/// Prozent mit Vorzeichen, z. B. „+12 %“.
pub fn percent_signed(value: f64) -> Value {
    json!({ "percent": value, "sign": true })
}

pub fn number(value: f64) -> Value {
    json!({ "number": value })
}

/// Hervorgehoben (fett), z. B. `strong("Anna")` oder `strong(money(1250))`.
pub fn strong(inline: impl Into<Value>) -> Value {
    json!({ "strong": inline.into() })
}

/// Mehrere Inline-Werte hintereinander.
pub fn parts(items: Vec<Value>) -> Value {
    Value::Array(items)
}

/// Text als Inline-Wert.
pub fn t(text: impl Into<String>) -> Value {
    Value::String(text.into())
}

// ---------- Bausteine ----------

pub fn heading(text: impl Into<Value>) -> Value {
    json!({ "type": "heading", "text": text.into() })
}

pub fn heading_with(text: impl Into<Value>, subtitle: impl Into<Value>) -> Value {
    json!({ "type": "heading", "text": text.into(), "subtitle": subtitle.into() })
}

pub fn text(text: impl Into<Value>) -> Value {
    json!({ "type": "text", "text": text.into() })
}

/// Text in einem Ton, z. B. `muted` für Nebensächliches.
pub fn text_tone(text: impl Into<Value>, tone: &str) -> Value {
    json!({ "type": "text", "text": text.into(), "tone": tone })
}

/// Hinweisbox. `tone`: `info`, `ok`, `warn`, `danger`.
pub fn notice(tone: &str, text: impl Into<Value>) -> Value {
    json!({ "type": "notice", "tone": tone, "text": text.into() })
}

/// Leerer Zustand mit Titel, Erklärung und Schaltflächen.
pub fn empty(title: impl Into<String>, text: impl Into<String>, actions: Vec<Value>) -> Value {
    json!({ "type": "empty", "title": title.into(), "text": text.into(), "actions": actions })
}

/// Kennzahl für [`stats`].
pub fn stat(label: impl Into<String>, value: impl Into<Value>) -> Value {
    json!({ "label": label.into(), "value": value.into() })
}

/// Kennzahl mit Ton und Zusatz (z. B. Vergleich zum Vormonat).
pub fn stat_with(
    label: impl Into<String>,
    value: impl Into<Value>,
    tone: Option<&str>,
    note: Option<Value>,
) -> Value {
    let mut v = stat(label, value);
    if let Some(t) = tone {
        v["tone"] = json!(t);
    }
    if let Some(n) = note {
        v["note"] = n;
    }
    v
}

/// Reihe von Kennzahlen (Kacheln).
pub fn stats(items: Vec<Value>) -> Value {
    json!({ "type": "stats", "items": items })
}

/// Karte mit Titel, Inhalt und optional Schaltflächen oben rechts.
pub fn section(title: impl Into<Value>, children: Vec<Value>) -> Value {
    json!({ "type": "section", "title": title.into(), "children": children })
}

pub fn section_with(title: impl Into<Value>, actions: Vec<Value>, children: Vec<Value>) -> Value {
    json!({ "type": "section", "title": title.into(), "actions": actions, "children": children })
}

/// Zwei Spalten nebeneinander (auf schmalen Fenstern untereinander).
pub fn columns(children: Vec<Value>) -> Value {
    json!({ "type": "columns", "children": children })
}

pub fn divider() -> Value {
    json!({ "type": "divider" })
}

/// Eintrag einer [`list`].
pub fn item(title: impl Into<Value>) -> Value {
    json!({ "title": title.into() })
}

/// Liste mit Titel, Untertitel, Wert rechts und Schaltflächen je Eintrag.
/// Felder eines Eintrags: `title`, `subtitle`, `value`, `tone`, `actions`.
pub fn list(items: Vec<Value>, empty_text: impl Into<String>) -> Value {
    json!({ "type": "list", "items": items, "empty": empty_text.into() })
}

/// Spalte einer [`table`]; `align`: `start` oder `end` (für Beträge).
pub fn column(label: impl Into<String>, align: &str) -> Value {
    json!({ "label": label.into(), "align": align })
}

/// Zeile einer [`table`].
pub fn row(cells: Vec<Value>, actions: Vec<Value>) -> Value {
    json!({ "cells": cells, "actions": actions })
}

pub fn table(columns: Vec<Value>, rows: Vec<Value>, empty_text: impl Into<String>) -> Value {
    json!({ "type": "table", "columns": columns, "rows": rows, "empty": empty_text.into() })
}

/// Fortschrittsbalken (z. B. Budget). `value` und `max` in derselben Einheit.
pub fn progress(
    label: impl Into<Value>,
    value: i64,
    max: i64,
    tone: &str,
    note: Option<Value>,
) -> Value {
    let mut v = json!({ "type": "progress", "label": label.into(), "value": value, "max": max, "tone": tone });
    if let Some(n) = note {
        v["note"] = n;
    }
    v
}

/// Balken für Beträge (Cent), der größte füllt die Breite.
/// Felder eines Balkens: `label`, `value`, `tone`, `note`.
pub fn bars(items: Vec<Value>) -> Value {
    json!({ "type": "bars", "items": items })
}

pub fn bar(label: impl Into<String>, cents: i64, note: Option<Value>) -> Value {
    let mut v = json!({ "label": label.into(), "value": cents });
    if let Some(n) = note {
        v["note"] = n;
    }
    v
}

// ---------- Schaltflächen ----------

/// Schaltfläche, die die Aktion `action` an das Plugin schickt.
pub fn button(label: impl Into<String>, action: &str) -> Value {
    json!({ "label": label.into(), "action": action })
}

/// Schaltfläche mit Wert, z. B. die ID eines Eintrags.
pub fn button_with(label: impl Into<String>, action: &str, payload: impl Into<Value>) -> Value {
    json!({ "label": label.into(), "action": action, "payload": payload.into() })
}

/// Schaltfläche, die zu einer Seite des Plugins wechselt (`page:<id>`), optional mit Zustand.
pub fn link(label: impl Into<String>, target: &str) -> Value {
    json!({ "label": label.into(), "navigate": target })
}

/// Hauptaktion hervorheben.
pub fn primary(mut button: Value) -> Value {
    button["style"] = json!("primary");
    button
}

/// Unauffällige Schaltfläche (ohne Rahmen).
pub fn ghost(mut button: Value) -> Value {
    button["style"] = json!("ghost");
    button
}

/// Gefährliche Aktion mit Rückfrage.
pub fn danger(mut button: Value, confirm: impl Into<String>) -> Value {
    button["style"] = json!("danger");
    button["confirm"] = json!(confirm.into());
    button
}

/// Symbol vor der Beschriftung (Name aus der App, z. B. `plus`, `edit`, `trash`, `check`, `back`).
pub fn icon(mut button: Value, name: &str) -> Value {
    button["icon"] = json!(name);
    button
}

pub fn buttons(items: Vec<Value>) -> Value {
    json!({ "type": "buttons", "items": items })
}

// ---------- Formulare ----------

/// Eingabefeld. `kind`: `text`, `textarea`, `money`, `number`, `date`, `month`,
/// `select`, `checkbox`. Weitere Felder setzt man direkt: `value`, `required`,
/// `placeholder`, `hint`, `options` (`[{value, label}]`), `suggestions` (Liste von Texten),
/// `min`, `max`.
pub fn field(name: &str, label: impl Into<String>, kind: &str) -> Value {
    json!({ "name": name, "label": label.into(), "kind": kind })
}

pub fn option(value: &str, label: impl Into<String>) -> Value {
    json!({ "value": value, "label": label.into() })
}

/// Formular; beim Absenden kommt `submit.action` mit allen Feldern in `values`.
pub fn form(id: &str, fields: Vec<Value>, submit: Value, secondary: Vec<Value>) -> Value {
    json!({ "type": "form", "id": id, "fields": fields, "submit": submit, "secondary": secondary })
}

/// Dialog über der Seite. Schließen (Escape, ×) schickt `close_action`.
pub fn dialog(title: impl Into<String>, close_action: &str, children: Vec<Value>) -> Value {
    json!({ "type": "dialog", "title": title.into(), "close": close_action, "children": children })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_json() {
        let b = danger(
            icon(button_with("Löschen", "delete", "e:1"), "trash"),
            "Wirklich?",
        );
        assert_eq!(b["style"], "danger");
        assert_eq!(b["payload"], "e:1");
        let s = stats(vec![stat_with(
            "Saldo",
            money(100),
            Some("ok"),
            Some(percent_signed(3.0)),
        )]);
        assert_eq!(s["items"][0]["note"]["sign"], true);
        let mut f = field("amount", "Betrag", "money");
        f["required"] = json!(true);
        assert_eq!(
            form("x", vec![f], primary(button("OK", "save")), vec![])["fields"][0]["kind"],
            "money"
        );
    }
}
