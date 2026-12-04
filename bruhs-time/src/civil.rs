//! Civil (wall-clock) values with no zone: [`Date`], [`Time`], [`DateTime`]
//! and [`Weekday`], on the proleptic Gregorian calendar.

use core::fmt;
use core::ops::{Add, Sub};
use core::str::FromStr;

use crate::fmt::{Formatted, Parsed, Parts};
use crate::span::Span;
use crate::zone::{Resolved, Zone, Zoned};
use crate::{ParseError, Timestamp};

pub(crate) const SECS_PER_DAY: i64 = 86_400;
pub(crate) const NANOS_PER_SEC: u32 = 1_000_000_000;

/// The earliest year a [`Date`] holds (the same range chrono had, so stored
/// and parsed values that were valid stay valid and no new ones appear).
pub(crate) const MIN_YEAR: i32 = -262_143;
/// The latest year a [`Date`] holds.
pub(crate) const MAX_YEAR: i32 = 262_142;

/// Days from 1970-01-01 to `year-month-day` (Howard Hinnant's algorithm).
pub(crate) const fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month = month as i64;
    let shifted_month = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + day as i64 - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The `(year, month, day)` `days` after 1970-01-01.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "month and day are 1..=12 and 1..=31 by construction"
)]
pub(crate) const fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + if month <= 2 { 1 } else { 0 };
    (year, month as u32, day as u32)
}

pub(crate) const fn is_leap_year(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

pub(crate) const fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if is_leap_year(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

const MONTH_NAMES: [&str; 12] = [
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

/// English month name for `month` 1..=12.
pub(crate) fn month_name(month: u32) -> &'static str {
    usize::try_from(month)
        .ok()
        .and_then(|month| month.checked_sub(1))
        .and_then(|index| MONTH_NAMES.get(index))
        .copied()
        .unwrap_or("")
}

/// A day of the week.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weekday {
    Mon,
    Tue,
    Wed,
    Thu,
    Fri,
    Sat,
    Sun,
}

impl Weekday {
    /// Monday through Sunday.
    pub const ALL: [Weekday; 7] = [
        Weekday::Mon,
        Weekday::Tue,
        Weekday::Wed,
        Weekday::Thu,
        Weekday::Fri,
        Weekday::Sat,
        Weekday::Sun,
    ];

    /// Days after Monday: Monday is 0, Sunday 6.
    pub const fn num_days_from_monday(self) -> u32 {
        match self {
            Weekday::Mon => 0,
            Weekday::Tue => 1,
            Weekday::Wed => 2,
            Weekday::Thu => 3,
            Weekday::Fri => 4,
            Weekday::Sat => 5,
            Weekday::Sun => 6,
        }
    }

    /// ISO day number: Monday is 1, Sunday 7.
    pub const fn number_from_monday(self) -> u32 {
        self.num_days_from_monday() + 1
    }

    /// Days after Sunday: Sunday is 0, Saturday 6.
    pub const fn num_days_from_sunday(self) -> u32 {
        (self.num_days_from_monday() + 1) % 7
    }

    /// Sunday is 1, Saturday 7.
    pub const fn number_from_sunday(self) -> u32 {
        self.num_days_from_sunday() + 1
    }

    /// The weekday `days` after Monday, wrapping around the week.
    pub const fn from_monday(days: u32) -> Weekday {
        Weekday::ALL[(days % 7) as usize]
    }

    /// The next day.
    pub const fn succ(self) -> Weekday {
        Weekday::from_monday(self.num_days_from_monday() + 1)
    }

    /// The previous day.
    pub const fn pred(self) -> Weekday {
        Weekday::from_monday(self.num_days_from_monday() + 6)
    }

    /// English abbreviation: `Mon`.
    pub const fn short_name(self) -> &'static str {
        match self {
            Weekday::Mon => "Mon",
            Weekday::Tue => "Tue",
            Weekday::Wed => "Wed",
            Weekday::Thu => "Thu",
            Weekday::Fri => "Fri",
            Weekday::Sat => "Sat",
            Weekday::Sun => "Sun",
        }
    }

    /// English name: `Monday`.
    pub const fn name(self) -> &'static str {
        match self {
            Weekday::Mon => "Monday",
            Weekday::Tue => "Tuesday",
            Weekday::Wed => "Wednesday",
            Weekday::Thu => "Thursday",
            Weekday::Fri => "Friday",
            Weekday::Sat => "Saturday",
            Weekday::Sun => "Sunday",
        }
    }
}

