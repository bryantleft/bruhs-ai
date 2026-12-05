//! toml 0.8.23 (`text.parse::<toml::Table>()`, what the Grok usage hub
//! called) against `bruhs_models::toml::parse`: accept or reject, and the
//! value tree, over the official toml-test 1.0 suites (`fetch-toml-test.sh`)
//! and generated documents. Also scores both against toml-test's verdicts
//! and expected values.

use crate::common::{Rng, Tally};
use bruhs_models::toml as ours;
use std::fmt::Write as _;

/// One canonical text per tree, so NaN and -0.0 compare by bits.
fn canon(value: &ours::Value, out: &mut String) {
    match value {
        ours::Value::String(s) => write!(out, "s{s:?}"),
        ours::Value::Integer(i) => write!(out, "i{i}"),
        ours::Value::Float(f) => write!(out, "f{:016x}", f.to_bits()),
        ours::Value::Boolean(b) => write!(out, "b{b}"),
        ours::Value::Datetime(d) => write!(out, "d{d:?}"),
        ours::Value::Array(items) => {
            out.push('[');
            for item in items {
                canon(item, out);
                out.push(',');
            }
            out.push(']');
            Ok(())
        }
        ours::Value::Table(table) => {
            canon_table(table, out);
            Ok(())
        }
    }
    .unwrap_or(());
}

fn canon_table(table: &ours::Table, out: &mut String) {
    out.push('{');
    for (key, value) in table {
        let _ = write!(out, "{key:?}=");
        canon(value, out);
        out.push(',');
    }
    out.push('}');
}

fn from_theirs(value: toml::Value) -> ours::Value {
    match value {
        toml::Value::String(s) => ours::Value::String(s),
        toml::Value::Integer(i) => ours::Value::Integer(i),
        toml::Value::Float(f) => ours::Value::Float(f),
        toml::Value::Boolean(b) => ours::Value::Boolean(b),
        toml::Value::Datetime(d) => ours::Value::Datetime(ours::Datetime {
            date: d.date.map(|d| ours::Date {
                year: d.year,
                month: d.month,
                day: d.day,
            }),
            time: d.time.map(|t| ours::Time {
                hour: t.hour,
                minute: t.minute,
                second: t.second,
                nanosecond: t.nanosecond,
            }),
            offset: d.offset.map(|o| match o {
                toml::value::Offset::Z => ours::Offset::Z,
                toml::value::Offset::Custom { minutes } => ours::Offset::Custom { minutes },
            }),
        }),
        toml::Value::Array(items) => ours::Value::Array(items.into_iter().map(from_theirs).collect()),
        toml::Value::Table(table) => ours::Value::Table(table.into_iter().map(|(k, v)| (k, from_theirs(v))).collect()),
    }
}

/// Both parsers' results as canonical text, `Err` for a rejection.
fn both(text: &str) -> (Result<String, ()>, Result<String, ()>) {
    let theirs = text.parse::<toml::Table>().map(|t| {
        let mut out = String::new();
        canon_table(&t.into_iter().map(|(k, v)| (k, from_theirs(v))).collect(), &mut out);
        out
    });
    let ours = ours::parse(text).map(|t| {
        let mut out = String::new();
        canon_table(&t, &mut out);
        out
    });
    (theirs.map_err(|_| ()), ours.map_err(|_| ()))
}

fn compare(tally: &mut Tally, label: &str, text: &str) -> Result<String, ()> {
    let (theirs, ours) = both(text);
    tally.check(theirs == ours, || format!("{label} {text:?}: original {theirs:?}, ours {ours:?}"));
    ours
}

fn suite_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/toml-test/tests")
}

