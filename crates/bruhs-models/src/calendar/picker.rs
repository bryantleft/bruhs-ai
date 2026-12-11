//! Date parsing and Gregorian geometry shared by the date pickers.

use crate::time::days_in_month;

/// Full English month names indexed `0..12`.
pub const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Two-letter Sunday-first weekday headings.
pub const WEEKDAYS: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];

/// Read the first three date fields and check the month and day ranges.
/// Callers that accept surrounding whitespace trim before parsing.
pub fn parse_iso_date(s: &str) -> Option<(i32, u32, u32)> {
    let mut parts = s.split('-');
    let y = parts.next()?.parse::<i32>().ok()?;
    let m = parts.next()?.parse::<u32>().ok()?;
    let d = parts.next()?.parse::<u32>().ok()?;
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then_some((y, m, d))
}

/// Parse `YYYY-MM-DDTHH:MM[:SS]` into `(year, month, day, hour, minute)`.
pub fn parse_iso_datetime(s: &str) -> Option<(i32, u32, u32, u32, u32)> {
    parse_datetime(s, parse_iso_date)
}

/// Accept surrounding whitespace and padding around the date before the separator.
pub fn parse_trimmed_iso_datetime(s: &str) -> Option<(i32, u32, u32, u32, u32)> {
    parse_datetime(s.trim(), |date| parse_iso_date(date.trim()))
}

type Date = (i32, u32, u32);
type DateTime = (i32, u32, u32, u32, u32);

fn parse_datetime(s: &str, parse_date: impl FnOnce(&str) -> Option<Date>) -> Option<DateTime> {
    let (date, time) = s.split_once('T')?;
    let (y, m, d) = parse_date(date)?;
    let (h, mi) = time.split_once(':')?;
    let mi = mi.split(':').next()?;
    let h = h.parse::<u32>().ok().filter(|h| *h < 24)?;
    let mi = mi.parse::<u32>().ok().filter(|x| *x < 60)?;
    Some((y, m, d, h, mi))
}

/// Days since `1970-01-01` in the proleptic Gregorian calendar (Howard Hinnant).
fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let d = i64::from(day);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `(year, month 1..=12, day 1..=31)` of `days` since 1970-01-01 (the
/// proleptic Gregorian calendar).
pub(crate) fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_from_march = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_from_march + 2) / 5 + 1;
    let month = if month_from_march < 10 {
        month_from_march + 3
    } else {
        month_from_march - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (
        year,
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

/// Weekday (`0 = Sunday ..= 6 = Saturday`) of the 1st of `(year, month)`.
pub fn first_weekday(year: i32, month: u32) -> u32 {
    if !(1..=12).contains(&month) {
        return 0;
    }
    // 1970-01-01 was a Thursday (index 4).
    u32::try_from((days_from_civil(year, month, 1) + 4).rem_euclid(7)).unwrap_or(0)
}

/// Advance a month by a signed number of months.
pub fn step_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let month = i64::from(i32::try_from(month).unwrap_or(1)) - 1;
    let index = (i64::from(year) * 12 + month + i64::from(delta))
        .clamp(i64::from(i32::MIN) * 12, i64::from(i32::MAX) * 12 + 11);
    (
        i32::try_from(index.div_euclid(12)).unwrap_or(year),
        u32::try_from(index.rem_euclid(12) + 1).unwrap_or(1),
    )
}

/// The month's days with empty cells before day one. Callers supply the
/// leading count from their calendar, including the browser's Date behavior.
pub fn month_day_cells(year: i32, month: u32, leading: usize) -> impl Iterator<Item = Option<u32>> {
    std::iter::repeat_n(None, leading)
        .chain((1..=days_in_month(year, month).unwrap_or(0)).map(Some))
}

/// Dates for a complete-week grid. The six-week grid includes adjacent dates
/// within the picker’s supported years so users can move focus into them.
pub fn month_grid(year: i32, month: u32, include_adjacent: bool) -> Vec<Option<Date>> {
    let lead = first_weekday(year, month);
    if !include_adjacent {
        let slots = (lead + days_in_month(year, month).unwrap_or(30)).div_ceil(7) * 7;
        return month_day_cells(year, month, lead as usize)
            .map(|day| day.map(|day| (year, month, day)))
            .chain(std::iter::repeat(None))
            .take(slots as usize)
            .collect();
    }
    if days_in_month(year, month).is_none() {
        return vec![None; 42];
    }
    let start = days_from_civil(year, month, 1) - i64::from(lead);
    (start..start + 42)
        .map(|days| {
            let (year, month, day) = civil_from_days(days);
            let year = i32::try_from(year).ok()?;
            (1..=9999).contains(&year).then_some((year, month, day))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picker_parsing_preserves_browser_and_native_whitespace_rules() {
        assert_eq!(parse_iso_date(" 2024-02-29 "), None);
        assert_eq!(parse_iso_datetime(" 2024-02-29 T09:30:15 "), None);
        assert_eq!(
            parse_trimmed_iso_datetime(" 2024-02-29 T09:30:15 "),
            Some((2024, 2, 29, 9, 30)),
        );
        assert_eq!(
            parse_iso_datetime("0001-01-01T00:00"),
            Some((1, 1, 1, 0, 0))
        );
        assert_eq!(parse_iso_datetime("2024-02-29T24:00"), None);
        assert_eq!(parse_iso_datetime("2024-02-29T00:60"), None);
    }

    #[test]
    fn month_grid_handles_leap_years_and_adjacent_years() {
        let february = month_grid(2024, 2, false);
        assert_eq!(february.len(), 35);
        assert_eq!(february[4], Some((2024, 2, 1)));
        assert_eq!(february[32], Some((2024, 2, 29)));
        assert_eq!(february[34], None);
        assert_eq!(month_grid(2026, 1, true)[0], Some((2025, 12, 28)));
        assert_eq!(month_grid(1, 1, true)[0], None);
        assert_eq!(month_grid(9999, 12, true)[41], None);
        assert!(month_grid(2026, 13, true).iter().all(Option::is_none));
    }
}
