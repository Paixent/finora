//! Plugin „Monatsabschluss“: fasst einen Monat zusammen und hält fest, was man
//! sich für den nächsten vornimmt.
//!
//! Braucht die Rechte `reports` (Monatsbericht von Finora) und `budgets`.
//! Abschlüsse liegen im eigenen Speicher unter `closed:<YYYY-MM>`.

use finora_plugin_sdk::text::Texts;
use finora_plugin_sdk::ui::{self, t};
use finora_plugin_sdk::{Request, Response, Value, date, host, json, storage};
use serde::{Deserialize, Serialize};

const TEXTS: &str = include_str!("../texts.json");
const PREFIX: &str = "closed:";

/// Was beim Abschließen gespeichert wird.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Closed {
    pub month: String,
    pub closed_on: String,
    #[serde(default)]
    pub note: Option<String>,
    pub income: i64,
    pub expense: i64,
    pub net: i64,
    #[serde(default)]
    pub rate: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub month: Option<String>,
}

/// Eine Auffälligkeit: Ton (`ok`, `warn`, `danger`, `muted`) und Text.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub tone: &'static str,
    pub text: Value,
}

fn i(v: &Value) -> i64 {
    v.as_i64().unwrap_or(0)
}

/// Veränderung in Prozent (eine Nachkommastelle), `None` ohne Vergleichswert.
pub fn change(now: i64, before: i64) -> Option<f64> {
    if before == 0 {
        return None;
    }
    let pct = (now.abs() - before.abs()) as f64 / before.abs() as f64 * 100.0;
    Some((pct * 10.0).round() / 10.0)
}

fn category_name(tx: &Texts, line: &Value) -> String {
    line["name"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| tx.t("uncategorizedName"))
}

