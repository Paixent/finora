//! Exporte als PDF und Excel.
//!
//! Die Zahlen kommen aus dem Rust-Kern ([`crate::ledger::reports`]), Texte,
//! Zahlen- und Datumsformat sowie die Farben des aktiven Themes aus der
//! Oberfläche ([`ExportContext`]). So sehen Exporte aus wie die App und sind in
//! der eingestellten Sprache. PDF-Dateien setzt [Typst](https://typst.app) mit
//! eingebetteter Vorlage und Schrift, Excel-Dateien schreibt `rust_xlsxwriter`.

pub mod pdf;
pub mod xlsx;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::{FinoraError, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Pdf,
    Xlsx,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Format::Pdf => "pdf",
            Format::Xlsx => "xlsx",
        }
    }
}

/// Zahlenformat der eingestellten Sprache, z. B. `1.234,56 €` oder `€1,234.56`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct NumberFormat {
    pub decimal: String,
    pub group: String,
    /// Text vor der Zahl, z. B. `€`
    pub prefix: String,
    /// Text nach der Zahl, z. B. ` €`
    pub suffix: String,
    /// Nach Prozentwerten, z. B. ` %`
    pub percent: String,
}

impl Default for NumberFormat {
    fn default() -> Self {
        Self {
            decimal: ",".into(),
            group: ".".into(),
            prefix: String::new(),
            suffix: "\u{a0}€".into(),
            percent: "\u{a0}%".into(),
        }
    }
}

/// Farben des aktiven Themes (helle Variante, Exporte sind zum Drucken).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportTheme {
    pub accent: Option<String>,
    pub accent_ink: Option<String>,
    pub ink: Option<String>,
    pub ink2: Option<String>,
    pub ink3: Option<String>,
    pub line: Option<String>,
    pub surface2: Option<String>,
    pub chart1: Option<String>,
    pub chart2: Option<String>,
    pub ok: Option<String>,
    pub danger: Option<String>,
}

/// Geprüfte Farben als `#rrggbb`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Palette {
    pub accent: String,
    pub accent_ink: String,
    pub ink: String,
    pub ink2: String,
    pub ink3: String,
    pub line: String,
    pub surface2: String,
    pub chart1: String,
    pub chart2: String,
    pub ok: String,
    pub danger: String,
}

/// `#abc` oder `#aabbcc` → `#aabbcc`, alles andere → `None`.
pub fn hex(s: Option<&str>) -> Option<String> {
    let s = s?.trim().strip_prefix('#')?;
    if !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    match s.len() {
        6 => Some(format!("#{}", s.to_ascii_lowercase())),
        3 => Some(format!(
            "#{}",
            s.chars()
                .flat_map(|c| [c, c])
                .collect::<String>()
                .to_ascii_lowercase()
        )),
        _ => None,
    }
}

