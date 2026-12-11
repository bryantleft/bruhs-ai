//! RFC 3339 and RFC 2822 timestamps.
//!
//! [`Zoned::parse_rfc3339`] takes `YYYY-MM-DDTHH:MM:SS[.fraction](Z|±HH:MM)`
//! exactly: four-digit years, two-digit fields, `T`, `t` or a space between
//! date and time, `Z` or `z`, any number of fraction digits (beyond nine
//! ignored), offsets up to ±23:59 (`-00:00` is UTC; U+2212 MINUS SIGN is
//! accepted for `-`), and second 60 as a leap second.
//!
//! [`Timestamp`](crate::Timestamp)'s `FromStr` is the lenient form the app stores: unpadded
//! numbers, spaces between parts, signed years, and `UTC` or offsets without
//! a colon.

use core::fmt;

use crate::civil::{Date, DateTime, Time, NANOS_PER_SEC};
use crate::fmt::{scan_nanoseconds, scan_number, write_auto_fraction, Parsed};
use crate::offset::Offset;
use crate::zone::{Zone, Zoned};
use crate::{ParseError, ParseErrorKind};

/// How many fraction digits an RFC 3339 string carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    /// None.
    Seconds,
    /// Always 3.
    Millis,
    /// Always 6.
    Micros,
    /// Always 9.
    Nanos,
    /// 0, 3, 6 or 9: the fewest that keep every nonzero digit.
    Auto,
}

pub(crate) fn write_rfc3339(
    out: &mut (impl fmt::Write + ?Sized),
    local: DateTime,
    offset: Offset,
    precision: Precision,
    zulu: bool,
) -> fmt::Result {
    let year = local.year();
    if (0..=9999).contains(&year) {
        write!(out, "{year:04}")?;
    } else {
        write!(out, "{year:+05}")?;
    }
    let (second, nanos) = if local.nanosecond() >= NANOS_PER_SEC {
        (local.second() + 1, local.nanosecond() - NANOS_PER_SEC)
    } else {
        (local.second(), local.nanosecond())
    };
    write!(
        out,
        "-{:02}-{:02}T{:02}:{:02}:{second:02}",
        local.month(),
        local.day(),
        local.hour(),
        local.minute()
    )?;
    match precision {
        Precision::Seconds => {}
        Precision::Millis => write!(out, ".{:03}", nanos / 1_000_000)?,
        Precision::Micros => write!(out, ".{:06}", nanos / 1000)?,
        Precision::Nanos => write!(out, ".{nanos:09}")?,
        Precision::Auto => write_auto_fraction(out, nanos)?,
    }
    offset.write_minutes(out, true, zulu)
}

fn error(kind: ParseErrorKind) -> ParseError {
    ParseError::new(kind)
}

fn digit(bytes: &[u8], at: usize) -> Result<u32, ParseError> {
    match bytes.get(at) {
        Some(byte) if byte.is_ascii_digit() => Ok(u32::from(byte - b'0')),
        _ => Err(error(ParseErrorKind::Invalid)),
    }
}

fn expect_byte(bytes: &[u8], at: usize, wanted: &[u8]) -> Result<(), ParseError> {
    match bytes.get(at) {
        Some(byte) if wanted.contains(byte) => Ok(()),
        _ => Err(error(ParseErrorKind::Invalid)),
    }
}

/// `±HH<sep>MM` or (with `zulu`) `Z`/`z`, as seconds east, and the rest.
/// `separator` consumes whatever may sit between hours and minutes.
pub(crate) fn scan_offset<'a>(
    text: &'a str,
    separator: impl Fn(&'a str) -> Result<&'a str, ParseError>,
    zulu: bool,
    minus_sign: bool,
) -> Result<(&'a str, i32), ParseError> {
    if zulu {
        if let Some(rest) = text.strip_prefix(['Z', 'z']) {
            return Ok((rest, 0));
        }
    }
    let (negative, rest) = if let Some(rest) = text.strip_prefix('+') {
        (false, rest)
    } else if let Some(rest) = text.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = text.strip_prefix('\u{2212}') {
        if !minus_sign {
            return Err(error(ParseErrorKind::Invalid));
        }
        (true, rest)
    } else if text.is_empty() {
        return Err(error(ParseErrorKind::TooShort));
    } else {
        return Err(error(ParseErrorKind::Invalid));
    };
    let two = |text: &str| -> Result<(u8, u8), ParseError> {
        match text.as_bytes() {
            [first, second, ..] => Ok((*first, *second)),
            _ => Err(error(ParseErrorKind::TooShort)),
        }
    };
    let hours = match two(rest)? {
        (tens @ b'0'..=b'9', ones @ b'0'..=b'9') => i32::from((tens - b'0') * 10 + (ones - b'0')),
        _ => return Err(error(ParseErrorKind::Invalid)),
    };
    let rest = separator(&rest[2..])?;
    let minutes = match two(rest)? {
        (tens @ b'0'..=b'5', ones @ b'0'..=b'9') => i32::from((tens - b'0') * 10 + (ones - b'0')),
        (b'6'..=b'9', b'0'..=b'9') => return Err(error(ParseErrorKind::OutOfRange)),
        _ => return Err(error(ParseErrorKind::Invalid)),
    };
    let seconds = hours * 3600 + minutes * 60;
    Ok((&rest[2..], if negative { -seconds } else { seconds }))
}

