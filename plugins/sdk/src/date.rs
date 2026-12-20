//! Kleine Datumsrechnung ohne Uhr (Plugins bekommen das heutige Datum von Finora).

/// Tage seit 1970-01-01 für `YYYY-MM-DD` (proleptischer gregorianischer Kalender).
pub fn days(date: &str) -> Option<i64> {
    let mut parts = date.get(..10)?.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: i64 = parts.next()?.parse().ok()?;
    let d: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || d < 1 || d > days_in_month(y, m) {
        return None;
    }
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Tage von `a` bis `b` (positiv, wenn `b` später ist).
pub fn diff(a: &str, b: &str) -> Option<i64> {
    Some(days(b)? - days(a)?)
}

pub fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if is_leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// `YYYY-MM` aus einem Datum.
pub fn month_of(date: &str) -> String {
    date.chars().take(7).collect()
}

/// Monat um `n` verschieben: `add_months("2026-01", -1)` = `2025-12`.
pub fn add_months(ym: &str, n: i64) -> String {
    let y: i64 = ym.get(..4).and_then(|s| s.parse().ok()).unwrap_or(1970);
    let m: i64 = ym.get(5..7).and_then(|s| s.parse().ok()).unwrap_or(1);
    let total = y * 12 + (m - 1) + n;
    format!(
        "{:04}-{:02}",
        total.div_euclid(12),
        total.rem_euclid(12) + 1
    )
}

/// Gültiger Monat `YYYY-MM`?
pub fn valid_month(ym: &str) -> bool {
    ym.len() == 7 && days(&format!("{ym}-01")).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar() {
        assert_eq!(days("1970-01-01"), Some(0));
        assert_eq!(diff("2026-02-27", "2026-03-01"), Some(2));
        assert_eq!(diff("2024-02-27", "2024-03-01"), Some(3));
        assert_eq!(days("2026-02-30"), None);
        assert_eq!(add_months("2026-01", -1), "2025-12");
        assert_eq!(add_months("2026-12", 1), "2027-01");
        assert!(valid_month("2026-11"));
        assert!(!valid_month("2026-13"));
        assert_eq!(month_of("2026-11-05"), "2026-11");
    }
}
