//! Hand-written declarations for the slice of sherpa-onnx's C API this crate
//! calls, mirroring `sherpa-onnx/c-api/c-api.h` from the pinned prebuilt
//! (v1.12.9, `include/` of the archive `build.rs` verifies).
//!
//! `tests::declarations_match_the_shipped_header` compiles C against the
//! shipped header. The config struct's size, field offsets and field types
//! come from Rust (`offset_of!`, `size_of`), so struct drift fails it. The
//! function signatures are checked through `tests::C_MIRROR`, a hand-kept C
//! copy of the `extern` block below: change both together. The test is
//! skipped when `BRUHS_SHERPA_LIB_DIR` provides no `include/` directory.

use std::ffi::c_char;
use std::marker::{PhantomData, PhantomPinned};

/// `SherpaOnnxSpeakerEmbeddingExtractorConfig`.
#[repr(C)]
pub(crate) struct SpeakerEmbeddingExtractorConfig {
    pub(crate) model: *const c_char,
    pub(crate) num_threads: i32,
    pub(crate) debug: i32,
    pub(crate) provider: *const c_char,
}

/// Opaque `SherpaOnnxSpeakerEmbeddingExtractor`: only ever behind a pointer.
#[repr(C)]
pub(crate) struct SpeakerEmbeddingExtractor {
    _opaque: [u8; 0],
    _marker: PhantomData<(*mut u8, PhantomPinned)>,
}

/// Opaque `SherpaOnnxOnlineStream`: only ever behind a pointer.
#[repr(C)]
pub(crate) struct OnlineStream {
    _opaque: [u8; 0],
    _marker: PhantomData<(*mut u8, PhantomPinned)>,
}

// Linked by build.rs (`sherpa-onnx-c-api`, and the ONNX Runtime it loads).
unsafe extern "C" {
    /// A static string such as `"1.12.9"`; never freed.
    pub(crate) fn SherpaOnnxGetVersionStr() -> *const c_char;

    /// Null when the config is invalid (no model file). Free with
    /// [`SherpaOnnxDestroySpeakerEmbeddingExtractor`].
    pub(crate) fn SherpaOnnxCreateSpeakerEmbeddingExtractor(
        config: *const SpeakerEmbeddingExtractorConfig,
    ) -> *const SpeakerEmbeddingExtractor;

    pub(crate) fn SherpaOnnxDestroySpeakerEmbeddingExtractor(p: *const SpeakerEmbeddingExtractor);

    pub(crate) fn SherpaOnnxSpeakerEmbeddingExtractorDim(
        p: *const SpeakerEmbeddingExtractor,
    ) -> i32;

    /// Free with [`SherpaOnnxDestroyOnlineStream`].
    pub(crate) fn SherpaOnnxSpeakerEmbeddingExtractorCreateStream(
        p: *const SpeakerEmbeddingExtractor,
    ) -> *const OnlineStream;

    pub(crate) fn SherpaOnnxDestroyOnlineStream(stream: *const OnlineStream);

    /// Samples normalized to [-1, 1]; resampled inside sherpa-onnx when
    /// `sample_rate` differs from the model's.
    pub(crate) fn SherpaOnnxOnlineStreamAcceptWaveform(
        stream: *const OnlineStream,
        sample_rate: i32,
        samples: *const f32,
        n: i32,
    );

    pub(crate) fn SherpaOnnxOnlineStreamInputFinished(stream: *const OnlineStream);

    /// 1 when the stream holds enough feature frames for an embedding.
    pub(crate) fn SherpaOnnxSpeakerEmbeddingExtractorIsReady(
        p: *const SpeakerEmbeddingExtractor,
        s: *const OnlineStream,
    ) -> i32;

    /// An array of `Dim(p)` floats. Free with
    /// [`SherpaOnnxSpeakerEmbeddingExtractorDestroyEmbedding`].
    pub(crate) fn SherpaOnnxSpeakerEmbeddingExtractorComputeEmbedding(
        p: *const SpeakerEmbeddingExtractor,
        s: *const OnlineStream,
    ) -> *const f32;

    pub(crate) fn SherpaOnnxSpeakerEmbeddingExtractorDestroyEmbedding(v: *const f32);
}

#[cfg(test)]
mod tests {
    use super::SpeakerEmbeddingExtractorConfig;
    use std::io::Write;
    use std::mem::{offset_of, size_of};
    use std::process::{Command, Stdio};

