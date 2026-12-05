//! Parity: `bruhs_models::semver` against `semver` 1.0.28: accept/reject,
//! the parsed fields, `Display`, and `cmp_precedence` over pairs.

use std::cmp::Ordering;

use crate::common::{Rng, Tally};
use bruhs_models::semver as ours;

type Parsed = Option<(u64, u64, u64, String, String, String)>;

fn theirs(text: &str) -> Parsed {
    semver::Version::parse(text).ok().map(|v| {
        (
            v.major,
            v.minor,
            v.patch,
            v.pre.as_str().to_owned(),
            v.build.as_str().to_owned(),
            v.to_string(),
        )
    })
}

fn mine(text: &str) -> Parsed {
    ours::Version::parse(text).ok().map(|v| {
        (
            v.major,
            v.minor,
            v.patch,
            v.pre.as_str().to_owned(),
            v.build.as_str().to_owned(),
            v.to_string(),
        )
    })
}

const NUMBERS: &[&str] = &[
    "0",
    "1",
    "2",
    "9",
    "10",
    "01",
    "00",
    "007",
    "42",
    "999",
    "18446744073709551615",
    "18446744073709551616",
    "99999999999999999999",
    "",
    "-1",
    "+1",
    " 1",
    "1 ",
    "٣",
];
const IDENTS: &[&str] = &[
    "alpha",
    "beta",
    "rc",
    "nightly",
    "0",
    "1",
    "01",
    "00",
    "10",
    "2",
    "11",
    "x-y",
    "-",
    "--",
    "a1",
    "1a",
    "0a",
    "A",
    "Z",
    "zz",
    "",
    "a_b",
    "é",
    "a b",
    "alpha1",
    "999999999999999999999",
    "100000000000000000000",
];

fn ident_list(rng: &mut Rng) -> String {
    let n = 1 + rng.below(4);
    (0..n)
        .map(|_| *rng.pick(IDENTS))
        .collect::<Vec<_>>()
        .join(".")
}

fn generate(rng: &mut Rng) -> String {
    let mut s = String::new();
    if rng.chance(5) {
        s.push('v');
    }
    let parts = if rng.chance(90) { 3 } else { rng.below(5) };
    for i in 0..parts {
        if i > 0 {
            s.push(if rng.chance(97) {
                '.'
            } else {
                *rng.pick(&[',', '-', '_'])
            });
        }
        if rng.chance(85) {
            s.push_str(&rng.range(0, 30).to_string());
        } else {
            s.push_str(rng.pick(NUMBERS));
        }
    }
    if rng.chance(50) {
        s.push('-');
        s.push_str(&ident_list(rng));
    }
    if rng.chance(30) {
        s.push('+');
        s.push_str(&ident_list(rng));
    }
    if rng.chance(5) {
        s.push(*rng.pick(&[' ', '\n', 'x', '+', '-', '.', '\u{0}']));
    }
    s
}

fn mutate(rng: &mut Rng, text: &str) -> String {
    let mut bytes: Vec<u8> = text.bytes().collect();
    for _ in 0..1 + rng.below(3) {
        let at = if bytes.is_empty() {
            0
        } else {
            rng.below(bytes.len() + 1)
        };
        match rng.below(3) {
            0 if at < bytes.len() => {
                bytes.remove(at);
            }
            1 => bytes.insert(at, *rng.pick(b"0123456789.-+abzAZ_ ")),
            _ if at < bytes.len() => bytes[at] = *rng.pick(b"0123456789.-+abzAZ_ "),
            _ => {}
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn run() -> Vec<Tally> {
    let mut rng = Rng(0x5e7);
    let mut parse = Tally::new("semver: parse + display");
    let mut order = Tally::new("semver: cmp_precedence");
    let hand = [
        "",
        "1.2.3",
        "v1.2.3",
        "1.2",
        "1.2.3.4",
        "1.2.3-",
        "1.2.3+",
        "1.2.3-+",
        "1.2.3-a..b",
        "1.2.3-.a",
        "1.2.3-a.",
        "1.2.3+a.",
        "1.2.3-01",
        "1.2.3-0",
        "1.2.3-0a",
        "1.2.3+001",
        "1.2.3+b+c",
        "1.2.3-b-c+d-e",
        "0.0.0",
        "00.0.0",
        "1.2.3 ",
        " 1.2.3",
        "1.2.3\n",
        "18446744073709551615.18446744073709551615.18446744073709551615",
        "18446744073709551616.0.0",
        "1.0.0-alpha.beta.1+exp.sha.5114f85",
        "2.0.0-nightly.20261204",
        "1.2.3-ünï",
        "1.2.3-a_b",
        "1.2.3+a_b",
        "1.2.3-\u{0}",
    ];
    let mut versions: Vec<String> = hand.iter().map(|s| s.to_string()).collect();
    for _ in 0..60_000 {
        let generated = generate(&mut rng);
        versions.push(generated);
    }
    for _ in 0..40_000 {
        let base = rng.pick(&versions).clone();
        versions.push(mutate(&mut rng, &base));
    }
    for _ in 0..20_000 {
        let len = rng.below(12);
        let random: String = (0..len)
            .map(|_| char::from(*rng.pick(b"0123456789.-+aZ")))
            .collect();
        versions.push(random);
    }
    for text in &versions {
        parse.eq(text, theirs(text), mine(text));
    }
    let valid: Vec<&String> = versions
        .iter()
        .filter(|text| semver::Version::parse(text).is_ok())
        .collect();
    for _ in 0..300_000 {
        let a = rng.pick(&valid);
        let b = if rng.chance(20) { a } else { rng.pick(&valid) };
        let theirs: Ordering = semver::Version::parse(a)
            .unwrap()
            .cmp_precedence(&semver::Version::parse(b).unwrap());
        let ours: Ordering = ours::Version::parse(a)
            .unwrap()
            .cmp_precedence(&ours::Version::parse(b).unwrap());
        order.eq((a, b), theirs, ours);
    }
    vec![parse, order]
}
