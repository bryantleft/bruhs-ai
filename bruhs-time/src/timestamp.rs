//! [`Timestamp`]: an instant on the UTC time line.

use core::fmt;
use core::ops::{Add, AddAssign, Sub, SubAssign};
use core::str::FromStr;

use crate::civil::{
    days_from_civil, Date, DateTime, MAX_YEAR, MIN_YEAR, NANOS_PER_SEC, SECS_PER_DAY,
};
use crate::fmt::{Formatted, Parts};
use crate::offset::Offset;
use crate::rfc::Precision;
use crate::span::Span;
use crate::zone::{Zone, Zoned};
use crate::ParseError;

const MIN_SECS: i64 = days_from_civil(MIN_YEAR as i64, 1, 1) * SECS_PER_DAY;
const MAX_SECS: i64 = days_from_civil(MAX_YEAR as i64, 12, 31) * SECS_PER_DAY + SECS_PER_DAY - 1;

/// An instant: seconds and nanoseconds since 1970-01-01T00:00:00Z, ignoring
/// leap seconds, covering the years of [`Date`].
///
/// An instant parsed from a leap second (`…T23:59:60Z`) keeps second 59
/// with 1e9 or more nanoseconds, so it orders and prints as that leap second
/// while [`Timestamp::as_millis`] reads the next second.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp {
    secs: i64,
    nanos: u32,
}

impl Timestamp {
    /// 1970-01-01T00:00:00Z.
    pub const UNIX_EPOCH: Timestamp = Timestamp { secs: 0, nanos: 0 };
    /// The first instant of [`Date::MIN`].
    pub const MIN: Timestamp = Timestamp {
        secs: MIN_SECS,
        nanos: 0,
    };
    /// The last nanosecond of [`Date::MAX`].
    pub const MAX: Timestamp = Timestamp {
        secs: MAX_SECS,
        nanos: NANOS_PER_SEC - 1,
    };

