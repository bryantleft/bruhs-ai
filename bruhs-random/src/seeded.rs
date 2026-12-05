//! A deterministic generator for reproducible choices.
//!
//! [`StdRng`] is ChaCha with 12 rounds, a 256-bit key, a 64-bit block counter
//! and a zero 64-bit stream, buffered four blocks (64 words) at a time. Its
//! seeding ([`StdRng::seed_from_u64`] expands the seed with PCG32), word and
//! double-word reads (including a `u64` that straddles a buffer refill), and
//! [`StdRng::random_range`] reproduce rand 0.9's `StdRng` and `Rng` exactly,
//! so results recorded with that crate (speaker re-clustering) do not change.
//! `bench/native-parity` compares the two over many seeds.
//!
//! This is not a source of secrets: anyone who knows the seed knows every
//! output. Use the crate's free functions for keys and tokens.

use std::ops::Range;

/// "expand 32-byte k", the ChaCha constants.
const CONSTANTS: [u32; 4] = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574];
const BLOCK_WORDS: usize = 16;
const BUFFER_BLOCKS: usize = 4;
const BUFFER_WORDS: usize = BLOCK_WORDS * BUFFER_BLOCKS;
/// ChaCha12: six double rounds.
const DOUBLE_ROUNDS: usize = 6;

/// ChaCha12, seeded and read as rand 0.9's `StdRng` is.
#[derive(Clone)]
pub struct StdRng {
    key: [u32; 8],
    /// The block counter of the next refill.
    counter: u64,
    buffer: [u32; BUFFER_WORDS],
    /// The next unread word of `buffer`; `BUFFER_WORDS` means empty.
    index: usize,
}

impl std::fmt::Debug for StdRng {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The key and buffer predict every future output; keep them out of logs.
        f.write_str("StdRng { .. }")
    }
}

impl StdRng {
    /// A generator keyed by the 32-byte `seed` (read as eight little-endian
    /// words), with the block counter and stream at zero.
    #[must_use]
    pub fn from_seed(seed: [u8; 32]) -> Self {
        let mut key = [0_u32; 8];
        for (word, bytes) in key.iter_mut().zip(seed.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        Self {
            key,
            counter: 0,
            buffer: [0; BUFFER_WORDS],
            index: BUFFER_WORDS,
        }
    }

    /// A generator whose 32-byte key is eight PCG32 outputs from `state`, as
    /// rand_core 0.9's default `SeedableRng::seed_from_u64` derives it.
    #[must_use]
    pub fn seed_from_u64(mut state: u64) -> Self {
        const MULTIPLIER: u64 = 6_364_136_223_846_793_005;
        const INCREMENT: u64 = 11_634_580_027_462_260_723;
        let mut seed = [0_u8; 32];
        for chunk in seed.as_chunks_mut::<4>().0 {
            // Advance first, so a low-weight input does not show through.
            state = state.wrapping_mul(MULTIPLIER).wrapping_add(INCREMENT);
            let (_, xorshifted) = split_u64(((state >> 18) ^ state) >> 27);
            let rotation = u32::try_from(state >> 59).expect("5 bits fit in u32");
            *chunk = xorshifted.rotate_right(rotation).to_le_bytes();
        }
        Self::from_seed(seed)
    }

    /// The next 32-bit word.
    pub fn next_u32(&mut self) -> u32 {
        if self.index >= BUFFER_WORDS {
            self.refill(0);
        }
        let value = self.buffer[self.index];
        self.index += 1;
        value
    }

    /// The next two words as a little-endian `u64`. When only one word is
    /// left, it becomes the low half and the first word of the next buffer
    /// the high half.
    pub fn next_u64(&mut self) -> u64 {
        let index = self.index;
        if index < BUFFER_WORDS - 1 {
            self.index += 2;
            join_u32(self.buffer[index + 1], self.buffer[index])
        } else if index >= BUFFER_WORDS {
            self.refill(2);
            join_u32(self.buffer[1], self.buffer[0])
        } else {
            let low = self.buffer[BUFFER_WORDS - 1];
            self.refill(1);
            join_u32(self.buffer[0], low)
        }
    }

    /// A uniformly distributed value in `range`, drawn as rand 0.9's
    /// `Rng::random_range` draws a `usize`: from one 32-bit word when the
    /// range's end fits in 32 bits (on every platform), otherwise from 64-bit
    /// words, by widening multiplication with at most one extra draw to
    /// reduce bias (rand's default, non-`unbiased` sampler).
    ///
    /// # Panics
    ///
    /// When `range` is empty, as rand does.
    pub fn random_range(&mut self, range: Range<usize>) -> usize {
        let Range { start, end } = range;
        assert!(start < end, "cannot sample empty range");
        if let (Ok(start32), Ok(end32)) = (u32::try_from(start), u32::try_from(end)) {
            let value = self.sample_u32(start32, end32 - 1);
            return usize::try_from(value).expect("u32 fits in usize on supported targets");
        }
        let start64 = u64::try_from(start).expect("usize fits in u64");
        let end64 = u64::try_from(end).expect("usize fits in u64");
        let value = self.sample_u64(start64, end64 - 1);
        usize::try_from(value).expect("value lies within a usize range")
    }

    /// `low..=high` from 32-bit words (rand 0.9 `UniformInt<u32>`
    /// `sample_single_inclusive`).
    fn sample_u32(&mut self, low: u32, high: u32) -> u32 {
        let range = high.wrapping_sub(low).wrapping_add(1);
        if range == 0 {
            return self.next_u32();
        }
        let (mut result, low_order) = split_u64(u64::from(self.next_u32()) * u64::from(range));
        if low_order > range.wrapping_neg() {
            let (new_high, _) = split_u64(u64::from(self.next_u32()) * u64::from(range));
            if low_order.checked_add(new_high).is_none() {
                result += 1;
            }
        }
        low.wrapping_add(result)
    }

    /// `low..=high` from 64-bit draws (rand 0.9 `UniformInt<u64>`
    /// `sample_single_inclusive`).
    fn sample_u64(&mut self, low: u64, high: u64) -> u64 {
        let range = high.wrapping_sub(low).wrapping_add(1);
        if range == 0 {
            return self.next_u64();
        }
        let (mut result, low_order) = split_u128(u128::from(self.next_u64()) * u128::from(range));
        if low_order > range.wrapping_neg() {
            let (new_high, _) = split_u128(u128::from(self.next_u64()) * u128::from(range));
            if low_order.checked_add(new_high).is_none() {
                result += 1;
            }
        }
        low.wrapping_add(result)
    }

    /// Generates the next four blocks and positions the read index.
    fn refill(&mut self, index: usize) {
        for block in 0..BUFFER_BLOCKS {
            let counter = self.counter.wrapping_add(u64::try_from(block).unwrap_or(0));
            let words = &mut self.buffer[block * BLOCK_WORDS..(block + 1) * BLOCK_WORDS];
            chacha_block(&self.key, counter, words);
        }
        self.counter = self.counter.wrapping_add(4);
        self.index = index;
    }
}

/// One ChaCha12 block for `counter` (stream zero) into `out`.
fn chacha_block(key: &[u32; 8], counter: u64, out: &mut [u32]) {
    let (counter_high, counter_low) = split_u64(counter);
    let mut input = [0_u32; BLOCK_WORDS];
    input[..4].copy_from_slice(&CONSTANTS);
    input[4..12].copy_from_slice(key);
    input[12] = counter_low;
    input[13] = counter_high;
    // Words 14 and 15 are the stream (nonce), zero for StdRng.
    let mut x = input;
    for _ in 0..DOUBLE_ROUNDS {
        quarter_round(&mut x, 0, 4, 8, 12);
        quarter_round(&mut x, 1, 5, 9, 13);
        quarter_round(&mut x, 2, 6, 10, 14);
        quarter_round(&mut x, 3, 7, 11, 15);
        quarter_round(&mut x, 0, 5, 10, 15);
        quarter_round(&mut x, 1, 6, 11, 12);
        quarter_round(&mut x, 2, 7, 8, 13);
        quarter_round(&mut x, 3, 4, 9, 14);
    }
    for ((out, mixed), original) in out.iter_mut().zip(x).zip(input) {
        *out = mixed.wrapping_add(original);
    }
}

fn quarter_round(x: &mut [u32; BLOCK_WORDS], a: usize, b: usize, c: usize, d: usize) {
    x[a] = x[a].wrapping_add(x[b]);
    x[d] = (x[d] ^ x[a]).rotate_left(16);
    x[c] = x[c].wrapping_add(x[d]);
    x[b] = (x[b] ^ x[c]).rotate_left(12);
    x[a] = x[a].wrapping_add(x[b]);
    x[d] = (x[d] ^ x[a]).rotate_left(8);
    x[c] = x[c].wrapping_add(x[d]);
    x[b] = (x[b] ^ x[c]).rotate_left(7);
}

fn join_u32(high: u32, low: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

/// `(high, low)` halves of `value`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "keeping the low 32 bits is the point"
)]
pub(crate) fn split_u64(value: u64) -> (u32, u32) {
    ((value >> 32) as u32, value as u32)
}

