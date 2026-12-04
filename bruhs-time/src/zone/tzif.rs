//! TZif files (RFC 8536, versions 2 and later) and the POSIX TZ strings in
//! their footers, as [`Rules`]: offsets at any instant and the instants a
//! wall time names.

use crate::civil::{civil_from_days, days_from_civil, days_in_month, SECS_PER_DAY};

/// One local time type: a total UTC offset and its abbreviation.
#[derive(Debug)]
pub(crate) struct LocalType {
    pub(crate) offset: i32,
    pub(crate) abbreviation: Box<str>,
}

/// A zone's complete history.
#[derive(Debug)]
pub(crate) struct Rules {
    /// UTC seconds of each transition, ascending.
    transitions: Box<[i64]>,
    /// The type in effect from each transition on.
    transition_types: Box<[u8]>,
    /// Type 0 also covers instants before the first transition.
    types: Box<[LocalType]>,
    /// From the last transition on (or always, with no transitions).
    footer: Option<Footer>,
    /// Every distinct total offset, for resolving wall times.
    offsets: Box<[i32]>,
}

/// A parsed POSIX TZ string such as `PST8PDT,M3.2.0,M11.1.0`.
#[derive(Debug)]
pub(crate) struct Footer {
    std: LocalType,
    dst: Option<Daylight>,
}

#[derive(Debug)]
struct Daylight {
    kind: LocalType,
    start: RuleDay,
    /// Seconds after local midnight (standard time) that daylight time starts.
    start_time: i64,
    end: RuleDay,
    /// Seconds after local midnight (daylight time) that it ends.
    end_time: i64,
}

#[derive(Clone, Copy, Debug)]
enum RuleDay {
    /// `Jn`: day 1..=365, never counting February 29.
    Julian1(u32),
    /// `n`: day 0..=365, counting February 29.
    Julian0(u32),
    /// `Mm.w.d`: weekday `d` (0 = Sunday) of week `w` (5 = last) of month `m`.
    Month { month: u32, week: u32, weekday: u32 },
}

impl RuleDay {
    /// Days since 1970-01-01 of this rule's day in `year`.
    fn unix_day(self, year: i64) -> i64 {
        match self {
            RuleDay::Julian1(day) => {
                let leap_shift = i64::from(crate::civil::is_leap_year(year) && day >= 60);
                days_from_civil(year, 1, 1) + i64::from(day) - 1 + leap_shift
            }
            RuleDay::Julian0(day) => days_from_civil(year, 1, 1) + i64::from(day),
            RuleDay::Month {
                month,
                week,
                weekday,
            } => {
                let first = days_from_civil(year, month, 1);
                // 1970-01-01 was a Thursday (4 with Sunday as 0).
                let first_weekday = (first + 4).rem_euclid(7);
                let mut day = first + (i64::from(weekday) - first_weekday).rem_euclid(7);
                day += 7 * (i64::from(week) - 1);
                let last = first + i64::from(days_in_month(year, month)) - 1;
                while day > last {
                    day -= 7;
                }
                day
            }
        }
    }
}

impl Footer {
    fn type_at(&self, utc: i64) -> &LocalType {
        let Some(dst) = &self.dst else {
            return &self.std;
        };
        if dst.in_effect(utc, self.std.offset) {
            &dst.kind
        } else {
            &self.std
        }
    }
}

impl Daylight {
    /// UTC seconds that daylight time starts and ends in `year`'s rule.
    fn bounds(&self, year: i64, std_offset: i32) -> (i64, i64) {
        let start =
            self.start.unix_day(year) * SECS_PER_DAY + self.start_time - i64::from(std_offset);
        let end =
            self.end.unix_day(year) * SECS_PER_DAY + self.end_time - i64::from(self.kind.offset);
        (start, end)
    }

    fn in_effect(&self, utc: i64, std_offset: i32) -> bool {
        let (year, _, _) = civil_from_days(utc.div_euclid(SECS_PER_DAY));
        // A daylight period starts in some year's rule and runs to the first
        // end after it, which may be the next year's (southern zones) or
        // meet the next start (all-year daylight time).
        (year - 2..=year + 1).any(|rule_year| {
            let (start, end) = self.bounds(rule_year, std_offset);
            let end = if end > start {
                end
            } else {
                self.bounds(rule_year + 1, std_offset).1
            };
            start <= utc && utc < end
        })
    }
}