    /// The system clock. Before 1970 is fine (negative seconds).
    ///
    /// Like [`std::time::SystemTime::now`], this panics on
    /// `wasm32-unknown-unknown`, which has no clock without JavaScript.
    pub fn now() -> Timestamp {
        use std::time::{SystemTime, UNIX_EPOCH};
        let (negative, since) = match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(since) => (false, since),
            Err(before) => (true, before.duration()),
        };
        let secs = i64::try_from(since.as_secs()).unwrap_or(i64::MAX);
        let nanos = since.subsec_nanos();
        let instant = if !negative {
            Timestamp { secs, nanos }
        } else if nanos == 0 {
            Timestamp { secs: -secs, nanos }
        } else {
            Timestamp {
                secs: -secs - 1,
                nanos: NANOS_PER_SEC - nanos,
            }
        };
        instant.clamp(Timestamp::MIN, Timestamp::MAX)
    }

    /// `secs` plus `nanos`, or `None` out of range. `nanos` of 1e9 or more
    /// marks a leap second and needs a second ending in :59.
    pub const fn from_parts(secs: i64, nanos: u32) -> Option<Timestamp> {
        if secs < MIN_SECS || secs > MAX_SECS || nanos >= 2 * NANOS_PER_SEC {
            return None;
        }
        if nanos >= NANOS_PER_SEC && secs.rem_euclid(60) != 59 {
            return None;
        }
        Some(Timestamp { secs, nanos })
    }

    pub(crate) const fn from_parts_unchecked(secs: i64, nanos: u32) -> Timestamp {
        Timestamp { secs, nanos }
    }

    /// Seconds since the Unix epoch, or `None` out of range.
    pub const fn from_secs(secs: i64) -> Option<Timestamp> {
        Timestamp::from_parts(secs, 0)
    }

    /// Milliseconds since the Unix epoch, or `None` out of range.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "rem_euclid(1000) is 0..=999"
    )]
    pub const fn from_millis(millis: i64) -> Option<Timestamp> {
        let secs = millis.div_euclid(1000);
        let nanos = millis.rem_euclid(1000) as u32 * 1_000_000;
        Timestamp::from_parts(secs, nanos)
    }

    /// Whole seconds since the Unix epoch (floor).
    pub const fn as_secs(self) -> i64 {
        self.secs
    }

    /// Milliseconds since the Unix epoch (floor).
    pub const fn as_millis(self) -> i64 {
        self.secs * 1000 + (self.nanos / 1_000_000) as i64
    }

    /// Nanoseconds past [`Timestamp::as_secs`]; 1e9 or more in a leap second.
    pub const fn subsec_nanos(self) -> u32 {
        self.nanos
    }

    /// The instant in `zone`.
    pub fn to_zone(self, zone: &Zone) -> Zoned {
        Zoned::new(self, *zone)
    }

    /// The instant in the machine's zone.
    pub fn to_local(self) -> Zoned {
        Zoned::new(self, Zone::local())
    }

    /// The instant at a fixed offset.
    pub fn to_offset(self, offset: Offset) -> Zoned {
        Zoned::new(self, Zone::fixed(offset))
    }

    /// The UTC wall time.
    pub fn datetime(self) -> DateTime {
        DateTime::from_unix_secs(self.secs, self.nanos)
    }

    /// The UTC date.
    pub fn date(self) -> Date {
        self.datetime().date()
    }

    pub fn checked_add(self, span: Span) -> Option<Timestamp> {
        let total = self.total_nanos().checked_add(span.as_nanos())?;
        Timestamp::from_total_nanos(total)
    }

    pub fn checked_sub(self, span: Span) -> Option<Timestamp> {
        self.checked_add(span.checked_neg()?)
    }

    pub(crate) fn total_nanos(self) -> i128 {
        i128::from(self.secs) * i128::from(NANOS_PER_SEC) + i128::from(self.nanos)
    }

    pub(crate) fn from_total_nanos(total: i128) -> Option<Timestamp> {
        let secs = i64::try_from(total.div_euclid(i128::from(NANOS_PER_SEC))).ok()?;
        let nanos = u32::try_from(total.rem_euclid(i128::from(NANOS_PER_SEC))).ok()?;
        Timestamp::from_parts(secs, nanos)
    }

    /// The span from `earlier` to this instant (negative when it is later).
    pub fn duration_since(self, earlier: Timestamp) -> Span {
        Span::from_nanos_saturating(self.total_nanos() - earlier.total_nanos())
    }

    /// Formats the UTC wall time with a strftime-style `pattern`; `%Z` is
    /// `UTC`. See [`crate::fmt`].
    pub fn format<'a>(&self, pattern: &'a str) -> Formatted<'a> {
        Formatted::new(Parts::zoned(&self.to_zone(&Zone::UTC)), pattern)
    }

    /// RFC 3339 with a `+00:00` offset and as many fraction digits as needed
    /// (0, 3, 6 or 9).
    pub fn to_rfc3339(self) -> String {
        self.to_zone(&Zone::UTC).to_rfc3339()
    }

    /// RFC 3339 with chosen fraction digits, and `Z` instead of `+00:00` when
    /// `zulu` is set.
    pub fn to_rfc3339_with(self, precision: Precision, zulu: bool) -> String {
        self.to_zone(&Zone::UTC).to_rfc3339_with(precision, zulu)
    }

    /// Parses an RFC 3339 timestamp with any offset; see
    /// [`Zoned::parse_rfc3339`].
    pub fn parse_rfc3339(text: &str) -> Result<Timestamp, ParseError> {
        Ok(Zoned::parse_rfc3339(text)?.timestamp())
    }
}

/// Panics out of range.
impl Add<Span> for Timestamp {
    type Output = Timestamp;

    fn add(self, span: Span) -> Timestamp {
        self.checked_add(span)
            .unwrap_or_else(|| panic!("`Timestamp + Span` out of range"))
    }
}

/// Panics out of range.
impl Sub<Span> for Timestamp {
    type Output = Timestamp;

    fn sub(self, span: Span) -> Timestamp {
        self.checked_sub(span)
            .unwrap_or_else(|| panic!("`Timestamp - Span` out of range"))
    }
}

impl AddAssign<Span> for Timestamp {
    fn add_assign(&mut self, span: Span) {
        *self = *self + span;
    }
}

impl SubAssign<Span> for Timestamp {
    fn sub_assign(&mut self, span: Span) {
        *self = *self - span;
    }
}

impl Sub for Timestamp {
    type Output = Span;

    fn sub(self, other: Timestamp) -> Span {
        self.duration_since(other)
    }
}

/// `2026-11-17 09:30:00 UTC`.
impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} UTC", self.datetime())
    }
}

/// `2026-11-17T09:30:00Z`.
impl fmt::Debug for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}Z", self.datetime())
    }
}

/// Lenient RFC 3339: a space may replace `T`, numbers may be unpadded,
/// spaces may separate parts, and `UTC` may replace the offset.
impl FromStr for Timestamp {
    type Err = ParseError;

    fn from_str(text: &str) -> Result<Timestamp, ParseError> {
        Ok(crate::rfc::parse_relaxed(text)?.timestamp())
    }
}
