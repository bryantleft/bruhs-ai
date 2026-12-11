//! Time zones ([`Zone`]), instants in a zone ([`Zoned`]) and the result of
//! naming a wall time in a zone ([`Resolved`]).

mod db;
mod local;
mod os_name;
mod tzif;

use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::ops::{Add, AddAssign, Sub, SubAssign};
use core::str::FromStr;

pub use db::{zone_names, TZDATA_VERSION};
pub use os_name::local_zone_name;

use crate::civil::{Date, DateTime, Time, Weekday};
use crate::fmt::{Formatted, Parts};
use crate::offset::Offset;
use crate::rfc::Precision;
use crate::span::Span;
use crate::timestamp::Timestamp;
use crate::ParseError;
use tzif::Rules;

/// A time zone: UTC, a fixed offset, or a set of IANA rules (a named zone
/// from the embedded database, or the machine's zone).
///
/// Zones are small `Copy` handles; rules are parsed once and shared.
#[derive(Clone, Copy)]
pub struct Zone {
    kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
    Utc,
    Fixed(Offset),
    Rules {
        name: Option<&'static str>,
        rules: &'static Rules,
    },
}

/// A name the embedded tz database does not have.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownZone {
    name: String,
}

impl fmt::Display for UnknownZone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown time zone {:?}", self.name)
    }
}

impl std::error::Error for UnknownZone {}

impl Zone {
    pub const UTC: Zone = Zone { kind: Kind::Utc };

    pub const fn fixed(offset: Offset) -> Zone {
        Zone {
            kind: Kind::Fixed(offset),
        }
    }

    /// The IANA zone or link `name` (exactly as the database spells it,
    /// `America/Los_Angeles`), or `None`.
    pub fn named(name: &str) -> Option<Zone> {
        let (name, rules) = db::lookup(name)?;
        Some(Zone {
            kind: Kind::Rules {
                name: Some(name),
                rules,
            },
        })
    }

    /// The machine's zone now; see the `zone::local` module docs for how it
    /// is found. The handle keeps those rules even if the machine zone
    /// changes later.
    pub fn local() -> Zone {
        Zone {
            kind: Kind::Rules {
                name: None,
                rules: local::rules(),
            },
        }
    }

    /// The IANA name of a named zone.
    pub const fn name(&self) -> Option<&'static str> {
        match self.kind {
            Kind::Rules { name, .. } => name,
            Kind::Utc | Kind::Fixed(_) => None,
        }
    }

    /// The offset in effect at `instant`.
    pub fn offset_at(&self, instant: Timestamp) -> Offset {
        match self.kind {
            Kind::Utc => Offset::UTC,
            Kind::Fixed(offset) => offset,
            Kind::Rules { rules, .. } => offset_of(rules.type_at(instant.as_secs()).offset),
        }
    }

    /// The abbreviation `%Z` prints at `instant`: `PST`, `+0530` style
    /// names from the tz database, `UTC`, or `+05:30` for a fixed offset.
    pub fn abbreviation_at(&self, instant: Timestamp) -> Abbreviation {
        match self.kind {
            Kind::Utc => Abbreviation::Utc,
            Kind::Fixed(offset) => Abbreviation::Offset(offset),
            Kind::Rules { rules, .. } => {
                Abbreviation::Named(&rules.type_at(instant.as_secs()).abbreviation)
            }
        }
    }

    /// The instants whose wall time in this zone is `local`.
    ///
    /// A wall time skipped by a forward jump is a [`Resolved::Gap`]; one
    /// repeated by a backward jump is [`Resolved::Ambiguous`] with the
    /// earlier instant first. Gaps start at the jump: on a day clocks go
    /// from 02:00 to 03:00, 02:00:00 itself does not exist.
    pub fn resolve(&self, local: DateTime) -> Resolved<Zoned> {
        let nanos = local.time().nanosecond();
        let wall = local.unix_secs();
        let zoned = |utc: i64, offset: Offset| Zoned {
            instant: Timestamp::from_parts_unchecked(utc, nanos),
            offset,
            zone: *self,
        };
        let in_range = |utc: i64| {
            let instant = Timestamp::from_parts_unchecked(utc, 0);
            (Timestamp::MIN..=Timestamp::MAX).contains(&instant)
        };
        match self.kind {
            Kind::Utc | Kind::Fixed(_) => {
                let offset = self.offset_at(Timestamp::UNIX_EPOCH);
                let utc = wall - i64::from(offset.seconds());
                if in_range(utc) {
                    Resolved::Single(zoned(utc, offset))
                } else {
                    Resolved::Gap
                }
            }
            Kind::Rules { rules, .. } => {
                let mut found = rules
                    .instants_at(wall)
                    .filter(|(utc, _)| in_range(*utc))
                    .map(|(utc, kind)| zoned(utc, offset_of(kind.offset)));
                match (found.next(), found.last()) {
                    (None, _) => Resolved::Gap,
                    (Some(only), None) => Resolved::Single(only),
                    (Some(earlier), Some(later)) => Resolved::Ambiguous(earlier, later),
                }
            }
        }
    }

    /// `local` the way a browser's `Date` reads a wall time (Temporal's
    /// "compatible" rule): a repeated time is its earlier instant, and a
    /// skipped one is read with the offset in effect before the jump, so
    /// 02:30 on a day clocks go from 02:00 to 03:00 becomes 03:30 and 02:00
    /// becomes 03:00. `None` only outside the supported range.
    pub fn resolve_compatible(&self, local: DateTime) -> Option<Zoned> {
        match self.resolve(local) {
            Resolved::Single(time) | Resolved::Ambiguous(time, _) => Some(time),
            Resolved::Gap => {
                // Offsets stay within ±26 h and zones never jump twice in two
                // days, so two days earlier is still before this jump.
                let wall = local.unix_secs();
                let before = Timestamp::from_secs(wall.checked_sub(2 * 86_400)?)?;
                let utc = wall.checked_sub(i64::from(self.offset_at(before).seconds()))?;
                Timestamp::from_secs(utc)?;
                let instant = Timestamp::from_parts_unchecked(utc, local.time().nanosecond());
                Some(instant.to_zone(self))
            }
        }
    }
}

