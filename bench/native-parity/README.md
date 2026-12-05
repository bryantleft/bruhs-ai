# Native dependency parity

Compares bruhs' own code with the third-party crates it replaced (or tried
to replace), at the versions the workspace lockfile had, over the behaviour
the apps relied on. Like `bench/dep-parity`, it is a standalone crate with
its own `[workspace]` and `Cargo.lock`, so the originals never re-enter the
main workspace.

| Original | Replacement |
| --- | --- |
| `rand` 0.9.4 (`StdRng`, `rng()`, `random_range`) | `bruhs-random` (OS generator; `bruhs_random::seeded::StdRng`, ChaCha12) |
| `uuid` 1.29.3 (v4, v5, serde) | `bruhs_models::Uuid` (`bruhs-models/src/uuid.rs`); v5 via `sha1` in `bruhs-core/src/usage_hubs/credits.rs` |
| `tempfile` 3.27.0 | `bruhs_os::temp` (`bruhs-os/src/temp.rs`) |
| `base64` 0.22.1 | `bruhs_models::base64` |
| `memchr` 2.8.3 | **kept** — the candidate (`src/byte_search_candidate.rs`) is correct but slower |
| `tokio-util` 0.7.20 (`ReaderStream`) | `bruhs_stream::read_chunks` (feature `tokio-io`) |
| `toml` 0.8.23 | `bruhs_models::toml` |
| `wiremock` 0.6.5 | `bruhs-mock-http` (dev-dependency of bruhs-core and bruhs-server) |

```sh
cd bench/native-parity
./fetch-toml-test.sh                                 # once: toml-test v2.2.0 into target/ (data only)
CARGO_INCREMENTAL=0 cargo run --release              # everything, ~2.5 min on an M2 Max
CARGO_INCREMENTAL=0 cargo run --release -- toml uuid # suites whose names contain a word
CARGO_INCREMENTAL=0 cargo run --release -- bench     # only the timing tables
```

Suite words: `rand random chacha`, `uuid`, `tempfile temp`, `base64`,
`memchr byte_search`, `tokio-util reader_stream`, `toml`,
`wiremock mock_http`. It exits nonzero on any mismatch and prints up to
eight examples per category. Inputs come from a seeded splitmix64, so runs
are repeatable.

## What it checks