/// toml-test's tagged JSON for a valid file, as our canonical text.
fn expected_canon(json: &serde_json::Value, out: &mut String) -> Option<()> {
    match json {
        serde_json::Value::Array(items) => {
            out.push('[');
            for item in items {
                expected_canon(item, out)?;
                out.push(',');
            }
            out.push(']');
        }
        serde_json::Value::Object(map) if map.len() == 2 && map.contains_key("type") && map.contains_key("value") => {
            let kind = map["type"].as_str()?;
            let text = map["value"].as_str()?;
            let value = match kind {
                "string" => ours::Value::String(text.to_owned()),
                "integer" => ours::Value::Integer(text.parse().ok()?),
                "bool" => ours::Value::Boolean(text == "true"),
                "float" => ours::Value::Float(match text {
                    "inf" | "+inf" => f64::INFINITY,
                    "-inf" => f64::NEG_INFINITY,
                    "nan" | "+nan" => f64::NAN.copysign(1.0),
                    "-nan" => f64::NAN.copysign(-1.0),
                    _ => text.parse().ok()?,
                }),
                // Date-times are given as RFC 3339 text: read the fields
                // directly rather than through either parser.
                _ => ours::Value::Datetime(rfc3339(text)?),
            };
            canon(&value, out);
        }
        serde_json::Value::Object(map) => {
            let table: std::collections::BTreeMap<_, _> = map.iter().collect();
            out.push('{');
            for (key, value) in table {
                let _ = write!(out, "{key:?}=");
                expected_canon(value, out)?;
                out.push(',');
            }
            out.push('}');
        }
        _ => return None,
    }
    Some(())
}

fn rfc3339(text: &str) -> Option<ours::Datetime> {
    let num = |s: &str| -> Option<u32> { s.chars().all(|c| c.is_ascii_digit()).then(|| s.parse().ok()).flatten() };
    let (date, rest) = if text.len() >= 10 && text.as_bytes()[4] == b'-' {
        let date = ours::Date {
            year: num(&text[0..4])? as u16,
            month: num(&text[5..7])? as u8,
            day: num(&text[8..10])? as u8,
        };
        (Some(date), text[10..].trim_start_matches(['T', 't', ' ']))
    } else {
        (None, text)
    };
    if rest.is_empty() {
        return Some(ours::Datetime { date, time: None, offset: None });
    }
    let (clock, offset) = match rest.find(['Z', 'z', '+', '-']) {
        Some(at) => (&rest[..at], Some(&rest[at..])),
        None => (rest, None),
    };
    let (hms, fraction) = clock.split_once('.').unwrap_or((clock, ""));
    let mut nanos: u32 = 0;
    for (i, c) in fraction.chars().take(9).enumerate() {
        nanos += c.to_digit(10)? * 10u32.pow(8 - i as u32);
    }
    let time = ours::Time {
        hour: num(&hms[0..2])? as u8,
        minute: num(&hms[3..5])? as u8,
        second: num(hms.get(6..8)?)? as u8,
        nanosecond: nanos,
    };
    let offset = match offset {
        None => None,
        Some("Z" | "z") => Some(ours::Offset::Z),
        Some(o) => {
            let minutes = (num(&o[1..3])? * 60 + num(&o[4..6])?) as i16;
            Some(ours::Offset::Custom {
                minutes: if o.starts_with('-') { -minutes } else { minutes },
            })
        }
    };
    Some(ours::Datetime { date, time: Some(time), offset })
}

/// The official suites: every file listed for TOML 1.0.
fn official(parity: &mut Tally, theirs_spec: &mut Tally, ours_spec: &mut Tally) {
    let dir = suite_dir();
    let list = std::fs::read_to_string(dir.join("files-toml-1.0.0"))
        .expect("run bench/native-parity/fetch-toml-test.sh first");
    let mut not_utf8 = 0;
    for name in list.lines().filter(|n| n.ends_with(".toml")) {
        let bytes = std::fs::read(dir.join(name)).unwrap();
        let Ok(text) = String::from_utf8(bytes) else {
            // Both take &str, and the Grok hub reads with read_to_string:
            // invalid UTF-8 is rejected before either parser runs.
            not_utf8 += 1;
            assert!(name.starts_with("invalid/"), "{name} is valid but not UTF-8");
            continue;
        };
        let (theirs, ours) = both(&text);
        parity.check(theirs == ours, || format!("{name}: original {theirs:?}, ours {ours:?}"));
        let valid = name.starts_with("valid/");
        let expected = if valid {
            let json: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(dir.join(name.replace(".toml", ".json"))).unwrap()).unwrap();
            let mut out = String::new();
            expected_canon(&json, &mut out).map(|()| out)
        } else {
            None
        };
        // toml-test writes NaN without a sign.
        let unsigned_nan = |tree: &str| tree.replace("fff8000000000000", "7ff8000000000000");
        let judge = |result: &Result<String, ()>| match (valid, result) {
            (false, result) => result.is_err(),
            (true, Ok(tree)) => expected
                .as_ref()
                .is_some_and(|e| unsigned_nan(e) == unsigned_nan(tree)),
            (true, Err(())) => false,
        };
        theirs_spec.check(judge(&theirs), || format!("{name}: {theirs:?}"));
        ours_spec.check(judge(&ours), || format!("{name}: {ours:?}"));
    }
    parity.notes.push(format!(
        "{not_utf8} invalid/ files are not UTF-8: rejected by read_to_string before either parser"
    ));
}