    /// The Rust declarations above, as C. Redeclaring a function with a
    /// different signature, after including the header, is a compile error.
    const C_MIRROR: &str = r"
const char *SherpaOnnxGetVersionStr(void);
const SherpaOnnxSpeakerEmbeddingExtractor *SherpaOnnxCreateSpeakerEmbeddingExtractor(
    const SherpaOnnxSpeakerEmbeddingExtractorConfig *config);
void SherpaOnnxDestroySpeakerEmbeddingExtractor(const SherpaOnnxSpeakerEmbeddingExtractor *p);
int32_t SherpaOnnxSpeakerEmbeddingExtractorDim(const SherpaOnnxSpeakerEmbeddingExtractor *p);
const SherpaOnnxOnlineStream *SherpaOnnxSpeakerEmbeddingExtractorCreateStream(
    const SherpaOnnxSpeakerEmbeddingExtractor *p);
void SherpaOnnxDestroyOnlineStream(const SherpaOnnxOnlineStream *stream);
void SherpaOnnxOnlineStreamAcceptWaveform(const SherpaOnnxOnlineStream *stream,
    int32_t sample_rate, const float *samples, int32_t n);
void SherpaOnnxOnlineStreamInputFinished(const SherpaOnnxOnlineStream *stream);
int32_t SherpaOnnxSpeakerEmbeddingExtractorIsReady(
    const SherpaOnnxSpeakerEmbeddingExtractor *p, const SherpaOnnxOnlineStream *s);
const float *SherpaOnnxSpeakerEmbeddingExtractorComputeEmbedding(
    const SherpaOnnxSpeakerEmbeddingExtractor *p, const SherpaOnnxOnlineStream *s);
void SherpaOnnxSpeakerEmbeddingExtractorDestroyEmbedding(const float *v);
";

    /// Field order, types, offsets and size of the config struct, checked
    /// by the C compiler against the header with Rust's own layout numbers.
    fn layout_asserts() -> String {
        type Config = SpeakerEmbeddingExtractorConfig;
        let fields = [
            ("model", "const char *", offset_of!(Config, model)),
            ("num_threads", "int32_t", offset_of!(Config, num_threads)),
            ("debug", "int32_t", offset_of!(Config, debug)),
            ("provider", "const char *", offset_of!(Config, provider)),
        ];
        let mut c = format!(
            "_Static_assert(sizeof(SherpaOnnxSpeakerEmbeddingExtractorConfig) == {}, \"size\");\n",
            size_of::<Config>()
        );
        for (field, ty, offset) in fields {
            c.push_str(&format!(
                "_Static_assert(offsetof(SherpaOnnxSpeakerEmbeddingExtractorConfig, {field}) \
                 == {offset}, \"{field} offset\");\n\
                 _Static_assert(__builtin_types_compatible_p(__typeof__(\
                 ((SherpaOnnxSpeakerEmbeddingExtractorConfig *)0)->{field}), {ty}), \
                 \"{field} type\");\n"
            ));
        }
        c
    }

    #[test]
    fn declarations_match_the_shipped_header() {
        let Some(include_dir) = option_env!("BRUHS_SHERPA_INCLUDE_DIR") else {
            eprintln!("skipped: BRUHS_SHERPA_LIB_DIR has no ../include/sherpa-onnx/c-api/c-api.h");
            return;
        };
        let source = format!(
            "#include <stddef.h>\n#include \"sherpa-onnx/c-api/c-api.h\"\n{C_MIRROR}\n{}",
            layout_asserts()
        );
        let mut cc = Command::new("cc")
            .args([
                "-fsyntax-only",
                "-Werror",
                "-Wall",
                "-std=c11",
                "-x",
                "c",
                "-I",
            ])
            .arg(include_dir)
            .arg("-")
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("run the C compiler (cc)");
        cc.stdin
            .take()
            .unwrap()
            .write_all(source.as_bytes())
            .unwrap();
        let output = cc.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "ffi.rs disagrees with {include_dir}/sherpa-onnx/c-api/c-api.h:\n{}\n--- source ---\n{source}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    #[test]
    fn the_layout_check_catches_a_mismatch() {
        let Some(include_dir) = option_env!("BRUHS_SHERPA_INCLUDE_DIR") else {
            return;
        };
        // A deliberately wrong signature must not compile, or the test above
        // proves nothing.
        let source = "#include \"sherpa-onnx/c-api/c-api.h\"\n\
                      int64_t SherpaOnnxSpeakerEmbeddingExtractorDim(\
                      const SherpaOnnxSpeakerEmbeddingExtractor *p);\n";
        let mut cc = Command::new("cc")
            .args(["-fsyntax-only", "-x", "c", "-I"])
            .arg(include_dir)
            .arg("-")
            .stdin(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        cc.stdin
            .take()
            .unwrap()
            .write_all(source.as_bytes())
            .unwrap();
        assert!(!cc.wait().unwrap().success());
    }
}
