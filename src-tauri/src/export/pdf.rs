//! PDF-Berichte mit Typst.
//!
//! Die Vorlage `report.typ` und die Schrift Hanken Grotesk (SIL Open Font
//! License, siehe `fonts/OFL.txt`) sind in die App eingebettet. Die Vorlage
//! bekommt alle Texte fertig formatiert als `data.json`; sie liest keine
//! anderen Dateien und lädt nichts aus dem Internet.

use std::sync::OnceLock;

use chrono::{Datelike, Local};
use serde::Serialize;
use typst::diag::{FileError, FileResult};
use typst::foundations::{Bytes, Datetime, Duration};
use typst::syntax::{FileId, RootedPath, Source, VirtualPath, VirtualRoot};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};
use typst_layout::PagedDocument;

use super::{ExportContext, Fmt, Palette};
use crate::error::{FinoraError, Result};
use crate::ledger::reports::{CategoryLine, PeriodKind, Report};

const TEMPLATE: &str = include_str!("report.typ");
const FONT: &[u8] = include_bytes!("../../fonts/HankenGrotesk.ttf");

// ---------- Typst-Umgebung ----------

struct Shared {
    library: LazyHash<Library>,
    book: LazyHash<FontBook>,
    fonts: Vec<Font>,
}

fn shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    SHARED.get_or_init(|| {
        let fonts: Vec<Font> = Font::iter(Bytes::new(FONT)).collect();
        Shared {
            library: LazyHash::new(Library::default()),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
        }
    })
}

fn file_id(path: &str) -> FileId {
    // Die Pfade sind fest im Code und immer gültig.
    RootedPath::new(
        VirtualRoot::Project,
        VirtualPath::new(path).expect("fester Pfad"),
    )
    .intern()
}

struct ReportWorld {
    main: Source,
    data_id: FileId,
    data: Bytes,
}

impl World for ReportWorld {
    fn library(&self) -> &LazyHash<Library> {
        &shared().library
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &shared().book
    }

    fn main(&self) -> FileId {
        self.main.id()
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.main.id() {
            Ok(self.main.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        if id == self.data_id {
            Ok(self.data.clone())
        } else {
            Err(FileError::AccessDenied)
        }
    }

    fn font(&self, index: usize) -> Option<Font> {
        shared().fonts.get(index).cloned()
    }

    fn today(&self, _offset: Option<Duration>) -> Option<Datetime> {
        let d = Local::now().date_naive();
        Datetime::from_ymd(d.year(), d.month() as u8, d.day() as u8)
    }
}

/// Setzt die Vorlage mit den Daten und gibt die PDF-Datei zurück.
fn render(doc: &Doc) -> Result<Vec<u8>> {
    let world = ReportWorld {
        main: Source::new(file_id("/report.typ"), TEMPLATE.to_string()),
        data_id: file_id("/data.json"),
        data: Bytes::new(serde_json::to_vec(doc)?),
    };
    let fail = |errors: Vec<String>| FinoraError::Other(format!("PDF: {}", errors.join("; ")));
    let document = typst::compile::<PagedDocument>(&world)
        .output
        .map_err(|e| fail(e.iter().map(|d| d.message.to_string()).collect()))?;
    let options = typst_pdf::PdfOptions {
        creator: typst::foundations::Smart::Custom(Some("Finora".into())),
        ..Default::default()
    };
    typst_pdf::pdf(&document, &options)
        .map_err(|e| fail(e.iter().map(|d| d.message.to_string()).collect()))
}

// ---------- Daten für die Vorlage ----------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Doc {
    lang: String,
    theme: Palette,
    title: String,
    period: String,
    generated: String,
    notes: Vec<String>,
    tiles: Vec<Tile>,
    chart: Option<Chart>,
    sections: Vec<Section>,
    footer: String,
    page: String,
}

#[derive(Debug, Serialize)]
struct Tile {
    label: String,
    value: String,
    note: String,
    /// `ok`, `danger` oder leer
    tone: &'static str,
}

#[derive(Debug, Serialize)]
struct Legend {
    name: String,
    color: String,
    dashed: bool,
}

#[derive(Debug, Serialize)]
struct Tick {
    value: f64,
    label: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Chart {
    title: String,
    /// `line` oder `columns`
    kind: &'static str,
    legend: Vec<Legend>,
    x_labels: Vec<String>,
    ticks: Vec<Tick>,
    max: f64,
    /// Werte in Euro, je Reihe
    series: Vec<Vec<f64>>,
}

#[derive(Debug, Serialize)]
struct CatRow {
    name: String,
    color: String,
    /// Balkenlänge 0…1
    bar: f64,
    cells: Vec<String>,
    /// Je Zelle: `strong`, `muted`, `ok` oder `danger`
    tones: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Section {
    Categories {
        title: String,
        head: Vec<String>,
        rows: Vec<CatRow>,
        total: Vec<String>,
        empty: String,
    },
    Table {
        title: String,
        head: Vec<String>,
        /// Spaltenbreiten als Anteile, 0 = so breit wie nötig
        widths: Vec<f64>,
        /// `l` oder `r` je Spalte
        align: Vec<&'static str>,
        rows: Vec<Vec<String>>,
        total: Option<Vec<String>>,
        empty: String,
    },
    Facts {
        title: String,
        items: Vec<Tile>,
    },
}

/// Runde Achsenwerte: Obergrenze und Schritte ab 0.
fn ticks(max: f64) -> (f64, Vec<f64>) {
    if max <= 0.0 {
        return (100.0, vec![0.0, 50.0, 100.0]);
    }
    let raw = max / 4.0;
    let mag = 10f64.powf(raw.log10().floor());
    let step = match raw / mag {
        n if n <= 1.0 => 1.0,
        n if n <= 2.0 => 2.0,
        n if n <= 2.5 => 2.5,
        n if n <= 5.0 => 5.0,
        _ => 10.0,
    } * mag;
    let top = (max / step).ceil() * step;
    let n = (top / step).round() as usize;
    (top, (0..=n).map(|i| i as f64 * step).collect())
}

fn euros(cents: i64) -> f64 {
    cents as f64 / 100.0
}

fn tone(good: bool, bad: bool) -> &'static str {
    if good {
        "ok"
    } else if bad {
        "danger"
    } else {
        ""
    }
}

impl Fmt<'_> {
    fn previous_note(&self, value: String) -> String {
        self.tr_with(
            "previous_value",
            &[("period", &self.ctx.previous_label), ("value", &value)],
        )
    }