impl ExportTheme {
    pub fn palette(&self) -> Palette {
        let pick = |v: &Option<String>, fallback: &str| {
            hex(v.as_deref()).unwrap_or_else(|| fallback.to_string())
        };
        Palette {
            accent: pick(&self.accent, "#d0021b"),
            accent_ink: pick(&self.accent_ink, "#ffffff"),
            ink: pick(&self.ink, "#16181d"),
            ink2: pick(&self.ink2, "#545a65"),
            ink3: pick(&self.ink3, "#80868f"),
            line: pick(&self.line, "#e1e3e8"),
            surface2: pick(&self.surface2, "#f8f9fa"),
            chart1: pick(&self.chart1, "#257de0"),
            chart2: pick(&self.chart2, "#e0701c"),
            ok: pick(&self.ok, "#18794a"),
            danger: pick(&self.danger, "#c0111f"),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CategoryInfo {
    pub name: String,
    pub color: Option<String>,
}

/// Alles, was die Oberfläche zu einem Export beisteuert.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportContext {
    /// Sprachcode, z. B. `de`
    pub lang: String,
    /// Texte der Sprachdatei unter `export.*`, ohne den Präfix
    pub labels: HashMap<String, String>,
    pub number: NumberFormat,
    /// z. B. `DD.MM.YYYY` oder `MM/DD/YYYY`
    pub date_pattern: String,
    /// z. B. „Dezember 2026“
    pub period_label: String,
    /// z. B. „November 2026“
    pub previous_label: String,
    /// Kurze Achsenbeschriftung je Tag oder Monat, z. B. „5“ oder „Jan.“
    pub point_labels: Vec<String>,
    /// Name und Farbe je Kategorie-ID
    pub categories: HashMap<String, CategoryInfo>,
    pub theme: ExportTheme,
}

/// Formatiert Geld, Prozent, Datum und Texte nach den Vorgaben der Oberfläche.
pub struct Fmt<'a> {
    pub ctx: &'a ExportContext,
}

impl Fmt<'_> {
    /// Text zum Schlüssel; fehlt er, der Schlüssel selbst.
    pub fn tr(&self, key: &str) -> String {
        self.ctx
            .labels
            .get(key)
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    /// Text mit Platzhaltern wie `{date}`.
    pub fn tr_with(&self, key: &str, values: &[(&str, &str)]) -> String {
        let mut s = self.tr(key);
        for (name, value) in values {
            s = s.replace(&format!("{{{name}}}"), value);
        }
        s
    }

    fn digits(&self, units: u64) -> String {
        let raw = units.to_string();
        let mut out = String::new();
        for (i, c) in raw.chars().enumerate() {
            if i > 0 && (raw.len() - i).is_multiple_of(3) {
                out.push_str(&self.ctx.number.group);
            }
            out.push(c);
        }
        out
    }

    fn wrap(&self, negative: bool, plus: bool, number: String) -> String {
        let sign = if negative {
            "-"
        } else if plus {
            "+"
        } else {
            ""
        };
        let n = &self.ctx.number;
        format!("{sign}{}{number}{}", n.prefix, n.suffix)
    }

    /// Cent → „1.234,56 €“
    pub fn money(&self, cents: i64) -> String {
        let abs = cents.unsigned_abs();
        let number = format!(
            "{}{}{:02}",
            self.digits(abs / 100),
            self.ctx.number.decimal,
            abs % 100
        );
        self.wrap(cents < 0, false, number)
    }

    /// Cent → „+1.234,56 €“ (immer mit Vorzeichen, außer bei 0)
    pub fn signed(&self, cents: i64) -> String {
        let s = self.money(cents);
        if cents > 0 { format!("+{s}") } else { s }
    }

    /// Cent → „1.235 €“ (gerundet auf ganze Euro)
    pub fn whole(&self, cents: i64) -> String {
        let euros = (cents.unsigned_abs() + 50) / 100;
        self.wrap(cents < 0 && euros > 0, false, self.digits(euros))
    }

    /// 59.7 → „59,7 %“
    pub fn percent(&self, value: f64) -> String {
        let s = format!("{value:.1}");
        let s = s
            .trim_end_matches(".0")
            .replace('.', &self.ctx.number.decimal);
        format!("{s}{}", self.ctx.number.percent)
    }

    /// `2026-12-19` → „19.12.2026“ nach dem Muster der Sprache
    pub fn date(&self, iso: &str) -> String {
        let pattern = if self.ctx.date_pattern.is_empty() {
            "DD.MM.YYYY"
        } else {
            &self.ctx.date_pattern
        };
        match (iso.get(0..4), iso.get(5..7), iso.get(8..10)) {
            (Some(y), Some(m), Some(d)) => {
                pattern.replace("YYYY", y).replace("MM", m).replace("DD", d)
            }
            _ => iso.to_string(),
        }
    }

    pub fn category(&self, id: Option<&str>) -> (String, Option<String>) {
        match id.and_then(|i| self.ctx.categories.get(i)) {
            Some(c) if !c.name.is_empty() => (c.name.clone(), hex(c.color.as_deref())),
            _ if id.is_none() => (self.tr("uncategorized"), None),
            _ => (self.tr("unknown_category"), None),
        }
    }
}

/// Prüft den Zielpfad: nur `.pdf` bzw. `.xlsx`, absoluter Pfad.
pub fn check_path(path: &str, format: Format) -> Result<std::path::PathBuf> {
    let p = std::path::PathBuf::from(path);
    let ok_ext = p
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case(format.extension()));
    if !p.is_absolute() || !ok_ext {
        return Err(FinoraError::Invalid("path"));
    }
    Ok(p)
}

