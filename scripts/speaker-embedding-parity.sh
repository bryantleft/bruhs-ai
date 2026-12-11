#!/usr/bin/env bash
# Speaker-embedding parity (macOS). Runs the capture daemon's embedding code
# paths (/enroll and sub-speaker diarization) over the same speech clips in
# this tree and in BASE, then requires bit-identical results. Rerun it when
# the sherpa-onnx pin in crates/bruhs-sherpa/build.rs moves.
#
#   scripts/speaker-embedding-parity.sh [BASE_REV]   # default: main
#
# Clips: synthesized with `say` (several voices, two lines each, one clip at
# 48 kHz stereo so the daemon's resampler runs too), unless
# BRUHS_SPEAKER_PARITY_CLIPS names a directory of .wav files.
# Model: the one the daemon pins (crates/bruhs-capture/src/models_dir.rs), checked
# against its SHA-256, unless BRUHS_SPEAKER_PARITY_MODEL names a file.
# Everything lands in target/speaker-parity; BASE builds in its own target
# directory there (a cold debug build of bruhs-capture the first time).
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
base=${1:-main}
work=$root/target/speaker-parity
mkdir -p "$work"
step() { printf '\n== %s\n' "$*"; }

# ---- model ------------------------------------------------------------------
models_rs=crates/bruhs-capture/src/models_dir.rs
file=$(sed -n 's/^pub const SHERPA_SPEAKER_MODEL_FILENAME: &str = "\(.*\)";/\1/p' "$models_rs")
sha=$(grep -A1 'const SHERPA_SPEAKER_MODEL_SHA256' "$models_rs" | sed -n 's/.*"\([0-9a-f]\{64\}\)".*/\1/p')
[[ -n $file && -n $sha ]] || { echo "could not read the model pin from $models_rs" >&2; exit 1; }
model=${BRUHS_SPEAKER_PARITY_MODEL:-$work/model/$sha/$file}
if [[ ! -f $model ]]; then
  step "fetch $file"
  # The GitHub release asset was replaced upstream on 2026-11-19; this
  # Hugging Face revision still serves the file the daemon pins.
  url="https://huggingface.co/csukuangfj/speaker-embedding-models/resolve/0743f301363dec56491a490f6d6cbc9d67f9a3bf/$file"
  mkdir -p "$(dirname "$model")"
  curl --fail --location --silent --show-error --output "$model.part" "$url"
  mv "$model.part" "$model"
fi
actual=$(shasum -a 256 "$model" | cut -d' ' -f1)
if [[ -z ${BRUHS_SPEAKER_PARITY_MODEL:-} && $actual != "$sha" ]]; then
  echo "$model has SHA-256 $actual, expected $sha" >&2
  exit 1
fi

# ---- clips ------------------------------------------------------------------
clips=${BRUHS_SPEAKER_PARITY_CLIPS:-$work/clips}
if [[ -z ${BRUHS_SPEAKER_PARITY_CLIPS:-} ]]; then
  step "synthesize clips"
  rm -rf "$clips" && mkdir -p "$clips"
  lines=("Let's move the launch review to Thursday so design can join us."
         "I checked the numbers again and the second quarter looks much better.")
  n=0
  for voice in Samantha Daniel Karen Moira; do
    for line in "${lines[@]}"; do
      n=$((n + 1))
      name=$(printf '%02d-%s' "$n" "$voice")
      say -v "$voice" -o "$work/$name.aiff" "$line"
      format=LEI16@16000 channels=1
      if (( n == 3 )); then format=LEI16@48000 channels=2; fi
      afconvert -f WAVE -d "$format" -c "$channels" "$work/$name.aiff" "$clips/$name.wav"
      rm "$work/$name.aiff"
    done
  done
fi

# ---- dumps ------------------------------------------------------------------
run_dump() { # <tree> <target dir> <out>
  (cd "$1" && CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=$2 \
    BRUHS_SPEAKER_PARITY_MODEL=$model BRUHS_SPEAKER_PARITY_CLIPS=$clips BRUHS_SPEAKER_PARITY_OUT=$3 \
    cargo test -p bruhs-capture --bin bruhs-capture --locked -- --ignored --exact \
      routes::enroll::speaker_parity::speaker_embedding_parity_dump --nocapture)
}

rev=$(git rev-parse --verify "$base^{commit}")
base_tree=$work/base-${rev:0:12}
step "BASE $base ($rev)"
if [[ ! -d $base_tree ]]; then
  mkdir -p "$base_tree.tmp"
  git archive "$rev" | tar -x -C "$base_tree.tmp"
  mv "$base_tree.tmp" "$base_tree"
fi
# Revisions before the crates/ move keep the capture crate at the top level.
base_capture=$base_tree/crates/bruhs-capture
[[ -d $base_capture ]] || base_capture=$base_tree/bruhs-capture
mkdir -p "$base_capture/src/routes/enroll"
cp crates/bruhs-capture/src/routes/enroll/speaker_parity.rs "$base_capture/src/routes/enroll/"
enroll_rs=$base_capture/src/routes/enroll.rs
grep -q '^mod speaker_parity;' "$enroll_rs" ||
  printf '\n#[cfg(all(test, target_os = "macos"))]\nmod speaker_parity;\n' >>"$enroll_rs"
run_dump "$base_tree" "$work/base-target" "$work/base.json"

step "HEAD (this tree)"
run_dump "$root" "${CARGO_TARGET_DIR:-$root/target}" "$work/head.json"

# ---- compare ----------------------------------------------------------------
step "compare"
python3 -I - "$work/base.json" "$work/head.json" <<'PY'
import json, struct, sys
base, head = (json.load(open(path)) for path in sys.argv[1:3])
f = lambda h: struct.unpack('>f', bytes.fromhex(h))[0]
def vectors(dump):
    for clip in dump['enroll']:
        yield 'enroll ' + clip['clip'], clip['embedding']
    for c in dump['subdiarize']['centroids']:
        yield 'centroid ' + c['label'], c['embedding']
    yield 'confidences', [s['speaker_confidence'] for s in dump['subdiarize']['segments']]
worst = 0.0
for (name, a), (_, b) in zip(vectors(base), vectors(head)):
    assert len(a) == len(b), name
    worst = max([worst] + [abs(f(x) - f(y)) for x, y in zip(a, b)])
clips = base['enroll']
print(f"clips: {len(clips)}, embedding dim: {clips[0]['dim']}, k: {base['subdiarize']['k']} -> {head['subdiarize']['k']}")
print('speaker ids:', [s['speaker_id'] for s in head['subdiarize']['segments']])
print(f'max abs difference: {worst}')
same = base == head
print('bit-identical:', 'yes' if same else 'NO')
sys.exit(0 if same else 1)
PY
cmp "$work/base.json" "$work/head.json" && echo "dumps are byte-identical"
