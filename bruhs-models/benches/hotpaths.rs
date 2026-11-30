use std::collections::BTreeMap;
use std::hint::black_box;
use std::time::{Duration, Instant};

use bruhs_models::apps::path_glob;
use bruhs_models::logic::{diff::lcs_diff, find::search_texts};
use bruhs_models::voice_dictionary::VoiceDictionary;

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn bench(name: &str, runs: usize, mut f: impl FnMut()) {
    // Warmup
    f();
    let samples: Vec<Duration> = (0..runs)
        .map(|_| {
            let t0 = Instant::now();
            f();
            t0.elapsed()
        })
        .collect();
    let med = median(samples);
    println!("{name:44} median {:9.3} ms", med.as_secs_f64() * 1_000.0);
}

fn main() {
    // 1. lcs_diff: 1-line edit near the top of a 1,500-line file
    let base_lines: Vec<String> = (0..1_500)
        .map(|i| format!("let value_{i} = compute_something({i});"))
        .collect();
    let old_top = base_lines.join("\n");
    let mut edited_top = base_lines.clone();
    edited_top[10] = "let value_10 = compute_something_new(10);".into();
    let new_top = edited_top.join("\n");

    bench("lcs_diff (1500 lines, top edit)", 15, || {
        let _ = black_box(lcs_diff(black_box(&old_top), black_box(&new_top)));
    });

    // 2. lcs_diff: 3 scattered edits across a 1,500-line file (prefix/suffix small)
    let mut edited_scattered = base_lines;
    edited_scattered[5] = "let value_5 = changed_a(5);".into();
    edited_scattered[750] = "let value_750 = changed_b(750);".into();
    edited_scattered[1494] = "let value_1494 = changed_c(1494);".into();
    let new_scattered = edited_scattered.join("\n");

    bench("lcs_diff (1500 lines, 3 scattered edits)", 15, || {
        let _ = black_box(lcs_diff(black_box(&old_top), black_box(&new_scattered)));
    });

    // 3. search_texts: ASCII diff/transcript search across 200 messages (~200 KB)
    let msgs: Vec<(String, String)> = (0..200)
        .map(|i| {
            let mut body =
                "fn process_item(input: &str) -> Result<usize, Error> { Ok(input.len()) }\n"
                    .repeat(14);
            if i % 10 == 0 {
                body.push_str("TargetSymbolName appears here\n");
            }
            (format!("m-{i}"), body)
        })
        .collect();
    let msg_refs: Vec<(&str, &str)> = msgs.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();

    bench("search_texts (200 KB ASCII transcript)", 25, || {
        let _ = black_box(search_texts(
            black_box("targetsymbolname"),
            black_box(&msg_refs),
        ));
    });

    // 4. search_texts: adversarial repetitive haystack (O(N*M) vs O(N+M))
    let rep_hay = format!("{}b", "a".repeat(20_000));
    let rep_needle = format!("{}b", "a".repeat(200));
    let rep_sources = [("rep", rep_hay.as_str())];

    bench("search_texts (20k repetitive worst-case)", 15, || {
        let _ = black_box(search_texts(
            black_box(&rep_needle),
            black_box(&rep_sources),
        ));
    });

    // 5. path_glob: multi-** pattern (exponential backtracking vs linear)
    let glob_pat = "/**/**/**/**/**/target";
    let glob_path = "/a/b/c/d/e/f/g/h/i/j/k/l/m/n/o/p/q/r/s/t/miss";

    bench("path_glob (5x ** non-matching 21 segs)", 15, || {
        let _ = black_box(path_glob(black_box(glob_pat), black_box(glob_path)));
    });

    // 6. VoiceDictionary::apply_scopes: 100 entries x 5 aliases over a 500-word transcript
    let mut dict_map = BTreeMap::new();
    for i in 0..100 {
        let term = format!("Term{i:03}");
        let aliases = (0..5).map(|j| format!("alias_{i:03}_{j}")).collect();
        dict_map.insert(term, aliases);
    }
    let dict = VoiceDictionary(dict_map);
    let transcript =
        "The quick brown fox jumps over alias_042_3 and mentions Term099 near the river. "
            .repeat(60);

    bench("VoiceDictionary::apply (600 words, 500w)", 15, || {
        let _ = black_box(dict.apply(None, black_box(&transcript)));
    });
}
