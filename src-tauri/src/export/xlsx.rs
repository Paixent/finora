//! Excel-Export eines Berichts: Übersicht mit Kennzahlen und Kategorien,
//! Verlauf je Tag bzw. Monat und alle Umsätze des Zeitraums als Tabelle.
//!
//! Summen, Anteile und Veränderungen sind echte Formeln, damit die Datei
//! nach eigenen Änderungen weiter stimmt. Farben kommen aus dem Theme.

use rust_xlsxwriter::{
    Chart, ChartAxisCrossing, ChartFormat, ChartLegendPosition, ChartLine, ChartSolidFill,
    ChartType, Color, ConditionalFormatDataBar, DocProperties, ExcelDateTime, Format, FormatAlign,
    FormatBorder, Formula, Table, TableColumn, TableFunction, TableStyle, Workbook, Worksheet,
    XlsxError,
};

use super::{ExportContext, Fmt, NumberFormat, Palette};
use crate::error::{FinoraError, Result};
use crate::ledger::accounts::Account;
use crate::ledger::reports::{CategoryLine, PeriodKind, Report};
use crate::ledger::transactions::Transaction;

impl From<XlsxError> for FinoraError {
    fn from(e: XlsxError) -> Self {
        FinoraError::Other(format!("Excel: {e}"))
    }
}

fn color(hex: &str) -> Color {
    u32::from_str_radix(hex.trim_start_matches('#'), 16)
        .map(Color::RGB)
        .unwrap_or(Color::Black)
}

/// Zahlenformat für Geld, z. B. `#,##0.00 "€"`. Excel zeigt Tausender- und
/// Dezimalzeichen selbst nach der Spracheinstellung des Rechners.
fn money_code(n: &NumberFormat) -> String {
    let pre = n.prefix.trim();
    let suf = n.suffix.trim();
    let mut code = String::new();
    if !pre.is_empty() {
        code.push_str(&format!("\"{pre}\""));
        if n.prefix.ends_with(char::is_whitespace) {
            code.push(' ');
        }
    }
    code.push_str("#,##0.00");
    if !suf.is_empty() {
        if n.suffix.starts_with(char::is_whitespace) {
            code.push(' ');
        }
        code.push_str(&format!("\"{suf}\""));
    }
    code
}

/// `DD.MM.YYYY` → `dd.mm.yyyy`
fn date_code(pattern: &str) -> String {
    let p = if pattern.is_empty() {
        "DD.MM.YYYY"
    } else {
        pattern
    };
    p.replace("YYYY", "yyyy")
        .replace("MM", "mm")
        .replace("DD", "dd")
}

fn date(iso: &str) -> Option<ExcelDateTime> {
    let y = iso.get(0..4)?.parse().ok()?;
    let m = iso.get(5..7)?.parse().ok()?;
    let d = iso.get(8..10)?.parse().ok()?;
    ExcelDateTime::from_ymd(y, m, d).ok()
}

fn euros(cents: i64) -> f64 {
    cents as f64 / 100.0
}

/// Formel mit vorberechnetem Ergebnis: Excel rechnet beim Öffnen neu,
/// andere Programme (LibreOffice, Numbers, Vorschau) zeigen sonst 0.
fn fx(expr: String, result: f64) -> Formula {
    Formula::new(expr).set_result(format!("{result}"))
}

/// Wie [`fx`], aber mit leerem Ergebnis, wenn es keinen Wert gibt.
fn fx_opt(expr: String, result: Option<f64>) -> Formula {
    match result {
        Some(v) => fx(expr, v),
        None => Formula::new(expr).set_result(""),
    }
}

fn ratio(part: i64, whole: i64) -> Option<f64> {
    (whole > 0).then(|| part as f64 / whole as f64)
}

/// Spaltenbuchstabe, 0 → `A`.
fn letter(col: u16) -> char {
    (b'A' + col as u8) as char
}

