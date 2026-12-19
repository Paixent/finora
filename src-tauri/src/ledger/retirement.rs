//! Altersvorsorge-Rechner: Reicht das Geld im Ruhestand?
//!
//! Alle Beträge gelten in heutiger Kaufkraft. Gerechnet wird deshalb mit der
//! Rendite nach Abzug der Inflation (real). Die Rentenlücke ist der Wunsch pro
//! Monat minus gesetzliche und sonstige Renten. Um sie bis zum gewählten Alter
//! zu decken, braucht man zum Rentenbeginn ein Kapital, das monatlich verzinst
//! und ausgezahlt wird (Annuität). Die Eingaben liegen verschlüsselt in der
//! Datenbank (`meta`), nichts davon verlässt das Gerät.

use chrono::{Datelike, NaiveDate};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use super::accounts::{self, AccountKind};
use super::forecast;
use crate::db;
use crate::error::{FinoraError, Result};

const META_KEY: &str = "retirement_plan";
const MAX_AMOUNT: i64 = 10_000_000_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RetirementInput {
    pub birth_year: Option<i32>,
    /// Rentenbeginn (Alter)
    pub retirement_age: u32,
    /// Bis zu diesem Alter soll das Geld reichen
    pub until_age: u32,
    /// Wunsch-Einkommen pro Monat im Ruhestand (netto, heutige Kaufkraft)
    pub desired: i64,
    /// Erwartete gesetzliche Rente pro Monat (netto, heutige Kaufkraft)
    pub pension: i64,
    /// Sonstige Renten pro Monat (Betriebsrente, Riester, Miete …)
    pub other: i64,
    /// Vermögen für die Rente heute; `None` = Summe der Depots
    pub assets: Option<i64>,
    /// Sparrate pro Monat für die Rente
    pub saving: i64,
    /// Erwartete Rendite pro Jahr in Prozent (vor Inflation)
    pub return_rate: f64,
    /// Erwartete Inflation pro Jahr in Prozent
    pub inflation: f64,
}

