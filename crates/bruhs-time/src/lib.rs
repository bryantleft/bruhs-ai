//! Time for bruhs: instants, civil dates and times, IANA time zones, RFC 3339
//! and strftime-style formatting.
//!
//! - [`Timestamp`]: an instant (seconds and nanoseconds since 1970 UTC).
//! - [`Zoned`]: an instant in a [`Zone`] (UTC, a fixed [`Offset`], a named
//!   IANA zone, or the machine's zone), so it has a wall time.
//! - [`Date`], [`Time`], [`DateTime`]: wall-clock values with no zone;
//!   [`Zone::resolve`] names one in a zone as a [`Resolved`] (single,
//!   ambiguous at a repeated hour, or a gap at a skipped one).
//! - [`Span`]: a signed length of time.
//! - [`fmt`]: the strftime-style patterns `format` and `parse` take.
//! - [`rfc`]: RFC 3339 and RFC 2822 parsing and formatting.
//!
//! The IANA tz database (release [`TZDATA_VERSION`]) is embedded and parsed
//! one zone at a time on first use; `scripts/update-tzdata.sh` regenerates
//! it. The machine's zone comes from the OS (see [`Zone::local`]).
//!
//! # Compatibility with chrono
//!
//! bruhs-time replaced `chrono` and `chrono-tz` (both unmaintained). It
//! keeps their observable behaviour for everything the app uses: the same
//! date range (years -262143..=262142), the same RFC 3339 / RFC 2822 /
//! strftime accept-reject rules and output, the same month-end clamping,
//! leap-second handling and zone data. `bench/time-parity` checks that
//! against chrono 0.4.45 and chrono-tz 0.10.4 over millions of cases.
//!
//! Deliberate differences, each an improvement no call site relied on:
//!
//! - **Repeated and skipped hours in the machine zone.** chrono's `Local`
//!   listed the two instants of a repeated hour with the *later* one first
//!   (so its `earliest()` returned the later instant), treated the exact
//!   start of a skipped hour (02:00:00 on a spring-forward day) as existing
//!   in standard time, and treated the exact end of a repeated hour as
//!   repeated. bruhs-time resolves every zone the way chrono-tz resolved
//!   named zones: earlier instant first, gaps and repeats as half-open
//!   ranges. Effects at call sites: a repeated hour now picks its earlier
//!   instant, as the web's `Date` does; the automation editors reject the
//!   exact start of a skipped hour like the rest of it ("Skipped wall times
//!   cannot run"); and the custom snooze picker reads wall times with
//!   [`Zone::resolve_compatible`], the web's `Date` rule, which keeps the old
//!   result at the exact start and now accepts the rest of the skipped hour
//!   as the web does instead of ignoring the submit.
//! - **After 2099.** chrono-tz stopped generating daylight-saving
//!   transitions after 2099; bruhs-time keeps applying each zone's rule.
//! - **`%Z` in the machine zone** prints the zone's abbreviation (`PST`)
//!   where chrono's `Local` printed the offset (`-08:00`); no call site
//!   formats `%Z` in the machine zone.
//! - **Windows machine zone.** chrono read Windows' own zone tables; the
//!   OS zone name is now looked up in the embedded IANA database.
//! - **Arithmetic across a leap second** (only produced by parsing `:60`)
//!   normalizes to the next second instead of following chrono's
//!   leap-second-preserving rules.
//! - **Leap-second TZif records** (`right/` zones as `TZ`) are ignored.
//! - **Unused strftime specifiers** (`%C %U %W %V %G %g %s %c %x %X %r %q`
//!   and `%::z`) are not implemented: a pattern with one fails to format
//!   instead of printing. No call site used them; [`fmt`] lists what is.

pub mod fmt;
pub mod rfc;

mod civil;
mod offset;
#[cfg(feature = "serde")]
mod serde;
mod span;
mod timestamp;
mod zone;

pub use civil::{Date, DateTime, Time, Weekday};
pub use fmt::Formatted;
pub use offset::Offset;
pub use rfc::Precision;
pub use span::Span;
pub use timestamp::Timestamp;
pub use zone::{
    local_zone_name, zone_names, Abbreviation, Resolved, UnknownZone, Zone, Zoned, TZDATA_VERSION,
};

use core::fmt as core_fmt;

/// Why a string did not parse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseError {
    kind: ParseErrorKind,
}

/// The kind of [`ParseError`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParseErrorKind {
    /// A field is outside its range, or the value is outside the supported
    /// dates.
    OutOfRange,
    /// Fields contradict each other (a weekday that is not the date's).
    Impossible,
    /// Fields needed for the value are missing.
    NotEnough,
    /// The text does not match the pattern.
    Invalid,
    /// The text ended early.
    TooShort,
    /// Text is left after the pattern.
    TooLong,
    /// The pattern itself is not supported.
    BadFormat,
}

impl ParseError {
    pub(crate) const fn new(kind: ParseErrorKind) -> ParseError {
        ParseError { kind }
    }

    pub const fn kind(&self) -> ParseErrorKind {
        self.kind
    }
}

impl core_fmt::Display for ParseError {
    fn fmt(&self, f: &mut core_fmt::Formatter<'_>) -> core_fmt::Result {
        f.write_str(match self.kind {
            ParseErrorKind::OutOfRange => "input is out of range",
            ParseErrorKind::Impossible => "no possible date and time matching input",
            ParseErrorKind::NotEnough => "input is not enough for unique date and time",
            ParseErrorKind::Invalid => "input contains invalid characters",
            ParseErrorKind::TooShort => "premature end of input",
            ParseErrorKind::TooLong => "trailing input",
            ParseErrorKind::BadFormat => "bad or unsupported format string",
        })
    }
}

impl std::error::Error for ParseError {}

/// The tz release the embedded data file itself records (equals
/// [`TZDATA_VERSION`]; exposed for tests and diagnostics).
pub fn embedded_tzdata_version() -> &'static str {
    zone::data_version()
}

#[cfg(test)]
mod tests;