    fn rate(&self, rate: Option<f64>) -> String {
        rate.map(|r| self.percent(r)).unwrap_or_else(|| "–".into())
    }

    /// Kategorie-Tabelle. Ausgaben stehen positiv da, „Veränderung“ heißt bei
    /// Ausgaben „mehr ausgegeben“ (rot) bzw. „weniger“ (grün). Ohne Daten im
    /// Zeitraum davor fallen die Vergleichsspalten weg.
    fn categories(
        &self,
        title: &str,
        lines: &[CategoryLine],
        expense: bool,
        compare: bool,
        palette: &Palette,
    ) -> Section {
        let with_budget = lines.iter().any(|l| l.budget.is_some());
        let mut head = vec![
            self.tr("col_category"),
            String::new(),
            self.tr("col_amount"),
            self.tr("col_share"),
        ];
        if compare {
            head.push(self.ctx.previous_label.clone());
            head.push(self.tr("col_change"));
        }
        if with_budget {
            head.push(self.tr("col_budget"));
        }
        let dash = || "–".to_string();
        let max = lines
            .iter()
            .map(|l| l.amount.abs())
            .max()
            .unwrap_or(0)
            .max(1);
        let rows = lines
            .iter()
            .filter(|l| compare || l.amount != 0)
            .map(|l| {
                let (name, color) = self.category(l.category_id.as_deref());
                let diff = l.amount.abs() - l.previous.abs();
                let mut cells = vec![
                    (self.money(l.amount.abs()), "strong"),
                    (self.percent(l.share), "muted"),
                ];
                if compare {
                    let prev = if l.previous == 0 {
                        dash()
                    } else {
                        self.money(l.previous.abs())
                    };
                    let change = if diff == 0 { dash() } else { self.signed(diff) };
                    let t = if expense {
                        tone(diff < 0, diff > 0)
                    } else {
                        tone(diff > 0, diff < 0)
                    };
                    cells.push((prev, "muted"));
                    cells.push((change, if t.is_empty() { "muted" } else { t }));
                }
                if with_budget {
                    cells.push((
                        l.budget.map(|b| self.money(b)).unwrap_or_else(dash),
                        "muted",
                    ));
                }
                CatRow {
                    name,
                    color: color.unwrap_or_else(|| palette.ink3.clone()),
                    bar: l.amount.abs() as f64 / max as f64,
                    cells: cells.iter().map(|c| c.0.clone()).collect(),
                    tones: cells.iter().map(|c| c.1).collect(),
                }
            })
            .collect();
        let sum: i64 = lines.iter().map(|l| l.amount).sum();
        let prev: i64 = lines.iter().map(|l| l.previous).sum();
        let diff = sum.abs() - prev.abs();
        let mut total = vec![
            self.tr("total"),
            self.money(sum.abs()),
            if sum == 0 {
                dash()
            } else {
                self.percent(100.0)
            },
        ];
        if compare {
            total.push(self.money(prev.abs()));
            total.push(if diff == 0 { dash() } else { self.signed(diff) });
        }
        if with_budget {
            let budget: i64 = lines.iter().filter_map(|l| l.budget).sum();
            total.push(self.money(budget));
        }
        Section::Categories {
            title: title.to_string(),
            head,
            rows,
            total,
            empty: self.tr("empty"),
        }
    }
}

fn build(report: &Report, ctx: &ExportContext, today: &str) -> Doc {
    let f = Fmt { ctx };
    let palette = ctx.theme.palette();
    let t = &report.totals;
    let p = &report.previous_totals;
    let month = report.period.kind == PeriodKind::Month;
    // Vergleich nur, wenn es im Zeitraum davor Buchungen gab
    let compare = p.count > 0;
    let note = |value: String| {
        if compare {
            f.previous_note(value)
        } else {
            f.tr_with("no_previous", &[("period", &ctx.previous_label)])
        }
    };

    let tiles = vec![
        Tile {
            label: f.tr("income"),
            value: f.money(t.income),
            note: note(f.money(p.income)),
            tone: "",
        },
        Tile {
            label: f.tr("expense"),
            value: f.money(t.expense.abs()),
            note: note(f.money(p.expense.abs())),
            tone: "",
        },
        Tile {
            label: f.tr("net"),
            value: f.signed(t.net),
            note: note(f.signed(p.net)),
            tone: tone(false, t.net < 0),
        },
        Tile {
            label: f.tr("rate"),
            value: f.rate(t.rate),
            note: note(f.rate(p.rate)),
            tone: "",
        },
    ];

    let mut notes = Vec::new();
    if !report.period.complete {
        notes.push(f.tr_with("running", &[("date", &f.date(today))]));
    }
    if report.uncategorized > 0 {
        notes.push(f.tr_with(
            if report.uncategorized == 1 {
                "uncategorized_note.one"
            } else {
                "uncategorized_note"
            },
            &[("count", &report.uncategorized.to_string())],
        ));
    }

    // Diagramm: im Monat die Ausgaben aufsummiert gegen den Vormonat,
    // im Jahr Einnahmen und Ausgaben je Monat.
    let chart = (t.count > 0 || p.count > 0).then(|| {
        if month {
            let cumulative = |points: &[crate::ledger::reports::Point], until: Option<&str>| {
                let mut sum = 0;
                points
                    .iter()
                    .take_while(|pt| until.is_none_or(|u| pt.key.as_str() <= u))
                    .map(|pt| {
                        sum += pt.expense.abs();
                        euros(sum)
                    })
                    .collect::<Vec<_>>()
            };
            let until = (!report.period.complete).then_some(today);
            let current = cumulative(&report.series, until);
            let before = cumulative(&report.previous_series, None);
            let max = current.iter().chain(&before).copied().fold(0.0, f64::max);
            let (top, steps) = ticks(max);
            let days = report.series.len().max(report.previous_series.len());
            Chart {
                title: f.tr("chart_month"),
                kind: "line",
                legend: vec![
                    Legend {
                        name: ctx.period_label.clone(),
                        color: palette.chart1.clone(),
                        dashed: false,
                    },
                    Legend {
                        name: ctx.previous_label.clone(),
                        color: palette.ink3.clone(),
                        dashed: true,
                    },
                ],
                x_labels: (1..=days)
                    .map(|d| {
                        if d == 1 || d % 5 == 0 {
                            d.to_string()
                        } else {
                            String::new()
                        }
                    })
                    .collect(),
                ticks: steps
                    .iter()
                    .map(|&v| Tick {
                        value: v,
                        label: f.whole((v * 100.0) as i64),
                    })
                    .collect(),
                max: top,
                series: vec![current, before],
            }
        } else {
            let income: Vec<f64> = report.series.iter().map(|pt| euros(pt.income)).collect();
            let expense: Vec<f64> = report
                .series
                .iter()
                .map(|pt| euros(pt.expense.abs()))
                .collect();
            let max = income.iter().chain(&expense).copied().fold(0.0, f64::max);
            let (top, steps) = ticks(max);
            Chart {
                title: f.tr("chart_year"),
                kind: "columns",
                legend: vec![
                    Legend {
                        name: f.tr("income"),
                        color: palette.chart1.clone(),
                        dashed: false,
                    },
                    Legend {
                        name: f.tr("expense"),
                        color: palette.chart2.clone(),
                        dashed: false,
                    },
                ],
                x_labels: (0..report.series.len())
                    .map(|i| ctx.point_labels.get(i).cloned().unwrap_or_default())
                    .collect(),
                ticks: steps
                    .iter()
                    .map(|&v| Tick {
                        value: v,
                        label: f.whole((v * 100.0) as i64),
                    })
                    .collect(),
                max: top,
                series: vec![income, expense],
            }
        }
    });

    let mut sections = vec![
        f.categories(
            &f.tr("expenses_title"),
            &report.expenses,
            true,
            compare,
            &palette,
        ),
        f.categories(
            &f.tr("income_title"),
            &report.income,
            false,
            compare,
            &palette,
        ),
    ];

    if !month {
        let rows = report
            .series
            .iter()
            .enumerate()
            .map(|(i, pt)| {
                vec![
                    ctx.point_labels
                        .get(i)
                        .cloned()
                        .unwrap_or_else(|| pt.key.clone()),
                    f.money(pt.income),
                    f.money(pt.expense.abs()),
                    f.signed(pt.income + pt.expense),
                ]
            })
            .collect();
        sections.push(Section::Table {
            title: f.tr("months_title"),
            head: vec![
                f.tr("col_month"),
                f.tr("income"),
                f.tr("expense"),
                f.tr("net"),
            ],
            widths: vec![1.0, 0.0, 0.0, 0.0],
            align: vec!["l", "r", "r", "r"],
            rows,
            total: Some(vec![
                f.tr("total"),
                f.money(t.income),
                f.money(t.expense.abs()),
                f.signed(t.net),
            ]),
            empty: f.tr("empty"),
        });
    }

    sections.push(Section::Table {
        title: f.tr("payees_title"),
        head: vec![f.tr("col_payee"), f.tr("col_count"), f.tr("col_amount")],
        widths: vec![1.0, 0.0, 0.0],
        align: vec!["l", "r", "r"],
        rows: report
            .payees
            .iter()
            .map(|p| vec![p.name.clone(), p.count.to_string(), f.money(p.amount.abs())])
            .collect(),
        total: None,
        empty: f.tr("empty"),
    });

    sections.push(Section::Table {
        title: f.tr("largest_title"),
        head: vec![
            f.tr("col_date"),
            f.tr("col_payee"),
            f.tr("col_category"),
            f.tr("col_amount"),
        ],
        widths: vec![0.0, 1.4, 1.0, 0.0],
        align: vec!["l", "l", "l", "r"],
        rows: report
            .largest
            .iter()
            .map(|tx| {
                let who = tx
                    .counterparty
                    .clone()
                    .or_else(|| tx.purpose.clone())
                    .unwrap_or_else(|| "–".into());
                vec![
                    f.date(&tx.booking_date),
                    short(&who, 48),
                    f.category(tx.category_id.as_deref()).0,
                    f.money(tx.amount.abs()),
                ]
            })
            .collect(),
        total: None,
        empty: f.tr("empty"),
    });

    let mut facts = Vec::new();
    if report.saved != 0 {
        facts.push(Tile {
            label: f.tr("saved"),
            value: f.signed(report.saved),
            note: f.tr("saved_note"),
            tone: "",
        });
    }
    if let Some(nw) = report.net_worth {
        let end = if report.period.complete {
            report.period.to.as_str()
        } else {
            today
        };
        facts.push(Tile {
            label: f.tr("net_worth"),
            value: f.money(nw),
            note: f.tr_with("net_worth_note", &[("date", &f.date(end))]),
            tone: "",
        });
        if let Some(change) = report.net_worth_change {
            facts.push(Tile {
                label: f.tr("net_worth_change"),
                value: f.signed(change),
                note: f.tr_with("net_worth_change_note", &[("period", &ctx.previous_label)]),
                tone: tone(change > 0, change < 0),
            });
        }
    }
    if !facts.is_empty() {
        sections.push(Section::Facts {
            title: f.tr("wealth_title"),
            items: facts,
        });
    }

    Doc {
        lang: if ctx.lang.is_empty() {
            "de".into()
        } else {
            ctx.lang.clone()
        },
        theme: palette,
        title: f.tr(if month { "title_month" } else { "title_year" }),
        period: ctx.period_label.clone(),
        generated: f.tr_with("generated", &[("date", &f.date(today))]),
        notes,
        tiles,
        chart,
        sections,
        footer: format!(
            "Finora · {} {}",
            f.tr(if month { "title_month" } else { "title_year" }),
            ctx.period_label
        ),
        page: f.tr("page"),
    }
}

/// Kürzt lange Texte mit „…“.
fn short(s: &str, max: usize) -> String {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= max {
        s
    } else {
        format!(
            "{}…",
            s.chars().take(max - 1).collect::<String>().trim_end()
        )
    }
}

/// Bericht als PDF.
pub fn report(report: &Report, ctx: &ExportContext, today: &str) -> Result<Vec<u8>> {
    render(&build(report, ctx, today))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ledger::accounts::{self, AccountInput, AccountKind};
    use crate::ledger::reports;
    use crate::ledger::transactions::{self, TxInput};
    use chrono::NaiveDate;

    pub(crate) fn sample(conn: &rusqlite::Connection) {
        let giro = accounts::save(
            conn,
            AccountInput {
                name: "Giro".into(),
                kind: Some(AccountKind::Giro),
                opening_balance: Some(100_000),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
        let rows = [
            ("2026-11-01", 250_000, "Arbeitgeber", Some("b-salary")),
            ("2026-11-03", -90_000, "Vermieter", Some("b-rent")),
            ("2026-11-10", -8_000, "Rewe", Some("b-groceries")),
            ("2026-12-01", 250_000, "Arbeitgeber", Some("b-salary")),
            ("2026-12-02", -90_000, "Vermieter", Some("b-rent")),
            ("2026-12-05", -6_000, "Rewe", Some("b-groceries")),
            ("2026-12-09", -4_500, "Bäckerei & Café <Müller>", None),
        ];
        for (date, amount, who, cat) in rows {
            transactions::save_manual(
                conn,
                TxInput {
                    account_id: giro.clone(),
                    booking_date: date.into(),
                    amount,
                    counterparty: Some(who.into()),
                    category_id: cat.map(Into::into),
                    ..Default::default()
                },
            )
            .unwrap();
        }
    }

    #[test]
    fn axis_ticks() {
        assert_eq!(ticks(0.0).0, 100.0);
        let (top, steps) = ticks(1_015.0);
        assert_eq!(top, 1_500.0);
        assert_eq!(steps.len(), 4);
        let (top, steps) = ticks(2_520.0);
        assert_eq!((top, steps[1]), (3_000.0, 1_000.0));
    }

    #[test]
    fn short_texts() {
        assert_eq!(short("  a   b ", 10), "a b");
        assert_eq!(short("abcdefghijk", 5), "abcd…");
    }

    #[test]
    fn renders_month_and_year_reports() {
        let (_d, conn) = crate::db::test_conn();
        sample(&conn);
        let today = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let ctx = crate::export::test_context("de");
        for (kind, key) in [(PeriodKind::Month, "2026-12"), (PeriodKind::Year, "2026")] {
            let r = reports::report(&conn, kind, key, today).unwrap();
            let doc = build(&r, &ctx, "2026-12-19");
            assert!(doc.chart.is_some());
            let pdf = render(&doc).unwrap();
            assert!(pdf.starts_with(b"%PDF-"), "PDF für {key}");
            assert!(pdf.len() > 5_000);
        }
        // Leerer Zeitraum: kein Diagramm, trotzdem ein gültiges PDF
        let r = reports::report(&conn, PeriodKind::Month, "2020-01", today).unwrap();
        let doc = build(&r, &ctx, "2026-12-19");
        assert!(doc.chart.is_none());
        assert!(render(&doc).unwrap().starts_with(b"%PDF-"));
    }
}