fn offset_of(seconds: i32) -> Offset {
    Offset::from_seconds(seconds).unwrap_or(Offset::UTC)
}

impl fmt::Debug for Zone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            Kind::Utc => f.write_str("UTC"),
            Kind::Fixed(offset) => write!(f, "{offset}"),
            Kind::Rules {
                name: Some(name), ..
            } => f.write_str(name),
            Kind::Rules { name: None, .. } => f.write_str("local"),
        }
    }
}

/// Zones are equal when they are the same kind and, for rules, the same
/// name or the same loaded rules.
impl PartialEq for Zone {
    fn eq(&self, other: &Zone) -> bool {
        match (self.kind, other.kind) {
            (Kind::Utc, Kind::Utc) => true,
            (Kind::Fixed(a), Kind::Fixed(b)) => a == b,
            (
                Kind::Rules {
                    name: a_name,
                    rules: a,
                },
                Kind::Rules {
                    name: b_name,
                    rules: b,
                },
            ) => a_name == b_name && core::ptr::eq(a, b),
            _ => false,
        }
    }
}

impl Eq for Zone {}

impl FromStr for Zone {
    type Err = UnknownZone;

    fn from_str(name: &str) -> Result<Zone, UnknownZone> {
        Zone::named(name).ok_or_else(|| UnknownZone {
            name: name.to_owned(),
        })
    }
}

/// What `%Z` prints for an instant in a zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Abbreviation {
    /// `UTC`.
    Utc,
    /// A fixed offset prints as itself, `+05:30`.
    Offset(Offset),
    /// The tz database's abbreviation, `PST` or `+0530`.
    Named(&'static str),
}

impl fmt::Display for Abbreviation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Abbreviation::Utc => f.write_str("UTC"),
            Abbreviation::Offset(offset) => write!(f, "{offset}"),
            Abbreviation::Named(name) => f.write_str(name),
        }
    }
}

/// The result of naming a wall time in a zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resolved<T> {
    /// Exactly one instant.
    Single(T),
    /// A repeated wall time: the earlier instant, then the later one.
    Ambiguous(T, T),
    /// A wall time skipped by a forward jump (or outside the supported
    /// range).
    Gap,
}

impl<T> Resolved<T> {
    /// The only instant, or `None` when there are two or none.
    pub fn single(self) -> Option<T> {
        match self {
            Resolved::Single(value) => Some(value),
            Resolved::Ambiguous(..) | Resolved::Gap => None,
        }
    }

