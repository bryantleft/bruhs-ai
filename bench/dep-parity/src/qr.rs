//! Parity: `bruhs_models::qr` against `qrcodegen` 1.8.0 `QrCode::encode_text`.
//!
//! Every case compares Ok/Err and, for Ok, size, version, mask, ECC level and
//! every module.
//!
//! Length sweeps: for each ECC level and each of numeric, alphanumeric,
//! ASCII-byte and UTF-8 text, lengths run from 0 to one past the version 40
//! capacity at that level (UTF-8 lengths are in bytes). Every length up to
//! 250 is checked, plus every length within 2 of any version's capacity
//! (taken from qrcodegen at a fixed version, for all four levels, so version,
//! count-field and ECC boost edges are all covered), plus every 17th length
//! elsewhere. Content is random per length.

use crate::common::{Rng, Tally};
use bruhs_models::qr::{QrCode as Ours, QrEcc};
use qrcodegen::{Mask, QrCode, QrCodeEcc, QrSegment, Version};

const LEVELS: [(QrCodeEcc, QrEcc); 4] = [
    (QrCodeEcc::Low, QrEcc::Low),
    (QrCodeEcc::Medium, QrEcc::Medium),
    (QrCodeEcc::Quartile, QrEcc::Quartile),
    (QrCodeEcc::High, QrEcc::High),
];

const ALNUM: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
const BASE64URL: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Numeric,
    Alnum,
    Ascii,
    Utf8,
}

const KINDS: [Kind; 4] = [Kind::Numeric, Kind::Alnum, Kind::Ascii, Kind::Utf8];

const SWEEP_NAMES: [[&str; 4]; 4] = [
    [
        "qr sweep Low numeric",
        "qr sweep Low alnum",
        "qr sweep Low ascii-byte",
        "qr sweep Low utf8",
    ],
    [
        "qr sweep Medium numeric",
        "qr sweep Medium alnum",
        "qr sweep Medium ascii-byte",
        "qr sweep Medium utf8",
    ],
    [
        "qr sweep Quartile numeric",
        "qr sweep Quartile alnum",
        "qr sweep Quartile ascii-byte",
        "qr sweep Quartile utf8",
    ],
    [
        "qr sweep High numeric",
        "qr sweep High alnum",
        "qr sweep High ascii-byte",
        "qr sweep High utf8",
    ],
];

fn ecc_of(theirs: QrCodeEcc) -> QrEcc {
    match theirs {
        QrCodeEcc::Low => QrEcc::Low,
        QrCodeEcc::Medium => QrEcc::Medium,
        QrCodeEcc::Quartile => QrEcc::Quartile,
        QrCodeEcc::High => QrEcc::High,
    }
}

/// Compares one encode; `None` when identical, else a short description.
fn diff(text: &str, theirs_ecc: QrCodeEcc, ours_ecc: QrEcc) -> Option<String> {
    let theirs = QrCode::encode_text(text, theirs_ecc);
    let ours = Ours::encode_text(text, ours_ecc);
    let show = || {
        if text.len() > 60 {
            format!(
                "{:?}… ({} bytes)",
                &text[..text.floor_char_boundary(60)],
                text.len()
            )
        } else {
            format!("{text:?}")
        }
    };
    match (theirs, ours) {
        (Err(_), Err(_)) => None,
        (Ok(t), Err(_)) => Some(format!(
            "{} {ours_ecc:?}: original Ok v{}, ours Err",
            show(),
            t.version().value()
        )),
        (Err(e), Ok(o)) => Some(format!(
            "{} {ours_ecc:?}: original Err {e}, ours Ok v{}",
            show(),
            o.version()
        )),
        (Ok(t), Ok(o)) => {
            let size = usize::try_from(t.size()).expect("size");
            let head_t = (
                size,
                t.version().value(),
                t.mask().value(),
                ecc_of(t.error_correction_level()),
            );
            let head_o = (o.size(), o.version(), o.mask(), o.ecc());
            if head_t != head_o {
                return Some(format!(
                    "{} {ours_ecc:?}: original {head_t:?}, ours {head_o:?}",
                    show()
                ));
            }
            // Includes one ring outside the symbol, where both must be light.
            for y in -1..=t.size() {
                for x in -1..=t.size() {
                    let ours_dark = match (usize::try_from(x), usize::try_from(y)) {
                        (Ok(x), Ok(y)) => o.module(x, y),
                        _ => false,
                    };
                    if t.get_module(x, y) != ours_dark {
                        return Some(format!("{} {ours_ecc:?}: module ({x},{y}) differs", show()));
                    }
                }
            }
            None
        }
    }
}