/// Regeln für „Das fiel auf“. `report` und `budgets` kommen von Finora.
pub fn findings(tx: &Texts, report: &Value, budgets: &Value) -> Vec<Finding> {
    let mut out = Vec::new();
    let totals = &report["totals"];
    let prev = &report["previousTotals"];
    if i(&totals["count"]) == 0 {
        return out;
    }
    let net = i(&totals["net"]);
    if net >= 0 {
        out.push(Finding {
            tone: "ok",
            text: tx.parts("f.surplus", &[("amount", ui::money(net))]),
        });
    } else {
        out.push(Finding {
            tone: "danger",
            text: tx.parts("f.deficit", &[("amount", ui::money(-net))]),
        });
    }
    let (exp, exp_prev) = (i(&totals["expense"]), i(&prev["expense"]));
    if let Some(pct) = change(exp, exp_prev).filter(|p| p.abs() >= 10.0) {
        let key = if pct > 0.0 { "f.expUp" } else { "f.expDown" };
        out.push(Finding {
            tone: if pct > 0.0 { "warn" } else { "ok" },
            text: tx.parts(
                key,
                &[
                    ("pct", ui::percent(pct.abs())),
                    ("amount", ui::money(-exp_prev)),
                ],
            ),
        });
    }
    // Kategorien: größte Anstiege (mindestens 30 € und 30 %), neue Ausgaben, größter Rückgang.
    let lines = report["expenses"].as_array().cloned().unwrap_or_default();
    let mut ups: Vec<(i64, Value)> = Vec::new();
    let mut downs: Vec<(i64, Value)> = Vec::new();
    for line in &lines {
        if line["categoryId"].is_null() {
            continue;
        }
        let (now, before) = (-i(&line["amount"]), -i(&line["previous"]));
        let diff = now - before;
        let name = category_name(tx, line);
        if before == 0 && exp_prev != 0 && now >= 5_000 {
            ups.push((
                diff,
                tx.parts(
                    "f.catNew",
                    &[("cat", ui::strong(name)), ("amount", ui::money(now))],
                ),
            ));
        } else if before > 0 && diff >= 3_000 && now * 10 >= before * 13 {
            let pct = change(now, before).unwrap_or(0.0);
            ups.push((
                diff,
                tx.parts(
                    "f.catUp",
                    &[
                        ("cat", ui::strong(name)),
                        ("amount", ui::money(diff)),
                        ("pct", ui::percent_signed(pct)),
                    ],
                ),
            ));
        } else if before > 0 && -diff >= 3_000 && now * 10 <= before * 7 {
            downs.push((
                -diff,
                tx.parts(
                    "f.catDown",
                    &[("cat", ui::strong(name)), ("amount", ui::money(-diff))],
                ),
            ));
        }
    }
    ups.sort_by_key(|u| std::cmp::Reverse(u.0));
    downs.sort_by_key(|d| std::cmp::Reverse(d.0));
    for (_, text) in ups.into_iter().take(2) {
        out.push(Finding { tone: "warn", text });
    }
    if let Some((_, text)) = downs.into_iter().next() {
        out.push(Finding { tone: "ok", text });
    }
    // Budgets
    let list = budgets.as_array().cloned().unwrap_or_default();
    let over: Vec<&Value> = list.iter().filter(|b| b["status"] == "over").collect();
    for b in &over {
        out.push(Finding {
            tone: "danger",
            text: tx.parts(
                "f.budgetOver",
                &[
                    ("cat", ui::strong(category_name(tx, b))),
                    ("amount", ui::money(i(&b["spent"]) - i(&b["amount"]))),
                ],
            ),
        });
    }
    if !list.is_empty() && over.is_empty() {
        let key = if list.len() == 1 {
            "f.budgetsOk.one"
        } else {
            "f.budgetsOk"
        };
        out.push(Finding {
            tone: "ok",
            text: t(tx.t(key)),
        });
    }
    if let Some(top) = report["largest"].as_array().and_then(|l| l.first()) {
        let who = top["counterparty"].as_str().unwrap_or("–").to_string();
        out.push(Finding {
            tone: "muted",
            text: tx.parts(
                "f.largest",
                &[
                    ("amount", ui::money(-i(&top["amount"]))),
                    ("who", ui::strong(who)),
                    ("date", ui::date(top["date"].as_str().unwrap_or(""))),
                ],
            ),
        });
    }
    if let Some(rate) = totals["rate"].as_f64().filter(|r| *r >= 20.0) {
        out.push(Finding {
            tone: "ok",
            text: tx.parts("f.rateGood", &[("pct", ui::percent(rate))]),
        });
    }
    let saved = i(&report["saved"]);
    if saved > 0 {
        out.push(Finding {
            tone: "ok",
            text: tx.parts("f.saved", &[("amount", ui::money(saved))]),
        });
    }
    if let Some(change) = report["netWorthChange"].as_i64().filter(|c| *c != 0) {
        out.push(Finding {
            tone: if change > 0 { "ok" } else { "warn" },
            text: tx.parts("f.netWorth", &[("amount", ui::money_signed(change))]),
        });
    }
    let uncategorized = i(&report["uncategorized"]);
    if uncategorized > 0 {
        out.push(Finding {
            tone: "warn",
            text: t(tx.count("f.uncategorized", uncategorized)),
        });
    }
    out
}

fn texts(req: &Request) -> Texts {
    Texts::new(TEXTS, &req.context.locale)
}

/// Standard: der letzte abgeschlossene Monat.
fn default_month(today: &str) -> String {
    date::add_months(&date::month_of(today), -1)
}

fn load_report(month: &str) -> Result<(Value, Value), String> {
    let report = host::call("reports.get", json!({ "kind": "month", "key": month }))?;
    let budgets = host::call("budgets.list", json!({ "month": month })).unwrap_or(Value::Null);
    Ok((report, budgets))
}

fn note_for_change(tx: &Texts, now: i64, before: i64, has_prev: bool) -> Value {
    match change(now, before) {
        Some(pct) if has_prev => tx.parts("vsPrev", &[("change", ui::percent_signed(pct))]),
        _ => t(tx.t("noPrev")),
    }
}

fn stats(tx: &Texts, report: &Value) -> Value {
    let (totals, prev) = (&report["totals"], &report["previousTotals"]);
    let has_prev = i(&prev["count"]) > 0;
    let net = i(&totals["net"]);
    let mut items = vec![
        ui::stat_with(
            tx.t("income"),
            ui::money(i(&totals["income"])),
            None,
            Some(note_for_change(
                tx,
                i(&totals["income"]),
                i(&prev["income"]),
                has_prev,
            )),
        ),
        ui::stat_with(
            tx.t("expenses"),
            ui::money(-i(&totals["expense"])),
            None,
            Some(note_for_change(
                tx,
                i(&totals["expense"]),
                i(&prev["expense"]),
                has_prev,
            )),
        ),
        ui::stat_with(
            tx.t("net"),
            ui::money_signed(net),
            Some(if net >= 0 { "ok" } else { "danger" }),
            None,
        ),
    ];
    if let Some(rate) = totals["rate"].as_f64() {
        items.push(ui::stat(tx.t("rate"), ui::percent(rate)));
    }
    ui::stats(items)
}