#[cfg(test)]
pub(crate) fn test_context(lang: &str) -> ExportContext {
    let mut ctx = ExportContext {
        lang: lang.into(),
        period_label: "Dezember 2026".into(),
        previous_label: "November 2026".into(),
        date_pattern: "DD.MM.YYYY".into(),
        ..Default::default()
    };
    if lang == "en" {
        ctx.number = NumberFormat {
            decimal: ".".into(),
            group: ",".into(),
            prefix: "€".into(),
            suffix: String::new(),
            percent: "%".into(),
        };
        ctx.date_pattern = "MM/DD/YYYY".into();
    }
    ctx.categories.insert(
        "b-housing".into(),
        CategoryInfo {
            name: "Wohnen".into(),
            color: Some("#7048e8".into()),
        },
    );
    ctx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_and_numbers() {
        let de = test_context("de");
        let f = Fmt { ctx: &de };
        assert_eq!(f.money(123_456), "1.234,56\u{a0}€");
        assert_eq!(f.money(-5), "-0,05\u{a0}€");
        assert_eq!(f.money(100_000_000), "1.000.000,00\u{a0}€");
        assert_eq!(f.signed(2_500), "+25,00\u{a0}€");
        assert_eq!(f.signed(0), "0,00\u{a0}€");
        assert_eq!(f.whole(-123_456), "-1.235\u{a0}€");
        assert_eq!(f.whole(-20), "0\u{a0}€");
        assert_eq!(f.percent(59.7), "59,7\u{a0}%");
        assert_eq!(f.percent(12.0), "12\u{a0}%");
        assert_eq!(f.date("2026-12-09"), "09.12.2026");
        let en = test_context("en");
        let f = Fmt { ctx: &en };
        assert_eq!(f.money(-123_456), "-€1,234.56");
        assert_eq!(f.percent(-3.5), "-3.5%");
        assert_eq!(f.date("2026-12-09"), "12/09/2026");
    }

    #[test]
    fn labels_categories_and_colors() {
        let mut ctx = test_context("de");
        ctx.labels
            .insert("generated".into(), "Erstellt am {date}".into());
        ctx.labels
            .insert("uncategorized".into(), "Ohne Kategorie".into());
        let f = Fmt { ctx: &ctx };
        assert_eq!(
            f.tr_with("generated", &[("date", "19.12.2026")]),
            "Erstellt am 19.12.2026"
        );
        assert_eq!(f.tr("missing"), "missing");
        assert_eq!(f.category(None).0, "Ohne Kategorie");
        assert_eq!(
            f.category(Some("b-housing")),
            ("Wohnen".into(), Some("#7048e8".into()))
        );
        assert_eq!(hex(Some(" #ABC ")), Some("#aabbcc".into()));
        assert_eq!(hex(Some("red")), None);
        assert_eq!(hex(Some("#12345")), None);
        let theme = ExportTheme {
            accent: Some("url(evil)".into()),
            chart1: Some("#000".into()),
            ..Default::default()
        };
        let p = theme.palette();
        assert_eq!(
            (p.accent.as_str(), p.chart1.as_str()),
            ("#d0021b", "#000000")
        );
    }

    #[test]
    fn paths() {
        let abs = if cfg!(windows) {
            "C:\\x\\bericht.PDF"
        } else {
            "/tmp/bericht.PDF"
        };
        assert!(check_path(abs, Format::Pdf).is_ok());
        assert!(check_path(abs, Format::Xlsx).is_err());
        assert!(check_path("bericht.pdf", Format::Pdf).is_err());
    }
}

/// Schreibt Beispiel-Exporte zum Anschauen:
/// `FINORA_EXPORT_OUT=/pfad cargo test --lib write_samples -- --ignored`
#[cfg(test)]
mod samples {
    use super::*;
    use crate::ledger::accounts::{self, AccountInput, AccountKind};
    use crate::ledger::reports::{self, PeriodKind};
    use crate::ledger::transactions::{self, TxInput};
    use chrono::NaiveDate;