/// The abbreviation, `Mon`.
impl fmt::Display for Weekday {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.short_name())
    }
}

/// A calendar date with no time or zone, from year -262143 to 262142.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    year: i32,
    month: u8,
    day: u8,
}

impl Default for Date {
    /// 1970-01-01.
    fn default() -> Self {
        Date::UNIX_EPOCH
    }
}

impl Date {
    /// The earliest date: -262143-01-01.
    pub const MIN: Date = Date {
        year: MIN_YEAR,
        month: 1,
        day: 1,
    };
    /// The latest date: +262142-12-31.
    pub const MAX: Date = Date {
        year: MAX_YEAR,
        month: 12,
        day: 31,
    };
    /// 1970-01-01.
    pub const UNIX_EPOCH: Date = Date {
        year: 1970,
        month: 1,
        day: 1,
    };

    /// The date, or `None` when it does not exist or is out of range.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "month and day are checked to be 1..=12 and 1..=31 first"
    )]
    pub const fn new(year: i32, month: u32, day: u32) -> Option<Date> {
        if year < MIN_YEAR || year > MAX_YEAR || month < 1 || month > 12 {
            return None;
        }
        if day < 1 || day > days_in_month(year as i64, month) {
            return None;
        }
        Some(Date {
            year,
            month: month as u8,
            day: day as u8,
        })
    }

    /// The date `days` after 1970-01-01, or `None` out of range.
    pub fn from_unix_days(days: i64) -> Option<Date> {
        if !(Date::MIN.unix_days()..=Date::MAX.unix_days()).contains(&days) {
            return None;
        }
        Some(Date::from_unix_days_unchecked(days))
    }

    /// Any day within a day or two of the range, for wall times of instants
    /// near its ends.
    pub(crate) fn from_unix_days_unchecked(days: i64) -> Date {
        let (year, month, day) = civil_from_days(days);
        Date {
            year: i32::try_from(year).unwrap_or(if year < 0 { i32::MIN } else { i32::MAX }),
            month: u8::try_from(month).unwrap_or(1),
            day: u8::try_from(day).unwrap_or(1),
        }
    }

    /// Days since 1970-01-01 (negative before it).
    pub const fn unix_days(self) -> i64 {
        days_from_civil(self.year as i64, self.month as u32, self.day as u32)
    }

    pub const fn year(self) -> i32 {
        self.year
    }

    /// 1..=12.
    pub const fn month(self) -> u32 {
        self.month as u32
    }

    /// 1..=31.
    pub const fn day(self) -> u32 {
        self.day as u32
    }

    /// Day of the year, 1..=366.
    pub fn ordinal(self) -> u32 {
        let first = days_from_civil(i64::from(self.year), 1, 1);
        u32::try_from(self.unix_days() - first + 1).unwrap_or(1)
    }

    pub fn weekday(self) -> Weekday {
        Weekday::from_monday(u32::try_from((self.unix_days() + 3).rem_euclid(7)).unwrap_or(0))
    }

    pub const fn is_leap_year(self) -> bool {
        is_leap_year(self.year as i64)
    }

    /// Days in this date's month, 28..=31.
    pub const fn days_in_month(self) -> u32 {
        days_in_month(self.year as i64, self.month as u32)
    }

    /// The date `days` later (earlier when negative), or `None` out of range.
    pub fn add_days(self, days: i64) -> Option<Date> {
        Date::from_unix_days(self.unix_days().checked_add(days)?)
    }

    pub fn checked_add_days(self, days: u64) -> Option<Date> {
        self.add_days(i64::try_from(days).ok()?)
    }

    pub fn checked_sub_days(self, days: u64) -> Option<Date> {
        self.add_days(i64::try_from(days).ok()?.checked_neg()?)
    }

    /// The same day `months` later. A day past the end of the target month
    /// becomes its last day (Jan 31 + 1 month is Feb 28 or 29).
    pub fn checked_add_months(self, months: u32) -> Option<Date> {
        self.add_months(i64::from(months))
    }

    /// The same day `months` earlier, clamped like [`Date::checked_add_months`].
    pub fn checked_sub_months(self, months: u32) -> Option<Date> {
        self.add_months(-i64::from(months))
    }

    fn add_months(self, months: i64) -> Option<Date> {
        if months == 0 {
            return Some(self);
        }
        let index = i64::from(self.year) * 12 + i64::from(self.month) - 1 + months;
        let year = i32::try_from(index.div_euclid(12)).ok()?;
        let month = u32::try_from(index.rem_euclid(12) + 1).ok()?;
        let day = self.day().min(days_in_month(i64::from(year), month));
        Date::new(year, month, day)
    }

    /// The next day, or `None` after [`Date::MAX`].
    pub fn succ(self) -> Option<Date> {
        self.add_days(1)
    }

    /// The previous day, or `None` before [`Date::MIN`].
    pub fn pred(self) -> Option<Date> {
        self.add_days(-1)
    }

    pub const fn with_day(self, day: u32) -> Option<Date> {
        Date::new(self.year, self.month as u32, day)
    }

    pub const fn with_month(self, month: u32) -> Option<Date> {
        Date::new(self.year, month, self.day as u32)
    }

    pub const fn with_year(self, year: i32) -> Option<Date> {
        Date::new(year, self.month as u32, self.day as u32)
    }

    /// This date at `time`.
    pub const fn at(self, time: Time) -> DateTime {
        DateTime { date: self, time }
    }

    /// This date at `hour:minute:second`, or `None` for an invalid time.
    pub const fn and_hms(self, hour: u32, minute: u32, second: u32) -> Option<DateTime> {
        match Time::new(hour, minute, second) {
            Some(time) => Some(self.at(time)),
            None => None,
        }
    }

    /// This date at `hour:minute:second.milli`.
    pub const fn and_hms_milli(
        self,
        hour: u32,
        minute: u32,
        second: u32,
        milli: u32,
    ) -> Option<DateTime> {
        match Time::from_hms_milli(hour, minute, second, milli) {
            Some(time) => Some(self.at(time)),
            None => None,
        }
    }

    /// Midnight starting this date.
    pub const fn start_of_day(self) -> DateTime {
        self.at(Time::MIDNIGHT)
    }

    /// Formats with a strftime-style `pattern`; see [`crate::fmt`].
    pub fn format<'a>(&self, pattern: &'a str) -> Formatted<'a> {
        Formatted::new(Parts::date(*self), pattern)
    }

    /// Parses `text` laid out as `pattern`; see [`crate::fmt`].
    pub fn parse(text: &str, pattern: &str) -> Result<Date, ParseError> {
        Parsed::parse(text, pattern)?.to_date()
    }
}