fn check(tally: &mut Tally, text: &str, theirs: QrCodeEcc, ours: QrEcc) {
    let found = diff(text, theirs, ours);
    tally.check(found.is_none(), || found.unwrap_or_default());
}

fn byte(v: i64) -> u8 {
    u8::try_from(v).expect("byte")
}

fn utf8_char(rng: &mut Rng, max_len: usize) -> char {
    loop {
        let width = 1 + rng.below(max_len.min(4));
        let code = match width {
            1 => rng.range(0x20, 0x7E),
            2 => rng.range(0x80, 0x7FF),
            3 => rng.range(0x800, 0xFFFF),
            _ => rng.range(0x1_0000, 0x10_FFFF),
        };
        if let Some(c) = char::from_u32(u32::try_from(code).expect("code")) {
            return c;
        }
    }
}

/// Random text of `kind` with exactly `len` bytes; ASCII-byte and UTF-8 text
/// always forces byte mode when it can, alphanumeric always has a non-digit.
fn text(rng: &mut Rng, kind: Kind, len: usize) -> String {
    match kind {
        Kind::Numeric => (0..len)
            .map(|_| char::from(*rng.pick(&ALNUM[..10])))
            .collect(),
        Kind::Alnum => {
            let mut bytes: Vec<u8> = (0..len).map(|_| *rng.pick(ALNUM)).collect();
            if len > 0 {
                let at = rng.below(len);
                bytes[at] = *rng.pick(&ALNUM[10..]);
            }
            String::from_utf8(bytes).expect("ascii")
        }
        Kind::Ascii => {
            let mut bytes: Vec<u8> = (0..len).map(|_| byte(rng.range(0x20, 0x7E))).collect();
            if len > 0 {
                let at = rng.below(len);
                bytes[at] = byte(rng.range(i64::from(b'a'), i64::from(b'z')));
            }
            String::from_utf8(bytes).expect("ascii")
        }
        Kind::Utf8 => {
            let mut out = String::with_capacity(len);
            while out.len() < len {
                out.push(utf8_char(rng, len - out.len()));
            }
            out
        }
    }
}

