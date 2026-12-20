//! Plugin „Verleihen und Schulden“: Wer schuldet wem wie viel?
//!
//! Jeder Eintrag ist eine Geldbewegung zwischen dir und einer Person:
//! verliehen, geliehen, zurückbekommen oder zurückgezahlt. Der Saldo je Person
//! ergibt sich aus allen Einträgen: positiv = die Person schuldet dir etwas,
//! negativ = du schuldest ihr etwas. Gespeichert wird nur im eigenen Speicher des
//! Plugins; Rechte auf Daten von Finora braucht es keine.

use std::collections::BTreeMap;

use finora_plugin_sdk::date;
use finora_plugin_sdk::text::Texts;
use finora_plugin_sdk::ui::{self, t};
use finora_plugin_sdk::{Request, Response, Value, json, storage};
use serde::{Deserialize, Serialize};

const TEXTS: &str = include_str!("../texts.json");
const PREFIX: &str = "e:";
const KINDS: [&str; 4] = ["lent", "borrowed", "got_back", "paid_back"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub person: String,
    /// `lent`, `borrowed`, `got_back`, `paid_back`
    pub kind: String,
    /// Cent, immer positiv
    pub amount: i64,
    pub date: String,
    #[serde(default)]
    pub due: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

impl Entry {
    /// Wirkung auf den Saldo der Person (positiv = sie schuldet dir mehr).
    pub fn effect(&self) -> i64 {
        match self.kind.as_str() {
            "lent" | "paid_back" => self.amount,
            _ => -self.amount,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Ausgewählte Person (Verlauf), sonst Übersicht
    pub person: Option<String>,
    /// Offener Dialog: `new` oder die ID des bearbeiteten Eintrags
    pub dialog: Option<String>,
    pub show_settled: bool,
    /// Fehlermeldung im Dialog
    pub error: Option<String>,
    /// Eingaben im Dialog nach einem Fehler
    pub draft: Option<Value>,
}

/// Saldo und Fälligkeit einer Person.
#[derive(Debug, Clone, PartialEq)]
pub struct Person {
    pub name: String,
    pub balance: i64,
    pub last: String,
    /// Frühestes Fälligkeitsdatum eines offenen Darlehens, falls angegeben
    pub due: Option<String>,
}

pub fn load() -> Vec<Entry> {
    let mut list: Vec<Entry> = storage::entries::<Entry>(PREFIX)
        .into_iter()
        .map(|(_, e)| e)
        .collect();
    list.sort_by(|a, b| b.date.cmp(&a.date).then(b.id.cmp(&a.id)));
    list
}

/// Personen mit Saldo, größte offene Beträge zuerst; Namen ohne Unterschied
/// in Groß- und Kleinschreibung zusammengefasst.
pub fn people(entries: &[Entry]) -> Vec<Person> {
    let mut map: BTreeMap<String, Person> = BTreeMap::new();
    // Älteste zuerst, damit Fälligkeiten in der richtigen Reihenfolge zählen.
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.date.cmp(&b.date).then(a.id.cmp(&b.id)));
    for e in sorted {
        let key = e.person.to_lowercase();
        let p = map.entry(key).or_insert_with(|| Person {
            name: e.person.clone(),
            balance: 0,
            last: e.date.clone(),
            due: None,
        });
        let before = p.balance;
        p.balance += e.effect();
        if e.date > p.last {
            p.last = e.date.clone();
        }
        // Ausgeglichen: alte Fälligkeiten zählen nicht mehr.
        if p.balance == 0 || (before != 0 && before.signum() != p.balance.signum()) {
            p.due = None;
        }
        if let Some(due) = &e.due
            && matches!(e.kind.as_str(), "lent" | "borrowed")
            && p.due.as_ref().is_none_or(|d| due < d)
        {
            p.due = Some(due.clone());
        }
    }
    let mut out: Vec<Person> = map.into_values().collect();
    out.sort_by(|a, b| {
        b.balance
            .abs()
            .cmp(&a.balance.abs())
            .then(a.name.cmp(&b.name))
    });
    out
}

fn texts(req: &Request) -> Texts {
    Texts::new(TEXTS, &req.context.locale)
}

fn state(req: &Request) -> State {
    serde_json::from_value(req.state.clone()).unwrap_or_default()
}

/// Untertitel einer Person: letzte Bewegung bzw. Fälligkeit.
fn subtitle(tx: &Texts, p: &Person, today: &str) -> Value {
    match &p.due {
        Some(due) if p.balance != 0 && due.as_str() < today => {
            tx.parts("overdue", &[("date", ui::date(due))])
        }
        Some(due) if p.balance != 0 => tx.parts("dueOn", &[("date", ui::date(due))]),
        _ => tx.parts("since", &[("date", ui::date(&p.last))]),
    }
}

fn balance_value(tx: &Texts, balance: i64) -> Value {
    let label = if balance > 0 {
        tx.t("owesYou")
    } else if balance < 0 {
        tx.t("youOweThem")
    } else {
        return t(tx.t("evenNow"));
    };
    ui::parts(vec![
        t(format!("{label} ")),
        ui::strong(ui::money(balance.abs())),
    ])
}

fn person_item(tx: &Texts, p: &Person, today: &str) -> Value {
    let tone = match (p.balance, &p.due) {
        (b, Some(d)) if b != 0 && d.as_str() < today => "danger",
        (b, _) if b > 0 => "ok",
        (b, _) if b < 0 => "warn",
        _ => "muted",
    };
    let mut actions = vec![ui::ghost(ui::button_with(
        tx.t("details"),
        "open",
        p.name.clone(),
    ))];
    if p.balance != 0 {
        actions.push(ui::button_with(tx.t("settle"), "settle", p.name.clone()));
        let last = actions.len() - 1;
        actions[last]["confirm"] = json!(tx.t("settleConfirm"));
    }
    json!({
        "title": p.name,
        "subtitle": subtitle(tx, p, today),
        "value": balance_value(tx, p.balance),
        "tone": tone,
        "actions": actions,
    })
}

fn totals(people: &[Person]) -> (i64, i64, i64) {
    let owed: i64 = people
        .iter()
        .filter(|p| p.balance > 0)
        .map(|p| p.balance)
        .sum();
    let owe: i64 = people
        .iter()
        .filter(|p| p.balance < 0)
        .map(|p| -p.balance)
        .sum();
    let open = people.iter().filter(|p| p.balance != 0).count() as i64;
    (owed, owe, open)
}

fn overview(tx: &Texts, st: &State, entries: &[Entry], today: &str) -> Vec<Value> {
    let people = people(entries);
    // Den Titel zeigt Finora schon über der Seite.
    let mut ui = vec![ui::text_tone(tx.t("subtitle"), "muted")];
    let new = ui::primary(ui::icon(ui::button(tx.t("new"), "new"), "plus"));
    if entries.is_empty() {
        ui.push(ui::empty(
            tx.t("emptyTitle"),
            tx.t("emptyText"),
            vec![ui::primary(ui::icon(
                ui::button(tx.t("first"), "new"),
                "plus",
            ))],
        ));
        return ui;
    }
    let (owed, owe, open) = totals(&people);
    ui.push(ui::stats(vec![
        ui::stat_with(
            tx.t("owedToYou"),
            ui::money(owed),
            Some(if owed > 0 { "ok" } else { "muted" }),
            None,
        ),
        ui::stat_with(
            tx.t("youOwe"),
            ui::money(owe),
            Some(if owe > 0 { "warn" } else { "muted" }),
            None,
        ),
        ui::stat(tx.t("openWith"), t(tx.count("people", open))),
    ]));
    let overdue: Vec<&str> = people
        .iter()
        .filter(|p| p.balance != 0 && p.due.as_deref().is_some_and(|d| d < today))
        .map(|p| p.name.as_str())
        .collect();
    if !overdue.is_empty() {
        ui.push(ui::notice(
            "warn",
            tx.f("overdueNotice", &[("names", &overdue.join(", "))]),
        ));
    }
    let open_items: Vec<Value> = people
        .iter()
        .filter(|p| p.balance != 0)
        .map(|p| person_item(tx, p, today))
        .collect();
    ui.push(ui::section_with(
        tx.t("open"),
        vec![new],
        vec![ui::list(open_items, tx.t("nobodyOpen"))],
    ));
    let settled: Vec<Value> = people
        .iter()
        .filter(|p| p.balance == 0)
        .map(|p| person_item(tx, p, today))
        .collect();
    if !settled.is_empty() {
        let toggle = ui::ghost(ui::button(
            tx.t(if st.show_settled {
                "hideSettled"
            } else {
                "showSettled"
            }),
            "toggle_settled",
        ));
        let mut children = Vec::new();
        if st.show_settled {
            children.push(ui::list(settled, ""));
        }
        ui.push(ui::section_with(
            ui::parts(vec![
                t(tx.t("settled")),
                t(format!(
                    " ({})",
                    people.iter().filter(|p| p.balance == 0).count()
                )),
            ]),
            vec![toggle],
            children,
        ));
    }
    ui
}

fn history(tx: &Texts, name: &str, entries: &[Entry]) -> Vec<Value> {
    let mine: Vec<&Entry> = entries
        .iter()
        .filter(|e| e.person.to_lowercase() == name.to_lowercase())
        .collect();
    let balance: i64 = mine.iter().map(|e| e.effect()).sum();
    let mut ui = vec![
        ui::buttons(vec![ui::ghost(ui::icon(
            ui::button(tx.t("back"), "back"),
            "back",
        ))]),
        ui::heading_with(t(name), balance_value(tx, balance)),
    ];
    let mut actions = vec![ui::primary(ui::icon(
        ui::button_with(tx.t("new"), "new", name),
        "plus",
    ))];
    if balance != 0 {
        let mut settle = ui::button_with(tx.t("settle"), "settle", name);
        settle["confirm"] = json!(tx.t("settleConfirm"));
        actions.push(settle);
    }
    ui.push(ui::buttons(actions));
    let rows: Vec<Value> = mine
        .iter()
        .map(|e| {
            let mut cells = vec![
                ui::date(&e.date),
                t(tx.t(&format!("short.{}", e.kind))),
                ui::money_signed(e.effect()),
                t(e.note.clone().unwrap_or_default()),
            ];
            if let Some(due) = &e.due {
                cells[3] = ui::parts(vec![
                    t(e.note
                        .clone()
                        .map(|n| format!("{n} · "))
                        .unwrap_or_default()),
                    tx.parts("dueOn", &[("date", ui::date(due))]),
                ]);
            }
            ui::row(
                cells,
                vec![
                    ui::ghost(ui::icon(
                        ui::button_with(tx.t("edit"), "edit", e.id.clone()),
                        "edit",
                    )),
                    ui::danger(
                        ui::ghost(ui::icon(
                            ui::button_with(tx.t("delete"), "delete", e.id.clone()),
                            "trash",
                        )),
                        tx.t("deleteConfirm"),
                    ),
                ],
            )
        })
        .collect();
    ui.push(ui::section(
        tx.t("details"),
        vec![ui::table(
            vec![
                ui::column(tx.t("date"), "start"),
                ui::column(tx.t("kind"), "start"),
                ui::column(tx.t("amount"), "end"),
                ui::column(tx.t("note"), "start"),
            ],
            rows,
            tx.t("noEntries"),
        )],
    ));
    ui
}

fn dialog(tx: &Texts, st: &State, entries: &[Entry], today: &str) -> Option<Value> {
    let which = st.dialog.as_deref()?;
    let editing = entries.iter().find(|e| e.id == which);
    let draft = st.draft.clone().unwrap_or(Value::Null);
    let pick = |name: &str, fallback: Value| -> Value {
        draft
            .get(name)
            .cloned()
            .filter(|v| !v.is_null())
            .unwrap_or(fallback)
    };
    let names: Vec<String> = people(entries).into_iter().map(|p| p.name).collect();
    let mut person = ui::field("person", tx.t("person"), "text");
    person["required"] = json!(true);
    person["suggestions"] = json!(names);
    person["value"] = pick(
        "person",
        json!(
            editing
                .map(|e| e.person.clone())
                .or(st.person.clone())
                .unwrap_or_default()
        ),
    );
    let mut kind = ui::field("kind", tx.t("kind"), "select");
    kind["options"] = Value::Array(
        KINDS
            .iter()
            .map(|k| ui::option(k, tx.t(&format!("kind.{k}"))))
            .collect(),
    );
    kind["value"] = pick(
        "kind",
        json!(editing.map(|e| e.kind.as_str()).unwrap_or("lent")),
    );
    let mut amount = ui::field("amount", tx.t("amount"), "money");
    amount["required"] = json!(true);
    amount["value"] = pick("amount", json!(editing.map(|e| e.amount)));
    let mut day = ui::field("date", tx.t("date"), "date");
    day["required"] = json!(true);
    day["value"] = pick(
        "date",
        json!(editing.map(|e| e.date.as_str()).unwrap_or(today)),
    );
    let mut due = ui::field("due", tx.t("due"), "date");
    due["hint"] = json!(tx.t("dueHint"));
    due["value"] = pick("due", json!(editing.and_then(|e| e.due.clone())));
    let mut note = ui::field("note", tx.t("note"), "text");
    note["value"] = pick("note", json!(editing.and_then(|e| e.note.clone())));
    let mut children = Vec::new();
    if let Some(err) = &st.error {
        children.push(ui::notice("danger", t(err.clone())));
    }
    children.push(ui::form(
        "entry",
        vec![person, kind, amount, day, due, note],
        ui::primary(ui::button_with(tx.t("save"), "save", which)),
        vec![ui::button(tx.t("cancel"), "close")],
    ));
    let title = if editing.is_some() {
        tx.t("editTitle")
    } else {
        tx.t("new")
    };
    Some(ui::dialog(title, "close", children))
}

/// Prüft die Eingaben und speichert den Eintrag.
fn save(req: &Request, tx: &Texts, id: Option<&str>) -> Result<Entry, String> {
    let person = req.text("person").ok_or_else(|| tx.t("errPerson"))?;
    let amount = req
        .cents("amount")
        .filter(|a| *a > 0)
        .ok_or_else(|| tx.t("errAmount"))?;
    let day = req
        .text("date")
        .filter(|d| date::days(d).is_some())
        .ok_or_else(|| tx.t("errDate"))?;
    let due = match req.text("due") {
        Some(d) if date::days(&d).is_some() => Some(d),
        Some(_) => return Err(tx.t("errDate")),
        None => None,
    };
    let kind = req
        .text("kind")
        .filter(|k| KINDS.contains(&k.as_str()))
        .unwrap_or_else(|| "lent".into());
    let id = match id {
        Some(id) if id.starts_with(PREFIX) => id.to_string(),
        _ => format!("{PREFIX}{:08}", storage::next_id("seq")),
    };
    let entry = Entry {
        id: id.clone(),
        person: person.chars().take(80).collect(),
        kind,
        amount,
        date: day,
        due,
        note: req.text("note").map(|n| n.chars().take(200).collect()),
    };
    storage::set(&id, &entry).map_err(String::from)?;
    Ok(entry)
}

fn settle(name: &str, today: &str) -> Result<i64, String> {
    let entries = load();
    let balance: i64 = entries
        .iter()
        .filter(|e| e.person.to_lowercase() == name.to_lowercase())
        .map(Entry::effect)
        .sum();
    if balance == 0 {
        return Ok(0);
    }
    let display = entries
        .iter()
        .find(|e| e.person.to_lowercase() == name.to_lowercase())
        .map(|e| e.person.clone())
        .unwrap_or_else(|| name.to_string());
    let id = format!("{PREFIX}{:08}", storage::next_id("seq"));
    let entry = Entry {
        id: id.clone(),
        person: display,
        kind: if balance > 0 { "got_back" } else { "paid_back" }.into(),
        amount: balance.abs(),
        date: today.to_string(),
        due: None,
        note: Some("✓".into()),
    };
    storage::set(&id, &entry).map_err(String::from)?;
    Ok(balance)
}

fn page(req: Request) -> Result<Response, String> {
    let tx = texts(&req);
    let today = req.context.today.clone();
    let mut st = state(&req);
    let mut toast: Option<(String, &str)> = None;
    if req.kind == "action" {
        let payload = req.payload_str().map(str::to_string);
        match req.action.as_deref().unwrap_or("") {
            "new" => {
                st.dialog = Some("new".into());
                st.error = None;
                st.draft = None;
                if let Some(p) = payload {
                    st.person = Some(p);
                }
            }
            "edit" => {
                st.dialog = payload;
                st.error = None;
                st.draft = None;
            }
            "close" => {
                st.dialog = None;
                st.error = None;
                st.draft = None;
            }
            "save" => {
                let id = payload.filter(|p| p != "new");
                match save(&req, &tx, id.as_deref()) {
                    Ok(e) => {
                        st.dialog = None;
                        st.error = None;
                        st.draft = None;
                        if st.person.is_some() {
                            st.person = Some(e.person);
                        }
                        toast = Some((tx.t("saved"), "ok"));
                    }
                    Err(msg) => {
                        st.error = Some(msg);
                        st.draft = Some(Value::Object(req.values.clone()));
                    }
                }
            }
            "delete" => {
                if let Some(id) = payload.filter(|p| p.starts_with(PREFIX)) {
                    storage::delete(&id).map_err(String::from)?;
                    toast = Some((tx.t("deleted"), "ok"));
                }
            }
            "settle" => {
                if let Some(name) = payload {
                    settle(&name, &today)?;
                    toast = Some((tx.f("settledToast", &[("name", &name)]), "ok"));
                }
            }
            "open" => st.person = payload,
            "back" => st.person = None,
            "toggle_settled" => st.show_settled = !st.show_settled,
            _ => {}
        }
    }
    let entries = load();
    // Gibt es die Person nicht mehr (alles gelöscht), zurück zur Übersicht.
    if let Some(p) = &st.person
        && st.dialog.is_none()
        && !entries
            .iter()
            .any(|e| e.person.to_lowercase() == p.to_lowercase())
    {
        st.person = None;
    }
    let mut ui = match &st.person {
        Some(name)
            if st.dialog.as_deref() != Some("new") || entries.iter().any(|e| &e.person == name) =>
        {
            history(&tx, name, &entries)
        }
        _ => overview(&tx, &st, &entries, &today),
    };
    if let Some(d) = dialog(&tx, &st, &entries, &today) {
        ui.push(d);
    }
    let mut res = Response::new(ui).title(tx.t("title")).state(&st);
    if let Some((text, tone)) = toast {
        res = res.toast(text, tone);
    }
    Ok(res)
}

fn widget(req: Request) -> Result<Response, String> {
    let tx = texts(&req);
    let today = req.context.today.clone();
    let entries = load();
    let people = people(&entries);
    let (owed, owe, _) = totals(&people);
    let open: Vec<&Person> = people.iter().filter(|p| p.balance != 0).collect();
    let mut ui = Vec::new();
    if open.is_empty() {
        ui.push(ui::text_tone(tx.t("widgetEmpty"), "muted"));
    } else {
        ui.push(ui::stats(vec![
            ui::stat_with(
                tx.t("owedToYou"),
                ui::money(owed),
                Some(if owed > 0 { "ok" } else { "muted" }),
                None,
            ),
            ui::stat_with(
                tx.t("youOwe"),
                ui::money(owe),
                Some(if owe > 0 { "warn" } else { "muted" }),
                None,
            ),
        ]));
        let items: Vec<Value> = open
            .iter()
            .take(3)
            .map(|p| {
                let mut item = person_item(&tx, p, &today);
                item["actions"] = json!([]);
                item
            })
            .collect();
        ui.push(ui::list(items, ""));
    }
    // Den Link zur Seite zeigt die Übersicht selbst über dem Baustein.
    Ok(Response::new(ui).title(tx.t("title")))
}

pub fn handle(req: Request) -> Result<Response, String> {
    match req.target.as_str() {
        "widget:summary" => widget(req),
        _ => page(req),
    }
}

finora_plugin_sdk::plugin!(include_bytes!("../manifest.json"), handle);

#[cfg(test)]
mod tests {
    use super::*;
    use finora_plugin_sdk::host::mock;

    fn request(
        kind: &str,
        action: Option<&str>,
        payload: Value,
        values: Value,
        state: Value,
    ) -> Request {
        serde_json::from_value(json!({
            "kind": kind, "target": "page:main", "action": action, "payload": payload,
            "values": values, "state": state,
            "context": {"locale": "de", "today": "2026-12-20"}
        }))
        .unwrap()
    }

    fn entry(
        id: &str,
        person: &str,
        kind: &str,
        amount: i64,
        date: &str,
        due: Option<&str>,
    ) -> Entry {
        Entry {
            id: id.into(),
            person: person.into(),
            kind: kind.into(),
            amount,
            date: date.into(),
            due: due.map(str::to_string),
            note: None,
        }
    }

    #[test]
    fn balances_per_person() {
        let list = vec![
            entry(
                "e:1",
                "Anna",
                "lent",
                5000,
                "2026-10-01",
                Some("2026-11-01"),
            ),
            entry("e:2", "anna", "got_back", 2000, "2026-11-15", None),
            entry("e:3", "Ben", "borrowed", 1200, "2026-12-01", None),
            entry("e:4", "Carla", "lent", 1000, "2026-09-01", None),
            entry("e:5", "Carla", "got_back", 1000, "2026-09-10", None),
        ];
        let p = people(&list);
        assert_eq!(p[0].name, "Anna");
        assert_eq!(p[0].balance, 3000);
        assert_eq!(p[0].due.as_deref(), Some("2026-11-01"));
        assert_eq!(p[1].balance, -1200);
        assert_eq!(p[2].balance, 0);
        assert_eq!(totals(&p), (3000, 1200, 2));
    }

    #[test]
    fn add_settle_and_delete() {
        mock::reset();
        let empty = handle(request("render", None, Value::Null, json!({}), Value::Null)).unwrap();
        assert_eq!(empty.ui[1]["type"], "empty");
        // Dialog öffnen, mit Fehler speichern, dann richtig.
        let open = handle(request(
            "action",
            Some("new"),
            Value::Null,
            json!({}),
            Value::Null,
        ))
        .unwrap();
        assert!(open.ui.iter().any(|n| n["type"] == "dialog"));
        let bad = handle(request(
            "action",
            Some("save"),
            json!("new"),
            json!({"person": "Anna", "amount": 0, "date": "2026-12-20"}),
            open.state.clone(),
        ))
        .unwrap();
        assert!(bad.state["error"].is_string());
        let ok = handle(request("action", Some("save"), json!("new"),
            json!({"person": " Anna ", "kind": "lent", "amount": 2500, "date": "2026-12-01", "due": "2026-12-10"}),
            bad.state.clone())).unwrap();
        assert!(ok.state["dialog"].is_null());
        assert_eq!(ok.toast.as_ref().unwrap()["tone"], "ok");
        assert_eq!(load().len(), 1);
        assert_eq!(load()[0].person, "Anna");
        // Überfällig seit 10.12.
        let text = serde_json::to_string(&ok.ui).unwrap();
        assert!(text.contains("Überfällig: Anna"));
        // Ausgleichen bucht eine Rückzahlung.
        handle(request(
            "action",
            Some("settle"),
            json!("anna"),
            json!({}),
            Value::Null,
        ))
        .unwrap();
        let all = load();
        assert_eq!(all.len(), 2);
        assert_eq!(people(&all)[0].balance, 0);
        let back = all.iter().find(|e| e.kind == "got_back").unwrap();
        assert_eq!((back.amount, back.date.as_str()), (2500, "2026-12-20"));
        // Löschen
        handle(request(
            "action",
            Some("delete"),
            json!(back.id),
            json!({}),
            Value::Null,
        ))
        .unwrap();
        assert_eq!(load().len(), 1);
        assert!(
            handle(request(
                "action",
                Some("delete"),
                json!("seq"),
                json!({}),
                Value::Null
            ))
            .is_ok()
        );
        assert_eq!(mock::storage().len(), 2);
    }

    #[test]
    fn widget_shows_totals() {
        mock::reset();
        let w = |s| {
            let mut r = request("render", None, Value::Null, json!({}), Value::Null);
            r.target = s;
            handle(r).unwrap()
        };
        let empty = w("widget:summary".into());
        assert_eq!(empty.ui[0]["type"], "text");
        storage::set(
            "e:00000001",
            &entry("e:00000001", "Ben", "borrowed", 900, "2026-12-01", None),
        )
        .unwrap();
        let some = w("widget:summary".into());
        assert_eq!(some.ui[0]["items"][1]["value"]["money"], 900);
    }
}
