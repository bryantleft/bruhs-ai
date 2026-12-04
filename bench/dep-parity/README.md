# Dependency parity

Compares bruhs' own code with the third-party crates it replaced, at the
versions the workspace lockfile had, over the behaviour the app relied on.
Like `bench/time-parity`, it is a standalone crate with its own
`[workspace]` and `Cargo.lock`, so the originals never re-enter the main
workspace.

| Original | Replacement |
| --- | --- |
| `directories` 6.0.0 | `bruhs_os::{BaseDirs, ProjectDirs, UserDirs}` (`bruhs-os/src/dirs.rs`) |
| `which` 8.0.6 | `bruhs_os::which` (`bruhs-os/src/which.rs`) |
| `sys-locale` 0.3.2 | `bruhs_os::preferred_languages` (`bruhs-os/src/locale.rs`) |
| `iana-time-zone` 0.1.65 | `bruhs_time::local_zone_name` (`bruhs-time/src/zone/os_name.rs`) |
| `semver` 1.0.28 | `bruhs_models::semver` |
| `indexmap` 2.14.2 | `bruhs_models::ordered_map::OrderedMap` |
| `serde_bytes` 0.11.19 | `bruhs_models::byte_buf` (a `#[serde(with)]` module) |
| `simdutf8` 0.1.5 | `std::str::from_utf8` |
| `csscolorparser` 0.9.2 | `bruhs_models::css_color` |
| `qrcodegen` 1.8.0 | `bruhs_models::qr` |
| `mail-builder` 0.4.4 | `bruhs_models::mime` |
| `console_log` 1.1 | `bruhs-web/src/console_logger.rs` (not run here, see below) |

```sh
cd bench/dep-parity
CARGO_INCREMENTAL=0 cargo run --release              # everything, ~45 s on an M2 Max
CARGO_INCREMENTAL=0 cargo run --release -- semver qr # suites whose names contain a word
CARGO_INCREMENTAL=0 cargo run --release -- bench     # only the UTF-8 timing table
```

Suite words: `os directories which sys-locale iana-time-zone`, `semver`,
`indexmap`, `serde_bytes`, `simdutf8 utf8`, `csscolorparser css`,
`qrcodegen qr`, `mail-builder mime`. It exits nonzero on any mismatch and
prints up to eight examples per category. Inputs come from a seeded
splitmix64, so runs are repeatable.

## What it checks

| Suite | Cases |
| --- | --- |
| directories | every `BaseDirs`/`ProjectDirs`/`UserDirs` path live under 768 `HOME` and `XDG_*` permutations (set, unset, empty, relative); the pure Linux, macOS and Windows rules against a table written from `directories`/`dirs-sys` sources, including `user-dirs.dirs` parsing and project-name mangling |
| which | live lookups of 26 names (absolute, relative with separators, `./`, empty, `.`, directories, symlinks, dangling links, non-executable files, spaces) under 120 `PATH` values (unset, empty, empty entries, relative entries, `~`) and two working directories |
| sys-locale | the live preferred-language list (and, on Linux, 400 `LANGUAGE`/`LC_ALL`/`LC_MESSAGES`/`LANG` permutations) |
| iana-time-zone | the live system zone under 12 `TZ` values |
| semver | accept/reject, every parsed field and `Display` over 120k generated, mutated and random strings; `cmp_precedence` over 300k pairs |
| indexmap | 4k random sequences of insert, get, `shift_remove`, `swap_indices`, retain, clear (order, length, keys, `Debug` after each step); serde_json maps incl. repeated keys and malformed input, both output forms; order-insensitive equality |
| serde_bytes | the serde data-model call on serialize (recorded, so `serialize_bytes` is proven, not just JSON); serde_json both ways; every visitor path (bytes, borrowed bytes, byte seq incl. out-of-range values, str, string) and rejected kinds |
| simdutf8 | accept/reject and the `&str` on 102k inputs: overlongs, surrogates, out-of-range and truncated sequences at every offset across 64-byte blocks, random bytes, JSON-like text and random scalars, with and without mutations |
| csscolorparser | 1.4M strings: named, hex, every function form, relative colors, `calc()`, nesting limits, mutations, random text; `to_rgba8()` and the raw `f32` channels bit for bit |
| qrcodegen | every length 0 to past the version-40 capacity for all four ECC levels and four text kinds (every length near a version boundary), random texts and pairing URLs: Ok/Err, size, version, mask, ECC and every module |
| mail-builder | 53k messages built the way `bruhs-core/src/mail/compose/mime.rs` builds them (names, encoded words, long subjects, CC/BCC, replies, attachments) with mail-builder's own boundary handed to ours; the output must be byte-identical |