struct Styles {
    title: Format,
    sub: Format,
    section: Format,
    head: Format,
    head_right: Format,
    text: Format,
    money: Format,
    change: Format,
    percent: Format,
    int: Format,
    date: Format,
    total: Format,
    total_money: Format,
    total_change: Format,
    total_percent: Format,
    total_int: Format,
}

impl Styles {
    fn new(p: &Palette, n: &NumberFormat, date_pattern: &str) -> Self {
        let money = money_code(n);
        let change = format!("+{money};-{money};{money}");
        let line = color(&p.line);
        let row = |f: Format| {
            f.set_border_bottom(FormatBorder::Thin)
                .set_border_bottom_color(line)
                .set_font_color(color(&p.ink))
        };
        let total = |f: Format| {
            f.set_bold()
                .set_border_top(FormatBorder::Medium)
                .set_border_top_color(color(&p.ink3))
                .set_font_color(color(&p.ink))
        };
        let head = Format::new()
            .set_bold()
            .set_font_color(color(&p.accent_ink))
            .set_background_color(color(&p.accent))
            .set_align(FormatAlign::VerticalCenter);
        Styles {
            title: Format::new()
                .set_bold()
                .set_font_size(18)
                .set_font_color(color(&p.accent)),
            sub: Format::new().set_font_color(color(&p.ink3)),
            section: Format::new()
                .set_bold()
                .set_font_size(13)
                .set_font_color(color(&p.ink)),
            head_right: head.clone().set_align(FormatAlign::Right),
            head,
            text: row(Format::new()),
            money: row(Format::new().set_num_format(&money)),
            change: row(Format::new().set_num_format(&change)),
            percent: row(Format::new().set_num_format("0.0%")),
            int: row(Format::new().set_num_format("0")),
            date: row(Format::new()
                .set_num_format(date_code(date_pattern))
                .set_align(FormatAlign::Left)),
            total: total(Format::new()),
            total_money: total(Format::new().set_num_format(&money)),
            total_change: total(Format::new().set_num_format(&change)),
            total_percent: total(Format::new().set_num_format("0.0%")),
            total_int: total(Format::new().set_num_format("0")),
        }
    }
}

const WIDTHS: [f64; 7] = [38.0, 16.0, 16.0, 16.0, 15.0, 13.0, 12.0];

struct Sheet<'a> {
    ws: &'a mut Worksheet,
    st: &'a Styles,
    f: Fmt<'a>,
    palette: &'a Palette,
    row: u32,
}