/// Whole days of `span`, truncated toward zero; panics out of range.
impl Add<Span> for Date {
    type Output = Date;

    fn add(self, span: Span) -> Date {
        self.add_days(span.num_days())
            .unwrap_or_else(|| panic!("`Date + Span` out of range"))
    }
}

impl Sub<Span> for Date {
    type Output = Date;

    fn sub(self, span: Span) -> Date {
        self.add_days(-span.num_days())
            .unwrap_or_else(|| panic!("`Date - Span` out of range"))
    }
}

/// The days between two dates.
impl Sub for Date {
    type Output = Span;

    fn sub(self, other: Date) -> Span {
        Span::days(self.unix_days() - other.unix_days())
    }
}

/// `2026-11-17`; years outside 0..=9999 carry a sign (`+12345-01-01`).
impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if (0..=9999).contains(&self.year) {
            write!(f, "{:04}", self.year)?;
        } else {
            write!(f, "{:+05}", self.year)?;
        }
        write!(f, "-{:02}-{:02}", self.month, self.day)
    }
}

impl fmt::Debug for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// `YYYY-MM-DD`, leniently: numbers may be unpadded and spaces may separate
/// the parts.
impl FromStr for Date {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Date, ParseError> {
        crate::fmt::parse_date_str(text)
    }
}