    /// The earlier instant of a repeated wall time, or the only one.
    pub fn earliest(self) -> Option<T> {
        match self {
            Resolved::Single(value) | Resolved::Ambiguous(value, _) => Some(value),
            Resolved::Gap => None,
        }
    }

    /// The later instant of a repeated wall time, or the only one.
    pub fn latest(self) -> Option<T> {
        match self {
            Resolved::Single(value) | Resolved::Ambiguous(_, value) => Some(value),
            Resolved::Gap => None,
        }
    }

    pub fn map<U>(self, mut f: impl FnMut(T) -> U) -> Resolved<U> {
        match self {
            Resolved::Single(value) => Resolved::Single(f(value)),
            Resolved::Ambiguous(earlier, later) => Resolved::Ambiguous(f(earlier), f(later)),
            Resolved::Gap => Resolved::Gap,
        }
    }
}

/// An instant together with a zone, so it has a wall time and an offset.
///
/// Equality, ordering and hashing compare the instant only.
#[derive(Clone, Copy)]
pub struct Zoned {
    instant: Timestamp,
    offset: Offset,
    zone: Zone,
}

impl Zoned {
    pub(crate) fn new(instant: Timestamp, zone: Zone) -> Zoned {
        Zoned {
            instant,
            offset: zone.offset_at(instant),
            zone,
        }
    }

    /// Now in the machine's zone.
    pub fn now() -> Zoned {
        Timestamp::now().to_local()
    }

    /// Now in `zone`.
    pub fn now_in(zone: &Zone) -> Zoned {
        Timestamp::now().to_zone(zone)
    }

    pub const fn timestamp(&self) -> Timestamp {
        self.instant
    }

    /// Whole seconds since the Unix epoch.
    pub const fn as_secs(&self) -> i64 {
        self.instant.as_secs()
    }

    /// Milliseconds since the Unix epoch.
    pub const fn as_millis(&self) -> i64 {
        self.instant.as_millis()
    }

    pub const fn offset(&self) -> Offset {
        self.offset
    }

    pub const fn zone(&self) -> Zone {
        self.zone
    }

    /// The same instant in another zone.
    pub fn with_zone(&self, zone: &Zone) -> Zoned {
        Zoned::new(self.instant, *zone)
    }

    /// The same instant in the machine's zone.
    pub fn to_local(&self) -> Zoned {
        self.with_zone(&Zone::local())
    }

    /// The same instant at its current offset, as a fixed zone.
    pub fn fixed(&self) -> Zoned {
        Zoned {
            zone: Zone::fixed(self.offset),
            ..*self
        }
    }

    /// The wall time.
    pub fn datetime(&self) -> DateTime {
        DateTime::from_unix_secs(
            self.instant.as_secs() + i64::from(self.offset.seconds()),
            self.instant.subsec_nanos(),
        )
    }

    pub fn date(&self) -> Date {
        self.datetime().date()
    }

    pub fn time(&self) -> Time {
        self.datetime().time()
    }

    pub fn year(&self) -> i32 {
        self.date().year()
    }

    pub fn month(&self) -> u32 {
        self.date().month()
    }

    pub fn day(&self) -> u32 {
        self.date().day()
    }

    pub fn ordinal(&self) -> u32 {
        self.date().ordinal()
    }

    pub fn weekday(&self) -> Weekday {
        self.date().weekday()
    }

    pub fn hour(&self) -> u32 {
        self.time().hour()
    }

    pub fn minute(&self) -> u32 {
        self.time().minute()
    }

    pub fn second(&self) -> u32 {
        self.time().second()
    }

    pub fn nanosecond(&self) -> u32 {
        self.time().nanosecond()
    }

    /// The wall time with `f` applied, named again in this zone; `None`
    /// when `f` fails or the new wall time is skipped or repeated.
    fn map_local(&self, f: impl FnOnce(DateTime) -> Option<DateTime>) -> Option<Zoned> {
        self.zone.resolve(f(self.datetime())?).single()
    }

    /// The same wall time `days` later; `None` when that is skipped or
    /// repeated in this zone.
    pub fn checked_add_days(&self, days: u64) -> Option<Zoned> {
        self.map_local(|local| local.checked_add_days(days))
    }

    pub fn checked_sub_days(&self, days: u64) -> Option<Zoned> {
        self.map_local(|local| local.checked_sub_days(days))
    }

    /// The same wall time `months` later (day clamped to the month end);
    /// `None` when that is skipped or repeated.
    pub fn checked_add_months(&self, months: u32) -> Option<Zoned> {
        self.map_local(|local| local.checked_add_months(months))
    }

