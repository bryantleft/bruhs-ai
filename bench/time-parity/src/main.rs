//! Empirical parity check: bruhs-time against chrono 0.4.45 and chrono-tz
//! 0.10.4, the crates it replaced. See README.md.
//!
//! `cargo run --release` runs every category and exits nonzero on any
//! unexplained mismatch. `cargo run --release -- local <TZ>` is the child
//! process the "machine zone" category spawns once per `TZ` value.

use std::borrow::Cow;
use std::fmt::Write as _;
use std::process::ExitCode;

use bruhs_time as bt;
use chrono::{
    DateTime, Datelike, Days, FixedOffset, Local, LocalResult, Months, NaiveDate, NaiveDateTime,
    NaiveTime, Offset as _, SecondsFormat, TimeDelta, TimeZone, Timelike, Utc,
};
use chrono_tz::{OffsetName, Tz};

/// Deterministic splitmix64.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `lo..=hi`.
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        let span = (hi as i128 - lo as i128 + 1) as u128;
        (lo as i128 + (self.next() as u128 % span) as i128) as i64
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// Cases and mismatches for one category, with the first few examples.
struct Tally {
    name: &'static str,
    cases: u64,
    mismatches: u64,
    examples: Vec<String>,
}

impl Tally {
    fn new(name: &'static str) -> Tally {
        Tally {
            name,
            cases: 0,
            mismatches: 0,
            examples: Vec::new(),
        }
    }

    fn check(&mut self, same: bool, describe: impl FnOnce() -> String) {
        self.cases += 1;
        if !same {
            self.mismatches += 1;
            if self.examples.len() < 8 {
                self.examples.push(describe());
            }
        }
    }

    fn merge(&mut self, other: Tally) {
        self.cases += other.cases;
        self.mismatches += other.mismatches;
        for example in other.examples {
            if self.examples.len() < 8 {
                self.examples.push(example);
            }
        }
    }
}

struct Report {
    tallies: Vec<Tally>,
    notes: Vec<String>,
}

impl Report {
    fn add(&mut self, tally: Tally) {
        println!(
            "{:<44} {:>13} cases {:>8} mismatches",
            tally.name, tally.cases, tally.mismatches
        );
        for example in &tally.examples {
            println!("    {example}");
        }
        self.tallies.push(tally);
    }
}

const START_1800: i64 = -5_364_662_400;
const START_2100: i64 = 4_102_444_800;
const START_2111: i64 = 4_449_600_000;

fn parallel<T: Send>(count: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut results: Vec<(usize, T)> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let index = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if index >= count {
                            break done;
                        }
                        done.push((index, work(index)));
                    }
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|handle| handle.join().expect("worker"))
            .collect()
    });
    results.sort_by_key(|(index, _)| *index);
    results.into_iter().map(|(_, value)| value).collect()
}

// ---------------------------------------------------------------- zones

fn chrono_abbreviation(offset: &chrono_tz::TzOffset) -> Cow<'static, str> {
    match offset.abbreviation() {
        Some(name) => Cow::Owned(name.to_owned()),
        None => Cow::Owned(offset.to_string()),
    }
}

fn chrono_at(zone: Tz, utc: i64) -> (i32, chrono_tz::TzOffset) {
    let naive = DateTime::from_timestamp(utc, 0)
        .expect("in range")
        .naive_utc();
    let offset = zone.offset_from_utc_datetime(&naive);
    (offset.fix().local_minus_utc(), offset)
}

fn bruhs_at(zone: &bt::Zone, utc: i64) -> (i32, &'static str) {
    let instant = bt::Timestamp::from_secs(utc).expect("in range");
    let name = match zone.abbreviation_at(instant) {
        bt::Abbreviation::Named(name) => name,
        other => panic!("named zone gave {other:?}"),
    };
    (zone.offset_at(instant).seconds(), name)
}

fn same_at(chrono_zone: Tz, zone: &bt::Zone, utc: i64) -> bool {
    let (c_offset, c_name) = chrono_at(chrono_zone, utc);
    let (b_offset, b_name) = bruhs_at(zone, utc);
    c_offset == b_offset
        && match c_name.abbreviation() {
            Some(name) => name == b_name,
            None => chrono_abbreviation(&c_name) == b_name,
        }
}