impl Sheet<'_> {
    fn header(&mut self, cells: &[String]) -> Result<()> {
        for (c, text) in cells.iter().enumerate() {
            let fmt = if c == 0 {
                &self.st.head
            } else {
                &self.st.head_right
            };
            self.ws
                .write_string_with_format(self.row, c as u16, text, fmt)?;
        }
        self.ws.set_row_height(self.row, 20)?;
        self.row += 1;
        Ok(())
    }

    fn section(&mut self, title: &str) -> Result<()> {
        self.row += 1;
        self.ws
            .write_string_with_format(self.row, 0, title, &self.st.section)?;
        self.ws.set_row_height(self.row, 22)?;
        self.row += 1;
        Ok(())
    }

    /// Kennzahlen: Zeitraum, Zeitraum davor, Veränderung (als Formeln).
    fn metrics(&mut self, r: &Report) -> Result<()> {
        let head = [
            self.f.tr("metric"),
            self.f.ctx.period_label.clone(),
            self.f.ctx.previous_label.clone(),
            self.f.tr("col_change"),
        ];
        self.header(&head)?;
        let f = &self.f;
        let st = self.st;
        let start = self.row;
        let (inc, exp, net, rate, count) = (start, start + 1, start + 2, start + 3, start + 4);
        let ex = |row: u32, col: char| format!("{col}{}", row + 1);
        let (t, p) = (&r.totals, &r.previous_totals);
        let pairs = [(t.income, p.income), (t.expense.abs(), p.expense.abs())];
        for (i, (now, before)) in pairs.iter().enumerate() {
            let row = start + i as u32;
            let label = if i == 0 {
                f.tr("income")
            } else {
                f.tr("expense")
            };
            self.ws.write_string_with_format(row, 0, &label, &st.text)?;
            self.ws
                .write_number_with_format(row, 1, euros(*now), &st.money)?;
            self.ws
                .write_number_with_format(row, 2, euros(*before), &st.money)?;
            let expr = format!("={}-{}", ex(row, 'B'), ex(row, 'C'));
            self.ws
                .write_formula_with_format(row, 3, fx(expr, euros(now - before)), &st.change)?;
        }
        self.ws
            .write_string_with_format(net, 0, f.tr("net"), &st.text)?;
        for (c, col, totals) in [(1, 'B', t), (2, 'C', p)] {
            let expr = format!("={}-{}", ex(inc, col), ex(exp, col));
            self.ws
                .write_formula_with_format(net, c, fx(expr, euros(totals.net)), &st.change)?;
            let expr = format!(
                "=IF({i}>0,{n}/{i},\"\")",
                i = ex(inc, col),
                n = ex(net, col)
            );
            self.ws.write_formula_with_format(
                rate,
                c,
                fx_opt(expr, ratio(totals.net, totals.income)),
                &st.percent,
            )?;
        }
        let expr = format!("={}-{}", ex(net, 'B'), ex(net, 'C'));
        self.ws
            .write_formula_with_format(net, 3, fx(expr, euros(t.net - p.net)), &st.change)?;
        self.ws
            .write_string_with_format(rate, 0, f.tr("rate"), &st.text)?;
        let expr = format!(
            "=IF(AND(ISNUMBER({b}),ISNUMBER({c})),{b}-{c},\"\")",
            b = ex(rate, 'B'),
            c = ex(rate, 'C')
        );
        let diff = ratio(t.net, t.income)
            .zip(ratio(p.net, p.income))
            .map(|(a, b)| a - b);
        self.ws
            .write_formula_with_format(rate, 3, fx_opt(expr, diff), &st.percent)?;
        self.ws
            .write_string_with_format(count, 0, f.tr("col_count"), &st.text)?;
        self.ws
            .write_number_with_format(count, 1, t.count as f64, &st.int)?;
        self.ws
            .write_number_with_format(count, 2, p.count as f64, &st.int)?;
        let expr = format!("={}-{}", ex(count, 'B'), ex(count, 'C'));
        self.ws.write_formula_with_format(
            count,
            3,
            fx(expr, (t.count - p.count) as f64),
            &st.int,
        )?;
        self.row = count + 1;
        Ok(())
    }

    /// Kategorie-Tabelle mit Datenbalken; gibt die Zeilen der Werte zurück.
    fn categories(&mut self, title: &str, lines: &[CategoryLine]) -> Result<Option<(u32, u32)>> {
        self.section(title)?;
        if lines.is_empty() {
            self.ws
                .write_string_with_format(self.row, 0, self.f.tr("empty"), &self.st.sub)?;
            self.row += 1;
            return Ok(None);
        }
        let with_budget = lines.iter().any(|l| l.budget.is_some());
        let mut head = vec![
            self.f.tr("col_category"),
            self.f.tr("col_amount"),
            self.f.tr("col_share"),
            self.f.ctx.previous_label.clone(),
            self.f.tr("col_change"),
        ];
        if with_budget {
            head.push(self.f.tr("col_budget"));
        }
        head.push(self.f.tr("col_count"));
        self.header(&head)?;
        let st = self.st;
        let first = self.row;
        let last = first + lines.len() as u32 - 1;
        let total = last + 1;
        let count_col: u16 = if with_budget { 6 } else { 5 };
        let sum_now: i64 = lines.iter().map(|l| l.amount.abs()).sum();
        let sum_before: i64 = lines.iter().map(|l| l.previous.abs()).sum();
        let sum_budget: i64 = lines.iter().filter_map(|l| l.budget).sum();
        let sum_count: i64 = lines.iter().map(|l| l.count).sum();
        for (i, l) in lines.iter().enumerate() {
            let row = first + i as u32;
            let (name, _) = self.f.category(l.category_id.as_deref());
            self.ws.write_string_with_format(row, 0, &name, &st.text)?;
            self.ws
                .write_number_with_format(row, 1, euros(l.amount.abs()), &st.money)?;
            let expr = format!("=IF($B${t}=0,0,B{r}/$B${t})", t = total + 1, r = row + 1);
            let share = ratio(l.amount.abs(), sum_now).unwrap_or(0.0);
            self.ws
                .write_formula_with_format(row, 2, fx(expr, share), &st.percent)?;
            self.ws
                .write_number_with_format(row, 3, euros(l.previous.abs()), &st.money)?;
            let expr = format!("=B{r}-D{r}", r = row + 1);
            let diff = euros(l.amount.abs() - l.previous.abs());
            self.ws
                .write_formula_with_format(row, 4, fx(expr, diff), &st.change)?;
            if with_budget {
                match l.budget {
                    Some(b) => self
                        .ws
                        .write_number_with_format(row, 5, euros(b), &st.money)?,
                    None => self.ws.write_blank(row, 5, &st.money)?,
                };
            }
            self.ws
                .write_number_with_format(row, count_col, l.count as f64, &st.int)?;
        }
        let sum = |col: char, v: f64| fx(format!("=SUM({col}{}:{col}{})", first + 1, last + 1), v);
        let t = total + 1;
        self.ws
            .write_string_with_format(total, 0, self.f.tr("total"), &st.total)?;
        self.ws
            .write_formula_with_format(total, 1, sum('B', euros(sum_now)), &st.total_money)?;
        let full = if sum_now == 0 { 0.0 } else { 1.0 };
        self.ws.write_formula_with_format(
            total,
            2,
            fx(format!("=IF(B{t}=0,0,1)"), full),
            &st.total_percent,
        )?;
        self.ws.write_formula_with_format(
            total,
            3,
            sum('D', euros(sum_before)),
            &st.total_money,
        )?;
        let diff = euros(sum_now - sum_before);
        self.ws.write_formula_with_format(
            total,
            4,
            fx(format!("=B{t}-D{t}"), diff),
            &st.total_change,
        )?;
        if with_budget {
            self.ws.write_formula_with_format(
                total,
                5,
                sum('F', euros(sum_budget)),
                &st.total_money,
            )?;
        }
        let counts = sum(letter(count_col), sum_count as f64);
        self.ws
            .write_formula_with_format(total, count_col, counts, &st.total_int)?;
        self.ws.add_conditional_format(
            first,
            1,
            last,
            1,
            &ConditionalFormatDataBar::new()
                .set_fill_color(color(&self.palette.chart1))
                .set_solid_fill(true)
                .set_border_off(true),
        )?;
        self.row = total + 1;
        Ok(Some((first, last)))
    }

    fn simple(&mut self, title: &str, head: &[String], rows: Vec<Vec<Cell>>) -> Result<()> {
        self.section(title)?;
        if rows.is_empty() {
            self.ws
                .write_string_with_format(self.row, 0, self.f.tr("empty"), &self.st.sub)?;
            self.row += 1;
            return Ok(());
        }
        // Text links, Zahlen und Datum rechts, wie in der ersten Zeile
        for (c, text) in head.iter().enumerate() {
            let right = matches!(rows[0].get(c), Some(Cell::Money(_) | Cell::Int(_)));
            let fmt = if right {
                &self.st.head_right
            } else {
                &self.st.head
            };
            self.ws
                .write_string_with_format(self.row, c as u16, text, fmt)?;
        }
        self.ws.set_row_height(self.row, 20)?;
        self.row += 1;
        for cells in rows {
            for (c, cell) in cells.into_iter().enumerate() {
                let c = c as u16;
                match cell {
                    Cell::Text(s) => {
                        self.ws
                            .write_string_with_format(self.row, c, &s, &self.st.text)?
                    }
                    Cell::Money(v) => {
                        self.ws
                            .write_number_with_format(self.row, c, euros(v), &self.st.money)?
                    }
                    Cell::Int(v) => {
                        self.ws
                            .write_number_with_format(self.row, c, v as f64, &self.st.int)?
                    }
                    Cell::Date(s) => match date(&s) {
                        Some(d) => {
                            self.ws
                                .write_datetime_with_format(self.row, c, d, &self.st.date)?
                        }
                        None => self
                            .ws
                            .write_string_with_format(self.row, c, &s, &self.st.text)?,
                    },
                };
            }
            self.row += 1;
        }
        Ok(())
    }
}