/// Largest byte length of `kind` text that fits exactly `version` at `ecc`,
/// read from qrcodegen with the mask fixed and boost off.
fn capacity(kind: Kind, ecc: QrCodeEcc, version: u8) -> usize {
    let fits = |len: usize| {
        let sample = match kind {
            Kind::Numeric => "1".repeat(len),
            Kind::Alnum => "A".repeat(len),
            Kind::Ascii | Kind::Utf8 => "a".repeat(len),
        };
        let segs = match kind {
            Kind::Numeric => vec![QrSegment::make_numeric(&sample)],
            Kind::Alnum => vec![QrSegment::make_alphanumeric(&sample)],
            Kind::Ascii | Kind::Utf8 => vec![QrSegment::make_bytes(sample.as_bytes())],
        };
        let v = Version::new(version);
        QrCode::encode_segments_advanced(&segs, ecc, v, v, Some(Mask::new(0)), false).is_ok()
    };
    let (mut lo, mut hi) = (0usize, 7100usize); // fits(lo), !fits(hi)
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        if fits(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

fn sweeps() -> Vec<Tally> {
    let mut tallies = Vec::new();
    let mut rng = Rng(0x5152_0001);
    for (k, &kind) in KINDS.iter().enumerate() {
        // Capacity edges of every version at every level: version, boost and
        // count-field boundaries all sit on these.
        let mut edges: Vec<usize> = Vec::new();
        for &(theirs, _) in &LEVELS {
            for v in 1..=40 {
                edges.push(capacity(kind, theirs, v));
            }
        }
        for (l, &(theirs, ours)) in LEVELS.iter().enumerate() {
            let max = edges[l * 40 + 39];
            let mut tally = Tally::new(SWEEP_NAMES[l][k]);
            for len in 0..=max + 1 {
                let near_edge = edges.iter().any(|&e| len + 2 >= e && len <= e + 2);
                if len <= 250 || near_edge || len % 17 == 0 || len == max + 1 {
                    let t = text(&mut rng, kind, len);
                    check(&mut tally, &t, theirs, ours);
                }
            }
            tallies.push(tally);
        }
    }
    tallies
}

fn random_texts() -> Tally {
    let mut tally = Tally::new("qr random texts");
    let mut rng = Rng(0x5152_0002);
    for _ in 0..2000 {
        let (theirs, ours) = *rng.pick(&LEVELS);
        let len = if rng.chance(80) {
            rng.below(400)
        } else {
            rng.below(3200)
        };
        let mut s = String::new();
        // Mostly one class, sometimes a mix of all of them.
        let mixed = rng.chance(30);
        let base = *rng.pick(&KINDS);
        while s.len() < len {
            let kind = if mixed { *rng.pick(&KINDS) } else { base };
            let chunk = 1 + rng.below(8).min(len - s.len() - 1);
            s.push_str(&text(&mut rng, kind, chunk));
        }
        check(&mut tally, &s, theirs, ours);
    }
    tally
}

fn pairing_urls() -> Tally {
    let mut tally = Tally::new("qr pairing urls");
    let mut rng = Rng(0x5152_0003);
    let label_chars = b"abcdefghijklmnopqrstuvwxyz0123456789-";
    for i in 0..1200 {
        let host = match i % 4 {
            0 => "bruhs-host.local".to_string(),
            1 => format!("192.168.{}.{}", rng.below(256), rng.below(256)),
            _ => {
                let host_len = 1 + rng.below(if i % 4 == 2 { 40 } else { 220 });
                let mut h = String::new();
                while h.len() < host_len {
                    if !h.is_empty() {
                        h.push('.');
                    }
                    let label = 1 + rng.below(20);
                    h.extend((0..label).map(|_| char::from(*rng.pick(label_chars))));
                }
                h
            }
        };
        let token: String = (0..43).map(|_| char::from(*rng.pick(BASE64URL))).collect();
        let port = *rng.pick(&[3001, 443, 8443, 3002, 65535]);
        let scheme = if rng.chance(80) { "https" } else { "http" };
        let url = format!("{scheme}://{host}:{port}/mobile/pair#token={token}");
        // The app uses Medium; the other levels ride along.
        let (theirs, ours) = if i % 2 == 0 {
            LEVELS[1]
        } else {
            *rng.pick(&LEVELS)
        };
        check(&mut tally, &url, theirs, ours);
    }
    tally
}

fn boundary_strings() -> Tally {
    let mut tally = Tally::new("qr boundary strings");
    let charset = std::str::from_utf8(ALNUM).expect("ascii").to_string();
    let mut cases: Vec<String> = vec![
        String::new(),
        charset.clone(),
        charset.to_lowercase(),
        "0123456789".into(),
        "HELLO WORLD".into(),
        "Hello World".into(),
        "hello world".into(),
        "ABCabc".into(),
        "https://bruhs-host.local:3001/mobile/pair#token=".into(),
        "HTTPS://BRUHS-HOST.LOCAL:3001/MOBILE/PAIR".into(),
        "é".into(),
        "日本語".into(),
        "🦀".into(),
        "\0".into(),
        "0".repeat(7089),
        "0".repeat(7090),
        "A".repeat(4296),
        "A".repeat(4297),
        "a".repeat(2953),
        "a".repeat(2954),
        "a".repeat(65_535),
        "a".repeat(65_536),
        "9".repeat(70_000),
        "€".repeat(984),
        "€".repeat(985),
    ];
    for b in 0u8..=0x7F {
        cases.push(char::from(b).to_string());
        cases.push(format!("A{}", char::from(b)));
        cases.push(format!("1{}2", char::from(b)));
    }
    for case in &cases {
        for &(theirs, ours) in &LEVELS {
            check(&mut tally, case, theirs, ours);
        }
    }
    tally
}

pub fn run() -> Vec<Tally> {
    let mut tallies = sweeps();
    tallies.push(random_texts());
    tallies.push(pairing_urls());
    tallies.push(boundary_strings());
    tallies
}