/// The first second in `(lo, hi]` where `key` differs from its value at `lo`.
fn bisect<K: PartialEq>(mut lo: i64, mut hi: i64, key: impl Fn(i64) -> K) -> i64 {
    let start = key(lo);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if key(mid) == start {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

#[derive(Debug, PartialEq)]
enum Resolution {
    None,
    Single(i64, u32, i32),
    Ambiguous((i64, u32, i32), (i64, u32, i32)),
}

fn chrono_resolution<T: TimeZone>(result: LocalResult<DateTime<T>>) -> Resolution {
    let key = |dt: &DateTime<T>| {
        (
            dt.timestamp(),
            dt.timestamp_subsec_nanos(),
            dt.offset().fix().local_minus_utc(),
        )
    };
    match result {
        LocalResult::None => Resolution::None,
        LocalResult::Single(dt) => {
            let (a, b, c) = key(&dt);
            Resolution::Single(a, b, c)
        }
        LocalResult::Ambiguous(x, y) => Resolution::Ambiguous(key(&x), key(&y)),
    }
}

fn bruhs_resolution(result: bt::Resolved<bt::Zoned>) -> Resolution {
    let key = |z: &bt::Zoned| {
        (
            z.as_secs(),
            z.timestamp().subsec_nanos(),
            z.offset().seconds(),
        )
    };
    match result {
        bt::Resolved::Gap => Resolution::None,
        bt::Resolved::Single(z) => {
            let (a, b, c) = key(&z);
            Resolution::Single(a, b, c)
        }
        bt::Resolved::Ambiguous(x, y) => Resolution::Ambiguous(key(&x), key(&y)),
    }
}

fn naive_from_secs(secs: i64) -> NaiveDateTime {
    DateTime::from_timestamp(secs, 0)
        .expect("in range")
        .naive_utc()
}

fn bruhs_from_naive(naive: NaiveDateTime) -> bt::DateTime {
    bt::Date::new(naive.year(), naive.month(), naive.day())
        .expect("date")
        .at(bt::Time::from_hms_nano(
            naive.hour(),
            naive.minute(),
            naive.second(),
            naive.nanosecond(),
        )
        .expect("time"))
}

struct ZoneTallies {
    hourly: Tally,
    transitions: Tally,
    resolution: Tally,
    random_resolution: Tally,
    zone_format: Tally,
    after_2099: Tally,
    after_2099_rule_only: bool,
}

fn check_zone(name: &'static str, seed: u64) -> ZoneTallies {
    let chrono_zone: Tz = name.parse().expect("chrono-tz zone");
    let zone = bt::Zone::named(name).expect("bruhs zone");
    let mut out = ZoneTallies {
        hourly: Tally::new("zone offset + abbreviation, hourly 1800-2099"),
        transitions: Tally::new("zone offset + abbreviation, transitions ±1s"),
        resolution: Tally::new("local -> instant around transitions"),
        random_resolution: Tally::new("local -> instant, random 1800-2099"),
        zone_format: Tally::new("named-zone format incl. %Z"),
        after_2099: Tally::new("2100-2110 hourly (informational)"),
        after_2099_rule_only: true,
    };
    let key_chrono = |utc: i64| {
        let (offset, tz) = chrono_at(chrono_zone, utc);
        (offset, chrono_abbreviation(&tz))
    };
    let key_bruhs = |utc: i64| {
        let (offset, name) = bruhs_at(&zone, utc);
        (offset, Cow::Borrowed(name))
    };
    let mut transitions: Vec<(i64, i32, i32)> = Vec::new();
    let mut previous = START_1800;
    let mut chrono_prev = key_chrono(previous);
    let mut bruhs_prev = key_bruhs(previous);
    let mut utc = START_1800 + 3600;
    while utc < START_2100 {
        let chrono_now = key_chrono(utc);
        let bruhs_now = key_bruhs(utc);
        out.hourly.check(chrono_now == bruhs_now, || {
            format!("{name} @{utc}: chrono {chrono_now:?} bruhs {bruhs_now:?}")
        });
        let mut found = Vec::new();
        if chrono_now != chrono_prev {
            found.push(bisect(previous, utc, key_chrono));
        }
        if bruhs_now != bruhs_prev {
            found.push(bisect(previous, utc, key_bruhs));
        }
        for at in found {
            for probe in [at - 1, at, at + 1] {
                out.transitions
                    .check(same_at(chrono_zone, &zone, probe), || {
                        format!(
                            "{name} @{probe}: chrono {:?} bruhs {:?}",
                            key_chrono(probe),
                            key_bruhs(probe)
                        )
                    });
            }
            let before = chrono_at(chrono_zone, at - 1).0;
            let after = chrono_at(chrono_zone, at).0;
            if transitions.last().map(|t| t.0) != Some(at) {
                transitions.push((at, before, after));
            }
        }
        chrono_prev = chrono_now;
        bruhs_prev = bruhs_now;
        previous = utc;
        utc += 3600;
    }
    // After chrono-tz's last generated transition (2099) bruhs-time keeps
    // applying the zone's rule; count those hours separately.
    let mut chrono_values = std::collections::HashSet::new();
    let mut utc = START_2100;
    while utc < START_2111 {
        chrono_values.insert(key_chrono(utc).0);
        out.after_2099
            .check(same_at(chrono_zone, &zone, utc), String::new);
        utc += 3600;
    }
    if chrono_values.len() > 1 {
        out.after_2099_rule_only = false;
    }

    let resolve_check = |tally: &mut Tally, local: i64| {
        let naive = naive_from_secs(local);
        let chrono = chrono_resolution(chrono_zone.from_local_datetime(&naive));
        let bruhs = bruhs_resolution(zone.resolve(bruhs_from_naive(naive)));
        tally.check(chrono == bruhs, || {
            format!("{name} local {naive}: chrono {chrono:?} bruhs {bruhs:?}")
        });
    };
    let format_check = |tally: &mut Tally, utc: i64| {
        let pattern = "%Y-%m-%d %H:%M:%S %Z %z %:z|%Y-%m-%d %H:%M %Z";
        let chrono = DateTime::from_timestamp(utc, 0)
            .expect("in range")
            .with_timezone(&chrono_zone)
            .format(pattern)
            .to_string();
        let bruhs = bt::Timestamp::from_secs(utc)
            .expect("in range")
            .to_zone(&zone)
            .format(pattern)
            .to_string();
        tally.check(chrono == bruhs, || {
            format!("{name} @{utc}: chrono {chrono} bruhs {bruhs}")
        });
    };
    for &(at, before, after) in &transitions {
        for probe in [at - 1, at, at + 1] {
            format_check(&mut out.zone_format, probe);
        }
        let low = at + i64::from(before.min(after)) - 7200;
        let high = at + i64::from(before.max(after)) + 7200;
        for edge in [at + i64::from(before), at + i64::from(after)] {
            for local in edge - 2..=edge + 2 {
                resolve_check(&mut out.resolution, local);
            }
        }
        let mut local = low;
        while local <= high {
            resolve_check(&mut out.resolution, local);
            local += 600;
        }
    }
    let mut rng = Rng(seed);
    for _ in 0..2000 {
        let local = rng.range(START_1800, START_2100 - 1);
        resolve_check(&mut out.random_resolution, local);
        format_check(&mut out.zone_format, rng.range(START_1800, START_2100 - 1));
    }
    out
}

fn zones(report: &mut Report) {
    let chrono_names: Vec<&'static str> =
        chrono_tz::TZ_VARIANTS.iter().map(|tz| tz.name()).collect();
    let mut sorted = chrono_names.clone();
    sorted.sort_unstable();
    let bruhs_names: Vec<&'static str> = bt::zone_names().collect();
    let mut names = Tally::new("zone name set");
    names.check(sorted == bruhs_names, || {
        format!(
            "chrono-tz {} names, bruhs-time {}",
            sorted.len(),
            bruhs_names.len()
        )
    });
    let mut parsing = Tally::new("zone name parsing (accept/reject)");
    let mut rng = Rng(7);
    let mut candidates: Vec<String> = Vec::new();
    for name in &chrono_names {
        candidates.push((*name).to_owned());
        candidates.push(name.to_lowercase());
        candidates.push(name.to_uppercase());
        candidates.push(format!(" {name}"));
        candidates.push(format!("{name} "));
        candidates.push(name[..name.len() - 1].to_owned());
        candidates.push(format!("{name}x"));
        candidates.push(name.replace('/', "_"));
        candidates.push(name.replace('_', " "));
    }
    for _ in 0..20_000 {
        let base = *rng.pick(&chrono_names);
        let mut bytes = base.as_bytes().to_vec();
        let at = rng.below(bytes.len());
        bytes[at] = b"abcXYZ/_-+019 "[rng.below(14)];
        candidates.push(String::from_utf8_lossy(&bytes).into_owned());
    }
    candidates.extend(
        [
            "",
            "UTC",
            "utc",
            "Z",
            "GMT+0",
            "Etc/GMT+14",
            "Etc/GMT+15",
            "Local",
            "localtime",
            "Factory",
        ]
        .map(String::from),
    );
    for candidate in &candidates {
        let chrono = candidate.parse::<Tz>().ok().map(|tz| tz.name());
        let bruhs = bt::Zone::named(candidate).and_then(|zone| zone.name());
        parsing.check(chrono == bruhs, || {
            format!("{candidate:?}: chrono {chrono:?} bruhs {bruhs:?}")
        });
    }
    report.add(names);
    report.add(parsing);

    let results = parallel(chrono_names.len(), |index| {
        check_zone(chrono_names[index], 1000 + index as u64)
    });
    let mut hourly = Tally::new("zone offset + abbreviation, hourly 1800-2099");
    let mut transitions = Tally::new("zone offset + abbreviation, transitions ±1s");
    let mut resolution = Tally::new("local -> instant around transitions");
    let mut random_resolution = Tally::new("local -> instant, random 1800-2099");
    let mut zone_format = Tally::new("named-zone format incl. %Z");
    let mut after = Tally::new("2100-2110 hourly (informational)");
    let mut rule_only = true;
    for result in results {
        hourly.merge(result.hourly);
        transitions.merge(result.transitions);
        resolution.merge(result.resolution);
        random_resolution.merge(result.random_resolution);
        zone_format.merge(result.zone_format);
        after.merge(result.after_2099);
        rule_only &= result.after_2099_rule_only;
    }
    report.add(hourly);
    report.add(transitions);
    report.add(resolution);
    report.add(random_resolution);
    report.add(zone_format);
    report.notes.push(format!(
        "2100-2110: {} of {} zone-hours differ; chrono-tz has no transitions after 2099 in every zone: {}",
        after.mismatches, after.cases, rule_only
    ));
    if !rule_only {
        report.add(after);
    }
}

// ---------------------------------------------------------------- RFC 3339

fn two(rng: &mut Rng, max: i64) -> String {
    format!("{:02}", rng.range(0, max))
}

/// Two digits up to `max`, or (one time in ten) up to `wide`.
fn two_wide(rng: &mut Rng, max: i64, wide: i64) -> String {
    let limit = if rng.chance(90) { max } else { wide };
    two(rng, limit)
}

fn mutate(rng: &mut Rng, mut text: String) -> String {
    let rounds = if rng.chance(70) { 0 } else { rng.range(1, 3) };
    for _ in 0..rounds {
        let chars: Vec<char> = text.chars().collect();
        let at = rng.below(chars.len() + 1);
        let junk = *rng.pick(&[
            '0', '9', ' ', 'T', 't', 'Z', 'z', ':', '-', '+', '.', 'x', '\u{2212}', '\t', 'é',
        ]);
        text = match rng.below(4) {
            0 if at < chars.len() => chars[..at].iter().chain(&chars[at + 1..]).collect(),
            1 => chars[..at]
                .iter()
                .chain([junk].iter())
                .chain(&chars[at..])
                .collect(),
            2 => chars[..at].iter().collect(),
            _ if at < chars.len() => {
                let mut chars = chars;
                chars[at] = junk;
                chars.into_iter().collect()
            }
            _ => text,
        };
    }
    text
}

fn rfc3339_candidate(rng: &mut Rng) -> String {
    let mut s = String::new();
    let year = if rng.chance(90) {
        format!("{:04}", rng.range(0, 9999))
    } else {
        rng.range(0, 99_999).to_string()
    };
    s.push_str(&year);
    s.push('-');
    s.push_str(&if rng.chance(90) {
        format!("{:02}", rng.range(1, 12))
    } else {
        two(rng, 13)
    });
    s.push('-');
    s.push_str(&if rng.chance(85) {
        format!("{:02}", rng.range(1, 28))
    } else {
        two(rng, 32)
    });
    s.push(*rng.pick(&['T', 'T', 'T', 't', ' ', '_']));
    s.push_str(&two_wide(rng, 23, 25));
    s.push(':');
    s.push_str(&two_wide(rng, 59, 61));
    s.push(':');
    s.push_str(&if rng.chance(10) {
        "60".into()
    } else {
        two_wide(rng, 59, 61)
    });
    if rng.chance(50) {
        s.push('.');
        for _ in 0..rng.range(0, 12) {
            s.push(char::from(b'0' + rng.range(0, 9) as u8));
        }
    }
    match rng.below(8) {
        0 => s.push('Z'),
        1 => s.push('z'),
        2 => {}
        3 => {
            s.push('\u{2212}');
            s.push_str(&format!("{}:{}", two(rng, 23), two(rng, 59)));
        }
        4 => s.push_str(&format!("+{}{}", two(rng, 23), two(rng, 59))),
        _ => {
            s.push(*rng.pick(&['+', '-']));
            let (hours, minutes) = (two_wide(rng, 23, 30), two_wide(rng, 59, 70));
            s.push_str(&format!("{hours}:{minutes}"));
        }
    }
    mutate(rng, s)
}

fn relaxed_candidate(rng: &mut Rng) -> String {
    let pad = |rng: &mut Rng, value: i64, width: usize| {
        if rng.chance(70) {
            format!("{value:0width$}")
        } else {
            value.to_string()
        }
    };
    let space = |rng: &mut Rng| {
        if rng.chance(85) {
            ""
        } else {
            *rng.pick(&[" ", "  ", "\t"])
        }
    };
    let mut s = String::new();
    s.push_str(space(rng));
    let year = rng.range(-12_000, 12_000);
    if rng.chance(80) {
        let value = rng.range(0, 9999);
        s.push_str(&pad(rng, value, 4));
    } else if year < 0 {
        s.push_str(&year.to_string());
    } else {
        s.push_str(&format!("+{year}"));
    }
    for (sep, value, width) in [("-", rng.range(0, 13), 2), ("-", rng.range(0, 32), 2)] {
        s.push_str(space(rng));
        s.push_str(sep);
        s.push_str(space(rng));
        s.push_str(&pad(rng, value, width));
    }
    s.push(*rng.pick(&['T', 't', ' ', 'X']));
    let hour = rng.range(0, 24);
    s.push_str(&pad(rng, hour, 2));
    for _ in 0..2 {
        s.push_str(space(rng));
        s.push(':');
        s.push_str(space(rng));
        let value = rng.range(0, 60);
        s.push_str(&pad(rng, value, 2));
    }
    if rng.chance(40) {
        s.push('.');
        for _ in 0..rng.range(0, 11) {
            s.push(char::from(b'0' + rng.range(0, 9) as u8));
        }
    }
    s.push_str(space(rng));
    match rng.below(7) {
        0 => s.push_str(*rng.pick(&["UTC", "utc", "Utc", "Z", "z"])),
        1 => s.push_str(&format!(
            "{}{}{}",
            rng.pick(&['+', '-', '\u{2212}']),
            two(rng, 23),
            two(rng, 59)
        )),
        2 => s.push_str(&format!(
            "{}{} : {}",
            rng.pick(&['+', '-']),
            two(rng, 23),
            two(rng, 59)
        )),
        3 => {}
        _ => s.push_str(&format!(
            "{}{}:{}",
            rng.pick(&['+', '-']),
            two(rng, 25),
            two(rng, 61)
        )),
    }
    s.push_str(space(rng));
    mutate(rng, s)
}

fn fixed_key(dt: &DateTime<FixedOffset>) -> String {
    format!(
        "{} {} {} | {} | {}",
        dt.timestamp(),
        dt.timestamp_subsec_nanos(),
        dt.offset().local_minus_utc(),
        dt.to_rfc3339(),
        dt.to_rfc3339_opts(SecondsFormat::Millis, true)
    )
}

fn zoned_key(z: &bt::Zoned) -> String {
    format!(
        "{} {} {} | {} | {}",
        z.as_secs(),
        z.timestamp().subsec_nanos(),
        z.offset().seconds(),
        z.to_rfc3339(),
        z.to_rfc3339_with(bt::Precision::Millis, true)
    )
}

fn rfc(report: &mut Report) {
    let mut rng = Rng(11);
    let mut parse = Tally::new("RFC 3339 parse");
    let mut accepted = 0u64;
    for _ in 0..2_000_000 {
        let text = rfc3339_candidate(&mut rng);
        let chrono = DateTime::parse_from_rfc3339(&text)
            .ok()
            .map(|dt| fixed_key(&dt));
        let bruhs = bt::Zoned::parse_rfc3339(&text).ok().map(|z| zoned_key(&z));
        accepted += u64::from(chrono.is_some());
        parse.check(chrono == bruhs, || {
            format!("{text:?}: chrono {chrono:?} bruhs {bruhs:?}")
        });
    }
    report.add(parse);
    report.notes.push(format!(
        "RFC 3339 parse: {accepted} of 2000000 candidates were valid"
    ));

    let mut relaxed = Tally::new("lenient RFC 3339 (Timestamp FromStr)");
    let mut accepted = 0u64;
    for _ in 0..1_000_000 {
        let text = relaxed_candidate(&mut rng);
        let chrono = text
            .parse::<DateTime<Utc>>()
            .ok()
            .map(|dt| (dt.timestamp(), dt.timestamp_subsec_nanos()));
        let bruhs = text
            .parse::<bt::Timestamp>()
            .ok()
            .map(|t| (t.as_secs(), t.subsec_nanos()));
        accepted += u64::from(chrono.is_some());
        relaxed.check(chrono == bruhs, || {
            format!("{text:?}: chrono {chrono:?} bruhs {bruhs:?}")
        });
    }
    report.add(relaxed);
    report.notes.push(format!(
        "lenient RFC 3339: {accepted} of 1000000 candidates were valid"
    ));

    let mut rfc2822 = Tally::new("RFC 2822 parse");
    let mut accepted = 0u64;
    let months = [
        "Jan", "feb", "MAR", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec", "Foo",
    ];
    let weekdays = ["Mon", "tue", "WED", "Thu", "Fri", "Sat", "Sun", "Xyz"];
    let zones = [
        "GMT", "UT", "Z", "z", "EST", "edt", "CST", "CDT", "MST", "MDT", "PST", "pdt", "A", "j",
        "M", "Y", "XYZ", "UTC",
    ];
    for _ in 0..1_000_000 {
        let mut s = String::new();
        if rng.chance(60) {
            s.push_str(rng.pick(&weekdays));
            s.push_str(if rng.chance(90) { ", " } else { " " });
        }
        s.push_str(&rng.range(0, 32).to_string());
        s.push(' ');
        s.push_str(rng.pick(&months));
        s.push_str(if rng.chance(90) { " " } else { "  " });
        s.push_str(&match rng.below(4) {
            0 => format!("{:02}", rng.range(0, 99)),
            1 => rng.range(100, 999).to_string(),
            _ => rng.range(1000, 2100).to_string(),
        });
        s.push(' ');
        s.push_str(&format!("{}:{}", two(&mut rng, 24), two(&mut rng, 60)));
        if rng.chance(70) {
            s.push_str(&format!(":{}", two(&mut rng, 60)));
        }
        s.push(' ');
        if rng.chance(50) {
            s.push_str(&format!(
                "{}{}{}",
                rng.pick(&['+', '-']),
                two(&mut rng, 99),
                two(&mut rng, 70)
            ));
        } else {
            s.push_str(rng.pick(&zones));
        }
        if rng.chance(20) {
            s.push_str(rng.pick(&[
                " (comment)",
                " (a (nested) one)",
                " (esc \\) aped)",
                " (open",
                "(x)(y)",
            ]));
        }
        let text = mutate(&mut rng, s);
        let chrono = DateTime::parse_from_rfc2822(&text)
            .ok()
            .map(|dt| (dt.timestamp(), dt.offset().local_minus_utc()));
        let bruhs = bt::Zoned::parse_rfc2822(&text)
            .ok()
            .map(|z| (z.as_secs(), z.offset().seconds()));
        accepted += u64::from(chrono.is_some());
        rfc2822.check(chrono == bruhs, || {
            format!("{text:?}: chrono {chrono:?} bruhs {bruhs:?}")
        });
    }
    report.add(rfc2822);
    report.notes.push(format!(
        "RFC 2822 parse: {accepted} of 1000000 candidates were valid"
    ));

    let mut format = Tally::new("RFC 3339 format (all precisions, Z/offset)");
    let forms = [
        (SecondsFormat::Secs, bt::Precision::Seconds),
        (SecondsFormat::Millis, bt::Precision::Millis),
        (SecondsFormat::Micros, bt::Precision::Micros),
        (SecondsFormat::Nanos, bt::Precision::Nanos),
        (SecondsFormat::AutoSi, bt::Precision::Auto),
    ];
    let min = DateTime::<Utc>::MIN_UTC.timestamp() + 86_400;
    let max = DateTime::<Utc>::MAX_UTC.timestamp() - 86_400;
    for _ in 0..1_000_000 {
        let (secs, nanos) = random_instant(&mut rng, min, max);
        let offset = random_offset(&mut rng);
        let Some(utc) = DateTime::from_timestamp(secs, nanos) else {
            continue;
        };
        let fixed = utc.with_timezone(&FixedOffset::east_opt(offset).expect("offset"));
        let instant = bt::Timestamp::from_parts(secs, nanos).expect("instant");
        let zoned = instant.to_offset(bt::Offset::from_seconds(offset).expect("offset"));
        let mut chrono = format!("{}|{}", utc.to_rfc3339(), fixed.to_rfc3339());
        let mut bruhs = format!("{}|{}", instant.to_rfc3339(), zoned.to_rfc3339());
        for (c_form, b_form) in forms {
            for zulu in [false, true] {
                let _ = write!(
                    chrono,
                    "|{}|{}",
                    utc.to_rfc3339_opts(c_form, zulu),
                    fixed.to_rfc3339_opts(c_form, zulu)
                );
                let _ = write!(
                    bruhs,
                    "|{}|{}",
                    instant.to_rfc3339_with(b_form, zulu),
                    zoned.to_rfc3339_with(b_form, zulu)
                );
            }
        }
        format.check(chrono == bruhs, || format!("chrono {chrono} bruhs {bruhs}"));
    }
    report.add(format);
}

fn random_instant(rng: &mut Rng, min: i64, max: i64) -> (i64, u32) {
    let secs = match rng.below(4) {
        0 => rng.range(min, max),
        1 => rng.range(-10_000_000_000, 10_000_000_000),
        _ => rng.range(START_1800, START_2100),
    };
    let nanos = match rng.below(6) {
        0 => 0,
        1 => rng.range(0, 999) as u32 * 1_000_000,
        2 => rng.range(0, 999_999) as u32 * 1000,
        3 if secs.rem_euclid(60) == 59 => rng.range(1_000_000_000, 1_999_999_999) as u32,
        _ => rng.range(0, 999_999_999) as u32,
    };
    (secs, nanos)
}

fn random_offset(rng: &mut Rng) -> i32 {
    match rng.below(4) {
        0 => 0,
        1 => rng.range(-14, 14) as i32 * 3600,
        2 => rng.range(-14 * 4, 14 * 4) as i32 * 900,
        _ => rng.range(-86_399, 86_399) as i32,
    }
}

// ---------------------------------------------------------------- strftime

const USED_PATTERNS: [&str; 20] = [
    "%Y-%m-%d",
    "%Y-%m-%d %H:%M UTC",
    "%A, %B %-d, %Y",
    "%A, %B %-d",
    "%b %-d",
    "%b %-d, %Y",
    "%b %-d %H:%M",
    "%H:%M",
    "%-m/%-d",
    "%a %H:%M",
    "%Y-%m-%d %H:%M %:z",
    "%Y-%m-%d %H:%M %Z",
    "%-I:%M %p",
    "%b %-d %H:%M",
    "%b %-d %-I:%M %p",
    "%Y-%m-%dT%H:%M:%S",
    "%Y-%m-%dT%H:%M",
    "%Y-%m-%d %H:%M",
    "%I:%M %p",
    "%Y-%m-%dT%H:%M:%S%.f",
];

const SPECIFIERS: [&str; 52] = [
    "%Y", "%y", "%m", "%d", "%e", "%j", "%H", "%k", "%I", "%l", "%M", "%S", "%f", "%.f", "%.3f",
    "%.6f", "%.9f", "%3f", "%6f", "%9f", "%p", "%P", "%b", "%h", "%B", "%a", "%A", "%u", "%w",
    "%Z", "%z", "%:z", "%F", "%T", "%R", "%D", "%%", "%n", "%t", "%-d", "%_d", "%0e", "%-m", "%-H",
    "%_H", "%-I", "%-Y", "%_Y", "%-j", "%-b", "%-Z", "%Q",
];

/// Specifiers chrono has that bruhs-time deliberately leaves out (no call
/// site uses them); listed so the report says so.
const NOT_SUPPORTED: [&str; 15] = [
    "%C", "%U", "%W", "%G", "%g", "%V", "%s", "%c", "%x", "%X", "%r", "%q", "%::z", "%:::z", "%#z",
];

fn formatted<T: std::fmt::Display>(value: T) -> Option<String> {
    let mut out = String::new();
    write!(out, "{value}").ok().map(|()| out)
}

fn random_pattern(rng: &mut Rng) -> String {
    let mut pattern = String::new();
    for _ in 0..rng.range(1, 6) {
        match rng.below(5) {
            0 => pattern.push_str(rng.pick(&[" ", "-", ":", "/", "T", ", ", "  ", "x", "é"])),
            _ => pattern.push_str(rng.pick(&SPECIFIERS)),
        }
    }
    pattern
}

fn strftime(report: &mut Report) {
    let mut rng = Rng(23);
    let mut used = Tally::new("strftime, used patterns (fixed/UTC/naive)");
    let mut random = Tally::new("strftime, random specifier mixes");
    let min = DateTime::<Utc>::MIN_UTC.timestamp() + 86_400;
    let max = DateTime::<Utc>::MAX_UTC.timestamp() - 86_400;
    for round in 0..600_000 {
        let (secs, nanos) = random_instant(&mut rng, min, max);
        let offset = random_offset(&mut rng);
        let Some(utc) = DateTime::from_timestamp(secs, nanos) else {
            continue;
        };
        let fixed = utc.with_timezone(&FixedOffset::east_opt(offset).expect("offset"));
        let instant = bt::Timestamp::from_parts(secs, nanos).expect("instant");
        let zoned = instant.to_offset(bt::Offset::from_seconds(offset).expect("offset"));
        let naive = fixed.naive_local();
        let local = zoned.datetime();
        let pattern_owned;
        let pattern: &str = if round % 2 == 0 {
            USED_PATTERNS[round / 2 % USED_PATTERNS.len()]
        } else {
            pattern_owned = random_pattern(&mut rng);
            &pattern_owned
        };
        let chrono = [
            formatted(utc.format(pattern)),
            formatted(fixed.format(pattern)),
            formatted(naive.format(pattern)),
            formatted(naive.date().format(pattern)),
            formatted(naive.time().format(pattern)),
        ];
        let bruhs = [
            formatted(instant.format(pattern)),
            formatted(zoned.format(pattern)),
            formatted(local.format(pattern)),
            formatted(local.date().format(pattern)),
            formatted(local.time().format(pattern)),
        ];
        let tally = if round % 2 == 0 {
            &mut used
        } else {
            &mut random
        };
        tally.check(chrono == bruhs, || {
            format!("{pattern:?} @{secs}.{nanos}{offset:+}: chrono {chrono:?} bruhs {bruhs:?}")
        });
    }
    report.add(used);
    report.add(random);
    let mut unsupported = Vec::new();
    let sample = DateTime::from_timestamp(0, 0).expect("epoch");
    for spec in NOT_SUPPORTED {
        let chrono_ok = formatted(sample.format(spec)).is_some();
        let bruhs_ok = formatted(bt::Timestamp::UNIX_EPOCH.format(spec)).is_some();
        unsupported.push(format!("{spec} chrono:{chrono_ok} bruhs:{bruhs_ok}"));
    }
    report.notes.push(format!(
        "not supported by design: {}",
        unsupported.join(", ")
    ));
}

// ---------------------------------------------------------------- parsing

#[derive(Clone, Copy)]
enum Kind {
    Date,
    Time,
    DateTime,
}

const PARSE_PATTERNS: [(&str, Kind); 9] = [
    ("%Y-%m-%d %H:%M", Kind::DateTime),
    ("%Y-%m-%dT%H:%M:%S%.f", Kind::DateTime),
    ("%Y-%m-%d %H:%M:%S%.f", Kind::DateTime),
    ("%Y-%m-%dT%H:%M:%S", Kind::DateTime),
    ("%Y-%m-%dT%H:%M", Kind::DateTime),
    ("%H:%M", Kind::Time),
    ("%I:%M %p", Kind::Time),
    ("%Y-%m-%d", Kind::Date),
    ("%b %-d, %Y %-I:%M %P", Kind::DateTime),
];

fn lenient_variant(rng: &mut Rng, text: &str) -> String {
    // Drop zero padding, add spaces, flip case, then the usual mutations.
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    let mut at_number_start = true;
    while let Some(c) = chars.next() {
        if c == '0'
            && at_number_start
            && chars.peek().is_some_and(|n| n.is_ascii_digit())
            && rng.chance(30)
        {
            continue;
        }
        at_number_start = !c.is_ascii_digit();
        if rng.chance(3) {
            out.push(' ');
        }
        out.push(if rng.chance(10) {
            c.to_ascii_lowercase()
        } else {
            c
        });
    }
    if rng.chance(5) {
        out.push(' ');
    }
    mutate(rng, out)
}

fn parsing(report: &mut Report) {
    let mut rng = Rng(31);
    let mut tally = Tally::new("parse_from_str, used patterns");
    let mut accepted = 0u64;
    for round in 0..1_500_000 {
        let (pattern, kind) = PARSE_PATTERNS[round % PARSE_PATTERNS.len()];
        let secs = rng.range(-70_000_000_000, 70_000_000_000);
        let nanos = match rng.below(3) {
            0 => 0,
            1 => rng.range(0, 999) as u32 * 1_000_000,
            _ => rng.range(0, 999_999_999) as u32,
        };
        let naive = DateTime::from_timestamp(secs, nanos)
            .expect("instant")
            .naive_utc();
        let mut text = naive.format(pattern).to_string();
        if rng.chance(5) {
            text = text.replacen(":5", ":60", 1);
        }
        let text = lenient_variant(&mut rng, &text);
        let (chrono, bruhs) = match kind {
            Kind::Date => (
                NaiveDate::parse_from_str(&text, pattern)
                    .ok()
                    .map(|d| d.to_string()),
                bt::Date::parse(&text, pattern).ok().map(|d| d.to_string()),
            ),
            Kind::Time => (
                NaiveTime::parse_from_str(&text, pattern)
                    .ok()
                    .map(|t| format!("{t:?}")),
                bt::Time::parse(&text, pattern)
                    .ok()
                    .map(|t| format!("{t:?}")),
            ),
            Kind::DateTime => (
                NaiveDateTime::parse_from_str(&text, pattern)
                    .ok()
                    .map(|t| format!("{t:?}")),
                bt::DateTime::parse(&text, pattern)
                    .ok()
                    .map(|t| format!("{t:?}")),
            ),
        };
        accepted += u64::from(chrono.is_some());
        tally.check(chrono == bruhs, || {
            format!("{pattern:?} {text:?}: chrono {chrono:?} bruhs {bruhs:?}")
        });
    }
    report.add(tally);
    report.notes.push(format!(
        "parse_from_str: {accepted} of 1500000 candidates were valid"
    ));

    let mut from_str = Tally::new("FromStr + serde for Date/Time/DateTime");
    for _ in 0..600_000 {
        let secs = rng.range(-70_000_000_000, 70_000_000_000);
        let nanos = match rng.below(3) {
            0 => 0,
            1 => rng.range(0, 999) as u32 * 1_000_000,
            _ => rng.range(0, 999_999_999) as u32,
        };
        let naive = DateTime::from_timestamp(secs, nanos)
            .expect("instant")
            .naive_utc();
        let (date_text, time_text, both_text) = (
            lenient_variant(&mut rng, &naive.date().to_string()),
            lenient_variant(&mut rng, &format!("{:?}", naive.time())),
            lenient_variant(&mut rng, &format!("{naive:?}")),
        );
        let chrono = (
            date_text.parse::<NaiveDate>().ok().map(|v| v.to_string()),
            time_text.parse::<NaiveTime>().ok().map(|v| v.to_string()),
            both_text
                .parse::<NaiveDateTime>()
                .ok()
                .map(|v| v.to_string()),
        );
        let bruhs = (
            date_text.parse::<bt::Date>().ok().map(|v| v.to_string()),
            time_text.parse::<bt::Time>().ok().map(|v| v.to_string()),
            both_text
                .parse::<bt::DateTime>()
                .ok()
                .map(|v| v.to_string()),
        );
        from_str.check(chrono == bruhs, || {
            format!("{date_text:?} {time_text:?} {both_text:?}: chrono {chrono:?} bruhs {bruhs:?}")
        });
        let ours = bruhs_from_naive(naive);
        let chrono_json = (
            serde_json::to_string(&naive.date()).expect("json"),
            serde_json::to_string(&naive.time()).expect("json"),
            serde_json::to_string(&naive).expect("json"),
        );
        let bruhs_json = (
            serde_json::to_string(&ours.date()).expect("json"),
            serde_json::to_string(&ours.time()).expect("json"),
            serde_json::to_string(&ours).expect("json"),
        );
        let back = (
            serde_json::from_str::<bt::Date>(&chrono_json.0).ok() == Some(ours.date()),
            serde_json::from_str::<bt::Time>(&chrono_json.1).ok() == Some(ours.time()),
            serde_json::from_str::<bt::DateTime>(&chrono_json.2).ok() == Some(ours),
        );
        from_str.check(
            chrono_json == bruhs_json && back == (true, true, true),
            || {
                format!(
                    "serde {naive:?}: chrono {chrono_json:?} bruhs {bruhs_json:?} back {back:?}"
                )
            },
        );
    }
    report.add(from_str);
}

// ---------------------------------------------------------------- arithmetic

fn random_date(rng: &mut Rng) -> NaiveDate {
    let min = NaiveDate::MIN.num_days_from_ce();
    let max = NaiveDate::MAX.num_days_from_ce();
    let days = match rng.below(5) {
        0 => rng.range(i64::from(min), i64::from(max)),
        1 => rng.range(i64::from(min), i64::from(min) + 400),
        2 => rng.range(i64::from(max) - 400, i64::from(max)),
        _ => rng.range(600_000, 800_000),
    };
    let date = NaiveDate::from_num_days_from_ce_opt(days as i32).expect("date");
    if rng.chance(30) {
        // Month ends and leap days are where clamping happens.
        let day = rng.range(28, 31) as u32;
        date.with_day(day).unwrap_or(date)
    } else {
        date
    }
}

fn to_bruhs_date(date: NaiveDate) -> bt::Date {
    bt::Date::new(date.year(), date.month(), date.day()).expect("date")
}

fn arithmetic(report: &mut Report) {
    let mut rng = Rng(41);
    let mut dates = Tally::new("date arithmetic (days, months, fields)");
    let mut construct = Tally::new("date construction (from_ymd)");
    let show = |d: Option<NaiveDate>| d.map(|d| d.to_string());
    let show_b = |d: Option<bt::Date>| d.map(|d| d.to_string());
    for _ in 0..1_500_000 {
        let date = random_date(&mut rng);
        let ours = to_bruhs_date(date);
        let days = match rng.below(4) {
            0 => rng.range(0, 40) as u64,
            1 => rng.range(0, 1_000_000) as u64,
            2 => rng.range(0, 200_000_000) as u64,
            _ => rng.next(),
        };
        let months = match rng.below(4) {
            0 => rng.range(0, 25) as u32,
            1 => rng.range(0, 10_000) as u32,
            2 => rng.range(0, 7_000_000) as u32,
            _ => rng.next() as u32,
        };
        let signed = rng.range(-3_000_000, 3_000_000);
        let other = random_date(&mut rng);
        let chrono = (
            show(date.checked_add_days(Days::new(days))),
            show(date.checked_sub_days(Days::new(days))),
            show(date.checked_add_months(Months::new(months))),
            show(date.checked_sub_months(Months::new(months))),
            (
                date.weekday().num_days_from_monday(),
                date.ordinal(),
                date.leap_year(),
            ),
            (show(date.succ_opt()), show(date.pred_opt())),
            (
                show(date.with_day(months % 33)),
                show(date.with_month(months % 14)),
            ),
            (
                show(date.checked_add_signed(TimeDelta::days(signed))),
                (date - other).num_days(),
            ),
        );
        let bruhs = (
            show_b(ours.checked_add_days(days)),
            show_b(ours.checked_sub_days(days)),
            show_b(ours.checked_add_months(months)),
            show_b(ours.checked_sub_months(months)),
            (
                ours.weekday().num_days_from_monday(),
                ours.ordinal(),
                ours.is_leap_year(),
            ),
            (show_b(ours.succ()), show_b(ours.pred())),
            (
                show_b(ours.with_day(months % 33)),
                show_b(ours.with_month(months % 14)),
            ),
            (
                show_b(ours.add_days(signed)),
                (ours - to_bruhs_date(other)).num_days(),
            ),
        );
        dates.check(chrono == bruhs, || {
            format!("{date} +{days}d +{months}m: chrono {chrono:?} bruhs {bruhs:?}")
        });

        let year = match rng.below(3) {
            0 => rng.range(-300_000, 300_000),
            1 => rng.range(-262_145, -262_140),
            _ => rng.range(262_140, 262_145),
        } as i32;
        let (month, day) = (rng.range(0, 13) as u32, rng.range(0, 32) as u32);
        construct.check(
            show(NaiveDate::from_ymd_opt(year, month, day))
                == show_b(bt::Date::new(year, month, day)),
            || format!("{year}-{month}-{day}"),
        );
    }
    report.add(dates);
    report.add(construct);

    // Zoned month/day steps re-resolve the wall time like chrono's
    // DateTime::checked_add_days/months (None when skipped or repeated).
    let mut zoned = Tally::new("zoned add days/months (UTC, fixed, IANA)");
    let names: Vec<&'static str> = chrono_tz::TZ_VARIANTS.iter().map(|tz| tz.name()).collect();
    for _ in 0..400_000 {
        // Results stay before 2100, where chrono-tz stops having DST.
        let secs = rng.range(START_1800, START_2100 - 86_400 * 1_400);
        let name = *rng.pick(&names);
        let chrono_zone: Tz = name.parse().expect("zone");
        let zone = bt::Zone::named(name).expect("zone");
        let utc = DateTime::from_timestamp(secs, 0).expect("instant");
        let instant = bt::Timestamp::from_secs(secs).expect("instant");
        let days = rng.range(0, 400) as u64;
        let months = rng.range(0, 30) as u32;
        let key = |dt: Option<i64>| dt;
        let chrono = (
            key(utc.checked_add_days(Days::new(days)).map(|d| d.timestamp())),
            key(utc
                .with_timezone(&chrono_zone)
                .checked_add_days(Days::new(days))
                .map(|d| d.timestamp())),
            key(utc
                .with_timezone(&chrono_zone)
                .checked_sub_months(Months::new(months))
                .map(|d| d.timestamp())),
            key(utc
                .with_timezone(&chrono_zone)
                .checked_add_months(Months::new(months))
                .map(|d| d.timestamp())),
        );
        let bruhs = (
            key(instant
                .to_zone(&bt::Zone::UTC)
                .checked_add_days(days)
                .map(|d| d.as_secs())),
            key(instant
                .to_zone(&zone)
                .checked_add_days(days)
                .map(|d| d.as_secs())),
            key(instant
                .to_zone(&zone)
                .checked_sub_months(months)
                .map(|d| d.as_secs())),
            key(instant
                .to_zone(&zone)
                .checked_add_months(months)
                .map(|d| d.as_secs())),
        );
        zoned.check(chrono == bruhs, || {
            format!("{name} @{secs} +{days}d ±{months}m: chrono {chrono:?} bruhs {bruhs:?}")
        });
    }
    report.add(zoned);

    let mut stamps = Tally::new("timestamp conversions (secs/millis/parts)");
    let edges = [
        DateTime::<Utc>::MIN_UTC.timestamp(),
        DateTime::<Utc>::MAX_UTC.timestamp(),
        DateTime::<Utc>::MIN_UTC.timestamp_millis(),
        DateTime::<Utc>::MAX_UTC.timestamp_millis(),
        0,
        i64::MIN,
        i64::MAX,
    ];
    for _ in 0..2_000_000 {
        let value = match rng.below(5) {
            0 => rng.next() as i64,
            1 => *rng.pick(&edges) + rng.range(-1000, 1000),
            2 => rng.range(-10_000_000_000_000, 10_000_000_000_000),
            _ => rng.range(-20_000_000_000_000_000, 20_000_000_000_000_000),
        };
        let nanos = match rng.below(3) {
            0 => 0,
            1 => rng.range(0, 1_999_999_999) as u32,
            _ => rng.next() as u32,
        };
        let civil = |dt: DateTime<Utc>| {
            (
                dt.timestamp(),
                dt.timestamp_millis(),
                dt.timestamp_subsec_nanos(),
                format!("{:?}", dt.naive_utc()),
            )
        };
        let civil_b = |t: bt::Timestamp| {
            (
                t.as_secs(),
                t.as_millis(),
                t.subsec_nanos(),
                format!("{:?}", t.datetime()),
            )
        };
        let chrono = (
            DateTime::from_timestamp_millis(value).map(civil),
            DateTime::from_timestamp(value, 0).map(civil),
            DateTime::from_timestamp(value, nanos).map(civil),
        );
        let bruhs = (
            bt::Timestamp::from_millis(value).map(civil_b),
            bt::Timestamp::from_secs(value).map(civil_b),
            bt::Timestamp::from_parts(value, nanos).map(civil_b),
        );
        stamps.check(chrono == bruhs, || {
            format!("{value} {nanos}: chrono {chrono:?} bruhs {bruhs:?}")
        });
    }
    report.add(stamps);

    let mut spans = Tally::new("spans (constructors, num_*, differences)");
    for _ in 0..1_000_000 {
        let count = match rng.below(3) {
            0 => rng.range(-100_000, 100_000),
            1 => rng.next() as i64 >> rng.range(0, 40),
            _ => rng.next() as i64,
        };
        let parts = |d: TimeDelta| {
            (
                d.num_days(),
                d.num_hours(),
                d.num_minutes(),
                d.num_seconds(),
                d.num_milliseconds(),
            )
        };
        let parts_b = |s: bt::Span| {
            (
                s.num_days(),
                s.num_hours(),
                s.num_minutes(),
                s.num_seconds(),
                s.num_milliseconds(),
            )
        };
        let chrono = (
            TimeDelta::try_days(count).map(parts),
            TimeDelta::try_hours(count).map(parts),
            TimeDelta::try_minutes(count).map(parts),
            TimeDelta::try_seconds(count).map(parts),
            parts(TimeDelta::milliseconds(count)),
        );
        let bruhs = (
            bt::Span::try_days(count).map(parts_b),
            bt::Span::try_hours(count).map(parts_b),
            bt::Span::try_minutes(count).map(parts_b),
            bt::Span::try_seconds(count).map(parts_b),
            parts_b(bt::Span::milliseconds(count)),
        );
        spans.check(chrono == bruhs, || {
            format!("{count}: chrono {chrono:?} bruhs {bruhs:?}")
        });
        let (a, an) = random_instant(&mut rng, START_1800, START_2100);
        let (b, bn) = random_instant(&mut rng, START_1800, START_2100);
        let (an, bn) = (an % 1_000_000_000, bn % 1_000_000_000);
        let chrono = parts(
            DateTime::from_timestamp(a, an)
                .expect("a")
                .signed_duration_since(DateTime::from_timestamp(b, bn).expect("b")),
        );
        let bruhs = parts_b(
            bt::Timestamp::from_parts(a, an).expect("a")
                - bt::Timestamp::from_parts(b, bn).expect("b"),
        );
        spans.check(chrono == bruhs, || {
            format!("{a}.{an} - {b}.{bn}: chrono {chrono:?} bruhs {bruhs:?}")
        });
    }
    report.add(spans);
}

// ---------------------------------------------------------------- machine zone

const LOCAL_ZONES: [&str; 16] = [
    "America/Los_Angeles",
    "America/Chicago",
    "America/New_York",
    "America/Sao_Paulo",
    "Europe/London",
    "Europe/Berlin",
    "Australia/Lord_Howe",
    "Asia/Kolkata",
    "Asia/Tokyo",
    "Pacific/Apia",
    "Africa/Casablanca",
    "UTC",
    ":America/Denver",
    "EST5EDT,M3.2.0,M11.1.0",
    "<+0330>-3:30",
    "",
];

#[derive(Default)]
struct LocalCounts {
    offsets: (u64, u64),
    resolution: (u64, u64),
    ambiguous_order: u64,
    boundary_second: u64,
    unexplained: Vec<String>,
}

/// Runs in a child process with `TZ` set: chrono's `Local` against
/// `Zone::local()`, both reading the system zoneinfo.
fn local_child() -> ExitCode {
    let zone = bt::Zone::local();
    let mut counts = LocalCounts::default();
    let offset_chrono = |utc: i64| {
        Local
            .offset_from_utc_datetime(&naive_from_secs(utc))
            .local_minus_utc()
    };
    let offset_bruhs = |utc: i64| {
        zone.offset_at(bt::Timestamp::from_secs(utc).expect("in range"))
            .seconds()
    };
    let mut transitions = Vec::new();
    let start = -2_208_988_800; // 1900
    let mut utc = start;
    let mut previous = offset_chrono(utc);
    while utc < START_2100 {
        let chrono = offset_chrono(utc);
        let bruhs = offset_bruhs(utc);
        counts.offsets.0 += 1;
        if chrono != bruhs {
            counts.offsets.1 += 1;
            if counts.unexplained.len() < 5 {
                counts
                    .unexplained
                    .push(format!("offset @{utc}: chrono {chrono} bruhs {bruhs}"));
            }
        }
        if chrono != previous {
            let at = bisect(utc - 3600, utc, offset_chrono);
            transitions.push((at, offset_chrono(at - 1), offset_chrono(at)));
        }
        previous = chrono;
        utc += 3600;
    }
    let mut check = |local: i64, edges: &[(i64, i32, i32)]| {
        let naive = naive_from_secs(local);
        let chrono = chrono_resolution(Local.from_local_datetime(&naive));
        let bruhs = bruhs_resolution(zone.resolve(bruhs_from_naive(naive)));
        counts.resolution.0 += 1;
        if chrono == bruhs {
            return;
        }
        counts.resolution.1 += 1;
        match (&chrono, &bruhs) {
            (Resolution::Ambiguous(a, b), Resolution::Ambiguous(c, d)) if a == d && b == c => {
                counts.ambiguous_order += 1;
                return;
            }
            _ => {}
        }
        // chrono's Local treats the exact wall time where a transition's
        // old offset ends as still in that offset.
        let at_boundary = edges
            .iter()
            .any(|(at, before, _)| local == at + i64::from(*before));
        if at_boundary {
            counts.boundary_second += 1;
        } else if counts.unexplained.len() < 5 {
            counts
                .unexplained
                .push(format!("local {naive}: chrono {chrono:?} bruhs {bruhs:?}"));
        }
    };
    let edges = transitions.clone();
    for &(at, before, after) in &transitions {
        for edge in [at + i64::from(before), at + i64::from(after)] {
            for local in edge - 2..=edge + 2 {
                check(local, &edges);
            }
        }
        let mut local = at + i64::from(before.min(after)) - 7200;
        while local <= at + i64::from(before.max(after)) + 7200 {
            check(local, &edges);
            local += 600;
        }
    }
    let mut rng = Rng(53);
    for _ in 0..200_000 {
        check(rng.range(start, START_2100 - 1), &edges);
    }
    let unexplained = counts.resolution.1 - counts.ambiguous_order - counts.boundary_second;
    println!(
        "{} {} {} {} {} {} {}",
        counts.offsets.0,
        counts.offsets.1,
        counts.resolution.0,
        counts.resolution.1,
        counts.ambiguous_order,
        counts.boundary_second,
        unexplained
    );
    for line in counts.unexplained {
        eprintln!("{line}");
    }
    ExitCode::SUCCESS
}

fn machine_zone(report: &mut Report) {
    let exe = std::env::current_exe().expect("own path");
    let mut offsets = Tally::new("machine zone offsets vs chrono Local");
    let mut resolution = Tally::new("machine zone local -> instant (unexplained)");
    let (mut order, mut boundary, mut total) = (0, 0, 0);
    for zone in LOCAL_ZONES {
        let output = std::process::Command::new(&exe)
            .args(["local"])
            .env("TZ", zone)
            .output()
            .expect("child runs");
        let text = String::from_utf8_lossy(&output.stdout);
        let numbers: Vec<u64> = text
            .split_whitespace()
            .filter_map(|n| n.parse().ok())
            .collect();
        let [o_cases, o_bad, r_cases, r_bad, r_order, r_boundary, r_unexplained] = numbers[..]
        else {
            panic!(
                "child for {zone:?} failed: {text} {}",
                String::from_utf8_lossy(&output.stderr)
            );
        };
        offsets.cases += o_cases;
        offsets.mismatches += o_bad;
        resolution.cases += r_cases;
        resolution.mismatches += r_unexplained;
        order += r_order;
        boundary += r_boundary;
        total += r_bad;
        for line in String::from_utf8_lossy(&output.stderr).lines() {
            if offsets.examples.len() < 8 {
                offsets.examples.push(format!("TZ={zone:?} {line}"));
            }
        }
    }
    report.add(offsets);
    report.add(resolution);
    report.notes.push(format!(
        "machine zone: {total} resolutions differ from chrono's Local, all intentional: {order} repeated-hour pairs chrono listed later-first, {boundary} wall times exactly at a transition edge"
    ));
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("local") {
        return local_child();
    }
    let only = args.get(1).cloned();
    let mut report = Report {
        tallies: Vec::new(),
        notes: Vec::new(),
    };
    println!(
        "bruhs-time {} (tzdata {}) vs chrono 0.4.45 + chrono-tz 0.10.4 (tzdata {})",
        env!("CARGO_PKG_VERSION"),
        bt::TZDATA_VERSION,
        chrono_tz::IANA_TZDB_VERSION
    );
    let started = std::time::Instant::now();
    let run = |name: &str| only.as_deref().is_none_or(|only| only == name);
    if run("zones") {
        zones(&mut report);
    }
    if run("rfc") {
        rfc(&mut report);
    }
    if run("strftime") {
        strftime(&mut report);
    }
    if run("parse") {
        parsing(&mut report);
    }
    if run("arithmetic") {
        arithmetic(&mut report);
    }
    if run("local") || run("machine") {
        machine_zone(&mut report);
    }
    let cases: u64 = report.tallies.iter().map(|t| t.cases).sum();
    let mismatches: u64 = report.tallies.iter().map(|t| t.mismatches).sum();
    for note in &report.notes {
        println!("note: {note}");
    }
    println!(
        "TOTAL {cases} cases, {mismatches} mismatches in {:.0?}",
        started.elapsed()
    );
    if mismatches == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
