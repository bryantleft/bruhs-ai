//! Behaviour tests on known zone transitions, RFC 3339 edges and calendar
//! arithmetic. `bench/time-parity` checks the same ground against chrono at
//! scale; these pin the cases that matter by name.

use crate::{
    Abbreviation, Date, DateTime, Offset, ParseErrorKind, Precision, Resolved, Span, Time,
    Timestamp, Weekday, Zone, Zoned,
};

fn zone(name: &str) -> Zone {
    Zone::named(name).unwrap_or_else(|| panic!("{name} is in the embedded database"))
}

fn utc(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> Timestamp {
    DateTime::new(year, month, day, hour, minute, second)
        .expect("valid wall time")
        .assume_utc()
}

fn wall(year: i32, month: u32, day: u32, hour: u32, minute: u32, second: u32) -> DateTime {
    DateTime::new(year, month, day, hour, minute, second).expect("valid wall time")
}

fn secs(seconds: i64) -> Span {
    Span::seconds(seconds)
}

/// Offset in seconds and abbreviation at `instant`.
fn at(zone: &Zone, instant: Timestamp) -> (i32, String) {
    (
        zone.offset_at(instant).seconds(),
        zone.abbreviation_at(instant).to_string(),
    )
}

/// The UTC instant and offset a resolution picked.
fn picked(zoned: Zoned) -> (Timestamp, i32) {
    (zoned.timestamp(), zoned.offset().seconds())
}

#[test]
fn los_angeles_springs_forward_and_falls_back() {
    let la = zone("America/Los_Angeles");
    // 2024-03-10 02:00 PST becomes 03:00 PDT at 10:00 UTC.
    let spring = utc(2024, 3, 10, 10, 0, 0);
    assert_eq!(at(&la, spring - secs(1)), (-8 * 3600, "PST".into()));
    assert_eq!(at(&la, spring), (-7 * 3600, "PDT".into()));
    assert_eq!(
        spring
            .to_zone(&la)
            .format("%Y-%m-%d %H:%M:%S %Z")
            .to_string(),
        "2024-03-10 03:00:00 PDT"
    );
    // The skipped hour is a gap, its edges are not.
    assert_eq!(la.resolve(wall(2024, 3, 10, 2, 0, 0)), Resolved::Gap);
    assert_eq!(la.resolve(wall(2024, 3, 10, 2, 59, 59)), Resolved::Gap);
    assert_eq!(
        la.resolve(wall(2024, 3, 10, 1, 59, 59)).map(picked),
        Resolved::Single((spring - secs(1), -8 * 3600))
    );
    assert_eq!(
        la.resolve(wall(2024, 3, 10, 3, 0, 0)).map(picked),
        Resolved::Single((spring, -7 * 3600))
    );

    // 2024-11-03 02:00 PDT falls back to 01:00 PST at 09:00 UTC.
    let fall = utc(2024, 11, 3, 9, 0, 0);
    assert_eq!(at(&la, fall - secs(1)), (-7 * 3600, "PDT".into()));
    assert_eq!(at(&la, fall), (-8 * 3600, "PST".into()));
    // 01:00-01:59:59 happens twice; earlier instant first.
    let repeated = la.resolve(wall(2024, 11, 3, 1, 30, 0));
    assert_eq!(
        repeated.map(picked),
        Resolved::Ambiguous(
            (fall - secs(1800), -7 * 3600),
            (fall + secs(1800), -8 * 3600)
        )
    );
    assert_eq!(
        repeated.earliest().map(|z| z.timestamp()),
        Some(fall - secs(1800))
    );
    assert_eq!(
        repeated.latest().map(|z| z.timestamp()),
        Some(fall + secs(1800))
    );
    assert_eq!(repeated.single(), None);
    // 02:00 itself is only PST: the span is half open.
    assert_eq!(
        la.resolve(wall(2024, 11, 3, 2, 0, 0)).map(picked),
        Resolved::Single((fall + secs(3600), -8 * 3600))
    );
    assert!(matches!(
        la.resolve(wall(2024, 11, 3, 1, 0, 0)),
        Resolved::Ambiguous(..)
    ));
}

#[test]
fn london_switches_between_gmt_and_bst_at_one_utc() {
    let london = zone("Europe/London");
    let spring = utc(2024, 3, 31, 1, 0, 0);
    assert_eq!(at(&london, spring - secs(1)), (0, "GMT".into()));
    assert_eq!(at(&london, spring), (3600, "BST".into()));
    assert_eq!(london.resolve(wall(2024, 3, 31, 1, 30, 0)), Resolved::Gap);

    let fall = utc(2024, 10, 27, 1, 0, 0);
    assert_eq!(at(&london, fall - secs(1)), (3600, "BST".into()));
    assert_eq!(at(&london, fall), (0, "GMT".into()));
    assert_eq!(
        london.resolve(wall(2024, 10, 27, 1, 15, 0)).map(picked),
        Resolved::Ambiguous((fall - secs(2700), 3600), (fall + secs(900), 0))
    );
    assert_eq!(
        fall.to_zone(&london).to_rfc3339(),
        "2024-10-27T01:00:00+00:00"
    );
}

#[test]
fn lord_howe_shifts_by_thirty_minutes() {
    let lord_howe = zone("Australia/Lord_Howe");
    // Daylight time ends 2024-04-07 02:00 +11 (15:00 UTC the day before),
    // back to +10:30.
    let end = utc(2024, 4, 6, 15, 0, 0);
    assert_eq!(at(&lord_howe, end - secs(1)), (11 * 3600, "+11".into()));
    assert_eq!(at(&lord_howe, end), (10 * 3600 + 1800, "+1030".into()));
    assert_eq!(
        lord_howe.resolve(wall(2024, 4, 7, 1, 45, 0)).map(picked),
        Resolved::Ambiguous(
            (end - secs(900), 11 * 3600),
            (end + secs(900), 10 * 3600 + 1800)
        )
    );
    // It starts again 2024-10-06 02:00 +10:30, skipping to 02:30.
    let start = utc(2024, 10, 5, 15, 30, 0);
    assert_eq!(at(&lord_howe, start - secs(1)).0, 10 * 3600 + 1800);
    assert_eq!(at(&lord_howe, start).0, 11 * 3600);
    assert_eq!(
        lord_howe.resolve(wall(2024, 10, 6, 2, 15, 0)),
        Resolved::Gap
    );
    assert!(matches!(
        lord_howe.resolve(wall(2024, 10, 6, 2, 30, 0)),
        Resolved::Single(_)
    ));
    assert_eq!(
        start
            .to_zone(&lord_howe)
            .format("%H:%M %z %:z %Z")
            .to_string(),
        "02:30 +1100 +11:00 +11"
    );
}

#[test]
fn kolkata_is_a_fixed_half_hour_offset() {
    let kolkata = zone("Asia/Kolkata");
    let offset = 5 * 3600 + 1800;
    for (year, month) in [(1990, 1), (2024, 3), (2024, 11), (2077, 7)] {
        let instant = utc(year, month, 15, 12, 0, 0);
        assert_eq!(at(&kolkata, instant), (offset, "IST".into()));
        assert_eq!(
            kolkata
                .resolve(wall(year, month, 15, 17, 30, 0))
                .map(picked),
            Resolved::Single((instant, offset))
        );
    }
    assert_eq!(
        utc(2024, 3, 1, 0, 0, 0)
            .to_zone(&kolkata)
            .format("%Y-%m-%d %H:%M %Z")
            .to_string(),
        "2024-03-01 05:30 IST"
    );
}

#[test]
fn apia_skips_the_thirtieth_of_december_2011() {
    let apia = zone("Pacific/Apia");
    // 2011-12-29 23:59:59 -10:00 is followed by 2011-12-31 00:00:00 +14:00.
    let jump = utc(2011, 12, 30, 10, 0, 0);
    assert_eq!(at(&apia, jump - secs(1)).0, -10 * 3600);
    assert_eq!(at(&apia, jump).0, 14 * 3600);
    assert_eq!(
        (jump - secs(1)).to_zone(&apia).datetime(),
        wall(2011, 12, 29, 23, 59, 59)
    );
    assert_eq!(jump.to_zone(&apia).datetime(), wall(2011, 12, 31, 0, 0, 0));
    for hour in [0, 9, 12, 23] {
        assert_eq!(
            apia.resolve(wall(2011, 12, 30, hour, 0, 0)),
            Resolved::Gap,
            "2011-12-30 {hour}:00 never happened in Apia"
        );
    }
    // A day step that lands in the missing day has no answer.
    let before = (jump - secs(3600)).to_zone(&apia);
    assert_eq!(before.checked_add_days(1), None);
    assert_eq!(
        before.checked_add_days(2).map(|z| z.datetime()),
        Some(wall(2011, 12, 31, 23, 0, 0))
    );
}

#[test]
fn daylight_time_continues_past_the_explicit_transitions() {
    // The compiled data lists transitions to 2037; the footer rule covers the
    // rest, including after 2099 where chrono-tz stopped.
    let la = zone("America/Los_Angeles");
    assert_eq!(at(&la, utc(2150, 7, 1, 0, 0, 0)), (-7 * 3600, "PDT".into()));
    assert_eq!(at(&la, utc(2150, 1, 1, 0, 0, 0)), (-8 * 3600, "PST".into()));
    let sydney = zone("Australia/Sydney");
    assert_eq!(at(&sydney, utc(2205, 1, 1, 0, 0, 0)).0, 11 * 3600);
    assert_eq!(at(&sydney, utc(2205, 7, 1, 0, 0, 0)).0, 10 * 3600);
}

#[test]
fn zone_names_and_fixed_zones() {
    assert_eq!(zone("UTC").name(), Some("UTC"));
    assert_eq!(Zone::named("america/los_angeles"), None);
    assert_eq!(Zone::named("Mars/Olympus_Mons"), None);
    assert!(crate::zone_names().any(|name| name == "Pacific/Apia"));
    assert_eq!(crate::zone_names().count(), 597);
    assert_eq!(crate::TZDATA_VERSION, "2025b");

    let plus = Zone::fixed(Offset::from_seconds(5 * 3600 + 1800).expect("offset"));
    let instant = utc(2024, 1, 1, 0, 0, 0);
    assert_eq!(plus.name(), None);
    assert_eq!(
        plus.abbreviation_at(instant),
        Abbreviation::Offset(Offset::from_seconds(19_800).expect("offset"))
    );
    assert_eq!(
        instant.to_zone(&plus).format("%H:%M %Z|%z|%:z").to_string(),
        "05:30 +05:30|+0530|+05:30"
    );
    assert_eq!(
        instant.format("%Y-%m-%d %H:%M %Z").to_string(),
        "2024-01-01 00:00 UTC"
    );
    assert_eq!(Offset::from_seconds(86_400), None);
    assert_eq!(Offset::from_seconds(-86_400), None);
}

#[test]
fn rfc3339_parsing_edges() {
    let parse = |text: &str| Zoned::parse_rfc3339(text);
    let instant = utc(2024, 2, 29, 12, 34, 56);

    // Separators and zone letters are case-insensitive; a space also works.
    for text in [
        "2024-02-29T12:34:56Z",
        "2024-02-29t12:34:56z",
        "2024-02-29 12:34:56Z",
        "2024-02-29T14:34:56+02:00",
        "2024-02-29T07:04:56\u{2212}05:30",
    ] {
        assert_eq!(parse(text).map(|z| z.timestamp()), Ok(instant), "{text}");
    }
    assert_eq!(
        parse("2024-02-29T14:34:56+02:00").map(|z| z.offset().seconds()),
        Ok(7200)
    );
    // `-00:00` and `Z` are both UTC.
    assert_eq!(
        parse("2024-02-29T12:34:56-00:00").map(|z| z.offset()),
        Ok(Offset::UTC)
    );

    // Any number of fraction digits; extra ones are cut, not rounded.
    let nanos = |text: &str| parse(text).map(|z| z.timestamp().subsec_nanos());
    assert_eq!(nanos("2024-02-29T12:34:56.5Z"), Ok(500_000_000));
    assert_eq!(nanos("2024-02-29T12:34:56.123456789999Z"), Ok(123_456_789));

    // A leap second parses and stays inside its minute.
    let leap = parse("2016-12-31T23:59:60.25Z").expect("leap second");
    assert_eq!(leap.as_secs(), utc(2016, 12, 31, 23, 59, 59).as_secs());
    assert_eq!(leap.timestamp().subsec_nanos(), 1_250_000_000);
    assert_eq!(leap.to_rfc3339(), "2016-12-31T23:59:60.250+00:00");
    assert_eq!(leap.as_millis(), utc(2017, 1, 1, 0, 0, 0).as_millis() + 250);

    let kind = |text: &str| parse(text).map(|_| ()).map_err(|e| e.kind());
    assert_eq!(
        kind("2024-02-30T00:00:00Z"),
        Err(ParseErrorKind::OutOfRange)
    );
    assert_eq!(
        kind("2023-02-29T00:00:00Z"),
        Err(ParseErrorKind::OutOfRange)
    );
    assert_eq!(
        kind("2024-01-01T24:00:00Z"),
        Err(ParseErrorKind::OutOfRange)
    );
    assert_eq!(
        kind("2024-01-01T00:00:00+24:00"),
        Err(ParseErrorKind::OutOfRange)
    );
    assert_eq!(
        kind("2024-01-01T00:00:00+0100"),
        Err(ParseErrorKind::Invalid)
    );
    assert_eq!(kind("2024-01-01T00:00:00"), Err(ParseErrorKind::TooShort));
    assert_eq!(kind("2024-01-01T00:00:00Z "), Err(ParseErrorKind::TooLong));
    assert_eq!(kind("2024-1-01T00:00:00Z"), Err(ParseErrorKind::Invalid));
    assert!(parse("").is_err());
    assert!(parse("2024-01-01T00:00:00.Z").is_err());

    // The lenient FromStr behind `"…".parse::<Timestamp>()`.
    let lenient = |text: &str| text.parse::<Timestamp>();
    assert_eq!(lenient("2024-02-29 12:34:56 UTC"), Ok(instant));
    assert_eq!(lenient("2024-02-29T12:34:56+0000"), Ok(instant));
    assert_eq!(lenient(" 2024-2-29 12:34:56 Z"), Ok(instant));
    assert!(lenient("2024-02-29").is_err());
}

#[test]
fn rfc3339_formatting() {
    let instant =
        Timestamp::from_parts(utc(2024, 5, 6, 7, 8, 9).as_secs(), 120_000_000).expect("instant");
    assert_eq!(instant.to_rfc3339(), "2024-05-06T07:08:09.120+00:00");
    assert_eq!(
        instant.to_rfc3339_with(Precision::Millis, true),
        "2024-05-06T07:08:09.120Z"
    );
    assert_eq!(
        instant.to_rfc3339_with(Precision::Seconds, true),
        "2024-05-06T07:08:09Z"
    );
    assert_eq!(
        instant.to_rfc3339_with(Precision::Micros, false),
        "2024-05-06T07:08:09.120000+00:00"
    );
    assert_eq!(
        instant.to_rfc3339_with(Precision::Nanos, true),
        "2024-05-06T07:08:09.120000000Z"
    );
    assert_eq!(
        utc(2024, 5, 6, 7, 8, 9).to_rfc3339(),
        "2024-05-06T07:08:09+00:00"
    );
    let tokyo = instant.to_zone(&zone("Asia/Tokyo"));
    assert_eq!(tokyo.to_rfc3339(), "2024-05-06T16:08:09.120+09:00");
    // `zulu` only shortens a zero offset.
    assert_eq!(
        tokyo.to_rfc3339_with(Precision::Seconds, true),
        "2024-05-06T16:08:09+09:00"
    );
    // Years outside four digits keep a sign, like chrono.
    assert_eq!(
        utc(10_000, 1, 1, 0, 0, 0).to_rfc3339(),
        "+10000-01-01T00:00:00+00:00"
    );
    // Round trip.
    let back = Zoned::parse_rfc3339(&tokyo.to_rfc3339()).expect("round trip");
    assert_eq!(back.timestamp(), instant);
    assert_eq!(back.offset().seconds(), 9 * 3600);
}

#[test]
fn month_steps_clamp_to_the_last_day() {
    let date = |y, m, d| Date::new(y, m, d).expect("valid date");
    assert_eq!(
        date(2023, 1, 31).checked_add_months(1),
        Some(date(2023, 2, 28))
    );
    assert_eq!(
        date(2024, 1, 31).checked_add_months(1),
        Some(date(2024, 2, 29))
    );
    assert_eq!(
        date(2024, 3, 31).checked_sub_months(1),
        Some(date(2024, 2, 29))
    );
    assert_eq!(
        date(2024, 5, 31).checked_add_months(1),
        Some(date(2024, 6, 30))
    );
    assert_eq!(
        date(2024, 2, 29).checked_add_months(12),
        Some(date(2025, 2, 28))
    );
    assert_eq!(
        date(2024, 2, 29).checked_add_months(48),
        Some(date(2028, 2, 29))
    );
    assert_eq!(
        date(2024, 12, 15).checked_add_months(1),
        Some(date(2025, 1, 15))
    );
    assert_eq!(
        date(2024, 1, 15).checked_sub_months(1),
        Some(date(2023, 12, 15))
    );
    // Clamping does not carry: Jan 31 + 1 + 1 months is Mar 28 in 2023.
    let twice = date(2023, 1, 31)
        .checked_add_months(1)
        .and_then(|d| d.checked_add_months(1));
    assert_eq!(twice, Some(date(2023, 3, 28)));
    assert_eq!(
        date(2023, 1, 31).checked_add_months(2),
        Some(date(2023, 3, 31))
    );
    assert_eq!(Date::MAX.checked_add_months(1), None);
    assert_eq!(Date::MIN.checked_sub_months(1), None);
    assert_eq!(
        date(2024, 1, 31).checked_add_months(0),
        Some(date(2024, 1, 31))
    );

    // Wall-clock month steps keep the time of day.
    let la = zone("America/Los_Angeles");
    let jan = la
        .resolve(wall(2024, 1, 31, 9, 15, 0))
        .single()
        .expect("unambiguous");
    assert_eq!(
        jan.checked_add_months(1).map(|z| z.datetime()),
        Some(wall(2024, 2, 29, 9, 15, 0))
    );
}

#[test]
fn leap_years_weekdays_and_ordinals() {
    let date = |y, m, d| Date::new(y, m, d).expect("valid date");
    assert!(date(2000, 1, 1).is_leap_year());
    assert!(!date(1900, 1, 1).is_leap_year());
    assert!(date(2024, 1, 1).is_leap_year());
    assert!(!date(2100, 1, 1).is_leap_year());
    assert_eq!(Date::new(2100, 2, 29), None);
    assert_eq!(Date::new(2024, 4, 31), None);
    assert_eq!(Date::new(2024, 13, 1), None);
    assert_eq!(Date::new(2024, 0, 1), None);
    assert_eq!(date(2024, 2, 1).days_in_month(), 29);

    assert_eq!(date(1970, 1, 1).weekday(), Weekday::Thu);
    assert_eq!(date(2000, 2, 29).weekday(), Weekday::Tue);
    assert_eq!(date(2024, 12, 25).weekday(), Weekday::Wed);
    assert_eq!(date(1600, 3, 1).weekday(), Weekday::Wed);
    assert_eq!(date(2024, 12, 31).ordinal(), 366);
    assert_eq!(date(2023, 12, 31).ordinal(), 365);
    assert_eq!(date(2024, 3, 1).ordinal(), 61);

    assert_eq!(date(2024, 2, 28).succ(), Some(date(2024, 2, 29)));
    assert_eq!(date(2024, 3, 1).pred(), Some(date(2024, 2, 29)));
    assert_eq!(
        date(2024, 12, 31).checked_add_days(1),
        Some(date(2025, 1, 1))
    );
    assert_eq!(date(2024, 3, 1) - date(2024, 2, 1), Span::days(29));
    assert_eq!(Date::MAX.succ(), None);
    assert_eq!(Date::MIN.pred(), None);
    assert_eq!(Date::default(), date(1970, 1, 1));
}

#[test]
fn timestamps_convert_like_unix_time() {
    assert_eq!(Timestamp::from_millis(-1).map(|t| t.as_secs()), Some(-1));
    assert_eq!(
        Timestamp::from_millis(-1).map(|t| t.subsec_nanos()),
        Some(999_000_000)
    );
    assert_eq!(
        Timestamp::from_millis(1_700_000_000_123).map(|t| t.datetime()),
        DateTime::new(2023, 11, 14, 22, 13, 20)
            .and_then(|dt| Some(dt.with_time(Time::from_hms_milli(22, 13, 20, 123)?)))
    );
    assert_eq!(Timestamp::from_millis(i64::MAX), None);
    assert_eq!(Timestamp::from_millis(i64::MIN), None);
    assert_eq!(Timestamp::from_secs(i64::MAX), None);
    assert_eq!(Timestamp::from_parts(0, 1_000_000_000), None);
    assert_eq!(
        Timestamp::from_secs(-62_135_596_800).map(|t| t.date()),
        Date::new(1, 1, 1)
    );
    assert_eq!(Timestamp::MAX.date(), Date::MAX);
    assert_eq!(Timestamp::MIN.date(), Date::MIN);
    assert!(Timestamp::now() > utc(2024, 1, 1, 0, 0, 0));

    let a = utc(2024, 1, 1, 0, 0, 0);
    let b = a + Span::hours(36) + Span::milliseconds(1);
    assert_eq!((b - a).num_hours(), 36);
    assert_eq!((a - b).num_hours(), -36);
    assert_eq!((a - b).num_milliseconds(), -(36 * 3_600_000 + 1));
    assert_eq!(Span::milliseconds(-1_500).num_seconds(), -1);
    assert_eq!(Span::try_days(i64::MAX / 86_400), None);
}

#[test]
fn strftime_patterns_in_use() {
    let moment = utc(2024, 3, 5, 15, 7, 9).to_zone(&zone("America/New_York"));
    let show = |pattern: &str| moment.format(pattern).to_string();
    assert_eq!(show("%A, %B %-d, %Y"), "Tuesday, March 5, 2024");
    assert_eq!(show("%b %-d"), "Mar 5");
    assert_eq!(show("%-m/%-d"), "3/5");
    assert_eq!(show("%a %H:%M"), "Tue 10:07");
    assert_eq!(show("%-I:%M %p"), "10:07 AM");
    assert_eq!(show("%Y-%m-%d %H:%M %:z"), "2024-03-05 10:07 -05:00");
    assert_eq!(show("%Y-%m-%d %H:%M %Z"), "2024-03-05 10:07 EST");
    assert_eq!(show("%Y-%m-%dT%H:%M:%S"), "2024-03-05T10:07:09");
    assert_eq!(show("%e|%_m|%j|%%"), " 5| 3|065|%");
    // Unknown specifiers fail instead of printing garbage.
    let mut out = String::new();
    assert!(std::fmt::write(&mut out, format_args!("{}", moment.format("%Q"))).is_err());
    assert!(std::fmt::write(&mut out, format_args!("{}", moment.format("%-%"))).is_err());

    let time = |text: &str, pattern: &str| Time::parse(text, pattern).ok();
    assert_eq!(time("9:05 pm", "%I:%M %p"), Time::new(21, 5, 0));
    assert_eq!(time("12:00 AM", "%I:%M %p"), Time::new(0, 0, 0));
    assert_eq!(time("13:00 PM", "%I:%M %p"), None);
    assert_eq!(time("23:59", "%H:%M"), Time::new(23, 59, 0));
    assert_eq!(
        DateTime::parse("2024-03-05T10:07:09.5", "%Y-%m-%dT%H:%M:%S%.f").ok(),
        wall(2024, 3, 5, 10, 7, 9)
            .with_time(Time::from_hms_milli(10, 7, 9, 500).expect("time"))
            .into()
    );
    assert_eq!(
        Date::parse("2024-02-30", "%Y-%m-%d").map_err(|e| e.kind()),
        Err(ParseErrorKind::OutOfRange)
    );
}

#[cfg(feature = "serde")]
#[test]
fn serde_matches_the_display_forms() {
    let time = Time::from_hms_milli(9, 30, 0, 250).expect("time");
    assert_eq!(
        serde_json::to_string(&time).expect("json"),
        "\"09:30:00.250\""
    );
    assert_eq!(
        serde_json::from_str::<Time>("\"09:30\"").expect("lenient"),
        Time::new(9, 30, 0).expect("time")
    );
    let at = wall(2024, 3, 5, 10, 7, 9);
    assert_eq!(
        serde_json::to_string(&at).expect("json"),
        "\"2024-03-05T10:07:09\""
    );
    assert_eq!(
        serde_json::from_str::<DateTime>("\"2024-03-05T10:07:09\"").expect("json"),
        at
    );
    assert_eq!(
        serde_json::from_str::<Date>("\"2024-03-05\"").expect("json"),
        at.date()
    );
}

#[test]
fn resolve_compatible_reads_wall_times_like_a_browser_date() {
    let pick = |zone: &Zone, local| zone.resolve_compatible(local).map(picked);
    let la = zone("America/Los_Angeles");
    // Skipped: read with the offset before the jump (`new Date(2024, 2, 10, 2, 30)`).
    assert_eq!(
        pick(&la, wall(2024, 3, 10, 2, 0, 0)),
        Some((utc(2024, 3, 10, 10, 0, 0), -7 * 3600))
    );
    assert_eq!(
        pick(&la, wall(2024, 3, 10, 2, 30, 0)),
        Some((utc(2024, 3, 10, 10, 30, 0), -7 * 3600))
    );
    // Repeated: the earlier instant. Ordinary: the only one.
    assert_eq!(
        pick(&la, wall(2024, 11, 3, 1, 30, 0)),
        Some((utc(2024, 11, 3, 8, 30, 0), -7 * 3600))
    );
    assert_eq!(
        pick(&la, wall(2024, 6, 1, 9, 0, 0)),
        Some((utc(2024, 6, 1, 16, 0, 0), -7 * 3600))
    );
    // A 30-minute jump (02:00 → 02:30 at +10:30).
    let lord_howe = zone("Australia/Lord_Howe");
    assert_eq!(
        pick(&lord_howe, wall(2024, 10, 6, 2, 15, 0)),
        Some((utc(2024, 10, 5, 15, 45, 0), 11 * 3600))
    );
    // Samoa skipped all of 2011-12-30 (−10 → +14).
    let apia = zone("Pacific/Apia");
    assert_eq!(
        pick(&apia, wall(2011, 12, 30, 12, 0, 0)),
        Some((utc(2011, 12, 30, 22, 0, 0), 14 * 3600))
    );
}
