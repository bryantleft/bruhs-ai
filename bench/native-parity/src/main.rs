//! Empirical parity check: bruhs' own replacements against the third-party
//! crates they replaced (rand, uuid, tempfile, base64, memchr, tokio-util,
//! toml, wiremock). See README.md.
//!
//! `cargo run --release` runs every suite and exits nonzero on any mismatch.
//! Pass words to run only the suites whose names contain one of them
//! (`cargo run --release -- uuid base64`), or `bench` for the timing tables.

use std::process::ExitCode;

mod base64;
mod byte_search;
mod byte_search_candidate;
mod common;
mod mock_http;
mod random;
mod reader_stream;
mod temp;
mod toml;
mod uuid;

use common::Tally;

type Suite = (&'static str, fn() -> Vec<Tally>);

const SUITES: &[Suite] = &[
    ("rand random chacha", random::run),
    ("uuid", uuid::run),
    ("tempfile temp", temp::run),
    ("base64", base64::run),
    ("memchr byte_search", byte_search::run),
    ("tokio-util reader_stream", reader_stream::run),
    ("toml", toml::run),
    ("wiremock mock_http", mock_http::run),
];

/// Timing tables, printed after the parity table (or alone with `bench`).
const BENCHES: &[(&str, fn())] = &[
    ("base64", base64::bench),
    ("memchr byte_search", byte_search::bench),
    ("toml", toml::bench),
];

fn main() -> ExitCode {
    let filters: Vec<String> = std::env::args().skip(1).collect();
    if filters.len() == 1 && filters[0] == "bench" {
        for (_, bench) in BENCHES {
            bench();
        }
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
    for (names, bench) in BENCHES {
        if selected(names) {
            bench();
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
