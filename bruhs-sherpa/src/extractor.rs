//! The safe speaker-embedding extractor over [`crate::ffi`].

use std::ffi::{CStr, CString};
use std::marker::PhantomData;
use std::num::NonZeroU16;
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr::NonNull;

use crate::ffi;

/// The ONNX Runtime execution provider. sherpa-rs passed `"cpu"` too (its
/// other providers were disabled upstream as unreliable across models).
const PROVIDER: &CStr = c"cpu";

/// How to load a speaker-embedding model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractorConfig {
    /// A sherpa-onnx speaker-embedding model (`.onnx`, 3D-Speaker or
    /// WeSpeaker). See the crate docs on why this should be a verified file.
    pub model: PathBuf,
    /// ONNX Runtime intra- and inter-op threads.
    pub num_threads: NonZeroU16,
    /// Print the config and model metadata to stderr while loading.
    pub debug: bool,
}

impl ExtractorConfig {
    /// One thread, quiet: the settings bruhs-capture has always used.
    pub fn new(model: impl Into<PathBuf>) -> Self {
        Self {
            model: model.into(),
            num_threads: NonZeroU16::MIN,
            debug: false,
        }
    }
}

/// Why an extractor could not be made or could not embed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    #[error("speaker model not found at {}", .0.display())]
    ModelNotFound(PathBuf),
    #[error("speaker model path contains a NUL byte: {}", .0.display())]
    ModelPathHasNul(PathBuf),
    #[error("sherpa-onnx could not load the speaker model at {}", .0.display())]
    LoadFailed(PathBuf),
    #[error("the speaker model reports an invalid embedding size ({0})")]
    InvalidDim(i32),
    #[error("{0} samples are more than sherpa-onnx takes in one call")]
    TooManySamples(usize),
    #[error("{0} Hz is not a usable sample rate")]
    InvalidSampleRate(u32),
    #[error("sherpa-onnx could not create an embedding stream")]
    StreamFailed,
    #[error("too little audio for an embedding ({samples} samples at {sample_rate} Hz)")]
    TooLittleAudio { samples: usize, sample_rate: u32 },
    #[error("sherpa-onnx returned no embedding")]
    ComputeFailed,
}

/// A loaded speaker-embedding model.
pub struct EmbeddingExtractor {
    raw: NonNull<ffi::SpeakerEmbeddingExtractor>,
    dim: usize,
}

// SAFETY: the handle owns a heap-allocated C++ object (an ONNX Runtime
// session, its options and the model metadata) with no thread affinity:
// nothing in it is thread-local, and ONNX Runtime sessions may be used from
// any thread. Moving the owner to another thread moves only the pointer.
// `Sync` is deliberately not claimed: sherpa-onnx documents no thread-safety
// for its C API, and nothing needs shared access (every call that reaches C
// takes `&mut self`; callers share one through a `Mutex`).
unsafe impl Send for EmbeddingExtractor {}

impl std::fmt::Debug for EmbeddingExtractor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EmbeddingExtractor")
            .field("dim", &self.dim)
            .finish_non_exhaustive()
    }
}

impl EmbeddingExtractor {
    /// Load the model. Fails without calling into sherpa-onnx when the model
    /// is not a file.
    pub fn new(config: &ExtractorConfig) -> Result<Self, Error> {
        if !config.model.is_file() {
            return Err(Error::ModelNotFound(config.model.clone()));
        }
        let model = CString::new(config.model.as_os_str().as_bytes())
            .map_err(|_| Error::ModelPathHasNul(config.model.clone()))?;
        let raw_config = ffi::SpeakerEmbeddingExtractorConfig {
            model: model.as_ptr(),
            num_threads: i32::from(config.num_threads.get()),
            debug: i32::from(config.debug),
            provider: PROVIDER.as_ptr(),
        };
        // SAFETY: `raw_config` and the strings it points at outlive the
        // call; sherpa-onnx copies them into its own config before
        // returning. It returns null on an invalid config.
        let raw = unsafe { ffi::SherpaOnnxCreateSpeakerEmbeddingExtractor(&raw_config) };
        let raw =
            NonNull::new(raw.cast_mut()).ok_or_else(|| Error::LoadFailed(config.model.clone()))?;
        // Owned from here on, so every early return below frees it.
        let mut extractor = Self { raw, dim: 0 };
        // SAFETY: `raw` is a live extractor from the call above.
        let dim = unsafe { ffi::SherpaOnnxSpeakerEmbeddingExtractorDim(extractor.raw.as_ptr()) };
        extractor.dim = usize::try_from(dim)
            .ok()
            .filter(|&dim| dim > 0)
            .ok_or(Error::InvalidDim(dim))?;
        Ok(extractor)
    }