impl Default for RetirementInput {
    fn default() -> Self {
        Self {
            birth_year: None,
            retirement_age: 67,
            until_age: 90,
            desired: 0,
            pension: 0,
            other: 0,
            assets: None,
            saving: 0,
            return_rate: 5.0,
            inflation: 2.0,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgePoint {
    pub age: u32,
    /// Kapital mit der eingetragenen Sparrate (heutige Kaufkraft)
    pub capital: i64,
    /// Kapital mit der nötigen Sparrate
    pub needed: i64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Outcome {
    pub age: u32,
    /// Jahre bis Rentenbeginn
    pub years: u32,
    /// Jahre, die das Geld reichen soll
    pub payout_years: u32,
    /// Rendite nach Inflation in Prozent pro Jahr
    pub real_rate: f64,
    /// Rentenlücke pro Monat
    pub gap: i64,
    /// Kapital, das zum Rentenbeginn nötig ist
    pub needed_capital: i64,
    /// Dasselbe in Euro des Jahres, in dem die Rente beginnt
    pub needed_capital_nominal: i64,
    /// Kapital zum Rentenbeginn mit der eingetragenen Sparrate
    pub projected_capital: i64,
    /// Nötig minus voraussichtlich; negativ = Überschuss
    pub shortfall: i64,
    /// Nötige Sparrate pro Monat; `None`, wenn bis zum Rentenbeginn keine Zeit mehr ist
    pub needed_saving: Option<i64>,
    /// Monatliche Auszahlung, die das voraussichtliche Kapital erlaubt
    pub possible_payout: i64,
    /// Alter, in dem das Geld aufgebraucht ist (`None` = reicht)
    pub lasts_until: Option<u32>,
    pub series: Vec<AgePoint>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Retirement {
    pub input: RetirementInput,
    /// Geburtsjahr eingetragen, Ergebnis berechnet
    pub configured: bool,
    /// Summe der Depots (Vorschlag für das Vermögen)
    pub depots: i64,
    /// Durchschnittliche Einnahmen pro Monat (Anhaltspunkt für den Wunsch)
    pub income: i64,
    /// Vermögen, mit dem gerechnet wurde
    pub assets: i64,
    pub outcome: Option<Outcome>,
}

fn validate(i: &RetirementInput, year: i32) -> Result<()> {
    let Some(birth) = i.birth_year else {
        return Ok(());
    };
    if !(year - 100..=year - 15).contains(&birth) {
        return Err(FinoraError::Invalid("birth_year"));
    }
    let age = (year - birth) as u32;
    if !(50..=80).contains(&i.retirement_age) {
        return Err(FinoraError::Invalid("retirement_age"));
    }
    if i.until_age <= i.retirement_age.max(age) || i.until_age > 110 {
        return Err(FinoraError::Invalid("until_age"));
    }
    for v in [
        i.desired,
        i.pension,
        i.other,
        i.saving,
        i.assets.unwrap_or(0),
    ] {
        if !(0..=MAX_AMOUNT).contains(&v) {
            return Err(FinoraError::Invalid("amount"));
        }
    }
    if !(i.return_rate.is_finite() && (-5.0..=15.0).contains(&i.return_rate))
        || !(i.inflation.is_finite() && (-2.0..=10.0).contains(&i.inflation))
    {
        return Err(FinoraError::Invalid("rate"));
    }
    Ok(())
}

/// Endwert einer monatlichen Zahlung von 1 über `months` Monate.
fn fv_factor(rm: f64, months: u32) -> f64 {
    if rm.abs() < 1e-12 {
        f64::from(months)
    } else {
        ((1.0 + rm).powi(months as i32) - 1.0) / rm
    }
}

/// Barwert einer monatlichen Auszahlung von 1 über `months` Monate.
fn pv_factor(rm: f64, months: u32) -> f64 {
    if rm.abs() < 1e-12 {
        f64::from(months)
    } else {
        (1.0 - (1.0 + rm).powi(-(months as i32))) / rm
    }
}

fn cents(v: f64) -> i64 {
    v.round() as i64
}

/// Rechnet den Plan durch. `assets` ist das Vermögen heute, `year` das laufende Jahr.
pub fn compute(i: &RetirementInput, assets: i64, year: i32) -> Option<Outcome> {
    let age = (year - i.birth_year?) as u32;
    let start = i.retirement_age.max(age);
    let years = start - age;
    let payout_years = i.until_age.saturating_sub(start);
    let real = (1.0 + i.return_rate / 100.0) / (1.0 + i.inflation / 100.0) - 1.0;
    let rm = (1.0 + real).powf(1.0 / 12.0) - 1.0;
    let m = years * 12;
    let n = payout_years * 12;
    let growth = (1.0 + rm).powi(m as i32);
    let assets = assets as f64;

    let gap = (i.desired - i.pension - i.other).max(0);
    let needed = gap as f64 * pv_factor(rm, n);
    let projected = assets * growth + i.saving as f64 * fv_factor(rm, m);
    let needed_saving = (m > 0).then(|| ((needed - assets * growth) / fv_factor(rm, m)).max(0.0));
    let possible = if n > 0 {
        projected / pv_factor(rm, n)
    } else {
        0.0
    };

    // Verlauf Monat für Monat, je Lebensjahr ein Punkt
    let mut series = Vec::new();
    let mut mine = assets;
    let mut target = assets;
    let mut lasts_until = None;
    for month in 0..=(m + n) {
        if month % 12 == 0 {
            series.push(AgePoint {
                age: age + month / 12,
                capital: cents(mine.max(0.0)),
                needed: cents(target.max(0.0)),
            });
        }
        if month == m + n {
            break;
        }
        if month < m {
            mine = mine * (1.0 + rm) + i.saving as f64;
            target = target * (1.0 + rm) + needed_saving.unwrap_or(0.0);
        } else {
            mine = (mine * (1.0 + rm) - gap as f64).max(0.0);
            target = (target * (1.0 + rm) - gap as f64).max(0.0);
            // Leer vor dem letzten Monat: Das Geld reicht nicht
            if gap > 0 && mine <= 0.0 && month + 1 < m + n && lasts_until.is_none() {
                lasts_until = Some(age + month / 12);
            }
        }
    }

    Some(Outcome {
        age,
        years,
        payout_years,
        real_rate: (real * 10_000.0).round() / 100.0,
        gap,
        needed_capital: cents(needed),
        needed_capital_nominal: cents(needed * (1.0 + i.inflation / 100.0).powi(years as i32)),
        projected_capital: cents(projected),
        shortfall: cents(needed - projected),
        needed_saving: needed_saving.map(cents),
        possible_payout: cents(possible),
        lasts_until,
        series,
    })
}

pub fn load(conn: &Connection) -> Result<RetirementInput> {
    Ok(db::get_meta(conn, META_KEY)?
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default())
}

pub fn get(conn: &Connection, today: NaiveDate) -> Result<Retirement> {
    let input = load(conn)?;
    let depots = accounts::list(conn)?
        .iter()
        .filter(|a| a.kind == AccountKind::Depot && !a.archived)
        .map(|a| a.balance)
        .sum();
    let (income, _, _) = forecast::averages(conn, today)?;
    let assets = input.assets.unwrap_or(depots).max(0);
    let outcome = compute(&input, assets, today.year());
    Ok(Retirement {
        configured: outcome.is_some(),
        input,
        depots,
        income,
        assets,
        outcome,
    })
}

pub fn save(conn: &Connection, input: RetirementInput, today: NaiveDate) -> Result<Retirement> {
    validate(&input, today.year())?;
    let json = serde_json::to_string(&input).map_err(|e| FinoraError::Other(e.to_string()))?;
    db::set_meta(conn, META_KEY, &json)?;
    get(conn, today)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> RetirementInput {
        RetirementInput {
            birth_year: Some(1991),
            retirement_age: 67,
            until_age: 90,
            desired: 250_000,
            pension: 150_000,
            other: 20_000,
            saving: 30_000,
            return_rate: 5.0,
            inflation: 2.0,
            ..Default::default()
        }
    }

    fn close(a: i64, b: i64, tolerance: i64) -> bool {
        (a - b).abs() <= tolerance
    }

    #[test]
    fn gap_capital_and_saving() {
        let o = compute(&plan(), 1_000_000, 2026).unwrap();
        assert_eq!(o.age, 35);
        assert_eq!(o.years, 32);
        assert_eq!(o.payout_years, 23);
        assert_eq!(o.gap, 80_000);
        assert!((o.real_rate - 2.94).abs() < 0.01, "{}", o.real_rate);
        // 800 € pro Monat über 23 Jahre bei 2,94 % real: rund 160.960 €
        assert!(
            close(o.needed_capital, 16_096_000, 1_000),
            "{}",
            o.needed_capital
        );
        assert!(o.projected_capital > o.needed_capital);
        assert!(o.shortfall < 0);
        assert_eq!(o.lasts_until, None);
        assert_eq!(o.series.first().unwrap().age, 35);
        assert_eq!(o.series.last().unwrap().age, 90);
        assert_eq!(o.series.len(), 56);
        // Der Pfad mit nötiger Sparrate endet bei null
        assert!(o.series.last().unwrap().needed < 100);
        // Mit der nötigen Sparrate wird genau das nötige Kapital erreicht
        let exact = compute(
            &RetirementInput {
                saving: o.needed_saving.unwrap(),
                ..plan()
            },
            1_000_000,
            2026,
        )
        .unwrap();
        assert!(close(exact.projected_capital, o.needed_capital, 500));
        // Nominal ist das nötige Kapital größer
        assert!(o.needed_capital_nominal > o.needed_capital);
    }

    #[test]
    fn money_runs_out() {
        let o = compute(
            &RetirementInput {
                saving: 0,
                desired: 300_000,
                ..plan()
            },
            0,
            2026,
        )
        .unwrap();
        assert_eq!(o.projected_capital, 0);
        assert_eq!(o.lasts_until, Some(67));
        assert!(o.needed_saving.unwrap() > 0);
        assert!(o.shortfall > 0);
    }

    #[test]
    fn zero_real_return_is_linear() {
        let o = compute(
            &RetirementInput {
                return_rate: 2.0,
                inflation: 2.0,
                ..plan()
            },
            0,
            2026,
        )
        .unwrap();
        assert_eq!(o.needed_capital, 80_000 * 23 * 12);
        assert_eq!(o.projected_capital, 30_000 * 32 * 12);
        assert_eq!(o.possible_payout, 30_000 * 32 / 23);
    }

    #[test]
    fn already_retired() {
        let o = compute(
            &RetirementInput {
                birth_year: Some(1956),
                ..plan()
            },
            5_000_000,
            2026,
        )
        .unwrap();
        assert_eq!(o.years, 0);
        assert_eq!(o.payout_years, 20);
        assert_eq!(o.needed_saving, None);
        assert_eq!(o.projected_capital, 5_000_000);
    }

    #[test]
    fn stored_and_validated() {
        let (_d, conn) = crate::db::test_conn();
        let today = NaiveDate::from_ymd_opt(2026, 12, 19).unwrap();
        let r = get(&conn, today).unwrap();
        assert!(!r.configured);
        assert_eq!(r.input.retirement_age, 67);

        let r = save(&conn, plan(), today).unwrap();
        assert!(r.configured);
        assert_eq!(load(&conn).unwrap(), plan());
        assert_eq!(r.assets, 0, "keine Depots");

        let err = |i: RetirementInput| save(&conn, i, today).unwrap_err().to_string();
        assert!(
            err(RetirementInput {
                birth_year: Some(2020),
                ..plan()
            })
            .contains("birth_year")
        );
        assert!(
            err(RetirementInput {
                retirement_age: 90,
                ..plan()
            })
            .contains("retirement_age")
        );
        assert!(
            err(RetirementInput {
                until_age: 60,
                ..plan()
            })
            .contains("until_age")
        );
        assert!(
            err(RetirementInput {
                desired: -1,
                ..plan()
            })
            .contains("amount")
        );
        assert!(
            err(RetirementInput {
                return_rate: f64::NAN,
                ..plan()
            })
            .contains("rate")
        );
    }
}