/// A time of day with nanoseconds and no zone.
///
/// A time parsed from a leap second (`23:59:60`) is kept as second 59 with
/// [`Time::nanosecond`] of 1_000_000_000 or more, so it still prints `:60`.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Time {
    secs: u32,
    nanos: u32,
}

impl Time {
    pub const MIDNIGHT: Time = Time { secs: 0, nanos: 0 };

    /// `hour:minute:second`, or `None` out of range.
    pub const fn new(hour: u32, minute: u32, second: u32) -> Option<Time> {
        Time::from_hms_nano(hour, minute, second, 0)
    }

    /// With milliseconds; 1000..=1999 marks a leap second at second 59.
    pub const fn from_hms_milli(hour: u32, minute: u32, second: u32, milli: u32) -> Option<Time> {
        match milli.checked_mul(1_000_000) {
            Some(nanos) => Time::from_hms_nano(hour, minute, second, nanos),
            None => None,
        }
    }

    /// With nanoseconds; 1e9 or more marks a leap second at second 59.
    pub const fn from_hms_nano(hour: u32, minute: u32, second: u32, nanos: u32) -> Option<Time> {
        if hour >= 24 || minute >= 60 || second >= 60 || nanos >= 2 * NANOS_PER_SEC {
            return None;
        }
        if nanos >= NANOS_PER_SEC && second != 59 {
            return None;
        }
        Some(Time {
            secs: hour * 3600 + minute * 60 + second,
            nanos,
        })
    }

    /// `secs` after midnight (below 86_400) plus `nanos`.
    pub const fn from_seconds_from_midnight(secs: u32, nanos: u32) -> Option<Time> {
        if secs >= 86_400 || nanos >= 2 * NANOS_PER_SEC {
            return None;
        }
        if nanos >= NANOS_PER_SEC && secs % 60 != 59 {
            return None;
        }
        Some(Time { secs, nanos })
    }

    pub(crate) const fn from_parts_unchecked(secs: u32, nanos: u32) -> Time {
        Time { secs, nanos }
    }

    pub const fn hour(self) -> u32 {
        self.secs / 3600
    }

    pub const fn minute(self) -> u32 {
        self.secs / 60 % 60
    }

    pub const fn second(self) -> u32 {
        self.secs % 60
    }

    /// Nanoseconds past the second; 1e9 or more during a leap second.
    pub const fn nanosecond(self) -> u32 {
        self.nanos
    }

    /// Whole seconds since midnight.
    pub const fn seconds_from_midnight(self) -> u32 {
        self.secs
    }

    /// The hour on a 12-hour clock (1..=12) and whether it is after noon.
    pub const fn hour12(self) -> (bool, u32) {
        let hour = self.hour();
        let twelve = match hour % 12 {
            0 => 12,
            other => other,
        };
        (hour >= 12, twelve)
    }

    pub const fn with_hour(self, hour: u32) -> Option<Time> {
        Time::from_hms_nano(hour, self.minute(), self.second(), self.nanos)
    }

    pub const fn with_minute(self, minute: u32) -> Option<Time> {
        Time::from_hms_nano(self.hour(), minute, self.second(), self.nanos)
    }

    pub const fn with_second(self, second: u32) -> Option<Time> {
        Time::from_hms_nano(self.hour(), self.minute(), second, self.nanos)
    }