enum Cell {
    Text(String),
    Money(i64),
    Int(i64),
    Date(String),
}

fn series_color(hex: &str) -> ChartFormat {
    let mut f = ChartFormat::new();
    f.set_solid_fill(ChartSolidFill::new().set_color(color(hex)));
    f
}

fn line_color(hex: &str) -> ChartFormat {
    let mut f = ChartFormat::new();
    f.set_line(ChartLine::new().set_color(color(hex)).set_width(2.25));
    f
}

/// Dezente Gitterlinien an der Werteachse, kein Diagrammtitel (steht im Blatt).
/// Bei Balkendiagrammen ist die x-Achse die Werteachse.
fn value_axis(chart: &mut Chart, bars: bool, p: &Palette, num_format: &str) {
    let axis = if bars { chart.x_axis() } else { chart.y_axis() };
    axis.set_major_gridlines(true)
        .set_major_gridlines_line(ChartLine::new().set_color(color(&p.line)))
        .set_num_format(num_format);
    chart.title().set_hidden();
}

/// Bericht als Excel-Datei.
pub fn report(
    report: &Report,
    transactions: &[Transaction],
    accounts: &[Account],
    ctx: &ExportContext,
    today: &str,
) -> Result<Vec<u8>> {
    let f = Fmt { ctx };
    let palette = ctx.theme.palette();
    let st = Styles::new(&palette, &ctx.number, &ctx.date_pattern);
    let month = report.period.kind == PeriodKind::Month;
    let title = format!(
        "{} {}",
        f.tr(if month { "title_month" } else { "title_year" }),
        ctx.period_label
    );

    let mut wb = Workbook::new();
    wb.set_properties(
        &DocProperties::new()
            .set_title(&title)
            .set_author("Finora")
            .set_comment(f.tr_with("generated", &[("date", &f.date(today))])),
    );

    // ---------- Übersicht ----------
    let overview_name = sheet_name(&f.tr("sheet_overview"), "Overview");
    {
        let ws = wb.add_worksheet();
        ws.set_name(&overview_name)?;
        ws.set_screen_gridlines(false);
        ws.set_tab_color(color(&palette.accent));
        ws.set_landscape();
        ws.set_print_fit_to_pages(1, 0);
        for (c, w) in WIDTHS.iter().enumerate() {
            ws.set_column_width(c as u16, *w)?;
        }
        ws.write_string_with_format(0, 0, &title, &st.title)?;
        ws.set_row_height(0, 28)?;
        ws.write_string_with_format(
            1,
            0,
            f.tr_with("generated", &[("date", &f.date(today))]),
            &st.sub,
        )?;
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
        if !notes.is_empty() {
            ws.write_string_with_format(2, 0, notes.join(" · "), &st.sub)?;
        }
        let mut sheet = Sheet {
            ws,
            st: &st,
            f: Fmt { ctx },
            palette: &palette,
            row: 4,
        };
        sheet.metrics(report)?;
        let expense_rows = sheet.categories(&f.tr("expenses_title"), &report.expenses)?;
        sheet.categories(&f.tr("income_title"), &report.income)?;
        sheet.simple(
            &f.tr("payees_title"),
            &[f.tr("col_payee"), f.tr("col_amount"), f.tr("col_count")],
            report
                .payees
                .iter()
                .map(|p| {
                    vec![
                        Cell::Text(p.name.clone()),
                        Cell::Money(p.amount.abs()),
                        Cell::Int(p.count),
                    ]
                })
                .collect(),
        )?;
        sheet.simple(
            &f.tr("largest_title"),
            &[
                f.tr("col_payee"),
                f.tr("col_amount"),
                f.tr("col_date"),
                f.tr("col_category"),
            ],
            report
                .largest
                .iter()
                .map(|tx| {
                    vec![
                        Cell::Text(
                            tx.counterparty
                                .clone()
                                .or_else(|| tx.purpose.clone())
                                .unwrap_or_default(),
                        ),
                        Cell::Money(tx.amount.abs()),
                        Cell::Date(tx.booking_date.clone()),
                        Cell::Text(f.category(tx.category_id.as_deref()).0),
                    ]
                })
                .collect(),
        )?;
        let mut facts = Vec::new();
        if report.saved != 0 {
            facts.push(vec![Cell::Text(f.tr("saved")), Cell::Money(report.saved)]);
        }
        if let Some(nw) = report.net_worth {
            facts.push(vec![Cell::Text(f.tr("net_worth")), Cell::Money(nw)]);
            if let Some(change) = report.net_worth_change {
                facts.push(vec![
                    Cell::Text(f.tr("net_worth_change")),
                    Cell::Money(change),
                ]);
            }
        }
        if !facts.is_empty() {
            sheet.simple(
                &f.tr("wealth_title"),
                &[f.tr("metric"), f.tr("col_amount")],
                facts,
            )?;
        }
        sheet.ws.set_freeze_panes(1, 0)?;

        if let Some((first, last)) = expense_rows {
            let mut chart = Chart::new(ChartType::Bar);
            chart
                .add_series()
                .set_name(f.tr("expense").as_str())
                .set_categories((overview_name.as_str(), first, 0, last, 0))
                .set_values((overview_name.as_str(), first, 1, last, 1))
                .set_format(&mut series_color(&palette.chart1))
                .set_gap(60);
            value_axis(
                &mut chart,
                true,
                &palette,
                &money_code(&ctx.number).replace(".00", ""),
            );
            // Größte Kategorie oben, Werteachse trotzdem unten
            chart
                .y_axis()
                .set_reverse()
                .set_crossing(ChartAxisCrossing::Max);
            chart.legend().set_hidden();
            chart
                .set_width(520)
                .set_height(40 + 26 * (last - first + 1).max(4));
            sheet.ws.insert_chart(4, 8, &chart)?;
        }
    }

    // ---------- Verlauf ----------
    {
        let name = sheet_name(
            &f.tr(if month { "sheet_days" } else { "sheet_months" }),
            "History",
        );
        let ws = wb.add_worksheet();
        ws.set_name(&name)?;
        ws.set_screen_gridlines(false);
        ws.set_column_width(0, 16)?;
        for c in 1..=3 {
            ws.set_column_width(c, 17)?;
        }
        ws.set_column_width(4, 23)?;
        let mut head = vec![
            f.tr(if month { "col_day" } else { "col_month" }),
            f.tr("income"),
            f.tr("expense"),
            f.tr("net"),
        ];
        head.push(f.tr(if month {
            "col_cumulative_expense"
        } else {
            "col_cumulative"
        }));
        let mut sheet = Sheet {
            ws,
            st: &st,
            f: Fmt { ctx },
            palette: &palette,
            row: 0,
        };
        sheet.header(&head)?;
        let first = sheet.row;
        let n = report.series.len() as u32;
        let mut cumulative = 0i64;
        for (i, pt) in report.series.iter().enumerate() {
            let row = first + i as u32;
            let r = row + 1;
            if month {
                match date(&pt.key) {
                    Some(d) => sheet.ws.write_datetime_with_format(row, 0, d, &st.date)?,
                    None => sheet
                        .ws
                        .write_string_with_format(row, 0, &pt.key, &st.text)?,
                };
            } else {
                let label = ctx
                    .point_labels
                    .get(i)
                    .cloned()
                    .unwrap_or_else(|| pt.key.clone());
                sheet
                    .ws
                    .write_string_with_format(row, 0, &label, &st.text)?;
            }
            sheet
                .ws
                .write_number_with_format(row, 1, euros(pt.income), &st.money)?;
            sheet
                .ws
                .write_number_with_format(row, 2, euros(pt.expense.abs()), &st.money)?;
            let net = pt.income + pt.expense;
            sheet.ws.write_formula_with_format(
                row,
                3,
                fx(format!("=B{r}-C{r}"), euros(net)),
                &st.change,
            )?;
            let running = if month { 'C' } else { 'D' };
            cumulative += if month { pt.expense.abs() } else { net };
            let formula = if i == 0 {
                format!("={running}{r}")
            } else {
                format!("=E{}+{running}{r}", r - 1)
            };
            let fmt = if month { &st.money } else { &st.change };
            sheet
                .ws
                .write_formula_with_format(row, 4, fx(formula, euros(cumulative)), fmt)?;
        }
        let total = first + n;
        let sum =
            |col: char, v: i64| fx(format!("=SUM({col}{}:{col}{})", first + 1, total), euros(v));
        let (income, expense): (i64, i64) = report
            .series
            .iter()
            .fold((0, 0), |(a, b), pt| (a + pt.income, b + pt.expense.abs()));
        sheet
            .ws
            .write_string_with_format(total, 0, f.tr("total"), &st.total)?;
        sheet
            .ws
            .write_formula_with_format(total, 1, sum('B', income), &st.total_money)?;
        sheet
            .ws
            .write_formula_with_format(total, 2, sum('C', expense), &st.total_money)?;
        sheet.ws.write_formula_with_format(
            total,
            3,
            sum('D', income - expense),
            &st.total_change,
        )?;
        sheet.ws.write_blank(total, 4, &st.total)?;
        sheet.ws.set_freeze_panes(1, 0)?;

        // Im laufenden Monat endet die Linie heute statt flach weiterzulaufen
        let last = if month && !report.period.complete {
            let days = report
                .series
                .iter()
                .filter(|pt| pt.key.as_str() <= today)
                .count() as u32;
            first + days.max(1) - 1
        } else {
            total - 1
        };
        let mut chart = if month {
            let mut c = Chart::new(ChartType::Line);
            c.add_series()
                .set_name(f.tr("col_cumulative_expense").as_str())
                .set_categories((name.as_str(), first, 0, last, 0))
                .set_values((name.as_str(), first, 4, last, 4))
                .set_format(&mut line_color(&palette.chart1));
            c.x_axis().set_num_format(
                date_code(&ctx.date_pattern)
                    .replace(".yyyy", "")
                    .replace("/yyyy", ""),
            );
            c
        } else {
            let mut c = Chart::new(ChartType::Column);
            c.add_series()
                .set_name(f.tr("income").as_str())
                .set_categories((name.as_str(), first, 0, last, 0))
                .set_values((name.as_str(), first, 1, last, 1))
                .set_format(&mut series_color(&palette.chart1))
                .set_overlap(-10)
                .set_gap(80);
            c.add_series()
                .set_name(f.tr("expense").as_str())
                .set_categories((name.as_str(), first, 0, last, 0))
                .set_values((name.as_str(), first, 2, last, 2))
                .set_format(&mut series_color(&palette.chart2));
            c
        };
        value_axis(
            &mut chart,
            false,
            &palette,
            &money_code(&ctx.number).replace(".00", ""),
        );
        chart.legend().set_position(ChartLegendPosition::Top);
        chart.set_width(720).set_height(340);
        sheet.ws.insert_chart(1, 6, &chart)?;
    }

    // ---------- Umsätze ----------
    {
        let name = sheet_name(&f.tr("sheet_transactions"), "Transactions");
        let ws = wb.add_worksheet();
        ws.set_name(&name)?;
        let widths = [12.0, 20.0, 30.0, 48.0, 22.0, 14.0, 28.0];
        for (c, w) in widths.iter().enumerate() {
            ws.set_column_width(c as u16, *w)?;
        }
        let account = |id: &str| {
            accounts
                .iter()
                .find(|a| a.id == id)
                .map(|a| a.name.clone())
                .unwrap_or_default()
        };
        let plain = Format::new();
        for (i, tx) in transactions.iter().enumerate() {
            let row = i as u32 + 1;
            match date(&tx.booking_date) {
                Some(d) => ws.write_datetime_with_format(row, 0, d, &st.date)?,
                None => ws.write_string(row, 0, &tx.booking_date)?,
            };
            ws.write_string_with_format(row, 1, account(&tx.account_id), &plain)?;
            ws.write_string_with_format(
                row,
                2,
                tx.counterparty.clone().unwrap_or_default(),
                &plain,
            )?;
            ws.write_string_with_format(row, 3, tx.purpose.clone().unwrap_or_default(), &plain)?;
            ws.write_string_with_format(row, 4, f.category(tx.category_id.as_deref()).0, &plain)?;
            ws.write_number_with_format(row, 5, euros(tx.amount), &st.money)?;
            ws.write_string_with_format(row, 6, tx.note.clone().unwrap_or_default(), &plain)?;
        }
        let head = Format::new()
            .set_bold()
            .set_font_color(color(&palette.accent_ink))
            .set_background_color(color(&palette.accent));
        let col = |key: &str| {
            TableColumn::new()
                .set_header(f.tr(key))
                .set_header_format(&head)
        };
        let columns = [
            col("col_date").set_total_label(f.tr("total")),
            col("col_account"),
            col("col_counterparty"),
            col("col_purpose"),
            col("col_category"),
            col("col_amount")
                .set_total_function(TableFunction::Sum)
                .set_format(st.money.clone()),
            col("col_note"),
        ];
        let rows = transactions.len().max(1) as u32;
        let table = Table::new()
            .set_columns(&columns)
            .set_style(TableStyle::Light1)
            .set_total_row(true);
        ws.add_table(0, 0, rows + 1, 6, &table)?;
        // Summe mit vorberechnetem Ergebnis (siehe `fx`)
        let sum: i64 = transactions.iter().map(|t| t.amount).sum();
        ws.write_formula_with_format(
            rows + 1,
            5,
            fx(format!("=SUBTOTAL(109,F2:F{})", rows + 1), euros(sum)),
            &st.total_money,
        )?;
        ws.set_freeze_panes(1, 0)?;
    }

    Ok(wb.save_to_buffer()?)
}