| Suite | Cases |
| --- | --- |
| rand | `seed_from_u64` and `from_seed` streams word for word, mixed `next_u32`/`next_u64` across buffer refills, `random_range` on both the u32 and u64 paths, the speaker-diarization k-means picks, and a byte histogram of the OS source |
| uuid | parse (every accepted form, the value, and the exact error text of every rejection), every display form, serde_json both ways (including byte arrays and `from_value`), bincode, ordering, equality and SipHash hashes, v4 bits and v5 against `new_v5` |
| tempfile | names (prefix, six random characters, suffix), file permissions, exclusive creation, `persist`/`persist_noclobber`/`into_parts`, cleanup on drop/`keep`/`close`, unnamed files, `reopen` |
| base64 | encode, decode (value or exact error variant, offset and message), `decode_slice`, `decode_vec` and `decoded_len_estimate` for all four engines over valid, mutated and random input |
| memchr | `memchr`, `memchr2`, `memchr2_iter` and `memmem::Finder` on random, small-alphabet and real text, plus prefilter-defeating repeats |
| tokio-util | the exact chunk sequence (sizes, bytes, errors, end) over scripted readers with random short reads, stalls and failures, and over files read the way the backup routes read them |
| toml | the 668 UTF-8 files of the official toml-test 1.0 suite (accept/reject and the whole value tree, plus both parsers against toml-test's own verdicts and expected values), 300,000 generated documents stressing header/dotted-key table rules, 300,000 with every value kind (30% mutated), nesting and key-length limits, and toml_edit's liberties |
| wiremock | 5,000 generated scenarios (every matcher, responder, priority, `up_to_n_times`, `expect` range, `named`, scoped mounts, resets) driven over real HTTP; each server's transcript of responses, recorded requests, `verify` result and drop panics must match after replacing the port |

## Last result

2026-12-04, Apple M2 Max, macOS 26.3 (timings taken with a load average
near 50 from other work on the machine, so they are noisy; see below):

| Suite | Category | Cases | Mismatches |
|---|---|---:|---:|
| rand | seed_from_u64 + next_u32 (300 words/seed) | 25000 | 0 |
| rand | mixed next_u32/next_u64 incl. refill straddles | 20000 | 0 |
| rand | from_seed(32 random bytes) + next_u64 | 20000 | 0 |
| rand | random_range usize (u32 and u64 paths) | 200000 | 0 |
| rand | subdiarize k-means index picks | 50000 | 0 |
| rand | OS source: 1 MiB byte histogram within 5 sigma | 256 | 0 |
| uuid | parse_str/FromStr: accept + value + error text | 2000040 | 0 |
| uuid | Display/Debug/{:x}/{:X}/simple/to_string/as_u128 | 1000000 | 0 |
| uuid | serde_json: serialize + deserialize (+ error text) | 3500046 | 0 |
| uuid | bincode (non-human-readable): bytes + errors | 1000040 | 0 |
| uuid | Ord/Eq/Hash (SipHash-1-3 zero keys) | 500000 | 0 |
| uuid | new_v4: version/variant bits, distinct | 200000 | 0 |
| uuid | v5 via sha1 + from_sha1_name_hash vs new_v5 | 500000 | 0 |
| tempfile | names: prefix/random/suffix shape, folder, absolute | 6001 | 0 |
| tempfile | permissions: files 0600 (dirs: see note) | 2000 | 0 |
| tempfile | exclusive creation: fixed name twice, error kind | 6000 | 0 |
| tempfile | persist/persist_noclobber/into_parts: results + files | 2000 | 0 |
| tempfile | drop/keep/close cleanup + close errors | 2001 | 0 |
| tempfile | tempfile(): no directory entry, read/write | 2000 | 0 |
| tempfile | reopen: same file; replaced path refused | 2000 | 0 |
| base64 | encode random bytes (0..400 B) x 4 engines | 800000 | 0 |
| base64 | decode: value or exact error (variant, offset, text) | 4000000 | 0 |
| base64 | decode_slice into random-size outputs | 4000000 | 0 |
| base64 | decode_vec appending to a prefix | 4000000 | 0 |
| base64 | decoded_len_estimate 0..100000 | 100000 | 0 |
| memchr | memchr/memchr2 first offset | 600000 | 0 |
| memchr | memchr2_iter all offsets | 300000 | 0 |
| memchr | memmem::Finder::find first offset | 900398 | 0 |
| tokio-util | scripted readers: chunks, stalls, errors, end | 100000 | 0 |
| tokio-util | files via File::take as the backup routes read | 60 | 0 |
| toml | toml-test 1.0 files: accept/reject and tree | 668 | 0 |
| toml | toml 0.8.23 vs toml-test verdicts and values | 668 | 0 |
| toml | ours vs toml-test verdicts and values | 668 | 0 |
| toml | generated: headers and dotted keys (table rules) | 300000 | 0 |
| toml | generated: every value kind, mutated 30% | 300000 | 0 |
| toml | nesting, key-length limits and edge cases | 61 | 0 |
| wiremock | generated scenarios: full transcripts | 2972 | 0 |
| wiremock | scenarios ending in an expectation panic | 2028 | 0 |

Timing (best of 5–7 rounds; ours/original below 1 is faster):

| Measure | Original | Ours | Ours/original |
|---|---:|---:|---:|
| base64 encode 1 MiB | 2377–2776 MB/s | 1909–2222 MB/s | 0.76–0.93 |
| base64 decode 1 MiB | 1385–1876 MB/s | 1740–2437 MB/s | 1.10–1.30 |
| base64 encode 1 KiB | 1580–2173 MB/s | 1070–2218 MB/s | 0.68–1.02 |
| base64 decode 1 KiB | 1205–2517 MB/s | 1348–1610 MB/s | 0.64–1.12 |
| byte search, 24 cases (64 B – 1 MiB) | | | 1.63–20.13 |
| toml parse, 256 KiB document | 21.9 ms | 7.2 ms | 0.33 |

An earlier, quieter run measured base64 at 0.88–0.92 (encode) and
0.85–0.89 (decode) of the original.

## Decisions and known differences

- **memchr is kept.** The candidate matches memchr on every case but takes
  1.6–20x as long (portable block scans against memchr's hand-written
  NEON/SSE2/AVX2), well past the 10% budget for code on the
  find-in-thread and search paths. bruhs-models still depends on it; bruhs-desktop's unused direct
  dependency was dropped.
- **base64 is replaced** although encoding is up to ~25% slower on some
  runs: it encodes tokens, small attachments and audio a few times per
  user action, never in a loop where 2 GB/s versus 2.4 GB/s shows.
- **tempfile:** directories are created 0700 rather than 0755 (owner
  only); no caller lets another user read them.
- **toml:** a nested table with the key `$__toml_private_datetime` is a
  table to us; toml's serde plumbing misreads it as a date-time marker
  (two cases listed in the run's notes). Files that are not UTF-8 never
  reach either parser (the Grok hub reads with `read_to_string`).
- **wiremock:** `MockServer::start` starts a fresh server instead of taking
  one from wiremock's process-wide pool; a scoped mock's guard stays on its
  own mock (wiremock's remembers an index, and after a priority sort can
  check or unmount another mock: 695 scenarios, compared up to that
  point); a failure report never panics printing a large non-UTF-8 body.
- **uuid and rand in the browser:** `bruhs-random` reads
  `crypto.getRandomValues` on wasm32 so bruhs-web's `Uuid::new_v4` keeps
  working; that path compiles (`cargo clippy -p bruhs-web --target
  wasm32-unknown-unknown`) but is not exercised here and goes away with
  bruhs-web.