    pub const fn with_nanosecond(self, nanos: u32) -> Option<Time> {
        Time::from_hms_nano(self.hour(), self.minute(), self.second(), nanos)
    }

    /// Formats with a strftime-style `pattern`; see [`crate::fmt`].
    pub fn format<'a>(&self, pattern: &'a str) -> Formatted<'a> {
        Formatted::new(Parts::time(*self), pattern)
    }

    /// Parses `text` laid out as `pattern`; see [`crate::fmt`].
    pub fn parse(text: &str, pattern: &str) -> Result<Time, ParseError> {
        Parsed::parse(text, pattern)?.to_time()
    }
}

/// `09:30:00`, then `.123`, `.123456` or `.123456789` when there is a
/// fraction; a leap second prints `:60`.
impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (second, nanos) = if self.nanos >= NANOS_PER_SEC {
            (self.second() + 1, self.nanos - NANOS_PER_SEC)
        } else {
            (self.second(), self.nanos)
        };
        write!(f, "{:02}:{:02}:{:02}", self.hour(), self.minute(), second)?;
        crate::fmt::write_auto_fraction(f, nanos)
    }
}

impl fmt::Debug for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// `HH:MM[:SS[.fraction]]`, leniently like [`Date`]'s parser.
impl FromStr for Time {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Time, ParseError> {
        crate::fmt::parse_time_str(text)
    }
}

/// A date and time of day with no zone: a wall-clock reading.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime {
    date: Date,
    time: Time,
}

impl DateTime {
    /// `year-month-day hour:minute:second`, or `None` when it is invalid.
    pub const fn new(
        year: i32,
        month: u32,
        day: u32,
        hour: u32,
        minute: u32,
        second: u32,
    ) -> Option<DateTime> {
        match Date::new(year, month, day) {
            Some(date) => date.and_hms(hour, minute, second),
            None => None,
        }
    }

    pub const fn from_parts(date: Date, time: Time) -> DateTime {
        DateTime { date, time }
    }

    /// The wall time `secs` (plus `nanos`) after 1970-01-01 00:00.
    pub(crate) fn from_unix_secs(secs: i64, nanos: u32) -> DateTime {
        let days = secs.div_euclid(SECS_PER_DAY);
        let of_day = u32::try_from(secs.rem_euclid(SECS_PER_DAY)).unwrap_or(0);
        DateTime {
            date: Date::from_unix_days_unchecked(days),
            time: Time::from_parts_unchecked(of_day, nanos),
        }
    }

    /// Seconds from 1970-01-01 00:00 to this wall time, ignoring zones.
    pub(crate) const fn unix_secs(self) -> i64 {
        self.date.unix_days() * SECS_PER_DAY + self.time.secs as i64
    }

    pub const fn date(self) -> Date {
        self.date
    }

    pub const fn time(self) -> Time {
        self.time
    }

    pub const fn year(self) -> i32 {
        self.date.year()
    }

    pub const fn month(self) -> u32 {
        self.date.month()
    }

    pub const fn day(self) -> u32 {
        self.date.day()
    }

    pub fn ordinal(self) -> u32 {
        self.date.ordinal()
    }

    pub fn weekday(self) -> Weekday {
        self.date.weekday()
    }

    pub const fn hour(self) -> u32 {
        self.time.hour()
    }

    pub const fn minute(self) -> u32 {
        self.time.minute()
    }

    pub const fn second(self) -> u32 {
        self.time.second()
    }

    pub const fn nanosecond(self) -> u32 {
        self.time.nanosecond()
    }

    /// The same wall time on another date.
    pub const fn with_date(self, date: Date) -> DateTime {
        DateTime {
            date,
            time: self.time,
        }
    }

    /// Another wall time on the same date.
    pub const fn with_time(self, time: Time) -> DateTime {
        DateTime {
            date: self.date,
            time,
        }
    }

    pub fn checked_add_days(self, days: u64) -> Option<DateTime> {
        Some(self.with_date(self.date.checked_add_days(days)?))
    }