    /// Length of every embedding this model returns.
    pub fn dim(&self) -> usize {
        self.dim
    }

    /// The raw (not normalized) embedding of `samples`: mono audio in
    /// [-1, 1] at `sample_rate`, resampled inside sherpa-onnx when it is not
    /// the model's rate.
    pub fn embed(&mut self, samples: &[f32], sample_rate: u32) -> Result<Vec<f32>, Error> {
        let n = i32::try_from(samples.len()).map_err(|_| Error::TooManySamples(samples.len()))?;
        let rate = i32::try_from(sample_rate)
            .ok()
            .filter(|&rate| rate > 0)
            .ok_or(Error::InvalidSampleRate(sample_rate))?;

        let stream = Stream::new(self)?;
        // SAFETY: `stream` is live; `samples` is valid for `n` reads and only
        // read during the call (features are computed and copied inside).
        unsafe {
            ffi::SherpaOnnxOnlineStreamAcceptWaveform(stream.raw(), rate, samples.as_ptr(), n);
            ffi::SherpaOnnxOnlineStreamInputFinished(stream.raw());
        }
        // SAFETY: both handles are live.
        let ready = unsafe {
            ffi::SherpaOnnxSpeakerEmbeddingExtractorIsReady(self.raw.as_ptr(), stream.raw())
        };
        if ready == 0 {
            // Without enough frames ComputeEmbedding returns an empty array
            // that must not be read as `dim` floats.
            return Err(Error::TooLittleAudio {
                samples: samples.len(),
                sample_rate,
            });
        }
        // SAFETY: both handles are live and the stream is ready.
        let embedding = unsafe {
            ffi::SherpaOnnxSpeakerEmbeddingExtractorComputeEmbedding(
                self.raw.as_ptr(),
                stream.raw(),
            )
        };
        let embedding = Embedding(NonNull::new(embedding.cast_mut()).ok_or(Error::ComputeFailed)?);
        // SAFETY: c-api.h documents the result as `Dim()` floats, owned by
        // `embedding` until it drops after this copy. sherpa-onnx sizes the
        // buffer from the model's output tensor, so this holds for a model
        // whose `output_dim` metadata matches its output; the C API exposes
        // no other length. bruhs-capture only loads the SHA-256-pinned model.
        let values = unsafe { std::slice::from_raw_parts(embedding.0.as_ptr(), self.dim) };
        Ok(values.to_vec())
    }
}

impl Drop for EmbeddingExtractor {
    fn drop(&mut self) {
        // SAFETY: `raw` came from SherpaOnnxCreateSpeakerEmbeddingExtractor
        // and is freed once, here; no stream or embedding outlives `self`.
        unsafe { ffi::SherpaOnnxDestroySpeakerEmbeddingExtractor(self.raw.as_ptr()) }
    }
}

/// One embedding stream, destroyed on drop. Borrows its extractor so it
/// cannot outlive it.
struct Stream<'a> {
    raw: NonNull<ffi::OnlineStream>,
    _extractor: PhantomData<&'a EmbeddingExtractor>,
}

impl<'a> Stream<'a> {
    fn new(extractor: &'a EmbeddingExtractor) -> Result<Self, Error> {
        // SAFETY: the extractor is live for `'a`.
        let raw =
            unsafe { ffi::SherpaOnnxSpeakerEmbeddingExtractorCreateStream(extractor.raw.as_ptr()) };
        let raw = NonNull::new(raw.cast_mut()).ok_or(Error::StreamFailed)?;
        Ok(Self {
            raw,
            _extractor: PhantomData,
        })
    }

    fn raw(&self) -> *const ffi::OnlineStream {
        self.raw.as_ptr()
    }
}

impl Drop for Stream<'_> {
    fn drop(&mut self) {
        // SAFETY: created by SherpaOnnxSpeakerEmbeddingExtractorCreateStream
        // and freed once, here.
        unsafe { ffi::SherpaOnnxDestroyOnlineStream(self.raw.as_ptr()) }
    }
}

/// An embedding array owned by sherpa-onnx, freed on drop.
struct Embedding(NonNull<f32>);

impl Drop for Embedding {
    fn drop(&mut self) {
        // SAFETY: returned by SherpaOnnxSpeakerEmbeddingExtractorComputeEmbedding
        // and freed once, here.
        unsafe { ffi::SherpaOnnxSpeakerEmbeddingExtractorDestroyEmbedding(self.0.as_ptr()) }
    }
}

