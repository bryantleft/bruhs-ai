//! memchr 2.8.3 (`memchr`, `memchr2`, `memchr2_iter`, `memmem::Finder`)
//! against the unshipped candidate in `byte_search_candidate.rs`: results on random and real text, and
//! timing on the sizes the apps search.

use crate::common::{Rng, Tally};
use crate::byte_search_candidate as ours;
use std::time::Instant;

/// Real text: the repository's prose and the bruhs-models sources (what
/// find-in-thread, search and workspace reads scan).
fn corpus() -> Vec<u8> {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    let mut text = Vec::new();
    for name in ["README.md", "CHANGELOG.md", "PERSONAL-SUITE.md", "CONTRIBUTING.md"] {
        text.extend(std::fs::read(format!("{root}/{name}")).unwrap_or_default());
    }
    let mut stack = vec![std::path::PathBuf::from(format!("{root}/bruhs-models/src"))];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).collect();
        entries.sort();
        for path in entries {
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                text.extend(std::fs::read(path).unwrap());
            }
        }
    }
    text
}

pub fn run() -> Vec<Tally> {
    let mut bytes = Tally::new("memchr/memchr2 first offset");
    let mut iter = Tally::new("memchr2_iter all offsets");
    let mut finder = Tally::new("memmem::Finder::find first offset");
    let mut gen = Rng(0x3e3c_4472);
    let text = corpus();

    for _ in 0..300_000 {
        // Small alphabets make hits and near misses common.
        let alphabet = 2 + gen.below(30);
        let hay: Vec<u8> = match gen.below(3) {
            0 => {
                let len = gen.below(300);
                (0..len).map(|_| b'a' + (gen.below(alphabet) as u8)).collect()
            }
            1 => {
                let len = gen.below(3000);
                let at = gen.below(text.len() - len);
                text[at..at + len].to_vec()
            }
            _ => {
                let len = gen.below(100);
                gen.bytes(len)
            }
        };
        let pick = |gen: &mut Rng| {
            if !hay.is_empty() && gen.chance(70) {
                hay[gen.below(hay.len())]
            } else {
                gen.next() as u8
            }
        };
        let (a, b) = (pick(&mut gen), pick(&mut gen));
        bytes.eq((a, &hay.len()), memchr::memchr(a, &hay), ours::memchr(a, &hay));
        bytes.eq((a, b, hay.len()), memchr::memchr2(a, b, &hay), ours::memchr2(a, b, &hay));
        iter.eq(
            (a, b, hay.len()),
            memchr::memchr2_iter(a, b, &hay).collect::<Vec<_>>(),
            ours::memchr2_iter(a, b, &hay).collect::<Vec<_>>(),
        );
        for _ in 0..3 {
            let needle: Vec<u8> = if !hay.is_empty() && gen.chance(60) {
                let len = gen.below(hay.len().min(40) + 1);
                let at = gen.below(hay.len() - len + 1);
                let mut needle = hay[at..at + len].to_vec();
                if !needle.is_empty() && gen.chance(30) {
                    let i = gen.below(needle.len());
                    needle[i] = needle[i].wrapping_add(1);
                }
                needle
            } else {
                let len = gen.below(6);
                (0..len).map(|_| b'a' + (gen.below(alphabet) as u8)).collect()
            };
            finder.eq(
                (String::from_utf8_lossy(&needle), hay.len()),
                memchr::memmem::Finder::new(&needle).find(&hay),
                ours::Finder::new(&needle).find(&hay),
            );
        }
    }
    // Repetitive inputs that defeat a prefilter.
    for n in 1..200 {
        let hay = [vec![b'a'; 5_000], vec![b'b']].concat();
        let needle = [vec![b'a'; n], vec![b'b']].concat();
        finder.eq(n, memchr::memmem::Finder::new(&needle).find(&hay), ours::Finder::new(&needle).find(&hay));
        let needle = [vec![b'a'; n], vec![b'c']].concat();
        finder.eq(n, memchr::memmem::Finder::new(&needle).find(&hay), ours::Finder::new(&needle).find(&hay));
    }
    vec![bytes, iter, finder]
}

fn best_ns(rounds: usize, f: &dyn Fn() -> usize) -> f64 {
    let mut best = f64::MAX;
    for _ in 0..7 {
        let start = Instant::now();
        let mut sink = 0;
        for _ in 0..rounds {
            sink += std::hint::black_box(f());
        }
        std::hint::black_box(sink);
        best = best.min(start.elapsed().as_nanos() as f64 / rounds as f64);
    }
    best
}

/// Timing on real text at the sizes the call sites see: a field or title
/// (64 B), a message (1 KiB), a long thread or note (16 KiB), and a large
/// workspace read (1 MiB).
pub fn bench() {
    let text = corpus();
    let dotted = "\u{130}".as_bytes()[1];
    let kelvin = "\u{212A}".as_bytes()[2];
    println!("\n| byte search (real text) | size | memchr 2.8.3 | ours | ours/original |");
    println!("|---|---:|---:|---:|---:|");
    let mut worst: f64 = 0.0;
    for size in [64, 1 << 10, 16 << 10, 1 << 20] {
        let hay = &text[..size.min(text.len())];
        let rounds = (4_000_000 / size).max(20);
        let cases: Vec<(&str, Box<dyn Fn() -> usize>, Box<dyn Fn() -> usize>)> = vec![
            (
                "memchr2_iter e/E (find: common first letter)",
                Box::new(|| memchr::memchr2_iter(b'e', b'E', std::hint::black_box(hay)).count()),
                Box::new(|| ours::memchr2_iter(b'e', b'E', std::hint::black_box(hay)).count()),
            ),
            (
                "memchr2_iter q/Q (rare first letter)",
                Box::new(|| memchr::memchr2_iter(b'q', b'Q', std::hint::black_box(hay)).count()),
                Box::new(|| ours::memchr2_iter(b'q', b'Q', std::hint::black_box(hay)).count()),
            ),
            (
                "memchr2_iter İ/K tail bytes (query normalize)",
                Box::new(move || memchr::memchr2_iter(dotted, kelvin, std::hint::black_box(hay)).count()),
                Box::new(move || ours::memchr2_iter(dotted, kelvin, std::hint::black_box(hay)).count()),
            ),
            (
                "Finder \"the\" (common token)",
                Box::new(|| memchr::memmem::Finder::new("the").find(std::hint::black_box(hay)).unwrap_or(0)),
                Box::new(|| ours::Finder::new("the").find(std::hint::black_box(hay)).unwrap_or(0)),
            ),
            (
                "Finder \"meeting notes\" (absent phrase)",
                Box::new(|| memchr::memmem::Finder::new("meeting notesx").find(std::hint::black_box(hay)).unwrap_or(0)),
                Box::new(|| ours::Finder::new("meeting notesx").find(std::hint::black_box(hay)).unwrap_or(0)),
            ),
            (
                "Finder \"workspace\" (absent at small sizes)",
                Box::new(|| memchr::memmem::Finder::new("workspace").find(std::hint::black_box(hay)).unwrap_or(0)),
                Box::new(|| ours::Finder::new("workspace").find(std::hint::black_box(hay)).unwrap_or(0)),
            ),
        ];
        for (name, theirs, ours_fn) in &cases {
            let t = best_ns(rounds, theirs.as_ref());
            let o = best_ns(rounds, ours_fn.as_ref());
            let ratio = o / t;
            worst = worst.max(ratio);
            println!("| {name} | {size} B | {t:.0} ns | {o:.0} ns | {ratio:.2} |");
        }
    }
    println!("worst ours/original ratio: {worst:.2}");
}