    pub fn checked_sub_days(self, days: u64) -> Option<DateTime> {
        Some(self.with_date(self.date.checked_sub_days(days)?))
    }

    /// Same wall time `months` later, with the day clamped to the month end.
    pub fn checked_add_months(self, months: u32) -> Option<DateTime> {
        Some(self.with_date(self.date.checked_add_months(months)?))
    }

    pub fn checked_sub_months(self, months: u32) -> Option<DateTime> {
        Some(self.with_date(self.date.checked_sub_months(months)?))
    }

    /// The wall time `span` later on a clock that never changes offset, or
    /// `None` out of range.
    pub fn checked_add(self, span: Span) -> Option<DateTime> {
        let total = self.nanos_since_epoch().checked_add(span.as_nanos())?;
        let result = DateTime::from_nanos_since_epoch(total)?;
        (Date::MIN..=Date::MAX)
            .contains(&result.date)
            .then_some(result)
    }

    pub fn checked_sub(self, span: Span) -> Option<DateTime> {
        self.checked_add(span.checked_neg()?)
    }

    fn nanos_since_epoch(self) -> i128 {
        i128::from(self.unix_secs()) * i128::from(NANOS_PER_SEC) + i128::from(self.time.nanos)
    }

    fn from_nanos_since_epoch(nanos: i128) -> Option<DateTime> {
        let secs = i64::try_from(nanos.div_euclid(i128::from(NANOS_PER_SEC))).ok()?;
        let rest = u32::try_from(nanos.rem_euclid(i128::from(NANOS_PER_SEC))).ok()?;
        Some(DateTime::from_unix_secs(secs, rest))
    }

    /// This wall time read as UTC.
    pub const fn assume_utc(self) -> Timestamp {
        Timestamp::from_parts_unchecked(self.unix_secs(), self.time.nanos)
    }

    /// The instants this wall time names in `zone`.
    pub fn in_zone(self, zone: &Zone) -> Resolved<Zoned> {
        zone.resolve(self)
    }

    /// The instants this wall time names in the machine's zone.
    pub fn in_local(self) -> Resolved<Zoned> {
        Zone::local().resolve(self)
    }

    /// Formats with a strftime-style `pattern`; see [`crate::fmt`].
    pub fn format<'a>(&self, pattern: &'a str) -> Formatted<'a> {
        Formatted::new(Parts::datetime(*self), pattern)
    }

    /// Parses `text` laid out as `pattern`; see [`crate::fmt`].
    pub fn parse(text: &str, pattern: &str) -> Result<DateTime, ParseError> {
        Parsed::parse(text, pattern)?.to_datetime()
    }
}

/// Panics when the result is out of range.
impl Add<Span> for DateTime {
    type Output = DateTime;

    fn add(self, span: Span) -> DateTime {
        self.checked_add(span)
            .unwrap_or_else(|| panic!("`DateTime + Span` out of range"))
    }
}

impl Sub<Span> for DateTime {
    type Output = DateTime;

    fn sub(self, span: Span) -> DateTime {
        self.checked_sub(span)
            .unwrap_or_else(|| panic!("`DateTime - Span` out of range"))
    }
}

/// The span between two wall times on a clock that never changes offset.
impl Sub for DateTime {
    type Output = Span;

    fn sub(self, other: DateTime) -> Span {
        Span::from_nanos_saturating(self.nanos_since_epoch() - other.nanos_since_epoch())
    }
}

/// `2026-11-17 09:30:00`.
impl fmt::Display for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.date, self.time)
    }
}

/// `2026-11-17T09:30:00`.
impl fmt::Debug for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}T{:?}", self.date, self.time)
    }
}

/// `YYYY-MM-DDTHH:MM:SS[.fraction]`, leniently like [`Date`]'s parser.
impl FromStr for DateTime {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<DateTime, ParseError> {
        crate::fmt::parse_datetime_str(text)
    }
}
