//! Speaker embeddings from [sherpa-onnx]'s C API: the one surface
//! bruhs-capture uses (sub-speaker diarization and voice enrollment).
//!
//! It replaces `sherpa-rs` 0.6.8 (archived upstream), which wrapped all of
//! sherpa-onnx. This crate is written from scratch and binds only the
//! speaker-embedding extractor: hand-written declarations in `ffi.rs`, and
//! [`EmbeddingExtractor`] over them, which frees every handle it creates
//! (extractor, stream, embedding buffer) on every path.
//!
//! ```no_run
//! # fn main() -> Result<(), bruhs_sherpa::Error> {
//! use bruhs_sherpa::{EmbeddingExtractor, ExtractorConfig};
//! let mut extractor = EmbeddingExtractor::new(&ExtractorConfig::new("campplus.onnx"))?;
//! let samples = vec![0.0_f32; 32_000];
//! let embedding = extractor.embed(&samples, 16_000)?;
//! assert_eq!(embedding.len(), extractor.dim());
//! # Ok(()) }
//! ```
//!
//! # The native library
//!
//! On macOS `build.rs` links the same prebuilt sherpa-onnx sherpa-rs 0.6.8
//! did, so embeddings are bit-identical (checked by
//! `scripts/speaker-embedding-parity.sh`):
//!
//! - release **v1.12.9**, archive `sherpa-onnx-v1.12.9-osx-universal2-shared.tar.bz2`
//!   from the k2-fsa/sherpa-onnx GitHub release;
//! - **SHA-256 `e3f3596b84c65eef8939a8a45ced3d7c4ed857455ba5ae1148ce7a1c93ff9a3c`**,
//!   checked before the archive is used; a mismatch fails the build;
//! - **dynamically linked**: `libsherpa-onnx-c-api.dylib` and
//!   `libonnxruntime.1.17.1.dylib`, both loaded by `@rpath`, as before.
//!
//! The archive is fetched with the system `curl` and unpacked with the
//! system `tar` (no new build dependencies), into a cache keyed by its
//! SHA-256: `$BRUHS_SHERPA_CACHE_DIR`, else `~/Library/Caches/bruhs-sherpa`.
//! A cached archive is verified again whenever it is used, so other
//! checkouts and `cargo clean` do not download it again.
//!
//! `BRUHS_SHERPA_LIB_DIR` skips the download: it names a directory holding
//! the two `.dylib` files (for offline builds or pre-provisioned libraries;
//! nothing about them is verified). When `../include` beside it holds the
//! headers, the layout test below still runs.
//!
//! The libraries are copied into the build-script output (which Cargo puts
//! on the library path of `cargo run` and `cargo test`) and into
//! `target/<profile>/`, where `scripts/bundle-macos.sh` picks them up: it
//! copies every `@rpath` library `otool -L` lists for `bruhs-capture` into
//! `Contents/Frameworks` and adds the matching rpath. A binary run straight
//! from `target/` has no rpath, exactly as with sherpa-rs.
//!
//! Other targets build an empty crate.
//!
//! # Decisions
//!
//! - **Dynamic, not static.** The static archive is a different build
//!   (different file, different link set); keeping the shared one keeps the
//!   bytes we run identical and the bundle script unchanged.
//! - **ONNX Runtime is linked directly** although only the C API library
//!   calls it, so `otool -L bruhs-capture` keeps listing it for the bundle
//!   script. sherpa-rs also linked CoreML, Foundation and `clang_rt.osx`;
//!   ONNX Runtime loads CoreML and Foundation itself and nothing here needs
//!   the clang runtime, so they are dropped.
//! - **CPU provider only**, one thread by default: what sherpa-rs passed.
//! - **`Send`, not `Sync`.** See [`EmbeddingExtractor`].
//! - **Layout check.** `ffi.rs`'s tests compile the declarations, written
//!   as C, against the archive's `c-api.h` with the C compiler, including
//!   the config struct's size, field offsets and field types taken from
//!   Rust. A version bump that changes the API fails `cargo test`.
//!
//! # Caveat: corrupt models end the process
//!
//! sherpa-onnx reports C++ exceptions and some bad model metadata by
//! terminating the process (`exit`, or an exception that cannot cross the C
//! boundary), not with an error. [`EmbeddingExtractor::new`] rejects a
//! missing path or a directory first, but a file must also be a valid
//! model: bruhs-capture only loads models its model store has verified by
//! length and SHA-256.
//!
//! [sherpa-onnx]: https://github.com/k2-fsa/sherpa-onnx

/// The sherpa-onnx release this crate is built against.
pub const SHERPA_ONNX_VERSION: &str = env!("BRUHS_SHERPA_ONNX_VERSION");

#[cfg(target_os = "macos")]
mod extractor;
#[cfg(target_os = "macos")]
mod ffi;

#[cfg(target_os = "macos")]
pub use extractor::{linked_version, EmbeddingExtractor, Error, ExtractorConfig};