    fn context(lang: &str) -> ExportContext {
        let file = format!(
            "{}/../src/lib/i18n/locales/{lang}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        let all: HashMap<String, String> =
            serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
        let mut ctx = test_context(lang);
        ctx.labels = all
            .iter()
            .filter_map(|(k, v)| {
                k.strip_prefix("export.")
                    .map(|k| (k.to_string(), v.clone()))
            })
            .collect();
        for (id, key) in [
            ("b-housing", "housing"),
            ("b-food", "food"),
            ("b-mobility", "mobility"),
            ("b-shopping", "shopping"),
            ("b-leisure", "leisure"),
            ("b-income", "income"),
            ("b-insurance", "insurance"),
            ("b-health", "health"),
        ] {
            ctx.categories.insert(
                id.into(),
                CategoryInfo {
                    name: all
                        .get(&format!("category.{key}"))
                        .cloned()
                        .unwrap_or(key.into()),
                    color: Some("#7048e8".into()),
                },
            );
        }
        ctx.point_labels = if lang == "de" {
            [
                "Jan.", "Feb.", "März", "Apr.", "Mai", "Juni", "Juli", "Aug.", "Sept.", "Okt.",
                "Nov.", "Dez.",
            ]
        } else {
            [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ]
        }
        .map(String::from)
        .to_vec();
        ctx
    }

    #[test]
    #[ignore]
    fn write_samples() {
        let Ok(out) = std::env::var("FINORA_EXPORT_OUT") else {
            return;
        };
        let (_d, conn) = crate::db::test_conn();
        let giro = accounts::save(
            &conn,
            AccountInput {
                name: "Girokonto".into(),
                kind: Some(AccountKind::Giro),
                opening_balance: Some(320_000),
                ..Default::default()
            },
        )
        .unwrap()
        .id;
        let mut seed = 7u64;
        let mut rnd = |n: i64| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as i64).rem_euclid(n)
        };
        for m in 1..=12u32 {
            let day = |d: u32| format!("2026-{m:02}-{d:02}");
            let add = |d: u32, amount: i64, who: &str, cat: Option<&str>| {
                if m == 12 && d > 19 {
                    return;
                }
                transactions::save_manual(
                    &conn,
                    TxInput {
                        account_id: giro.clone(),
                        booking_date: day(d),
                        amount,
                        counterparty: Some(who.into()),
                        purpose: Some(format!("{who} {m}/2026")),
                        category_id: cat.map(Into::into),
                        ..Default::default()
                    },
                )
                .unwrap();
            };
            add(1, 285_000, "Muster GmbH", Some("b-salary"));
            add(2, -98_000, "Hausverwaltung Schmidt", Some("b-rent"));
            add(4, -4_499, "Telekom", Some("b-internet"));
            add(5, -1_299, "Netflix", Some("b-leisure"));
            add(6, -8_950, "Allianz", Some("b-insurance"));
            for k in 0..6 {
                add(
                    3 + k * 5,
                    -(3_500 + rnd(6_000)),
                    if k % 2 == 0 { "Rewe" } else { "Edeka" },
                    Some("b-groceries"),
                );
            }
            add(
                9,
                -(2_000 + rnd(5_000)),
                "Pizzeria Roma",
                Some("b-restaurants"),
            );
            add(14, -(5_000 + rnd(4_000)), "Aral", Some("b-fuel"));
            add(17, -(2_000 + rnd(15_000)), "Amazon", Some("b-online"));
            add(
                21,
                -(1_500 + rnd(3_000)),
                "dm-drogerie markt",
                Some("b-drugstore"),
            );
            add(24, -(1_000 + rnd(4_000)), "Kiosk am Markt", None);
            if m % 4 == 0 {
                add(
                    12,
                    -(20_000 + rnd(40_000)),
                    "MediaMarkt",
                    Some("b-electronics"),
                );
            }
        }
        let today = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        for lang in ["de", "en"] {
            let mut ctx = context(lang);
            for (kind, key, name) in [
                (PeriodKind::Month, "2026-12", "monat"),
                (PeriodKind::Year, "2026", "jahr"),
            ] {
                if kind == PeriodKind::Year {
                    ctx.period_label = "2026".into();
                    ctx.previous_label = "2025".into();
                }
                let r = reports::report(&conn, kind, key, today).unwrap();
                let pdf = pdf::report(&r, &ctx, "2026-12-19").unwrap();
                std::fs::write(format!("{out}/{name}-{lang}.pdf"), pdf).unwrap();
                let txs = reports::all_transactions(&conn, &r).unwrap();
                let accs = accounts::list(&conn).unwrap();
                let x = xlsx::report(&r, &txs, &accs, &ctx, "2026-12-19").unwrap();
                std::fs::write(format!("{out}/{name}-{lang}.xlsx"), x).unwrap();
            }
        }
    }
}
