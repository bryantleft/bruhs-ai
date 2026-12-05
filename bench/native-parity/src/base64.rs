//! base64 0.22.1's four general-purpose engines against `bruhs_models::base64`:
//! encode, decode (value or exact error), decode_slice, decode_vec and
//! decoded_len_estimate, plus throughput.

use crate::common::{Rng, Tally};
use base64::Engine as _;
use bruhs_models::base64 as ours;
use std::time::Instant;

type Pair = (&'static str, base64::engine::GeneralPurpose, ours::Engine);

fn engines() -> [Pair; 4] {
    use base64::engine::general_purpose as gp;
    [
        ("STANDARD", gp::STANDARD, ours::STANDARD),
        (
            "STANDARD_NO_PAD",
            gp::STANDARD_NO_PAD,
            ours::STANDARD_NO_PAD,
        ),
        ("URL_SAFE", gp::URL_SAFE, ours::URL_SAFE),
        (
            "URL_SAFE_NO_PAD",
            gp::URL_SAFE_NO_PAD,
            ours::URL_SAFE_NO_PAD,
        ),
    ]
}

const NOISE: &[u8] = b"=+/-_ \n\r\tAz09!.\xc3\xa9\x00\xff";
const SYMBOLS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/-_=";

fn their_error(e: base64::DecodeError) -> String {
    format!("{e:?} / {e}")
}

fn our_error(e: ours::DecodeError) -> String {
    format!("{e:?} / {e}")
}

/// Inputs: an encoding (any engine's) of random bytes, mutated or not; a
/// random string over every engine's symbols and `=`; or random bytes.
fn input(gen: &mut Rng) -> Vec<u8> {
    match gen.below(4) {
        0 | 1 => {
            let len = gen.below(80);
            let bytes = gen.bytes(len);
            let (_, theirs, _) = &engines()[gen.below(4)];
            let mut text = theirs.encode(&bytes).into_bytes();
            if gen.below(4) != 0 {
                for _ in 0..1 + gen.below(3) {
                    let at = gen.below(text.len() + 1);
                    let noise = *gen.pick(NOISE);
                    match gen.below(4) {
                        0 if at < text.len() => text[at] = noise,
                        1 => text.insert(at, noise),
                        2 if at < text.len() => {
                            text.remove(at);
                        }
                        _ => text.push(b'='),
                    }
                }
            }
            text
        }
        2 => {
            let len = gen.below(24);
            (0..len).map(|_| *gen.pick(SYMBOLS)).collect()
        }
        _ => {
            let len = gen.below(16);
            gen.bytes(len)
        }
    }
}

pub fn run() -> Vec<Tally> {
    let mut encode = Tally::new("encode random bytes (0..400 B) x 4 engines");
    let mut decode = Tally::new("decode: value or exact error (variant, offset, text)");
    let mut slice = Tally::new("decode_slice into random-size outputs");
    let mut vec = Tally::new("decode_vec appending to a prefix");
    let mut estimate = Tally::new("decoded_len_estimate 0..100000");
    let mut gen = Rng(0xba5e_0064);
    let mut kinds = std::collections::BTreeSet::new();

    for _ in 0..200_000 {
        let len = gen.below(400);
        let bytes = gen.bytes(len);
        for (name, theirs, ours) in engines() {
            encode.eq(
                (name, bytes.len()),
                theirs.encode(&bytes),
                ours.encode(&bytes),
            );
        }
    }

    for _ in 0..1_000_000 {
        let text = input(&mut gen);
        for (name, theirs, ours) in engines() {
            let a = theirs.decode(&text).map_err(their_error);
            let b = ours.decode(&text).map_err(our_error);
            if let Err(e) = &a {
                kinds.insert(
                    e.split('(')
                        .next()
                        .unwrap_or("")
                        .split(' ')
                        .next()
                        .unwrap_or("")
                        .to_string(),
                );
            }
            decode.eq((name, String::from_utf8_lossy(&text)), a, b);

            let room = gen.below(text.len() + 4);
            let mut out_a = vec![0xaa; room];
            let mut out_b = vec![0xaa; room];
            let a = theirs
                .decode_slice(&text, &mut out_a)
                .map(|n| out_a[..n].to_vec())
                .map_err(|e| format!("{e:?} / {e}"));
            let b = ours
                .decode_slice(&text, &mut out_b)
                .map(|n| out_b[..n].to_vec())
                .map_err(|e| format!("{e:?} / {e}"));
            slice.eq((name, String::from_utf8_lossy(&text), room), a, b);

            let prefix_len = gen.below(4) * 3;
            let prefix = gen.bytes(prefix_len);
            let (mut vec_a, mut vec_b) = (prefix.clone(), prefix);
            let a = theirs
                .decode_vec(&text, &mut vec_a)
                .map(|()| vec_a)
                .map_err(their_error);
            let b = ours
                .decode_vec(&text, &mut vec_b)
                .map(|()| vec_b)
                .map_err(our_error);
            vec.eq((name, String::from_utf8_lossy(&text)), a, b);
        }
    }
    decode
        .notes
        .push(format!("error variants exercised: {kinds:?}"));

    for len in 0..100_000 {
        estimate.eq(
            len,
            base64::decoded_len_estimate(len),
            ours::decoded_len_estimate(len),
        );
    }
    vec![encode, decode, slice, vec, estimate]
}

/// Throughput on 1 MiB (an image or a short WAV) and 1 KiB (tokens).
pub fn bench() {
    let mut gen = Rng(7);
    println!("\n| base64 STANDARD | size | base64 0.22.1 | ours | ours/original |");
    println!("|---|---:|---:|---:|---:|");
    for (size, rounds) in [(1 << 20, 200), (1 << 10, 200_000)] {
        let bytes = gen.bytes(size);
        let text = base64::engine::general_purpose::STANDARD.encode(&bytes);
        let time = |f: &dyn Fn() -> usize| {
            let mut best = f64::MAX;
            for _ in 0..5 {
                let start = Instant::now();
                let mut sink = 0;
                for _ in 0..rounds {
                    sink += std::hint::black_box(f());
                }
                std::hint::black_box(sink);
                best = best.min(start.elapsed().as_secs_f64());
            }
            (size * rounds) as f64 / best / 1e6
        };
        let te = time(&|| {
            base64::engine::general_purpose::STANDARD
                .encode(std::hint::black_box(&bytes))
                .len()
        });
        let oe = time(&|| ours::STANDARD.encode(std::hint::black_box(&bytes)).len());
        println!(
            "| encode | {size} B | {te:.0} MB/s | {oe:.0} MB/s | {:.2} |",
            oe / te
        );
        let td = time(&|| {
            base64::engine::general_purpose::STANDARD
                .decode(std::hint::black_box(&text))
                .unwrap()
                .len()
        });
        let od = time(&|| {
            ours::STANDARD
                .decode(std::hint::black_box(&text))
                .unwrap()
                .len()
        });
        println!(
            "| decode | {size} B | {td:.0} MB/s | {od:.0} MB/s | {:.2} |",
            od / td
        );
    }
}