/// The version string of the sherpa-onnx library loaded at run time, such
/// as `"1.12.9"`.
pub fn linked_version() -> Option<&'static str> {
    // SAFETY: returns a pointer to a static NUL-terminated string (c-api.h:
    // "statically allocated", never freed).
    let version = unsafe { ffi::SherpaOnnxGetVersionStr() };
    if version.is_null() {
        return None;
    }
    // SAFETY: non-null, NUL-terminated and static, per above.
    unsafe { CStr::from_ptr(version) }.to_str().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_linked_library_is_the_pinned_release() {
        assert_eq!(linked_version(), Some(crate::SHERPA_ONNX_VERSION));
    }

    #[test]
    fn config_defaults_match_what_sherpa_rs_passed() {
        let config = ExtractorConfig::new("/m.onnx");
        assert_eq!(config.model, Path::new("/m.onnx"));
        assert_eq!(config.num_threads.get(), 1);
        assert!(!config.debug);
        assert_eq!(PROVIDER, c"cpu");
    }

    #[test]
    fn a_missing_model_fails_before_reaching_sherpa() {
        let missing = Path::new("/nonexistent/bruhs-sherpa/model.onnx");
        let error = EmbeddingExtractor::new(&ExtractorConfig::new(missing)).unwrap_err();
        assert!(matches!(&error, Error::ModelNotFound(path) if path == missing));
        assert!(error.to_string().contains("model.onnx"), "{error}");
    }

    #[test]
    fn a_directory_is_not_a_model() {
        // A directory must never reach ONNX Runtime, which aborts the
        // process on a model it cannot parse.
        let dir = std::env::temp_dir();
        let error = EmbeddingExtractor::new(&ExtractorConfig::new(&dir)).unwrap_err();
        assert!(matches!(error, Error::ModelNotFound(_)));
    }

    #[test]
    fn errors_read_as_sentences() {
        let error = Error::TooLittleAudio {
            samples: 0,
            sample_rate: 16_000,
        };
        assert_eq!(
            error.to_string(),
            "too little audio for an embedding (0 samples at 16000 Hz)"
        );
        assert_eq!(
            Error::InvalidSampleRate(0).to_string(),
            "0 Hz is not a usable sample rate"
        );
    }

    /// The model bruhs-capture downloads, when a test run points at it:
    /// `BRUHS_SHERPA_TEST_MODEL=/path/to/3dspeaker_….onnx cargo test -p
    /// bruhs-sherpa -- --ignored`.
    fn test_model() -> Option<PathBuf> {
        std::env::var_os("BRUHS_SHERPA_TEST_MODEL").map(PathBuf::from)
    }

    #[test]
    #[ignore = "needs BRUHS_SHERPA_TEST_MODEL (a speaker-embedding .onnx)"]
    fn embeds_with_the_real_model() {
        let Some(model) = test_model() else {
            panic!("set BRUHS_SHERPA_TEST_MODEL");
        };
        let mut extractor = EmbeddingExtractor::new(&ExtractorConfig::new(model)).unwrap();
        assert_eq!(extractor.dim(), 512, "3D-Speaker CAM++ embeds to 512");

        // Two seconds of a 440 Hz tone, as the old sherpa_spike example used.
        let tone: Vec<f32> = (0..32_000_u16)
            .map(|i| (f32::from(i) / 16_000.0 * 440.0 * std::f32::consts::TAU).sin() * 0.3)
            .collect();
        let first = extractor.embed(&tone, 16_000).unwrap();
        assert_eq!(first.len(), extractor.dim());
        assert!(first.iter().all(|v| v.is_finite()));
        assert!(first.iter().map(|v| v * v).sum::<f32>() > 0.0);
        // Deterministic, and each call starts from a fresh stream.
        assert_eq!(extractor.embed(&tone, 16_000).unwrap(), first);

        assert!(matches!(
            extractor.embed(&[], 16_000),
            Err(Error::TooLittleAudio { samples: 0, .. })
        ));
        assert!(matches!(
            extractor.embed(&tone, 0),
            Err(Error::InvalidSampleRate(0))
        ));
        // Resampled inside sherpa-onnx rather than rejected.
        let at_8k: Vec<f32> = tone.iter().step_by(2).copied().collect();
        assert_eq!(extractor.embed(&at_8k, 8_000).unwrap().len(), 512);
    }
}