/// Reads big-endian fields from a TZif body.
struct Reader<'a> {
    bytes: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        if self.bytes.len() < len {
            return None;
        }
        let (head, rest) = self.bytes.split_at(len);
        self.bytes = rest;
        Some(head)
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }

    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }

    fn i64(&mut self) -> Option<i64> {
        Some(i64::from_be_bytes(self.take(8)?.try_into().ok()?))
    }

    fn u8(&mut self) -> Option<u8> {
        Some(*self.take(1)?.first()?)
    }
}

struct Counts {
    isut: usize,
    isstd: usize,
    leap: usize,
    time: usize,
    types: usize,
    chars: usize,
}

fn header(reader: &mut Reader<'_>) -> Option<(u8, Counts)> {
    if reader.take(4)? != b"TZif" {
        return None;
    }
    let version = reader.u8()?;
    reader.take(15)?;
    let mut count = || usize::try_from(reader.u32()?).ok();
    Some((
        version,
        Counts {
            isut: count()?,
            isstd: count()?,
            leap: count()?,
            time: count()?,
            types: count()?,
            chars: count()?,
        },
    ))
}

impl Rules {
    /// Parses a TZif file. Leap-second records (the `right/` zones) are
    /// skipped: instants here never count leap seconds.
    pub(crate) fn from_tzif(bytes: &[u8]) -> Option<Rules> {
        let mut reader = Reader { bytes };
        let (version, v1) = header(&mut reader)?;
        let (time_size, counts) = if version >= b'2' {
            reader
                .take(v1.time * 5 + v1.types * 6 + v1.chars + v1.leap * 8 + v1.isstd + v1.isut)?;
            let (_, counts) = header(&mut reader)?;
            (8, counts)
        } else {
            (4, v1)
        };
        // Counts come from the file header: grow as bytes are read rather than
        // reserving up front, so a corrupt header cannot request a huge buffer.
        let mut transitions = Vec::new();
        for _ in 0..counts.time {
            transitions.push(if time_size == 8 {
                reader.i64()?
            } else {
                i64::from(reader.i32()?)
            });
        }
        if transitions.windows(2).any(|pair| pair[0] >= pair[1]) {
            return None;
        }
        let transition_types = reader.take(counts.time)?.to_vec();
        let mut raw_types = Vec::new();
        for _ in 0..counts.types {
            let offset = reader.i32()?;
            reader.u8()?;
            let abbreviation_index = usize::from(reader.u8()?);
            raw_types.push((offset, abbreviation_index));
        }
        let chars = reader.take(counts.chars)?;
        reader.take(counts.leap * (time_size + 4) + counts.isstd + counts.isut)?;
        if raw_types.is_empty()
            || transition_types
                .iter()
                .any(|index| usize::from(*index) >= raw_types.len())
        {
            return None;
        }
        let types = raw_types
            .into_iter()
            .map(|(offset, index)| {
                let rest = chars.get(index..)?;
                let end = rest.iter().position(|byte| *byte == 0)?;
                Some(LocalType {
                    offset,
                    abbreviation: core::str::from_utf8(&rest[..end]).ok()?.into(),
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let footer = if version >= b'2' {
            let text = reader.bytes.strip_prefix(b"\n")?;
            let end = text.iter().position(|byte| *byte == b'\n')?;
            let text = core::str::from_utf8(&text[..end]).ok()?;
            if text.is_empty() {
                None
            } else {
                Some(Footer::parse(text, true)?)
            }
        } else {
            None
        };
        Some(Rules::new(
            transitions.into(),
            transition_types.into(),
            types.into(),
            footer,
        ))
    }

    /// Rules from a TZ string alone (the `TZ` variable).
    #[cfg_attr(
        not(unix),
        expect(
            dead_code,
            reason = "only the Unix machine zone reads a POSIX TZ variable"
        )
    )]
    pub(crate) fn from_tz_string(text: &str) -> Option<Rules> {
        let footer = Footer::parse(text, false)?;
        let std = LocalType {
            offset: footer.std.offset,
            abbreviation: footer.std.abbreviation.clone(),
        };
        Some(Rules::new(
            Box::new([]),
            Box::new([]),
            Box::new([std]),
            Some(footer),
        ))
    }

    /// A single fixed type.
    pub(crate) fn fixed(offset: i32, abbreviation: &str) -> Rules {
        Rules::new(
            Box::new([]),
            Box::new([]),
            Box::new([LocalType {
                offset,
                abbreviation: abbreviation.into(),
            }]),
            None,
        )
    }

    fn new(
        transitions: Box<[i64]>,
        transition_types: Box<[u8]>,
        types: Box<[LocalType]>,
        footer: Option<Footer>,
    ) -> Rules {
        let mut offsets: Vec<i32> = types.iter().map(|kind| kind.offset).collect();
        if let Some(footer) = &footer {
            offsets.push(footer.std.offset);
            offsets.extend(footer.dst.as_ref().map(|dst| dst.kind.offset));
        }
        offsets.sort_unstable();
        offsets.dedup();
        Rules {
            transitions,
            transition_types,
            types,
            footer,
            offsets: offsets.into(),
        }
    }

    /// The local time type at UTC second `utc`.
    pub(crate) fn type_at(&self, utc: i64) -> &LocalType {
        let after_last = self.transitions.last().is_none_or(|last| utc >= *last);
        if after_last {
            if let Some(footer) = &self.footer {
                return footer.type_at(utc);
            }
        }
        let index = self.transitions.partition_point(|at| *at <= utc);
        let kind = match index.checked_sub(1) {
            Some(last) => usize::from(self.transition_types[last]),
            None => 0,
        };
        &self.types[kind]
    }

    /// Every UTC second whose wall time in this zone is `local`, ascending,
    /// with its type: none in a gap, two in a repeated hour.
    pub(crate) fn instants_at(&self, local: i64) -> impl Iterator<Item = (i64, &LocalType)> + '_ {
        let mut found: Vec<(i64, &LocalType)> = self
            .offsets
            .iter()
            .filter_map(|offset| {
                let utc = local.checked_sub(i64::from(*offset))?;
                let kind = self.type_at(utc);
                (kind.offset == *offset).then_some((utc, kind))
            })
            .collect();
        found.sort_unstable_by_key(|(utc, _)| *utc);
        found.into_iter()
    }
}

/// Byte cursor over a TZ string.
struct Cursor<'a> {
    bytes: &'a [u8],
}

