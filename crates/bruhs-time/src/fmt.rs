//! strftime-style patterns for formatting and parsing.
//!
//! | Specifier | Meaning | Example |
//! |---|---|---|
//! | `%Y` | year, at least 4 digits; signed outside 0..=9999 | `2026`, `+12345` |
//! | `%y` | year modulo 100 (parsing: 70..=99 is 19xx, else 20xx) | `26` |
//! | `%m` | month | `07` |
//! | `%d` / `%e` | day of the month, zero / space padded | `05`, ` 5` |
//! | `%j` | day of the year | `001` |
//! | `%H` / `%k` | hour 0..=23, zero / space padded | `09`, ` 9` |
//! | `%I` / `%l` | hour 1..=12, zero / space padded | `09`, ` 9` |
//! | `%M` | minute | `05` |
//! | `%S` | second (60 in a leap second) | `07` |
//! | `%f` | nanoseconds, 9 digits | `026490000` |
//! | `%.f` | `.` and 3, 6 or 9 fraction digits, or nothing for 0 | `.026490` |
//! | `%.3f` `%.6f` `%.9f` | `.` and exactly that many digits | `.026` |
//! | `%3f` `%6f` `%9f` | exactly that many digits, no `.` | `026` |
//! | `%p` / `%P` | `AM`/`PM`, `am`/`pm` | `PM` |
//! | `%b` `%h` / `%B` | month name, abbreviated / full | `Jul`, `July` |
//! | `%a` / `%A` | weekday name, abbreviated / full | `Sun`, `Sunday` |
//! | `%u` / `%w` | weekday number, Monday 1..=7 / Sunday 0..=6 | `7`, `0` |
//! | `%Z` | zone abbreviation: `PST`, `UTC`, or `+05:30` for a fixed offset | `PST` |
//! | `%z` / `%:z` | offset, seconds rounded to the minute | `-0800`, `-08:00` |
//! | `%F` `%T` `%R` `%D` | `%Y-%m-%d`, `%H:%M:%S`, `%H:%M`, `%m/%d/%y` | |
//! | `%%` `%n` `%t` | `%`, newline, tab | |
//!
//! A numeric specifier may take a padding flag after `%`: `-` none (`%-d`
//! is `5`), `_` spaces, `0` zeros. Names are English.
//!
//! Formatting fails (`Display` returns an error, so `to_string` panics) on
//! an unknown specifier, a flag on a non-numeric one, or a field the value
//! does not have (`%H` on a [`Date`], `%Z` on a [`DateTime`]). Week-number
//! (`%U %W %V %G %g`), century, timestamp and locale (`%c %x %X %r`)
//! specifiers are not supported.
//!
//! Parsing is lenient the way the app's stored strings need: whitespace in
//! the pattern matches any run of whitespace (including none), numbers may
//! have leading whitespace and need not be padded (`%H` takes one or two
//! digits, `%Y` up to four or any number after a sign), names are
//! case-insensitive and `%B`/`%A` also take abbreviations, `%.f` is
//! optional, and the whole text must be used. Seconds default to 0; a
//! 12-hour clock needs `%p`.

use core::fmt;