/// The instant `local` names at `offset`, or out of range.
pub(crate) fn at_offset(local: DateTime, offset_seconds: i32) -> Result<Zoned, ParseError> {
    let offset = Offset::from_seconds(offset_seconds).ok_or(error(ParseErrorKind::OutOfRange))?;
    Zone::fixed(offset)
        .resolve(local)
        .single()
        .ok_or(error(ParseErrorKind::Impossible))
}

pub(crate) fn parse_rfc3339(text: &str) -> Result<Zoned, ParseError> {
    let bytes = text.as_bytes();
    if bytes.len() < 19 {
        return Err(error(ParseErrorKind::TooShort));
    }
    let year =
        digit(bytes, 0)? * 1000 + digit(bytes, 1)? * 100 + digit(bytes, 2)? * 10 + digit(bytes, 3)?;
    expect_byte(bytes, 4, b"-")?;
    let month = digit(bytes, 5)? * 10 + digit(bytes, 6)?;
    expect_byte(bytes, 7, b"-")?;
    let day = digit(bytes, 8)? * 10 + digit(bytes, 9)?;
    let date = Date::new(i32::try_from(year).unwrap_or(0), month, day)
        .ok_or(error(ParseErrorKind::OutOfRange))?;
    expect_byte(bytes, 10, b"Tt ")?;
    let hour = digit(bytes, 11)? * 10 + digit(bytes, 12)?;
    expect_byte(bytes, 13, b":")?;
    let minute = digit(bytes, 14)? * 10 + digit(bytes, 15)?;
    expect_byte(bytes, 16, b":")?;
    let second = digit(bytes, 17)? * 10 + digit(bytes, 18)?;
    let (second, leap) = if second == 60 {
        (59, NANOS_PER_SEC)
    } else {
        (second, 0)
    };
    let (rest, fraction) = if bytes.get(19) == Some(&b'.') {
        scan_nanoseconds(&text[20..])?
    } else {
        (&text[19..], 0)
    };
    let time = Time::from_hms_nano(hour, minute, second, leap + fraction)
        .ok_or(error(ParseErrorKind::OutOfRange))?;
    let (rest, offset) = scan_offset(
        rest,
        |rest| {
            rest.strip_prefix(':').ok_or_else(|| {
                error(if rest.is_empty() {
                    ParseErrorKind::TooShort
                } else {
                    ParseErrorKind::Invalid
                })
            })
        },
        true,
        true,
    )?;
    if !rest.is_empty() {
        return Err(error(ParseErrorKind::TooLong));
    }
    at_offset(date.at(time), offset)
}

/// Spaces and colons between offset hours and minutes.
fn colons_or_spaces(text: &str) -> Result<&str, ParseError> {
    Ok(text.trim_start_matches(|c: char| c == ':' || c.is_whitespace()))
}

pub(crate) fn parse_relaxed(text: &str) -> Result<Zoned, ParseError> {
    let mut parsed = Parsed::default();
    let rest = parsed.consume(text, "%Y -%m -%d")?;
    let rest = match rest.as_bytes().first() {
        Some(b't' | b'T' | b' ') => &rest[1..],
        Some(_) => return Err(error(ParseErrorKind::Invalid)),
        None => return Err(error(ParseErrorKind::TooShort)),
    };
    let rest = parsed.consume(rest, "%H :%M :%S%.f ")?;
    let rest = rest.trim_start();
    let (rest, offset) = if rest.len() >= 3 && rest.as_bytes()[..3].eq_ignore_ascii_case(b"UTC") {
        (&rest[3..], 0)
    } else {
        scan_offset(rest, colons_or_spaces, true, true)?
    };
    if !rest.trim_start().is_empty() {
        return Err(error(ParseErrorKind::TooLong));
    }
    at_offset(parsed.to_datetime()?, offset)
}

