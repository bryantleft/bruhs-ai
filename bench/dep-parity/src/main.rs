//! Empirical parity check: bruhs' own replacements against the third-party
//! crates they replaced (directories, which, sys-locale, iana-time-zone,
//! semver, indexmap, serde_bytes, simdutf8, csscolorparser, qrcodegen,
//! mail-builder). See README.md.
//!
//! `cargo run --release` runs every category and exits nonzero on any
//! mismatch. Pass words to run only the categories whose names contain one
//! of them (`cargo run --release -- semver qr`), or `bench` for the UTF-8
//! timing table alone.

use std::process::ExitCode;

mod byte_buf;
mod common;
mod css_color;
mod mime;
mod ordered_map;
mod os;
mod qr;
mod semver;
mod utf8;

use common::Tally;

type Suite = (&'static str, fn() -> Vec<Tally>);

const SUITES: &[Suite] = &[
    ("os directories which sys-locale iana-time-zone", os::run),
    ("semver", semver::run),
    ("indexmap", ordered_map::run),
    ("serde_bytes", byte_buf::run),
    ("simdutf8 utf8", utf8::run),
    ("csscolorparser css", css_color::run),
    ("qrcodegen qr", qr::run),
    ("mail-builder mime", mime::run),
];

fn main() -> ExitCode {
    let filters: Vec<String> = std::env::args().skip(1).collect();
    if filters.iter().any(|f| f == "bench") && filters.len() == 1 {
        utf8::bench();
        return ExitCode::SUCCESS;
    }
    let selected = |names: &str| {
        filters.is_empty()
            || filters
                .iter()
                .any(|f| names.split(' ').any(|n| n.contains(f.as_str())))
    };
    let mut tallies = Vec::new();
    for (names, run) in SUITES {
        if selected(names) {
            let start = std::time::Instant::now();
            let suite = run();
            eprintln!("{names}: {:.1}s", start.elapsed().as_secs_f64());
            let krate = names.split(' ').next().unwrap_or(names);
            tallies.extend(suite.into_iter().map(|t| (krate, t)));
        }
    }

    println!("| suite | category | cases | mismatches |");
    println!("|---|---|---:|---:|");
    let mut failed = false;
    for (krate, t) in &tallies {
        println!("| {krate} | {} | {} | {} |", t.name, t.cases, t.mismatches);
        failed |= t.mismatches > 0;
    }
    for (_, t) in &tallies {
        for example in &t.examples {
            println!("MISMATCH {}: {example}", t.name);
        }
        for note in &t.notes {
            println!("NOTE {}: {note}", t.name);
        }
    }
    if filters.is_empty() || filters.iter().any(|f| f == "bench") {
        utf8::bench();
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