/// Excel erlaubt höchstens 31 Zeichen und keine `[]:*?/\` im Blattnamen.
fn sheet_name(name: &str, fallback: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| !"[]:*?/\\".contains(*c))
        .take(31)
        .collect();
    let clean = clean.trim().trim_matches('\'').to_string();
    if clean.is_empty() {
        fallback.to_string()
    } else {
        clean
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::{accounts, reports};
    use chrono::NaiveDate;

    #[test]
    fn formats() {
        let de = crate::export::test_context("de");
        assert_eq!(money_code(&de.number), "#,##0.00 \"€\"");
        let en = crate::export::test_context("en");
        assert_eq!(money_code(&en.number), "\"€\"#,##0.00");
        assert_eq!(date_code("MM/DD/YYYY"), "mm/dd/yyyy");
        assert_eq!(letter(6), 'G');
        assert_eq!(sheet_name("Umsätze: 2026/12", "x"), "Umsätze 202612");
        assert_eq!(sheet_name("[]", "Overview"), "Overview");
    }

    #[test]
    fn writes_workbooks() {
        let (_d, conn) = crate::db::test_conn();
        crate::export::pdf::tests::sample(&conn);
        let today = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let ctx = crate::export::test_context("de");
        let accs = accounts::list(&conn).unwrap();
        for (kind, key) in [
            (PeriodKind::Month, "2026-12"),
            (PeriodKind::Year, "2026"),
            (PeriodKind::Month, "2020-01"),
        ] {
            let r = reports::report(&conn, kind, key, today).unwrap();
            let txs = reports::all_transactions(&conn, &r).unwrap();
            let bytes = report(&r, &txs, &accs, &ctx, "2026-12-19").unwrap();
            assert!(bytes.starts_with(b"PK"), "xlsx für {key}");
        }
    }
}
