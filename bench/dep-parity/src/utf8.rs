//! `simdutf8` 0.1.5 against `std::str::from_utf8`: the same accept/reject
//! answer on valid, invalid and mutated input, and the speed on the desktop
//! state file's shapes (the only caller validates it before serde_json).

use std::hint::black_box;
use std::time::{Duration, Instant};

use crate::common::{Rng, Tally};

/// JSON-ish text like the desktop state: ASCII keys and values with some
/// multi-byte characters in titles.
fn json_like(rng: &mut Rng, len: usize) -> Vec<u8> {
    const PIECES: &[&str] = &[
        "{\"id\":\"0b6f3c1e-58a4-4d6a\",",
        "\"title\":\"Inbox zero \u{2014} triage\",",
        "\"model\":\"claude/opus\",\"effort\":\"high\",",
        "\"open\":true,\"width\":1280.5,",
        "\"name\":\"caf\u{e9} \u{1F600} \u{65E5}\u{672C}\",",
        "\"path\":\"/Users/someone/projects/app\"},",
        "[1,2,3,4,5,6,7,8,9,10],",
        "\"notes\":\"line one\\nline two\",",
    ];
    let mut out = Vec::with_capacity(len + 64);
    while out.len() < len {
        out.extend_from_slice(rng.pick(PIECES).as_bytes());
    }
    // Cut back to a char boundary at or below `len`.
    let mut end = len.min(out.len());
    while std::str::from_utf8(&out[..end]).is_err() {
        end -= 1;
    }
    out.truncate(end);
    out
}

fn compare(t: &mut Tally, bytes: &[u8]) {
    let theirs = simdutf8::basic::from_utf8(bytes).ok();
    let ours = std::str::from_utf8(bytes).ok();
    t.check(theirs == ours, || {
        format!("{bytes:?}: simdutf8 {theirs:?}, std {ours:?}")
    });
}

pub fn run() -> Vec<Tally> {
    let mut rng = Rng(0x0f8);
    let mut t = Tally::new("simdutf8: validate");
    // Edge sequences: overlongs, surrogates, out of range, truncation.
    let edges: &[&[u8]] = &[
        b"",
        b"\x00",
        b"\x7f",
        b"\x80",
        b"\xbf",
        b"\xc0\x80",
        b"\xc1\xbf",
        b"\xc2\x80",
        b"\xdf\xbf",
        b"\xe0\x80\x80",
        b"\xe0\x9f\xbf",
        b"\xe0\xa0\x80",
        b"\xed\x9f\xbf",
        b"\xed\xa0\x80",
        b"\xed\xbf\xbf",
        b"\xee\x80\x80",
        b"\xef\xbf\xbf",
        b"\xf0\x8f\xbf\xbf",
        b"\xf0\x90\x80\x80",
        b"\xf4\x8f\xbf\xbf",
        b"\xf4\x90\x80\x80",
        b"\xf5\x80\x80\x80",
        b"\xff",
        b"\xfe",
        b"\xe2\x82",
        b"\xf0\x9f\x98",
        b"a\xc3",
        b"\xc3a",
    ];
    for edge in edges {
        // At every offset across the 64-byte SIMD block boundaries.
        for pad in 0..80 {
            let mut bytes = vec![b'a'; pad];
            bytes.extend_from_slice(edge);
            bytes.extend(std::iter::repeat_n(b'z', rng.below(80)));
            compare(&mut t, &bytes);
        }
    }
    for round in 0..100_000 {
        let len = if round % 100 == 0 {
            rng.below(70_000)
        } else {
            rng.below(300)
        };
        let mut bytes = match rng.below(3) {
            0 => rng.bytes(len),
            1 => json_like(&mut rng, len),
            _ => {
                let s: String = (0..len)
                    .map(|_| char::from_u32(rng.next() as u32 % 0x11_0000).unwrap_or('\u{fffd}'))
                    .collect();
                s.into_bytes()
            }
        };
        // Mutate a few bytes of otherwise valid text.
        if !bytes.is_empty() && rng.chance(50) {
            for _ in 0..1 + rng.below(3) {
                let at = rng.below(bytes.len());
                bytes[at] = rng.next() as u8;
            }
        }
        compare(&mut t, &bytes);
    }
    vec![t]
}

/// Best-of-batches nanoseconds per call.
fn time(bytes: &[u8], f: impl Fn(&[u8]) -> bool) -> f64 {
    let mut iterations = 1u32;
    loop {
        let start = Instant::now();
        for _ in 0..iterations {
            black_box(f(black_box(bytes)));
        }
        if start.elapsed() > Duration::from_millis(20) {
            break;
        }
        iterations *= 2;
    }
    (0..15)
        .map(|_| {
            let start = Instant::now();
            for _ in 0..iterations {
                black_box(f(black_box(bytes)));
            }
            start.elapsed().as_nanos() as f64 / f64::from(iterations)
        })
        .fold(f64::INFINITY, f64::min)
}

/// Prints validation time with each, next to the serde_json parse that
/// follows it in `decode_desktop_state`.
pub fn bench() {
    let mut rng = Rng(0xbe4c);
    println!("\nUTF-8 validation, best of 15 batches (release, this machine)\n");
    println!(
        "| input | simdutf8 | std | std / simdutf8 | serde_json::Value parse | std share of decode |"
    );
    println!("|---|---|---|---|---|---|");
    for (label, len) in [
        ("1 KB", 1_024usize),
        ("11 KB (real state file size)", 11_085),
        ("100 KB", 100_000),
        ("1 MB", 1_000_000),
        ("10 MB", 10_000_000),
    ] {
        let mut body = json_like(&mut rng, len.saturating_sub(2));
        // Make it one JSON array so serde_json can parse it.
        let text = String::from_utf8(body.clone()).unwrap();
        let items: Vec<&str> = text.split_inclusive(',').collect();
        let joined: String = items
            .iter()
            .map(|item| serde_json::to_string(item.trim_end_matches(',')).unwrap())
            .collect::<Vec<_>>()
            .join(",");
        body = format!("[{joined}]").into_bytes();
        let simd = time(&body, |b| simdutf8::basic::from_utf8(b).is_ok());
        let std = time(&body, |b| std::str::from_utf8(b).is_ok());
        let parse = time(&body, |b| {
            serde_json::from_slice::<serde_json::Value>(b).is_ok()
        });
        let fmt = |ns: f64| {
            if ns >= 1e6 {
                format!("{:.2} ms", ns / 1e6)
            } else {
                format!("{:.2} µs", ns / 1e3)
            }
        };
        println!(
            "| {label} ({} B) | {} | {} | {:.2}x | {} | {:.1}% |",
            body.len(),
            fmt(simd),
            fmt(std),
            std / simd,
            fmt(parse),
            100.0 * std / (std + parse),
        );
    }
}