## Last result

2026-12-04, Apple M2 Max, macOS 26.3:

| Suite | Category | Cases | Mismatches |
|---|---|---:|---:|
| os | directories: live | 768 | 0 |
| os | directories: rules table | 23 | 0 |
| os | which: live | 3,120 | 0 |
| os | sys-locale: live | 1 | 0 |
| os | iana-time-zone: live | 12 | 0 |
| semver | parse + display | 120,031 | 0 |
| semver | cmp_precedence | 300,000 | 0 |
| indexmap | operations | 1,140,835 | 0 |
| indexmap | serde_json | 144,895 | 0 |
| indexmap | equality | 80,000 | 0 |
| serde_bytes | serialize | 20,000 | 0 |
| serde_bytes | serde_json | 40,009 | 0 |
| serde_bytes | visitors | 100,009 | 0 |
| simdutf8 | validate | 102,240 | 0 |
| csscolorparser | all categories incl. bitwise `f32` | 1,415,634 | 0 |
| qrcodegen | sweeps, random texts, URLs, boundaries | 18,729 | 0 |
| mail-builder | call-site shape, other boundaries, dates, bounded writer | 53,303 | 0 |
| **total** | | **3,539,609** | **0** |

### UTF-8 validation timing

`decode_desktop_state` validates the state file and then hands it to
serde_json. Best of 15 batches, JSON-like input:

| Input | simdutf8 | std | std / simdutf8 | serde_json parse | std share of decode |
|---|---|---|---|---|---|
| 1.3 KB | 0.06 µs | 0.14 µs | 2.34x | 5.96 µs | 2.3% |
| 14 KB (the real state file is 11 KB) | 0.66 µs | 1.59 µs | 2.40x | 54.35 µs | 2.8% |
| 129 KB | 5.36 µs | 13.60 µs | 2.54x | 504.51 µs | 2.6% |
| 1.3 MB | 93.55 µs | 206.81 µs | 2.21x | 5.15 ms | 3.9% |
| 13 MB | 1.33 ms | 2.25 ms | 1.69x | 53.66 ms | 4.0% |

std is about 2.4x slower at validating, but validation is under 4% of the
decode at every size, and at the real file size the difference is under one
microsecond once per load. That is not material, so the desktop uses
`std::str::from_utf8`.

## Differences and limits

- **`user-dirs.dirs` lines that panic.** `dirs-sys` 0.5 panics on a line
  `XDG_DIR=…` (no name between `XDG_` and `_DIR`) and on a value that is a
  lone `"`. `bruhs-os` skips those lines. Reported as a note.
- **mail-builder dates beyond year 9999.** Exact for |t| < 2^52; across the
  full `i64` range 87 of 20,006 timestamps differ in the weekday only, where
  mail-builder's float floor rounds. The call site passes only
  0..=253,402,300,799. Reported as a note, not counted.
- **Multipart boundary.** mail-builder made its own boundary from the time
  and a hash of a stack address, the thread id and a counter; the harness
  hands that boundary to ours. The app now makes boundaries of the same shape
  (three `_`-joined hex numbers) from the time and 128 random bits
  (`bruhs-core/src/mail/compose/mime.rs`), so boundaries differ by design.
- **Windows `iana-time-zone`.** The original asks WinRT
  (`Windows.Globalization.Calendar`); `bruhs-time` asks ICU
  (`ucal_getDefaultTimeZone` from the system `icu.dll`, Windows 10 1903+,
  loaded at run time) to avoid a WinRT binding, and returns nothing on older
  systems. Neither was run on Windows here.
- **Other operating systems.** The live categories ran on macOS only. Linux
  and Windows directory rules are checked as pure functions; `which`'s
  Windows paths (`PATHEXT`, `GetBinaryTypeW`, case correction), Windows
  locales and Windows/Linux zone lookup only compile (`cargo clippy --target
  x86_64-pc-windows-msvc` / `x86_64-unknown-linux-gnu`) and have unit tests.
- **sys-locale on macOS** is one live case: CoreFoundation's language list
  cannot be varied from the environment. The POSIX path has unit tests.
- **console_log** writes to the browser console, which only exists in wasm.
  `bruhs-web/src/console_logger.rs` has unit tests for the level-to-method
  mapping and filtering and builds for `wasm32-unknown-unknown`; it was not
  watched in a browser here.
