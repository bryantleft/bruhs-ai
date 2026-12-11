//! [`Offset`]: a fixed difference from UTC.

use core::fmt;

/// A fixed UTC offset in seconds east of Greenwich, strictly within ±24
/// hours.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Offset {
    seconds: i32,
}

impl Offset {
    pub const UTC: Offset = Offset { seconds: 0 };

    /// `None` unless `seconds` is strictly within ±86_400.
    pub const fn from_seconds(seconds: i32) -> Option<Offset> {
        if seconds > -86_400 && seconds < 86_400 {
            Some(Offset { seconds })
        } else {
            None
        }
    }

    /// `hours` east, or `None` beyond ±23.
    pub const fn from_hours(hours: i32) -> Option<Offset> {
        match hours.checked_mul(3600) {
            Some(seconds) => Offset::from_seconds(seconds),
            None => None,
        }
    }

    /// Seconds east of UTC (local minus UTC).
    pub const fn seconds(self) -> i32 {
        self.seconds
    }

    /// Writes `+hh:mm` (or `+hhmm` without `colon`), rounding seconds to the
    /// nearest minute, or `Z` for UTC when `zulu` is set.
    pub(crate) fn write_minutes(
        self,
        out: &mut (impl fmt::Write + ?Sized),
        colon: bool,
        zulu: bool,
    ) -> fmt::Result {
        if zulu && self.seconds == 0 {
            return out.write_char('Z');
        }
        let sign = if self.seconds < 0 { '-' } else { '+' };
        let minutes = (self.seconds.unsigned_abs() + 30) / 60;
        let separator = if colon { ":" } else { "" };
        write!(
            out,
            "{sign}{:02}{separator}{:02}",
            minutes / 60,
            minutes % 60
        )
    }
}

/// `+05:30`, with `:ss` when the offset has seconds (`-07:52:58`).
impl fmt::Display for Offset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.seconds < 0 { '-' } else { '+' };
        let total = self.seconds.unsigned_abs();
        let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);
        if seconds == 0 {
            write!(f, "{sign}{hours:02}:{minutes:02}")
        } else {
            write!(f, "{sign}{hours:02}:{minutes:02}:{seconds:02}")
        }
    }
}

impl fmt::Debug for Offset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}