impl Cursor<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.first().copied()
    }

    fn eat(&mut self, byte: u8) -> bool {
        if self.peek() == Some(byte) {
            self.bytes = &self.bytes[1..];
            true
        } else {
            false
        }
    }

    fn number(&mut self) -> Option<i64> {
        let digits = self.bytes.iter().take_while(|b| b.is_ascii_digit()).count();
        if digits == 0 || digits > 9 {
            return None;
        }
        let (head, rest) = self.bytes.split_at(digits);
        self.bytes = rest;
        core::str::from_utf8(head).ok()?.parse().ok()
    }

    /// `std`/`dst` name: 3+ letters, or `<...>` with letters, digits, + and -.
    fn name(&mut self) -> Option<Box<str>> {
        let (name, rest) = if self.eat(b'<') {
            let end = self.bytes.iter().position(|b| *b == b'>')?;
            let name = &self.bytes[..end];
            if !name
                .iter()
                .all(|b| b.is_ascii_alphanumeric() || *b == b'+' || *b == b'-')
            {
                return None;
            }
            (name, &self.bytes[end + 1..])
        } else {
            let end = self
                .bytes
                .iter()
                .position(|b| !b.is_ascii_alphabetic())
                .unwrap_or(self.bytes.len());
            self.bytes.split_at(end)
        };
        if name.len() < 3 {
            return None;
        }
        self.bytes = rest;
        Some(core::str::from_utf8(name).ok()?.into())
    }

    /// `[+|-]hh[:mm[:ss]]` as seconds; `max_hours` bounds the hours.
    fn hms(&mut self, max_hours: i64) -> Option<i64> {
        let negative = if self.eat(b'-') {
            true
        } else {
            self.eat(b'+');
            false
        };
        let hours = self.number()?;
        let mut seconds = hours * 3600;
        if hours > max_hours {
            return None;
        }
        if self.eat(b':') {
            let minutes = self.number()?;
            if minutes > 59 {
                return None;
            }
            seconds += minutes * 60;
            if self.eat(b':') {
                let secs = self.number()?;
                if secs > 59 {
                    return None;
                }
                seconds += secs;
            }
        }
        Some(if negative { -seconds } else { seconds })
    }

    fn rule(&mut self, extended: bool) -> Option<(RuleDay, i64)> {
        let day = if self.eat(b'J') {
            let day = u32::try_from(self.number()?).ok()?;
            (1..=365).contains(&day).then_some(RuleDay::Julian1(day))?
        } else if self.eat(b'M') {
            let month = u32::try_from(self.number()?).ok()?;
            if !self.eat(b'.') {
                return None;
            }
            let week = u32::try_from(self.number()?).ok()?;
            if !self.eat(b'.') {
                return None;
            }
            let weekday = u32::try_from(self.number()?).ok()?;
            if !(1..=12).contains(&month) || !(1..=5).contains(&week) || weekday > 6 {
                return None;
            }
            RuleDay::Month {
                month,
                week,
                weekday,
            }
        } else {
            let day = u32::try_from(self.number()?).ok()?;
            (day <= 365).then_some(RuleDay::Julian0(day))?
        };
        let time = if self.eat(b'/') {
            // RFC 8536 lets TZif footers use -167..=167 hours.
            let time = self.hms(if extended { 167 } else { 24 })?;
            if !extended && time < 0 {
                return None;
            }
            time
        } else {
            2 * 3600
        };
        Some((day, time))
    }
}