const KEYS: &[&str] = &["a", "b", "c", "\"a\"", "'b'", "\"\"", "1", "d-e", "\"a.b\"", "true"];

fn key(gen: &mut Rng, parts: usize) -> String {
    (0..parts)
        .map(|_| {
            let ws = |gen: &mut Rng| if gen.chance(15) { " " } else { "" };
            format!("{}{}{}", ws(gen), gen.pick(KEYS), ws(gen))
        })
        .collect::<Vec<_>>()
        .join(".")
}

fn digits(gen: &mut Rng, alphabet: &[u8], underscores: bool) -> String {
    let len = 1 + gen.below(6);
    let mut out = String::new();
    for i in 0..len {
        if underscores && i > 0 && gen.chance(15) {
            out.push('_');
        }
        out.push(char::from(*gen.pick(alphabet)));
    }
    out
}

fn number(gen: &mut Rng) -> String {
    let sign = *gen.pick(&["", "", "+", "-"]);
    match gen.below(9) {
        0 => format!("{sign}{}", gen.pick(&["0", "9223372036854775807", "9223372036854775808", "00", "01"])),
        1 => format!("{sign}{}", digits(gen, b"0123456789", true)),
        2 => format!("0x{}", digits(gen, b"0123456789abcdefABCDEF", true)),
        3 => format!("0o{}", digits(gen, b"01234567", true)),
        4 => format!("0b{}", digits(gen, b"01", true)),
        5 => format!(
            "{sign}{}.{}",
            digits(gen, b"123456789", true),
            digits(gen, b"0123456789", true)
        ),
        6 => format!(
            "{sign}{}{}e{}{}",
            digits(gen, b"0123456789", true),
            if gen.chance(50) { ".5" } else { "" },
            gen.pick(&["", "+", "-"]),
            digits(gen, b"0123456789", true)
        ),
        7 => format!("{sign}{}", gen.pick(&["inf", "nan", "1e400", "1e-400", "1.7976931348623157e308", "0.0", "1e308"])),
        _ => format!("0x{}", gen.pick(&["7FFFFFFFFFFFFFFF", "8000000000000000", "_1", "1_"])),
    }
}

fn datetime(gen: &mut Rng) -> String {
    let two = |gen: &mut Rng, hi: usize| format!("{:02}", gen.below(hi));
    let date = format!(
        "{:04}-{}-{}",
        gen.below(2400),
        two(gen, 14),
        two(gen, 33)
    );
    let time = format!(
        "{}:{}:{}{}",
        two(gen, 25),
        two(gen, 61),
        two(gen, 62),
        if gen.chance(40) {
            format!(".{}", digits(gen, b"0123456789", false).repeat(1 + gen.below(3)))
        } else {
            String::new()
        }
    );
    let offset = match gen.below(5) {
        0 => "Z".to_owned(),
        1 => "z".to_owned(),
        2 => format!("{}{}:{}", gen.pick(&["+", "-"]), two(gen, 25), two(gen, 61)),
        _ => String::new(),
    };
    match gen.below(4) {
        0 => date,
        1 => time,
        2 => format!("{date}{}{time}", gen.pick(&["T", "t", " "])),
        _ => format!("{date}T{time}{offset}"),
    }
}

const STRING_BITS: &[&str] = &[
    "a", "é", "😀", " ", "\t", "\\n", "\\t", "\\\"", "\\\\", "\\u00e9", "\\U0001F600", "\\uD800", "\\x41", "\\e",
    "\\ ", "\\\n  ", "'", "''", "\"", "\"\"", "\n", "\r\n", "\u{7f}", "\u{1}", "#", "]", "=",
];

