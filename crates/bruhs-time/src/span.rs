//! [`Span`]: a signed length of time.

use core::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

const NANOS_PER_MILLI: i128 = 1_000_000;
const NANOS_PER_SEC: i128 = 1_000_000_000;
/// `i64::MAX` milliseconds, the same bound chrono's `TimeDelta` had, so
/// every span the app computed before still fits.
const MAX_NANOS: i128 = i64::MAX as i128 * NANOS_PER_MILLI;

/// A signed length of time with nanosecond precision, up to `i64::MAX`
/// milliseconds either way.
///
/// The `num_*` accessors truncate toward zero, so `Span::minutes(-90)` is
/// `-1` hours.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct Span {
    nanos: i128,
}

impl Span {
    pub const ZERO: Span = Span { nanos: 0 };
    pub const MAX: Span = Span { nanos: MAX_NANOS };
    pub const MIN: Span = Span { nanos: -MAX_NANOS };

    const fn from_nanos_checked(nanos: i128) -> Option<Span> {
        if nanos < -MAX_NANOS || nanos > MAX_NANOS {
            None
        } else {
            Some(Span { nanos })
        }
    }

    pub(crate) fn from_nanos_saturating(nanos: i128) -> Span {
        Span {
            nanos: nanos.clamp(-MAX_NANOS, MAX_NANOS),
        }
    }

    const fn scaled(count: i64, unit: i128) -> Option<Span> {
        match (count as i128).checked_mul(unit) {
            Some(nanos) => Span::from_nanos_checked(nanos),
            None => None,
        }
    }

    const fn expect_in_range(span: Option<Span>, what: &str) -> Span {
        match span {
            Some(span) => span,
            None => panic!("{}", what),
        }
    }

    pub const fn try_weeks(weeks: i64) -> Option<Span> {
        Span::scaled(weeks, 7 * 86_400 * NANOS_PER_SEC)
    }

    pub const fn try_days(days: i64) -> Option<Span> {
        Span::scaled(days, 86_400 * NANOS_PER_SEC)
    }

    pub const fn try_hours(hours: i64) -> Option<Span> {
        Span::scaled(hours, 3600 * NANOS_PER_SEC)
    }

    pub const fn try_minutes(minutes: i64) -> Option<Span> {
        Span::scaled(minutes, 60 * NANOS_PER_SEC)
    }

    pub const fn try_seconds(seconds: i64) -> Option<Span> {
        Span::scaled(seconds, NANOS_PER_SEC)
    }

    /// `weeks` weeks; panics beyond the range.
    pub const fn weeks(weeks: i64) -> Span {
        Span::expect_in_range(Span::try_weeks(weeks), "Span::weeks out of range")
    }

    /// `days` days of 24 hours; panics beyond the range.
    pub const fn days(days: i64) -> Span {
        Span::expect_in_range(Span::try_days(days), "Span::days out of range")
    }

    /// Panics beyond the range.
    pub const fn hours(hours: i64) -> Span {
        Span::expect_in_range(Span::try_hours(hours), "Span::hours out of range")
    }

    /// Panics beyond the range.
    pub const fn minutes(minutes: i64) -> Span {
        Span::expect_in_range(Span::try_minutes(minutes), "Span::minutes out of range")
    }

    /// Panics beyond the range.
    pub const fn seconds(seconds: i64) -> Span {
        Span::expect_in_range(Span::try_seconds(seconds), "Span::seconds out of range")
    }

    /// Any `i64` count of milliseconds fits.
    pub const fn milliseconds(millis: i64) -> Span {
        Span {
            nanos: millis as i128 * NANOS_PER_MILLI,
        }
    }

    pub const fn microseconds(micros: i64) -> Span {
        Span {
            nanos: micros as i128 * 1000,
        }
    }

    pub const fn nanoseconds(nanos: i64) -> Span {
        Span {
            nanos: nanos as i128,
        }
    }

    /// The whole span in nanoseconds.
    pub const fn as_nanos(self) -> i128 {
        self.nanos
    }