/// `(high, low)` halves of `value`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "keeping the low 64 bits is the point"
)]
pub(crate) fn split_u128(value: u128) -> (u64, u64) {
    ((value >> 64) as u64, value as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pinned by rand 0.9's output (bench/native-parity checks millions more
    /// words and samples).
    #[test]
    fn matches_rand_0_9_std_rng_for_known_seeds() {
        let mut rng = StdRng::seed_from_u64(0);
        let words: Vec<u32> = (0..4).map(|_| rng.next_u32()).collect();
        assert_eq!(words, RAND_SEED0_FIRST_WORDS);
        let mut rng = StdRng::seed_from_u64(42);
        let picks: Vec<usize> = (0..8).map(|_| rng.random_range(0..10)).collect();
        assert_eq!(picks, RAND_SEED42_RANGE10);
    }

    #[test]
    fn u64_reads_straddle_a_refill_like_block_rng() {
        let mut a = StdRng::seed_from_u64(7);
        let mut b = StdRng::seed_from_u64(7);
        let words: Vec<u32> = (0..130).map(|_| a.next_u32()).collect();
        // 63 words, then a u64 from the last word plus the next buffer's first.
        for word in &words[..63] {
            assert_eq!(b.next_u32(), *word);
        }
        assert_eq!(b.next_u64(), join_u32(words[64], words[63]));
        assert_eq!(b.next_u32(), words[65]);
    }

    #[test]
    #[should_panic(expected = "cannot sample empty range")]
    fn empty_range_panics() {
        let _ = StdRng::seed_from_u64(1).random_range(3..3);
    }

    #[test]
    fn debug_hides_the_key() {
        assert_eq!(format!("{:?}", StdRng::seed_from_u64(1)), "StdRng { .. }");
    }

    // Recorded from rand 0.9.4 (`StdRng::seed_from_u64`, `next_u32`,
    // `random_range(0..10)`) before the crate was removed.
    const RAND_SEED0_FIRST_WORDS: [u32; 4] =
        [3_442_241_407, 3_140_108_210, 2_384_947_579, 3_321_986_196];
    const RAND_SEED42_RANGE10: [usize; 8] = [1, 5, 2, 5, 8, 6, 9, 4];
}
