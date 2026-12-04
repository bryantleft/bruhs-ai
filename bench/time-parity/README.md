# bruhs-time parity

Compares `bruhs-time` with the crates it replaced, `chrono` 0.4.45 and
`chrono-tz` 0.10.4 (the versions the workspace lockfile had), over the
behaviour the app relied on. It is a standalone crate with its own
`[workspace]` and `Cargo.lock`, so chrono never re-enters the main workspace.

```sh
cd bench/time-parity
CARGO_INCREMENTAL=0 cargo run --release            # everything, ~45 s on an M2 Max
CARGO_INCREMENTAL=0 cargo run --release -- zones   # one category: zones, rfc, strftime, parse, arithmetic, machine
```

It exits nonzero on any mismatch and prints up to eight examples per
category. Inputs come from a seeded splitmix64, so runs are repeatable.

## What it checks

| Category | Cases |
| --- | --- |
| Zone name set and name parsing | all 597 names, plus case, whitespace, truncation and random one-byte edits |
| Offset + abbreviation | every hour 1800–2099 in every zone |
| Transitions | each transition found by bisection, at T−1 s, T and T+1 s |
| Local → instant | ±2 s around both wall-clock edges of each transition, a 10-minute sweep 2 h either side, and random wall times; gap, single and ambiguous (both instants, in order) must agree |
| Named-zone formatting | `%Z`, `%z`, `%:z` at transitions and random instants |
| RFC 3339 parse | generated strings incl. `t`/`z`/space separators, `:60`, long fractions, U+2212, bad fields, then random deletions/insertions/truncations; value, offset and both output forms must match, as must rejection |
| Lenient RFC 3339 | `"…".parse::<DateTime<Utc>>()` against `"…".parse::<Timestamp>()` |
| RFC 2822 parse | the Retry-After parser: weekdays, 2/3/4-digit years, zone names, military letters, comments |
| RFC 3339 format | every precision with and without `Z`, at fixed offsets incl. seconds offsets and leap seconds |
| strftime | every pattern the app used, on UTC, fixed-offset, naive date-time, date and time values, plus random mixes of 52 specifiers and flags (including unknown ones, which must fail in both) |
| `parse_from_str` | every pattern the app parsed, on formatted values with dropped padding, inserted spaces, lowercase and mutations |
| `FromStr` + serde | `Date`, `Time`, `DateTime` text forms and their JSON (both directions) |
| Date arithmetic | add/sub days and months (month-end clamping, leap days, range edges), succ/pred, with_day/with_month, weekday, ordinal, leap year, date differences, construction |
| Zoned arithmetic | day and month steps in UTC and random IANA zones, which return nothing when the result is skipped or repeated |
| Timestamps | seconds, milliseconds and seconds+nanos (incl. negative, leap and out-of-range values) to civil time and back |
| Spans | constructors at their limits, truncating `num_*`, instant differences |
| Machine zone | child processes with `TZ` set to 16 values (named zones, `:path`, POSIX rules, empty) compare chrono's `Local` with `Zone::local()` |

## Last result

2026-12-04, bruhs-time 0.1.0 (tzdata 2025b), Apple M2 Max:

```
zone name set                                            1 cases        0 mismatches
zone name parsing (accept/reject)                    25383 cases        0 mismatches
zone offset + abbreviation, hourly 1800-2099    1569961347 cases        0 mismatches
zone offset + abbreviation, transitions ±1s         392622 cases        0 mismatches
local -> instant around transitions                2681979 cases        0 mismatches
local -> instant, random 1800-2099                 1194000 cases        0 mismatches
named-zone format incl. %Z                         1390311 cases        0 mismatches
RFC 3339 parse                                     2000000 cases        0 mismatches
lenient RFC 3339 (Timestamp FromStr)               1000000 cases        0 mismatches
RFC 2822 parse                                     1000000 cases        0 mismatches
RFC 3339 format (all precisions, Z/offset)         1000000 cases        0 mismatches
strftime, used patterns (fixed/UTC/naive)           300000 cases        0 mismatches
strftime, random specifier mixes                    300000 cases        0 mismatches
parse_from_str, used patterns                      1500000 cases        0 mismatches
FromStr + serde for Date/Time/DateTime             1200000 cases        0 mismatches
date arithmetic (days, months, fields)             1500000 cases        0 mismatches
date construction (from_ymd)                       1500000 cases        0 mismatches
zoned add days/months (UTC, fixed, IANA)            400000 cases        0 mismatches
timestamp conversions (secs/millis/parts)          2000000 cases        0 mismatches
spans (constructors, num_*, differences)           2000000 cases        0 mismatches
machine zone offsets vs chrono Local              28050816 cases        0 mismatches
machine zone local -> instant (unexplained)        3313076 cases        0 mismatches
note: 2100-2110: 11532808 of 57569904 zone-hours differ; chrono-tz has no transitions after 2099 in every zone: true
note: RFC 3339 parse: 733225 of 2000000 candidates were valid
note: lenient RFC 3339: 322093 of 1000000 candidates were valid
note: RFC 2822 parse: 134536 of 1000000 candidates were valid
note: not supported by design: %C %U %W %G %g %V %s %c %x %X %r %q %::z %:::z (chrono formats them, bruhs-time rejects them)
note: parse_from_str: 758805 of 1500000 candidates were valid
note: machine zone: 20406 resolutions differ from chrono's Local, all intentional: 14987 repeated-hour pairs chrono listed later-first, 5419 wall times exactly at a transition edge
TOTAL 1622709535 cases, 0 mismatches in 46s
```

## Intentional differences

These are excluded from the mismatch count and reported as notes. Each is
also listed in the `bruhs_time` crate docs.

- **DST after 2099.** chrono-tz generates transitions only up to 2099 and
  then stays on standard time. bruhs-time keeps applying the zone's POSIX
  rule from the TZif footer, so 2100+ summers still have DST. The hourly
  check stops at 2099; 2100–2110 is reported separately.
- **Machine zone ambiguity order.** chrono's `Local` returned a repeated
  wall time as `Ambiguous(later instant, earlier instant)`, so `.earliest()`
  gave the later one. bruhs-time returns `(earlier, later)` for every zone,
  like chrono-tz already did. The only call site that cared
  (`snooze_ui::local_datetime_ms`, "as the web reads") meant the earlier
  instant.
- **Machine zone transition edges.** chrono's `Local` resolved the exact wall
  time where the old offset ends inclusively: the first skipped second of a
  spring-forward gap came back as a real time in the old offset, and the
  first second after a repeated hour came back as ambiguous. bruhs-time
  uses half-open spans everywhere, like chrono-tz.
- **Unused strftime specifiers.** Week numbers, ISO week years, `%C`, `%s`,
  locale composites (`%c %x %X %r`), quarters and `%::z` forms are not
  implemented; no call site used them, and a pattern with one fails to
  format instead of printing something.

The other differences in the crate docs (`%Z` on the machine zone, Windows
zone lookup, leap-second arithmetic) are outside what this harness can run
side by side: chrono's `Local` has no abbreviation to compare, and the app
never formats `%Z` on the machine zone or does arithmetic on leap seconds.