fn closed_list() -> Vec<Closed> {
    let mut list: Vec<Closed> = storage::entries::<Closed>(PREFIX)
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    list.sort_by(|a, b| b.month.cmp(&a.month));
    list
}

fn page(req: Request) -> Result<Response, String> {
    let tx = texts(&req);
    let today = req.context.today.clone();
    let current = date::month_of(&today);
    let mut st: State = serde_json::from_value(req.state.clone()).unwrap_or_default();
    let mut month = st
        .month
        .clone()
        .filter(|m| date::valid_month(m) && *m <= current)
        .unwrap_or_else(|| default_month(&today));
    let mut toast = None;
    if req.kind == "action" {
        match req.action.as_deref().unwrap_or("") {
            "prev" => month = date::add_months(&month, -1),
            "next" if month < current => month = date::add_months(&month, 1),
            "show" => {
                if let Some(m) = req.payload_str().filter(|m| date::valid_month(m)) {
                    month = m.to_string();
                }
            }
            "close" if month < current => {
                let (report, _) = load_report(&month)?;
                let totals = &report["totals"];
                let closed = Closed {
                    month: month.clone(),
                    closed_on: today.clone(),
                    note: req.text("note").map(|n| n.chars().take(1000).collect()),
                    income: i(&totals["income"]),
                    expense: i(&totals["expense"]),
                    net: i(&totals["net"]),
                    rate: totals["rate"].as_f64(),
                };
                storage::set(&format!("{PREFIX}{month}"), &closed)?;
                toast = Some(tx.t("closedToast"));
            }
            "reopen" => {
                storage::delete(&format!("{PREFIX}{month}"))?;
                toast = Some(tx.t("reopenedToast"));
            }
            _ => {}
        }
    }
    st.month = Some(month.clone());
    let (report, budgets) = load_report(&month)?;
    let closed: Option<Closed> = storage::get(&format!("{PREFIX}{month}"));

    let mut nav_next = ui::ghost(ui::button(tx.t("next"), "next"));
    if month >= current {
        nav_next["disabled"] = json!(true);
    }
    let mut ui = vec![
        // „Monatsabschluss“ steht schon als Seitentitel darüber.
        ui::heading(ui::month(&month)),
        ui::buttons(vec![
            ui::ghost(ui::icon(ui::button(tx.t("prev"), "prev"), "back")),
            nav_next,
        ]),
    ];
    if month == current {
        ui.push(ui::notice("info", t(tx.t("running"))));
    }
    if let Some(c) = &closed {
        let mut text = vec![tx.parts("closed", &[("date", ui::date(&c.closed_on))])];
        if let Some(note) = &c.note {
            text.push(t(format!(" „{note}“")));
        }
        ui.push(ui::notice("ok", ui::parts(text)));
    }
    if i(&report["totals"]["count"]) == 0 {
        ui.push(ui::empty(tx.t("noData"), "", vec![]));
    } else {
        ui.push(stats(&tx, &report));
        let found = findings(&tx, &report, &budgets);
        let items: Vec<Value> = found
            .iter()
            .map(|f| json!({ "title": f.text, "tone": f.tone }))
            .collect();
        ui.push(ui::section(
            tx.t("findings"),
            vec![ui::list(items, tx.t("nothing"))],
        ));

        let mut left = Vec::new();
        let bars: Vec<Value> = report["expenses"]
            .as_array()
            .into_iter()
            .flatten()
            .take(7)
            .map(|l| {
                let (now, before) = (-i(&l["amount"]), -i(&l["previous"]));
                let note = change(now, before).map(ui::percent_signed);
                ui::bar(category_name(&tx, l), now, note)
            })
            .collect();
        left.push(ui::section(tx.t("categories"), vec![ui::bars(bars)]));
        let budget_rows: Vec<Value> = budgets
            .as_array()
            .into_iter()
            .flatten()
            .map(|b| {
                let tone = match b["status"].as_str() {
                    Some("over") => "danger",
                    Some("warn") => "warn",
                    _ => "ok",
                };
                ui::progress(
                    t(category_name(&tx, b)),
                    i(&b["spent"]),
                    i(&b["amount"]).max(1),
                    tone,
                    Some(ui::parts(vec![
                        ui::money(i(&b["spent"])),
                        t(" / "),
                        ui::money(i(&b["amount"])),
                    ])),
                )
            })
            .collect();
        if !budget_rows.is_empty() {
            left.push(ui::section(tx.t("budgets"), budget_rows));
        }
        ui.push(ui::columns(left));

        if month < current {
            if closed.is_some() {
                ui.push(ui::buttons(vec![ui::danger(
                    ui::ghost(ui::button(tx.t("reopen"), "reopen")),
                    tx.t("reopenConfirm"),
                )]));
            } else {
                let mut note = ui::field("note", tx.t("note"), "textarea");
                note["placeholder"] = json!(tx.t("notePlaceholder"));
                ui.push(ui::section(
                    tx.t("closeTitle"),
                    vec![
                        ui::text_tone(tx.t("closeText"), "muted"),
                        ui::form(
                            "close",
                            vec![note],
                            ui::primary(ui::icon(ui::button(tx.t("close"), "close"), "check")),
                            vec![],
                        ),
                    ],
                ));
            }
        }
    }
    let rows: Vec<Value> = closed_list()
        .iter()
        .map(|c| {
            ui::row(
                vec![
                    ui::month(&c.month),
                    ui::money_signed(c.net),
                    c.rate.map(ui::percent).unwrap_or_else(|| t("–")),
                    t(c.note.clone().unwrap_or_default()),
                ],
                vec![ui::ghost(ui::button_with(
                    tx.t("show"),
                    "show",
                    c.month.clone(),
                ))],
            )
        })
        .collect();
    ui.push(ui::section(
        tx.t("history"),
        vec![ui::table(
            vec![
                ui::column(tx.t("month"), "start"),
                ui::column(tx.t("net"), "end"),
                ui::column(tx.t("rate"), "end"),
                ui::column(tx.t("note"), "start"),
            ],
            rows,
            tx.t("noHistory"),
        )],
    ));
    let mut res = Response::new(ui).title(tx.t("title")).state(&st);
    if let Some(text) = toast {
        res = res.toast(text, "ok");
    }
    Ok(res)
}