fn short_name<'a>(text: &'a str, names: &[&str]) -> Option<(&'a str, usize)> {
    let head = text.get(..3)?;
    let index = names.iter().position(|name| {
        name.get(..3)
            .is_some_and(|name| name.eq_ignore_ascii_case(head))
    })?;
    Some((&text[3..], index))
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];
const WEEKDAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];

/// One or more whitespace characters.
fn space(text: &str) -> Result<&str, ParseError> {
    let rest = text.trim_start();
    if rest.len() < text.len() {
        Ok(rest)
    } else if text.is_empty() {
        Err(error(ParseErrorKind::TooShort))
    } else {
        Err(error(ParseErrorKind::Invalid))
    }
}

/// An RFC 2822 zone: `±HHMM`, `UT`/`GMT`/`Z`, the North American names, or a
/// military letter (read as UTC, as RFC 2822 recommends).
fn zone_2822(text: &str) -> Result<(&str, i32), ParseError> {
    let letters = text
        .bytes()
        .position(|byte| !byte.is_ascii_alphabetic())
        .unwrap_or(text.len());
    if letters == 0 {
        return scan_offset(text, Ok, false, false);
    }
    let (name, rest) = text.split_at(letters);
    let hours = |hours: i32| Ok((rest, hours * 3600));
    let named = |candidates: &[&str]| candidates.iter().any(|c| c.eq_ignore_ascii_case(name));
    if named(&["gmt", "ut", "z"]) {
        hours(0)
    } else if named(&["edt"]) {
        hours(-4)
    } else if named(&["est", "cdt"]) {
        hours(-5)
    } else if named(&["cst", "mdt"]) {
        hours(-6)
    } else if named(&["mst", "pdt"]) {
        hours(-7)
    } else if named(&["pst"]) {
        hours(-8)
    } else if name.len() == 1 && !name.eq_ignore_ascii_case("j") {
        Ok((rest, 0))
    } else {
        Err(error(ParseErrorKind::Invalid))
    }
}

/// A parenthesized comment (nesting and `\` escapes allowed) after spaces.
fn comment_2822(text: &str) -> Option<&str> {
    let text = text.trim_start();
    let mut bytes = text.bytes().enumerate();
    if bytes.next()?.1 != b'(' {
        return None;
    }
    let mut depth = 1_usize;
    let mut escaped = false;
    for (at, byte) in bytes {
        if escaped {
            escaped = false;
            continue;
        }
        match byte {
            b'\\' => escaped = true,
            b'(' => depth += 1,
            b')' if depth == 1 => return Some(&text[at + 1..]),
            b')' => depth -= 1,
            _ => {}
        }
    }
    None
}

pub(crate) fn parse_rfc2822(text: &str) -> Result<Zoned, ParseError> {
    let mut parsed = Parsed::default();
    let mut rest = text.trim_start();
    if let Some((after, weekday)) = short_name(rest, &WEEKDAYS) {
        rest = after
            .strip_prefix(',')
            .ok_or(error(ParseErrorKind::Invalid))?;
        parsed.set_weekday(crate::civil::Weekday::ALL[weekday])?;
    }
    rest = rest.trim_start();
    let (after, day) = scan_number(rest, 1, 2)?;
    parsed.set_day(day)?;
    rest = space(after)?;
    let (after, month) = short_name(rest, &MONTHS).ok_or_else(|| {
        error(if rest.len() < 3 {
            ParseErrorKind::TooShort
        } else {
            ParseErrorKind::Invalid
        })
    })?;
    parsed.set_month(i64::try_from(month).unwrap_or(0) + 1)?;
    rest = space(after)?;
    let (after, year) = scan_number(rest, 2, usize::MAX)?;
    let year = match (rest.len() - after.len(), year) {
        (2, 0..=49) => year + 2000,
        (2, 50..=99) | (3, _) => year + 1900,
        _ => year,
    };
    parsed.set_year(year)?;
    rest = space(after)?;
    let (after, hour) = scan_number(rest, 2, 2)?;
    parsed.set_hour(hour)?;
    rest = after
        .trim_start()
        .strip_prefix(':')
        .ok_or(error(ParseErrorKind::Invalid))?
        .trim_start();
    let (after, minute) = scan_number(rest, 2, 2)?;
    parsed.set_minute(minute)?;
    rest = after;
    if let Some(after) = rest.trim_start().strip_prefix(':') {
        let (after, second) = scan_number(after, 2, 2)?;
        parsed.set_second(second)?;
        rest = after;
    }
    rest = space(rest)?;
    let (after, offset) = zone_2822(rest)?;
    rest = after;
    while let Some(after) = comment_2822(rest) {
        rest = after;
    }
    if !rest.is_empty() {
        return Err(error(ParseErrorKind::TooLong));
    }
    at_offset(parsed.to_datetime()?, offset)
}