fn string(gen: &mut Rng) -> String {
    let body: String = (0..gen.below(6)).map(|_| *gen.pick(STRING_BITS)).collect();
    match gen.below(4) {
        0 => format!("\"{body}\""),
        1 => format!("'{body}'"),
        2 => format!("\"\"\"{}{body}{}\"\"\"", gen.pick(&["", "\n", "\r\n"]), gen.pick(&["", "\"", "\"\"", "\"\"\""])),
        _ => format!("'''{}{body}{}'''", gen.pick(&["", "\n"]), gen.pick(&["", "'", "''", "'''"])),
    }
}

fn value(gen: &mut Rng, depth: usize) -> String {
    let choice = if depth > 3 { gen.below(5) } else { gen.below(8) };
    match choice {
        0 => number(gen),
        1 => datetime(gen),
        2 => string(gen),
        3 => gen.pick(&["true", "false", "tru", "inf", "nan", "-nan"]).to_string(),
        4 => number(gen),
        5 | 6 => {
            let mut out = String::from("[");
            for i in 0..gen.below(4) {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(gen.pick(&["", " ", "\n", " # c\n", "\r\n"]));
                out.push_str(&value(gen, depth + 1));
            }
            out.push_str(gen.pick(&["", ",", " ", "\n", ",\n# c\n"]));
            out.push(']');
            out
        }
        _ => {
            let mut out = String::from("{");
            for i in 0..gen.below(4) {
                if i > 0 {
                    out.push(',');
                }
                let parts = 1 + gen.below(3);
                out.push_str(&format!(" {} = {}", key(gen, parts), value(gen, depth + 1)));
            }
            out.push_str(gen.pick(&["", " ", " ,", "\n"]));
            out.push('}');
            out
        }
    }
}

const NOISE: &[char] = &[
    '"', '\'', '[', ']', '{', '}', '=', '.', ',', '#', '\n', '\r', ' ', '\t', '\\', '_', 'e', '0', ':', '-', '+', 'Z',
    'T', 'x', '\u{7f}', '\u{0}', 'é', '\u{feff}',
];

fn document(gen: &mut Rng, rich: bool) -> String {
    let mut out = String::new();
    if gen.chance(3) {
        out.push('\u{feff}');
    }
    for _ in 0..1 + gen.below(8) {
        let parts = 1 + gen.below(3);
        let line = match gen.below(if rich { 6 } else { 5 }) {
            0 => format!("[{}]", key(gen, parts)),
            1 => format!("[[{}]]", key(gen, parts)),
            2 | 3 => {
                let v = if rich {
                    value(gen, 0)
                } else {
                    gen.pick(&["1", "{}", "[]", "[{}]", "{x = 1}", "{a.b = 1}"]).to_string()
                };
                format!("{} = {v}", key(gen, parts))
            }
            4 => gen.pick(&["", "# comment", "   ", "\t# é"]).to_string(),
            _ => format!("{} = {}", key(gen, parts), value(gen, 0)),
        };
        out.push_str(gen.pick(&["", "", " ", "\t"]));
        out.push_str(&line);
        out.push_str(gen.pick(&["\n", "\n", "\r\n", " # trailing\n", ""]));
    }
    if gen.chance(30) {
        let mut chars: Vec<char> = out.chars().collect();
        for _ in 0..1 + gen.below(3) {
            let at = gen.below(chars.len() + 1);
            let noise = *gen.pick(NOISE);
            match gen.below(3) {
                0 if at < chars.len() => chars[at] = noise,
                1 if at < chars.len() => {
                    chars.remove(at);
                }
                _ => chars.insert(at, noise),
            }
        }
        out = chars.into_iter().collect();
    }
    out
}