    pub fn checked_sub_months(&self, months: u32) -> Option<Zoned> {
        self.map_local(|local| local.checked_sub_months(months))
    }

    /// Another wall time on the same date; `None` when it is invalid,
    /// skipped or repeated.
    pub fn with_time(&self, time: Time) -> Option<Zoned> {
        self.map_local(|local| Some(local.with_time(time)))
    }

    /// The instant `span` later, in the same zone.
    pub fn checked_add(&self, span: Span) -> Option<Zoned> {
        Some(Zoned::new(self.instant.checked_add(span)?, self.zone))
    }

    pub fn checked_sub(&self, span: Span) -> Option<Zoned> {
        Some(Zoned::new(self.instant.checked_sub(span)?, self.zone))
    }

    /// Formats the wall time with a strftime-style `pattern`; see
    /// [`crate::fmt`].
    pub fn format<'a>(&self, pattern: &'a str) -> Formatted<'a> {
        Formatted::new(Parts::zoned(self), pattern)
    }

    pub(crate) fn abbreviation(&self) -> Abbreviation {
        self.zone.abbreviation_at(self.instant)
    }

    /// RFC 3339 with a numeric offset (`+00:00` for UTC) and 0, 3, 6 or 9
    /// fraction digits, as needed.
    pub fn to_rfc3339(&self) -> String {
        self.to_rfc3339_with(Precision::Auto, false)
    }

    /// RFC 3339 with chosen fraction digits, and `Z` for a zero offset when
    /// `zulu` is set.
    pub fn to_rfc3339_with(&self, precision: Precision, zulu: bool) -> String {
        let mut out = String::with_capacity(32);
        // Writing to a String cannot fail.
        let _ = crate::rfc::write_rfc3339(&mut out, self.datetime(), self.offset, precision, zulu);
        out
    }

    /// Parses an RFC 3339 timestamp (`2026-11-17T09:30:00-08:00`); see
    /// [`crate::rfc`]. The result keeps the parsed offset as a fixed zone.
    pub fn parse_rfc3339(text: &str) -> Result<Zoned, ParseError> {
        crate::rfc::parse_rfc3339(text)
    }

    /// Parses an RFC 2822 (email and HTTP) date such as
    /// `Tue, 17 Nov 2026 09:30:00 GMT`.
    pub fn parse_rfc2822(text: &str) -> Result<Zoned, ParseError> {
        crate::rfc::parse_rfc2822(text)
    }
}

impl PartialEq for Zoned {
    fn eq(&self, other: &Zoned) -> bool {
        self.instant == other.instant
    }
}

impl Eq for Zoned {}

impl PartialOrd for Zoned {
    fn partial_cmp(&self, other: &Zoned) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Zoned {
    fn cmp(&self, other: &Zoned) -> Ordering {
        self.instant.cmp(&other.instant)
    }
}

impl Hash for Zoned {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.instant.hash(state);
    }
}

/// Panics out of range.
impl Add<Span> for Zoned {
    type Output = Zoned;

    fn add(self, span: Span) -> Zoned {
        self.checked_add(span)
            .unwrap_or_else(|| panic!("`Zoned + Span` out of range"))
    }
}

/// Panics out of range.
impl Sub<Span> for Zoned {
    type Output = Zoned;

    fn sub(self, span: Span) -> Zoned {
        self.checked_sub(span)
            .unwrap_or_else(|| panic!("`Zoned - Span` out of range"))
    }
}

impl AddAssign<Span> for Zoned {
    fn add_assign(&mut self, span: Span) {
        *self = *self + span;
    }
}

impl SubAssign<Span> for Zoned {
    fn sub_assign(&mut self, span: Span) {
        *self = *self - span;
    }
}

impl Sub for Zoned {
    type Output = Span;

    fn sub(self, other: Zoned) -> Span {
        self.instant.duration_since(other.instant)
    }
}

/// `2026-11-17 09:30:00 -08:00` (`UTC` for UTC, the abbreviation for a
/// named zone).
impl fmt::Display for Zoned {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.datetime(), self.abbreviation())
    }
}

/// `2026-11-17T09:30:00-08:00`.
impl fmt::Debug for Zoned {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}{:?}", self.datetime(), self.offset)
    }
}

pub(crate) fn data_version() -> &'static str {
    db::data_version()
}