fn widget(req: Request) -> Result<Response, String> {
    let tx = texts(&req);
    let month = default_month(&req.context.today);
    let closed: Option<Closed> = storage::get(&format!("{PREFIX}{month}"));
    let mut ui = Vec::new();
    if closed.is_some() {
        ui.push(ui::text_tone(
            tx.parts("widgetDone", &[("month", ui::month(&month))]),
            "muted",
        ));
        return Ok(Response::new(ui).title(tx.t("title")));
    }
    let (report, budgets) = load_report(&month)?;
    if i(&report["totals"]["count"]) == 0 {
        // Ohne Buchungen im Vormonat gibt es nichts zu zeigen.
        return Ok(Response::new(Vec::new()).title(tx.t("title")));
    }
    let found = findings(&tx, &report, &budgets);
    let notable = found
        .iter()
        .filter(|f| f.tone == "warn" || f.tone == "danger")
        .count() as i64;
    ui.push(ui::text(
        tx.parts("widgetReady", &[("month", ui::month(&month))]),
    ));
    let net = i(&report["totals"]["net"]);
    ui.push(ui::stats(vec![
        ui::stat_with(
            tx.t("net"),
            ui::money_signed(net),
            Some(if net >= 0 { "ok" } else { "danger" }),
            None,
        ),
        ui::stat(tx.t("findings"), t(tx.count("widgetFindings", notable))),
    ]));
    ui.push(ui::buttons(vec![ui::primary(ui::link(
        tx.t("show"),
        "page:main",
    ))]));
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

    fn report() -> Value {
        json!({
            "period": {"key": "2026-11"},
            "totals": {"income": 320000, "expense": -250000, "net": 70000, "rate": 21.9, "count": 80},
            "previousTotals": {"income": 310000, "expense": -200000, "net": 110000, "rate": 35.5, "count": 70},
            "expenses": [
                {"categoryId": "b-food", "name": "Lebensmittel", "amount": -60000, "previous": -40000},
                {"categoryId": "b-travel", "name": "Reisen", "amount": -30000, "previous": 0},
                {"categoryId": "b-car", "name": "Auto", "amount": -10000, "previous": -25000},
                {"categoryId": null, "name": null, "amount": -5000, "previous": -1000}
            ],
            "largest": [{"amount": -30000, "counterparty": "Bahn", "date": "2026-11-12"}],
            "uncategorized": 3,
            "saved": 20000,
            "netWorthChange": 50000
        })
    }

    fn texts() -> Texts {
        Texts::new(TEXTS, "de")
    }

    #[test]
    fn finds_what_stood_out() {
        let budgets = json!([
            {"categoryId": "b-food", "name": "Lebensmittel", "amount": 50000, "spent": 60000, "status": "over"},
            {"categoryId": "b-car", "name": "Auto", "amount": 20000, "spent": 10000, "status": "ok"}
        ]);
        let f = findings(&texts(), &report(), &budgets);
        let s =
            serde_json::to_string(&f.iter().map(|f| f.text.clone()).collect::<Vec<_>>()).unwrap();
        assert_eq!(f[0].tone, "ok"); // übrig
        assert!(s.contains("Die Ausgaben sind um ")); // +25 %
        assert!(s.contains("Reisen") && s.contains("im Vormonat nichts"));
        assert!(s.contains("Lebensmittel") && s.contains("mehr als im Vormonat"));
        assert!(s.contains("weniger als im Vormonat")); // Auto
        assert!(s.contains("überschritten"));
        assert!(s.contains("Größte Ausgabe"));
        assert!(s.contains("stark!"));
        assert!(s.contains("Sparziele"));
        assert!(s.contains("3 Buchungen haben"));
        assert_eq!(change(-250000, -200000), Some(25.0));
        assert_eq!(change(1, 0), None);
    }

    fn request(kind: &str, action: Option<&str>, values: Value, state: Value) -> Request {
        serde_json::from_value(json!({
            "kind": kind, "target": "page:main", "action": action, "values": values, "state": state,
            "context": {"locale": "de", "today": "2026-12-20"}
        }))
        .unwrap()
    }

    #[test]
    fn close_and_reopen_a_month() {
        mock::reset();
        mock::respond("reports.get", report());
        mock::respond("budgets.list", json!([]));
        let r = handle(request("render", None, json!({}), Value::Null)).unwrap();
        assert_eq!(r.state["month"], "2026-11");
        assert!(
            serde_json::to_string(&r.ui)
                .unwrap()
                .contains(r#""type":"form""#)
        );
        let closed = handle(request(
            "action",
            Some("close"),
            json!({"note": "Weniger bestellen"}),
            r.state,
        ))
        .unwrap();
        assert!(closed.toast.is_some());
        let saved: Closed = storage::get("closed:2026-11").unwrap();
        assert_eq!(
            (saved.net, saved.note.as_deref()),
            (70000, Some("Weniger bestellen"))
        );
        // Widget meldet den Monat als abgeschlossen.
        let mut w = request("render", None, json!({}), Value::Null);
        w.target = "widget:summary".into();
        let widget = handle(w).unwrap();
        assert!(
            serde_json::to_string(&widget.ui)
                .unwrap()
                .contains("abgeschlossen")
        );
        // Laufender Monat lässt sich nicht abschließen; „next“ geht nicht über heute hinaus.
        let next = handle(request(
            "action",
            Some("next"),
            json!({}),
            json!({"month": "2026-12"}),
        ))
        .unwrap();
        assert_eq!(next.state["month"], "2026-12");
        handle(request(
            "action",
            Some("close"),
            json!({}),
            json!({"month": "2026-12"}),
        ))
        .unwrap();
        assert!(storage::get::<Closed>("closed:2026-12").is_none());
        handle(request(
            "action",
            Some("reopen"),
            json!({}),
            json!({"month": "2026-11"}),
        ))
        .unwrap();
        assert!(storage::get::<Closed>("closed:2026-11").is_none());
    }

    #[test]
    fn needs_report_permission() {
        mock::reset();
        // Ohne Antwort (Recht fehlt) meldet das Plugin einen Fehler statt abzustürzen.
        assert!(handle(request("render", None, json!({}), Value::Null)).is_err());
    }
}