pub fn run() -> Vec<Tally> {
    let mut parity = Tally::new("toml-test 1.0 files: accept/reject and tree");
    let mut theirs_spec = Tally::new("toml 0.8.23 vs toml-test verdicts and values");
    let mut ours_spec = Tally::new("ours vs toml-test verdicts and values");
    official(&mut parity, &mut theirs_spec, &mut ours_spec);

    let mut tables = Tally::new("generated: headers and dotted keys (table rules)");
    let mut docs = Tally::new("generated: every value kind, mutated 30%");
    let mut limits = Tally::new("nesting, key-length limits and edge cases");
    let mut gen = Rng(0x7011_1e57);
    let (mut accepted, mut total) = (0u64, 0u64);
    for _ in 0..300_000 {
        let text = document(&mut gen, false);
        accepted += u64::from(compare(&mut tables, "", &text).is_ok());
        total += 1;
    }
    tables.notes.push(format!("{accepted} of {total} documents valid"));
    let (mut accepted, mut total) = (0u64, 0u64);
    for _ in 0..300_000 {
        let text = document(&mut gen, true);
        accepted += u64::from(compare(&mut docs, "", &text).is_ok());
        total += 1;
    }
    docs.notes.push(format!("{accepted} of {total} documents valid"));
    for n in 75..85 {
        let _ = compare(&mut limits, "arrays", &format!("a = {}{}", "[".repeat(n), "]".repeat(n)));
        let _ = compare(&mut limits, "tables", &format!("a = {}{}", "{b=".repeat(n), "1}".to_owned() + &"}".repeat(n - 1)));
        let _ = compare(&mut limits, "mixed", &format!("a = {}1{}", "[{b=".repeat(n / 2), "}]".repeat(n / 2)));
        let _ = compare(&mut limits, "key", &format!("{} = 1", vec!["k"; n].join(".")));
        let _ = compare(&mut limits, "header", &format!("[{}]", vec!["k"; n].join(".")));
    }

    // toml_edit's liberties, which ours keeps (see bruhs_models::toml).
    for text in [
        "x = -1e400",
        "x = 1e400",
        "[[a.b]]\n[a]\nb.c.d = 1",
        "[[a.b]]\n[a]\nb.c = 1",
        "[a.b.c]\n[a]\nb.d.e = 1",
        "a.b = 1\n[a.c]",
        "x = 1979-05-27 07:32:00.1234567891234",
        "x = \"\"\"\"\"\"\"\"",
        "x = '''''''''",
        "x = 0x7FFFFFFFFFFFFFFF",
        "x = -0.0",
    ] {
        let _ = compare(&mut limits, "edge", text);
    }
    // The one known difference, kept on purpose: toml's serde plumbing marks
    // a date-time as a table with the key `$__toml_private_datetime`, so a
    // real nested table with that key is misread (an error, or a date-time).
    // Ours reads it as the table it is.
    for text in [
        "[t]\n\"$__toml_private_datetime\" = 1",
        "x = {\"$__toml_private_datetime\" = \"1979-05-27\"}",
    ] {
        let (theirs, ours) = both(text);
        limits.notes.push(format!(
            "known difference (toml misreads a table keyed `$__toml_private_datetime`): {text:?}: original {theirs:?}, ours {ours:?}"
        ));
    }
    let mut out = vec![parity, theirs_spec, ours_spec, tables, docs, limits];
    out[0].notes.push("toml-test verdicts: valid files must parse to the expected values, invalid files must fail".into());
    out
}

/// Parse time on a large config-like document.
pub fn bench() {
    let mut gen = Rng(11);
    let mut text = String::new();
    let mut n = 0;
    while text.len() < 256 << 10 {
        let line = format!("k{n} = {}\n", value(&mut gen, 0));
        if ours::parse(&line).is_ok() {
            if n % 20 == 0 {
                text.push_str(&format!("\n[section{n}]\n"));
            }
            text.push_str(&line);
            n += 1;
        }
    }
    let time = |f: &dyn Fn() -> bool| {
        let mut best = f64::MAX;
        for _ in 0..7 {
            let start = std::time::Instant::now();
            for _ in 0..20 {
                assert!(std::hint::black_box(f()));
            }
            best = best.min(start.elapsed().as_secs_f64() / 20.0);
        }
        best * 1e6
    };
    let t = time(&|| std::hint::black_box(&text).parse::<toml::Table>().is_ok());
    let o = time(&|| ours::parse(std::hint::black_box(&text)).is_ok());
    println!("\n| toml parse | size | toml 0.8.23 | ours | ours/original |");
    println!("|---|---:|---:|---:|---:|");
    println!("| generated document | {} B | {t:.0} µs | {o:.0} µs | {:.2} |", text.len(), o / t);
}