use crate::civil::{month_name, Date, DateTime, Time, Weekday, NANOS_PER_SEC};
use crate::offset::Offset;
use crate::zone::{Abbreviation, Zoned};
use crate::{ParseError, ParseErrorKind};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pad {
    None,
    Zero,
    Space,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Numeric {
    Year,
    YearMod100,
    Month,
    Day,
    Ordinal,
    Hour,
    Hour12,
    Minute,
    Second,
    Nanosecond,
    WeekdayFromMonday,
    DaysFromSunday,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fixed {
    ShortMonth,
    LongMonth,
    ShortWeekday,
    LongWeekday,
    UpperAmPm,
    LowerAmPm,
    /// `%.f`.
    Fraction,
    /// `%.3f` style (`dot`) and `%3f` style.
    FractionDigits {
        digits: usize,
        dot: bool,
    },
    ZoneName,
    Offset {
        colon: bool,
    },
}

#[derive(Clone, Copy)]
enum Item<'a> {
    Literal(&'a str),
    Space(&'a str),
    Numeric(Numeric, Pad),
    Fixed(Fixed),
    Error,
}

/// Splits a pattern into items. Composite specifiers expand in place.
struct Items<'a> {
    rest: &'a str,
    queue: [Option<Item<'static>>; 5],
}

impl<'a> Items<'a> {
    fn new(pattern: &'a str) -> Items<'a> {
        Items {
            rest: pattern,
            queue: [None; 5],
        }
    }

    fn expand(&mut self, items: &[Item<'static>]) -> Item<'a> {
        for (slot, item) in self.queue.iter_mut().zip(items.iter().skip(1)) {
            *slot = Some(*item);
        }
        items[0]
    }

    fn specifier(&mut self) -> Item<'a> {
        let mut chars = self.rest.chars();
        let mut next = || chars.next();
        let mut spec = next();
        let pad = match spec {
            Some('-') => Some(Pad::None),
            Some('_') => Some(Pad::Space),
            Some('0') => Some(Pad::Zero),
            _ => None,
        };
        if pad.is_some() {
            spec = next();
        }
        use Numeric as N;
        let item = match spec {
            Some('Y') => Item::Numeric(N::Year, Pad::Zero),
            Some('y') => Item::Numeric(N::YearMod100, Pad::Zero),
            Some('m') => Item::Numeric(N::Month, Pad::Zero),
            Some('d') => Item::Numeric(N::Day, Pad::Zero),
            Some('e') => Item::Numeric(N::Day, Pad::Space),
            Some('j') => Item::Numeric(N::Ordinal, Pad::Zero),
            Some('H') => Item::Numeric(N::Hour, Pad::Zero),
            Some('k') => Item::Numeric(N::Hour, Pad::Space),
            Some('I') => Item::Numeric(N::Hour12, Pad::Zero),
            Some('l') => Item::Numeric(N::Hour12, Pad::Space),
            Some('M') => Item::Numeric(N::Minute, Pad::Zero),
            Some('S') => Item::Numeric(N::Second, Pad::Zero),
            Some('f') => Item::Numeric(N::Nanosecond, Pad::Zero),
            Some('u') => Item::Numeric(N::WeekdayFromMonday, Pad::None),
            Some('w') => Item::Numeric(N::DaysFromSunday, Pad::None),
            Some('b' | 'h') => Item::Fixed(Fixed::ShortMonth),
            Some('B') => Item::Fixed(Fixed::LongMonth),
            Some('a') => Item::Fixed(Fixed::ShortWeekday),
            Some('A') => Item::Fixed(Fixed::LongWeekday),
            Some('p') => Item::Fixed(Fixed::UpperAmPm),
            Some('P') => Item::Fixed(Fixed::LowerAmPm),
            Some('Z') => Item::Fixed(Fixed::ZoneName),
            Some('z') => Item::Fixed(Fixed::Offset { colon: false }),
            Some(':') => match next() {
                Some('z') => Item::Fixed(Fixed::Offset { colon: true }),
                _ => Item::Error,
            },
            Some('.') => match next() {
                Some('f') => Item::Fixed(Fixed::Fraction),
                Some(digit @ ('3' | '6' | '9')) if next() == Some('f') => {
                    Item::Fixed(Fixed::FractionDigits {
                        digits: digit_count(digit),
                        dot: true,
                    })
                }
                _ => Item::Error,
            },
            Some(digit @ ('3' | '6' | '9')) if pad.is_none() && next() == Some('f') => {
                Item::Fixed(Fixed::FractionDigits {
                    digits: digit_count(digit),
                    dot: false,
                })
            }
            Some('F') => self.expand(&[
                Item::Numeric(N::Year, Pad::Zero),
                Item::Literal("-"),
                Item::Numeric(N::Month, Pad::Zero),
                Item::Literal("-"),
                Item::Numeric(N::Day, Pad::Zero),
            ]),
            Some('T') => self.expand(&[
                Item::Numeric(N::Hour, Pad::Zero),
                Item::Literal(":"),
                Item::Numeric(N::Minute, Pad::Zero),
                Item::Literal(":"),
                Item::Numeric(N::Second, Pad::Zero),
            ]),
            Some('R') => self.expand(&[
                Item::Numeric(N::Hour, Pad::Zero),
                Item::Literal(":"),
                Item::Numeric(N::Minute, Pad::Zero),
            ]),
            Some('D') => self.expand(&[
                Item::Numeric(N::Month, Pad::Zero),
                Item::Literal("/"),
                Item::Numeric(N::Day, Pad::Zero),
                Item::Literal("/"),
                Item::Numeric(N::YearMod100, Pad::Zero),
            ]),
            Some('%') => Item::Literal("%"),
            Some('n') => Item::Space("\n"),
            Some('t') => Item::Space("\t"),
            _ => Item::Error,
        };
        self.rest = chars.as_str();
        match (pad, item) {
            (None, item) => item,
            (Some(pad), Item::Numeric(kind, _)) => Item::Numeric(kind, pad),
            (Some(_), _) => Item::Error,
        }
    }
}

fn digit_count(digit: char) -> usize {
    match digit {
        '3' => 3,
        '6' => 6,
        _ => 9,
    }
}

impl<'a> Iterator for Items<'a> {
    type Item = Item<'a>;

    fn next(&mut self) -> Option<Item<'a>> {
        if let Some(slot) = self.queue.iter_mut().find(|slot| slot.is_some()) {
            return slot.take();
        }
        let first = self.rest.chars().next()?;
        if first == '%' {
            self.rest = &self.rest[1..];
            return Some(self.specifier());
        }
        let is_space = first.is_whitespace();
        let end = self
            .rest
            .char_indices()
            .find(|(_, c)| *c == '%' || c.is_whitespace() != is_space)
            .map_or(self.rest.len(), |(at, _)| at);
        let (head, rest) = self.rest.split_at(end);
        self.rest = rest;
        Some(if is_space {
            Item::Space(head)
        } else {
            Item::Literal(head)
        })
    }
}

/// The fields a value can format.
#[derive(Clone, Copy)]
pub(crate) struct Parts {
    date: Option<Date>,
    time: Option<Time>,
    zone: Option<(Offset, Abbreviation)>,
}

impl Parts {
    pub(crate) fn date(date: Date) -> Parts {
        Parts {
            date: Some(date),
            time: None,
            zone: None,
        }
    }

    pub(crate) fn time(time: Time) -> Parts {
        Parts {
            date: None,
            time: Some(time),
            zone: None,
        }
    }

    pub(crate) fn datetime(datetime: DateTime) -> Parts {
        Parts {
            date: Some(datetime.date()),
            time: Some(datetime.time()),
            zone: None,
        }
    }

    pub(crate) fn zoned(zoned: &Zoned) -> Parts {
        let local = zoned.datetime();
        Parts {
            date: Some(local.date()),
            time: Some(local.time()),
            zone: Some((zoned.offset(), zoned.abbreviation())),
        }
    }
}

/// A value and a pattern, formatted when displayed (`to_string`,
/// `format!`). Width and alignment flags apply to the whole result.
pub struct Formatted<'a> {
    parts: Parts,
    pattern: &'a str,
}

impl<'a> Formatted<'a> {
    pub(crate) fn new(parts: Parts, pattern: &'a str) -> Formatted<'a> {
        Formatted { parts, pattern }
    }
}

impl fmt::Display for Formatted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = String::with_capacity(self.pattern.len() + 16);
        write_pattern(&mut out, &self.parts, self.pattern)?;
        f.pad(&out)
    }
}

impl fmt::Debug for Formatted<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

/// `.123`, `.123456` or `.123456789` for a nonzero fraction, else nothing.
pub(crate) fn write_auto_fraction(out: &mut (impl fmt::Write + ?Sized), nanos: u32) -> fmt::Result {
    if nanos == 0 {
        Ok(())
    } else if nanos.is_multiple_of(1_000_000) {
        write!(out, ".{:03}", nanos / 1_000_000)
    } else if nanos.is_multiple_of(1000) {
        write!(out, ".{:06}", nanos / 1000)
    } else {
        write!(out, ".{nanos:09}")
    }
}

fn write_two(out: &mut String, value: u32, pad: Pad) -> fmt::Result {
    use fmt::Write as _;
    match (value / 10, pad) {
        (0, Pad::None) => write!(out, "{}", value % 10),
        (0, Pad::Space) => write!(out, " {}", value % 10),
        _ => write!(out, "{value:02}"),
    }
}

fn write_width(out: &mut String, value: i64, width: usize, pad: Pad, signed: bool) -> fmt::Result {
    use fmt::Write as _;
    match (signed, pad) {
        (true, Pad::None) => write!(out, "{value:+}"),
        (true, Pad::Zero) => write!(out, "{value:+0width$}", width = width + 1),
        (true, Pad::Space) => write!(out, "{value:+width$}", width = width + 1),
        (false, Pad::None) => write!(out, "{value}"),
        (false, Pad::Zero) => write!(out, "{value:0width$}"),
        (false, Pad::Space) => write!(out, "{value:width$}"),
    }
}

fn write_numeric(out: &mut String, parts: &Parts, kind: Numeric, pad: Pad) -> fmt::Result {
    use fmt::Write as _;
    let date = || parts.date.ok_or(fmt::Error);
    let time = || parts.time.ok_or(fmt::Error);
    match kind {
        Numeric::Year => {
            let year = date()?.year();
            if (1000..=9999).contains(&year) {
                write!(out, "{year}")
            } else {
                write_width(out, i64::from(year), 4, pad, !(0..10_000).contains(&year))
            }
        }
        Numeric::YearMod100 => {
            let year = date()?.year().rem_euclid(100);
            write_two(out, year.unsigned_abs(), pad)
        }
        Numeric::Month => write_two(out, date()?.month(), pad),
        Numeric::Day => write_two(out, date()?.day(), pad),
        Numeric::Ordinal => write_width(out, i64::from(date()?.ordinal()), 3, pad, false),
        Numeric::WeekdayFromMonday => write!(out, "{}", date()?.weekday().number_from_monday()),
        Numeric::DaysFromSunday => write!(out, "{}", date()?.weekday().num_days_from_sunday()),
        Numeric::Hour => write_two(out, time()?.hour(), pad),
        Numeric::Hour12 => write_two(out, time()?.hour12().1, pad),
        Numeric::Minute => write_two(out, time()?.minute(), pad),
        Numeric::Second => {
            let time = time()?;
            write_two(out, time.second() + time.nanosecond() / NANOS_PER_SEC, pad)
        }
        Numeric::Nanosecond => write_width(
            out,
            i64::from(time()?.nanosecond() % NANOS_PER_SEC),
            9,
            pad,
            false,
        ),
    }
}

fn write_fixed(out: &mut String, parts: &Parts, kind: Fixed) -> fmt::Result {
    use fmt::Write as _;
    let date = || parts.date.ok_or(fmt::Error);
    let time = || parts.time.ok_or(fmt::Error);
    let zone = || parts.zone.ok_or(fmt::Error);
    match kind {
        Fixed::ShortMonth => out.write_str(month_name(date()?.month()).get(..3).unwrap_or("")),
        Fixed::LongMonth => out.write_str(month_name(date()?.month())),
        Fixed::ShortWeekday => out.write_str(date()?.weekday().short_name()),
        Fixed::LongWeekday => out.write_str(date()?.weekday().name()),
        Fixed::UpperAmPm => out.write_str(if time()?.hour12().0 { "PM" } else { "AM" }),
        Fixed::LowerAmPm => out.write_str(if time()?.hour12().0 { "pm" } else { "am" }),
        Fixed::Fraction => write_auto_fraction(out, time()?.nanosecond() % NANOS_PER_SEC),
        Fixed::FractionDigits { digits, dot } => {
            let nanos = time()?.nanosecond() % NANOS_PER_SEC;
            if dot {
                out.write_char('.')?;
            }
            match digits {
                3 => write!(out, "{:03}", nanos / 1_000_000),
                6 => write!(out, "{:06}", nanos / 1000),
                _ => write!(out, "{nanos:09}"),
            }
        }
        Fixed::ZoneName => write!(out, "{}", zone()?.1),
        Fixed::Offset { colon } => zone()?.0.write_minutes(out, colon, false),
    }
}

fn write_pattern(out: &mut String, parts: &Parts, pattern: &str) -> fmt::Result {
    for item in Items::new(pattern) {
        match item {
            Item::Literal(text) | Item::Space(text) => out.push_str(text),
            Item::Numeric(kind, pad) => write_numeric(out, parts, kind, pad)?,
            Item::Fixed(kind) => write_fixed(out, parts, kind)?,
            Item::Error => return Err(fmt::Error),
        }
    }
    Ok(())
}

fn error(kind: ParseErrorKind) -> ParseError {
    ParseError::new(kind)
}

/// `min..=max` ASCII digits (more are left for the next item).
pub(crate) fn scan_number(text: &str, min: usize, max: usize) -> Result<(&str, i64), ParseError> {
    let bytes = text.as_bytes();
    if bytes.len() < min {
        return Err(error(ParseErrorKind::TooShort));
    }
    let mut value: i64 = 0;
    for (at, byte) in bytes.iter().take(max).enumerate() {
        if !byte.is_ascii_digit() {
            if at < min {
                return Err(error(ParseErrorKind::Invalid));
            }
            return Ok((&text[at..], value));
        }
        value = value
            .checked_mul(10)
            .and_then(|value| value.checked_add(i64::from(byte - b'0')))
            .ok_or(error(ParseErrorKind::OutOfRange))?;
    }
    Ok((&text[bytes.len().min(max)..], value))
}

/// 1..=9 fraction digits as nanoseconds; further digits are skipped.
pub(crate) fn scan_nanoseconds(text: &str) -> Result<(&str, u32), ParseError> {
    let (rest, value) = scan_number(text, 1, 9)?;
    let used = text.len() - rest.len();
    let scale = 10_i64.pow(u32::try_from(9 - used).unwrap_or(0));
    let nanos = u32::try_from(value * scale).map_err(|_| error(ParseErrorKind::OutOfRange))?;
    Ok((rest.trim_start_matches(|c: char| c.is_ascii_digit()), nanos))
}

fn scan_fixed_digits(text: &str, digits: usize) -> Result<(&str, u32), ParseError> {
    let (rest, value) = scan_number(text, digits, digits)?;
    let scale = 10_i64.pow(u32::try_from(9 - digits).unwrap_or(0));
    let nanos = u32::try_from(value * scale).map_err(|_| error(ParseErrorKind::OutOfRange))?;
    Ok((rest, nanos))
}

/// A name from `names` (first three letters, or with `long` the whole name
/// when it follows), case-insensitively; returns its index.
fn scan_name<'t>(
    text: &'t str,
    names: &[&str],
    long: bool,
) -> Result<(&'t str, usize), ParseError> {
    let Some(head) = text.get(..3) else {
        return Err(error(if text.len() < 3 {
            ParseErrorKind::TooShort
        } else {
            ParseErrorKind::Invalid
        }));
    };
    let index = names
        .iter()
        .position(|name| name[..3].eq_ignore_ascii_case(head))
        .ok_or(error(ParseErrorKind::Invalid))?;
    let mut rest = &text[3..];
    if long {
        let suffix = &names[index][3..];
        if rest
            .get(..suffix.len())
            .is_some_and(|tail| tail.eq_ignore_ascii_case(suffix))
        {
            rest = &rest[suffix.len()..];
        }
    }
    Ok((rest, index))
}

const LONG_MONTHS: [&str; 12] = [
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
const LONG_WEEKDAYS: [&str; 7] = [
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
    "Sunday",
];

/// Fields read by a parse, checked for consistency as they arrive.
#[derive(Clone, Default)]
pub(crate) struct Parsed {
    year: Option<i32>,
    year_mod_100: Option<i32>,
    month: Option<u32>,
    day: Option<u32>,
    ordinal: Option<u32>,
    weekday: Option<Weekday>,
    hour_div_12: Option<u32>,
    hour_mod_12: Option<u32>,
    minute: Option<u32>,
    second: Option<u32>,
    nanosecond: Option<u32>,
    offset: Option<i32>,
}

fn set<T: PartialEq>(field: &mut Option<T>, value: T) -> Result<(), ParseError> {
    match field {
        Some(old) if *old != value => Err(error(ParseErrorKind::Impossible)),
        _ => {
            *field = Some(value);
            Ok(())
        }
    }
}

fn in_range(value: i64, range: core::ops::RangeInclusive<i64>) -> Result<u32, ParseError> {
    if range.contains(&value) {
        u32::try_from(value).map_err(|_| error(ParseErrorKind::OutOfRange))
    } else {
        Err(error(ParseErrorKind::OutOfRange))
    }
}

impl Parsed {
    pub(crate) fn set_year(&mut self, value: i64) -> Result<(), ParseError> {
        let year = i32::try_from(value).map_err(|_| error(ParseErrorKind::OutOfRange))?;
        set(&mut self.year, year)
    }

    fn set_year_mod_100(&mut self, value: i64) -> Result<(), ParseError> {
        let year = i32::try_from(in_range(value, 0..=99)?).unwrap_or(0);
        set(&mut self.year_mod_100, year)
    }

    pub(crate) fn set_month(&mut self, value: i64) -> Result<(), ParseError> {
        let month = in_range(value, 1..=12)?;
        set(&mut self.month, month)
    }

    pub(crate) fn set_day(&mut self, value: i64) -> Result<(), ParseError> {
        let day = in_range(value, 1..=31)?;
        set(&mut self.day, day)
    }

    fn set_ordinal(&mut self, value: i64) -> Result<(), ParseError> {
        let ordinal = in_range(value, 1..=366)?;
        set(&mut self.ordinal, ordinal)
    }

    pub(crate) fn set_weekday(&mut self, weekday: Weekday) -> Result<(), ParseError> {
        set(&mut self.weekday, weekday)
    }

    pub(crate) fn set_hour(&mut self, value: i64) -> Result<(), ParseError> {
        let hour = in_range(value, 0..=23)?;
        set(&mut self.hour_div_12, hour / 12)?;
        set(&mut self.hour_mod_12, hour % 12)
    }

    fn set_hour12(&mut self, value: i64) -> Result<(), ParseError> {
        let hour = in_range(value, 1..=12)?;
        set(&mut self.hour_mod_12, hour % 12)
    }

    fn set_pm(&mut self, pm: bool) -> Result<(), ParseError> {
        set(&mut self.hour_div_12, u32::from(pm))
    }

    pub(crate) fn set_minute(&mut self, value: i64) -> Result<(), ParseError> {
        let minute = in_range(value, 0..=59)?;
        set(&mut self.minute, minute)
    }

    pub(crate) fn set_second(&mut self, value: i64) -> Result<(), ParseError> {
        let second = in_range(value, 0..=60)?;
        set(&mut self.second, second)
    }

    fn set_nanosecond(&mut self, value: u32) -> Result<(), ParseError> {
        if value >= NANOS_PER_SEC {
            return Err(error(ParseErrorKind::OutOfRange));
        }
        set(&mut self.nanosecond, value)
    }

    /// Parses `text` against the whole `pattern`, requiring all of it used.
    pub(crate) fn parse(text: &str, pattern: &str) -> Result<Parsed, ParseError> {
        let mut parsed = Parsed::default();
        let rest = parsed.consume(text, pattern)?;
        if rest.is_empty() {
            Ok(parsed)
        } else {
            Err(error(ParseErrorKind::TooLong))
        }
    }

    /// Reads `pattern` from the start of `text`; returns what is left.
    pub(crate) fn consume<'t>(
        &mut self,
        text: &'t str,
        pattern: &str,
    ) -> Result<&'t str, ParseError> {
        let mut rest = text;
        for item in Items::new(pattern) {
            rest = match item {
                Item::Literal(literal) => match rest.strip_prefix(literal) {
                    Some(after) => after,
                    None if rest.len() < literal.len() => {
                        return Err(error(ParseErrorKind::TooShort))
                    }
                    None => return Err(error(ParseErrorKind::Invalid)),
                },
                Item::Space(_) => rest.trim_start(),
                Item::Numeric(kind, _) => self.consume_numeric(rest.trim_start(), kind)?,
                Item::Fixed(kind) => self.consume_fixed(rest, kind)?,
                Item::Error => return Err(error(ParseErrorKind::BadFormat)),
            };
        }
        Ok(rest)
    }

    fn consume_numeric<'t>(&mut self, text: &'t str, kind: Numeric) -> Result<&'t str, ParseError> {
        if kind == Numeric::Year {
            let (rest, value) = if let Some(digits) = text.strip_prefix('-') {
                let (rest, value) = scan_number(digits, 1, usize::MAX)?;
                (rest, -value)
            } else if let Some(digits) = text.strip_prefix('+') {
                scan_number(digits, 1, usize::MAX)?
            } else {
                scan_number(text, 1, 4)?
            };
            self.set_year(value)?;
            return Ok(rest);
        }
        let width = match kind {
            Numeric::Ordinal => 3,
            Numeric::Nanosecond => 9,
            Numeric::WeekdayFromMonday | Numeric::DaysFromSunday => 1,
            _ => 2,
        };
        let (rest, value) = scan_number(text, 1, width)?;
        match kind {
            Numeric::Year | Numeric::YearMod100 => self.set_year_mod_100(value)?,
            Numeric::Month => self.set_month(value)?,
            Numeric::Day => self.set_day(value)?,
            Numeric::Ordinal => self.set_ordinal(value)?,
            Numeric::Hour => self.set_hour(value)?,
            Numeric::Hour12 => self.set_hour12(value)?,
            Numeric::Minute => self.set_minute(value)?,
            Numeric::Second => self.set_second(value)?,
            Numeric::Nanosecond => {
                let nanos = u32::try_from(value).map_err(|_| error(ParseErrorKind::OutOfRange))?;
                self.set_nanosecond(nanos)?;
            }
            Numeric::WeekdayFromMonday => {
                let day = in_range(value, 1..=7)?;
                self.set_weekday(Weekday::from_monday(day - 1))?;
            }
            Numeric::DaysFromSunday => {
                let day = in_range(value, 0..=6)?;
                self.set_weekday(Weekday::from_monday(day + 6))?;
            }
        }
        Ok(rest)
    }

    fn consume_fixed<'t>(&mut self, text: &'t str, kind: Fixed) -> Result<&'t str, ParseError> {
        Ok(match kind {
            Fixed::ShortMonth | Fixed::LongMonth => {
                let (rest, index) = scan_name(text, &LONG_MONTHS, kind == Fixed::LongMonth)?;
                self.set_month(i64::try_from(index).unwrap_or(0) + 1)?;
                rest
            }
            Fixed::ShortWeekday | Fixed::LongWeekday => {
                let (rest, index) = scan_name(text, &LONG_WEEKDAYS, kind == Fixed::LongWeekday)?;
                self.set_weekday(Weekday::ALL[index])?;
                rest
            }
            Fixed::UpperAmPm | Fixed::LowerAmPm => {
                let pm = match text.as_bytes() {
                    [first, second, ..] => match (first | 32, second | 32) {
                        (b'a', b'm') => false,
                        (b'p', b'm') => true,
                        _ => return Err(error(ParseErrorKind::Invalid)),
                    },
                    _ => return Err(error(ParseErrorKind::TooShort)),
                };
                self.set_pm(pm)?;
                &text[2..]
            }
            Fixed::Fraction => match text.strip_prefix('.') {
                Some(digits) => {
                    let (rest, nanos) = scan_nanoseconds(digits)?;
                    self.set_nanosecond(nanos)?;
                    rest
                }
                None => text,
            },
            Fixed::FractionDigits { digits, dot: true } => match text.strip_prefix('.') {
                Some(after) => {
                    let (rest, nanos) = scan_fixed_digits(after, digits)?;
                    self.set_nanosecond(nanos)?;
                    rest
                }
                None => text,
            },
            Fixed::FractionDigits { digits, dot: false } => {
                if text.len() < digits {
                    return Err(error(ParseErrorKind::TooShort));
                }
                let (rest, nanos) = scan_fixed_digits(text, digits)?;
                self.set_nanosecond(nanos)?;
                rest
            }
            Fixed::ZoneName => text.trim_start_matches(|c: char| !c.is_whitespace()),
            Fixed::Offset { .. } => {
                let (rest, offset) = crate::rfc::scan_offset(
                    text.trim_start(),
                    |text| Ok(text.trim_start_matches(|c: char| c == ':' || c.is_whitespace())),
                    false,
                    true,
                )?;
                set(&mut self.offset, offset)?;
                rest
            }
        })
    }

    fn resolved_year(&self) -> Result<Option<i32>, ParseError> {
        match (self.year, self.year_mod_100) {
            (year, None) => Ok(year),
            (Some(year), Some(modulo)) => {
                if year < 0 || year % 100 != modulo {
                    Err(error(ParseErrorKind::Impossible))
                } else {
                    Ok(Some(year))
                }
            }
            (None, Some(modulo)) => Ok(Some(modulo + if modulo < 70 { 2000 } else { 1900 })),
        }
    }

    pub(crate) fn to_date(&self) -> Result<Date, ParseError> {
        let Some(year) = self.resolved_year()? else {
            return Err(error(ParseErrorKind::NotEnough));
        };
        let date = match (self.month, self.day, self.ordinal) {
            (Some(month), Some(day), _) => {
                Date::new(year, month, day).ok_or(error(ParseErrorKind::OutOfRange))?
            }
            (_, _, Some(ordinal)) => Date::new(year, 1, 1)
                .and_then(|first| first.add_days(i64::from(ordinal) - 1))
                .filter(|date| date.year() == year)
                .ok_or(error(ParseErrorKind::OutOfRange))?,
            _ => return Err(error(ParseErrorKind::NotEnough)),
        };
        let consistent = self.month.is_none_or(|month| month == date.month())
            && self.day.is_none_or(|day| day == date.day())
            && self.ordinal.is_none_or(|ordinal| ordinal == date.ordinal())
            && self.weekday.is_none_or(|weekday| weekday == date.weekday());
        if consistent {
            Ok(date)
        } else {
            Err(error(ParseErrorKind::Impossible))
        }
    }

    pub(crate) fn to_time(&self) -> Result<Time, ParseError> {
        let hour_div_12 = self.hour_div_12.ok_or(error(ParseErrorKind::NotEnough))?;
        let hour_mod_12 = self.hour_mod_12.ok_or(error(ParseErrorKind::NotEnough))?;
        let minute = self.minute.ok_or(error(ParseErrorKind::NotEnough))?;
        let (second, leap) = match self.second.unwrap_or(0) {
            60 => (59, NANOS_PER_SEC),
            second => (second, 0),
        };
        let nanos = match self.nanosecond {
            Some(_) if self.second.is_none() => return Err(error(ParseErrorKind::NotEnough)),
            Some(nanos) => nanos,
            None => 0,
        };
        Time::from_hms_nano(hour_div_12 * 12 + hour_mod_12, minute, second, leap + nanos)
            .ok_or(error(ParseErrorKind::OutOfRange))
    }

    pub(crate) fn to_datetime(&self) -> Result<DateTime, ParseError> {
        let date = self.to_date();
        let time = self.to_time();
        Ok(date?.at(time?))
    }
}

pub(crate) fn parse_date_str(text: &str) -> Result<Date, ParseError> {
    Parsed::parse(text, "%Y -%m -%d ")?.to_date()
}

pub(crate) fn parse_datetime_str(text: &str) -> Result<DateTime, ParseError> {
    Parsed::parse(text, "%Y -%m -%d T%H :%M :%S%.f ")?.to_datetime()
}

pub(crate) fn parse_time_str(text: &str) -> Result<Time, ParseError> {
    let mut parsed = Parsed::default();
    let rest = parsed.consume(text, "%H :%M")?;
    // Seconds are optional: a failed attempt leaves the text as it was.
    let mut with_seconds = parsed.clone();
    let rest = match with_seconds.consume(rest, " :%S%.f ") {
        Ok(after) => {
            parsed = with_seconds;
            after
        }
        Err(_) => rest,
    };
    if !rest.trim_start().is_empty() {
        return Err(error(ParseErrorKind::TooLong));
    }
    parsed.to_time()
}