    fn truncated(self, unit: i128) -> i64 {
        // In range by construction: |nanos| <= i64::MAX ms.
        i64::try_from(self.nanos / unit).unwrap_or(if self.nanos < 0 { i64::MIN } else { i64::MAX })
    }

    pub fn num_weeks(self) -> i64 {
        self.truncated(7 * 86_400 * NANOS_PER_SEC)
    }

    pub fn num_days(self) -> i64 {
        self.truncated(86_400 * NANOS_PER_SEC)
    }

    pub fn num_hours(self) -> i64 {
        self.truncated(3600 * NANOS_PER_SEC)
    }

    pub fn num_minutes(self) -> i64 {
        self.truncated(60 * NANOS_PER_SEC)
    }

    pub fn num_seconds(self) -> i64 {
        self.truncated(NANOS_PER_SEC)
    }

    pub fn num_milliseconds(self) -> i64 {
        self.truncated(NANOS_PER_MILLI)
    }

    pub const fn is_zero(self) -> bool {
        self.nanos == 0
    }

    pub const fn is_negative(self) -> bool {
        self.nanos < 0
    }

    pub const fn abs(self) -> Span {
        Span {
            nanos: self.nanos.abs(),
        }
    }

    pub const fn checked_add(self, other: Span) -> Option<Span> {
        Span::from_nanos_checked(self.nanos + other.nanos)
    }

    pub const fn checked_sub(self, other: Span) -> Option<Span> {
        Span::from_nanos_checked(self.nanos - other.nanos)
    }

    pub const fn checked_neg(self) -> Option<Span> {
        Some(Span { nanos: -self.nanos })
    }

    pub fn checked_mul(self, factor: i64) -> Option<Span> {
        Span::from_nanos_checked(self.nanos.checked_mul(i128::from(factor))?)
    }

    /// The span as a [`std::time::Duration`], or `None` when negative.
    pub fn to_std(self) -> Option<core::time::Duration> {
        let secs = u64::try_from(self.nanos / NANOS_PER_SEC).ok()?;
        let nanos = u32::try_from(self.nanos % NANOS_PER_SEC).ok()?;
        Some(core::time::Duration::new(secs, nanos))
    }

    /// `None` when the duration is beyond the range.
    pub fn from_std(duration: core::time::Duration) -> Option<Span> {
        Span::from_nanos_checked(i128::try_from(duration.as_nanos()).ok()?)
    }
}

impl Neg for Span {
    type Output = Span;

    fn neg(self) -> Span {
        Span { nanos: -self.nanos }
    }
}

/// Panics beyond the range.
impl Add for Span {
    type Output = Span;

    fn add(self, other: Span) -> Span {
        self.checked_add(other)
            .unwrap_or_else(|| panic!("`Span + Span` out of range"))
    }
}

/// Panics beyond the range.
impl Sub for Span {
    type Output = Span;

    fn sub(self, other: Span) -> Span {
        self.checked_sub(other)
            .unwrap_or_else(|| panic!("`Span - Span` out of range"))
    }
}

impl AddAssign for Span {
    fn add_assign(&mut self, other: Span) {
        *self = *self + other;
    }
}

impl SubAssign for Span {
    fn sub_assign(&mut self, other: Span) {
        *self = *self - other;
    }
}

/// Panics beyond the range.
impl Mul<i32> for Span {
    type Output = Span;

    fn mul(self, factor: i32) -> Span {
        self.checked_mul(i64::from(factor))
            .unwrap_or_else(|| panic!("`Span * i32` out of range"))
    }
}

/// Truncates toward zero; panics when dividing by zero.
impl Div<i32> for Span {
    type Output = Span;

    fn div(self, divisor: i32) -> Span {
        Span {
            nanos: self.nanos / i128::from(divisor),
        }
    }
}

impl core::iter::Sum for Span {
    fn sum<I: Iterator<Item = Span>>(iter: I) -> Span {
        iter.fold(Span::ZERO, |total, span| total + span)
    }
}