impl Footer {
    /// `extended` allows RFC 8536's wider rule times (TZif footers).
    fn parse(text: &str, extended: bool) -> Option<Footer> {
        let mut cursor = Cursor {
            bytes: text
                .trim_matches(|c: char| c.is_ascii_whitespace())
                .as_bytes(),
        };
        let std_name = cursor.name()?;
        // POSIX offsets are west-positive.
        let std_offset = i32::try_from(-cursor.hms(24)?).ok()?;
        let std = LocalType {
            offset: std_offset,
            abbreviation: std_name,
        };
        if cursor.bytes.is_empty() {
            return Some(Footer { std, dst: None });
        }
        let dst_name = cursor.name()?;
        let dst_offset = match cursor.peek() {
            Some(b',') => std_offset + 3600,
            Some(_) => i32::try_from(-cursor.hms(24)?).ok()?,
            None => return None,
        };
        if !cursor.eat(b',') {
            return None;
        }
        let (start, start_time) = cursor.rule(extended)?;
        if !cursor.eat(b',') {
            return None;
        }
        let (end, end_time) = cursor.rule(extended)?;
        if !cursor.bytes.is_empty() {
            return None;
        }
        Some(Footer {
            std,
            dst: Some(Daylight {
                kind: LocalType {
                    offset: dst_offset,
                    abbreviation: dst_name,
                },
                start,
                start_time,
                end,
                end_time,
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn posix_rules_cover_both_hemispheres_and_all_year_daylight_time() {
        let la = Footer::parse("PST8PDT,M3.2.0,M11.1.0", true).unwrap();
        // 2026-03-08 09:59:59Z is 01:59:59 PST; a second later it is 03:00 PDT.
        assert_eq!(la.type_at(1_772_963_999).offset, -8 * 3600);
        assert_eq!(&*la.type_at(1_772_964_000).abbreviation, "PDT");
        let sydney = Footer::parse("AEST-10AEDT,M10.1.0,M4.1.0/3", true).unwrap();
        // January is summer in Sydney.
        assert_eq!(&*sydney.type_at(1_767_225_600).abbreviation, "AEDT");
        assert_eq!(&*sydney.type_at(1_782_864_000).abbreviation, "AEST");
        let always = Footer::parse("EST5EDT,0/0,J365/25", true).unwrap();
        for utc in [0, 15_000_000, 31_535_999, 1_800_000_000] {
            assert_eq!(&*always.type_at(utc).abbreviation, "EDT", "{utc}");
        }
        let quoted = Footer::parse("<+0545>-5:45", true).unwrap();
        assert_eq!(quoted.std.offset, 5 * 3600 + 45 * 60);
        assert_eq!(&*quoted.std.abbreviation, "+0545");
        assert!(Footer::parse("EST5EDT", false).is_none());
        assert!(Footer::parse("PST8PDT,M3.2.0,M11.1.0/-1", false).is_none());
    }
}
