//! Speaker-embedding parity dump, run by `scripts/speaker-embedding-parity.sh`.
//!
//! Records, bit for bit, what the daemon computes from a set of WAV clips
//! through its own code paths: `/enroll`'s decode, model load and
//! L2-normalized embedding for each clip, and sub-speaker diarization of a
//! `sys.wav` made by joining the clips with silence between them. The
//! script runs this same file in two trees (say, before and after a
//! sherpa-onnx bump) and compares the dumps.
//!
//! The file only uses items that predate `bruhs-sherpa`, so it also compiles
//! in a tree that still used sherpa-rs.

use super::{compute_embedding, decode_wav_bytes_to_f32_mono_16k, load_extractor};
use bruhs_models::TranscriptSegment;
use serde_json::{json, Value};
use std::path::PathBuf;

const RATE: usize = 16_000;
/// Silence between clips in the joined `sys.wav`.
const GAP_SAMPLES: usize = RATE / 5;

fn var(name: &str) -> PathBuf {
    std::env::var_os(name).map_or_else(|| panic!("set {name}"), PathBuf::from)
}

/// f32s as their IEEE-754 bit patterns, so the comparison is exact.
fn bits(values: &[f32]) -> Vec<String> {
    values
        .iter()
        .map(|v| format!("{:08x}", v.to_bits()))
        .collect()
}

fn ms(samples: usize) -> u32 {
    u32::try_from(samples * 1000 / RATE).expect("clip under 49 days")
}

#[test]
#[ignore = "run by scripts/speaker-embedding-parity.sh"]
fn speaker_embedding_parity_dump() {
    let model = var("BRUHS_SPEAKER_PARITY_MODEL");
    let clips_dir = var("BRUHS_SPEAKER_PARITY_CLIPS");
    let out = var("BRUHS_SPEAKER_PARITY_OUT");

    let mut clips: Vec<PathBuf> = std::fs::read_dir(&clips_dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "wav"))
        .collect();
    clips.sort();
    assert!(
        !clips.is_empty(),
        "no .wav clips in {}",
        clips_dir.display()
    );

    let mut extractor = load_extractor(&model).unwrap();
    let mut enroll = Vec::new();
    let mut sys = Vec::new();
    let mut segments = Vec::new();
    for clip in &clips {
        let name = clip.file_name().unwrap().to_string_lossy().into_owned();
        let samples = decode_wav_bytes_to_f32_mono_16k(&std::fs::read(clip).unwrap()).unwrap();
        let embedding = compute_embedding(&mut extractor, samples.clone()).unwrap();
        enroll.push(json!({
            "clip": name,
            "samples": samples.len(),
            "dim": embedding.len(),
            "embedding": bits(&embedding),
        }));

        let start = sys.len();
        sys.extend_from_slice(&samples);
        segments.push(TranscriptSegment {
            id: name,
            meeting_id: "parity".into(),
            speaker_id: Some("them".into()),
            start_ms: ms(start),
            end_ms: ms(sys.len()),
            text: String::new(),
            confidence: 1.0,
            partial: false,
            speaker_confidence: None,
        });
        sys.resize(sys.len() + GAP_SAMPLES, 0.0);
    }
    drop(extractor);

    let sys_wav = out.with_extension("sys.wav");
    let rate = u32::try_from(RATE).unwrap();
    std::fs::write(
        &sys_wav,
        bruhs_models::logic::wav::encode_wav_16bit_mono(&sys, rate).unwrap(),
    )
    .unwrap();
    let (k, centroids) =
        crate::subdiarize::assign_subspeakers(&mut segments, &sys_wav, &model, 4).unwrap();

    let dump = json!({
        "enroll": enroll,
        "subdiarize": {
            "k": k,
            "segments": segments.iter().map(|s| json!({
                "id": s.id,
                "speaker_id": s.speaker_id,
                "speaker_confidence": s.speaker_confidence.map(f32::to_bits).map(|b| format!("{b:08x}")),
            })).collect::<Vec<Value>>(),
            "centroids": centroids.iter().map(|c| json!({
                "label": c.cluster_label,
                "first_seen_ms": c.first_seen_ms,
                "embedding": bits(&c.embedding),
            })).collect::<Vec<Value>>(),
        },
    });
    std::fs::write(&out, serde_json::to_string_pretty(&dump).unwrap()).unwrap();
    println!("wrote {} ({} clips, k = {k})", out.display(), clips.len());
}
