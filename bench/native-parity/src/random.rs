//! rand 0.9.4 `StdRng` (ChaCha12) and `Rng::random_range` against
//! `bruhs_random::seeded::StdRng`, plus a sanity check of the OS source.

use crate::common::{Rng, Tally};
use rand::{Rng as _, RngCore, SeedableRng};

type Theirs = rand::rngs::StdRng;
type Ours = bruhs_random::seeded::StdRng;

pub fn run() -> Vec<Tally> {
    let mut words = Tally::new("seed_from_u64 + next_u32 (300 words/seed)");
    let mut mixed = Tally::new("mixed next_u32/next_u64 incl. refill straddles");
    let mut from_seed = Tally::new("from_seed(32 random bytes) + next_u64");
    let mut ranges = Tally::new("random_range usize (u32 and u64 paths)");
    let mut kmeans = Tally::new("subdiarize k-means index picks");
    let mut gen = Rng(0x5eed_0001);

    for seed in (0..20_000_u64).chain((0..5_000).map(|_| gen.next())) {
        let mut a = Theirs::seed_from_u64(seed);
        let mut b = Ours::seed_from_u64(seed);
        let theirs: Vec<u32> = (0..300).map(|_| a.next_u32()).collect();
        let ours: Vec<u32> = (0..300).map(|_| b.next_u32()).collect();
        words.eq(seed, theirs, ours);
    }

    for _ in 0..20_000 {
        let seed = gen.next();
        let mut a = Theirs::seed_from_u64(seed);
        let mut b = Ours::seed_from_u64(seed);
        let mut theirs = Vec::new();
        let mut ours = Vec::new();
        for _ in 0..200 {
            if gen.chance(50) {
                theirs.push(u64::from(a.next_u32()));
                ours.push(u64::from(b.next_u32()));
            } else {
                theirs.push(a.next_u64());
                ours.push(b.next_u64());
            }
        }
        mixed.eq(seed, theirs, ours);
    }

    for _ in 0..20_000 {
        let mut seed = [0_u8; 32];
        seed.copy_from_slice(&gen.bytes(32));
        let mut a = Theirs::from_seed(seed);
        let mut b = Ours::from_seed(seed);
        let theirs: Vec<u64> = (0..70).map(|_| a.next_u64()).collect();
        let ours: Vec<u64> = (0..70).map(|_| b.next_u64()).collect();
        from_seed.eq(seed, theirs, ours);
    }

    let edges: [usize; 10] = [
        1,
        2,
        3,
        7,
        1 << 31,
        (1 << 31) + 1,
        u32::MAX as usize,
        u32::MAX as usize + 1,
        u32::MAX as usize + 2,
        usize::MAX,
    ];
    for _ in 0..200_000 {
        let seed = gen.next();
        let mut a = Theirs::seed_from_u64(seed);
        let mut b = Ours::seed_from_u64(seed);
        // Burn a random number of words so samples start at every buffer
        // offset, including the last word before a refill.
        for _ in 0..gen.below(70) {
            a.next_u32();
            b.next_u32();
        }
        let (start, end) = match gen.below(4) {
            0 => (0, 1 + gen.below(64)),
            1 => (0, *gen.pick(&edges)),
            2 => {
                let end = (gen.next() as usize).max(1);
                (gen.below(end), end)
            }
            _ => {
                let end = (gen.next() >> 32) as usize + 1;
                (gen.below(end), end)
            }
        };
        let theirs: Vec<usize> = (0..8).map(|_| a.random_range(start..end)).collect();
        let ours: Vec<usize> = (0..8).map(|_| b.random_range(start..end)).collect();
        let after = (a.next_u32(), b.next_u32());
        ranges.check(theirs == ours && after.0 == after.1, || {
            format!("seed {seed} {start}..{end}: original {theirs:?}, ours {ours:?}")
        });
    }

    // The exact loop bruhs-capture's k-means runs: distinct starting indices
    // per restart, then occasional empty-cluster re-seeds.
    for _ in 0..50_000 {
        let seed = gen.next();
        let len = 2 + gen.below(200);
        let k = 2 + gen.below(len - 1).min(8);
        let mut a = Theirs::seed_from_u64(seed);
        let mut b = Ours::seed_from_u64(seed);
        let mut theirs = Vec::new();
        let mut ours = Vec::new();
        for _ in 0..8 {
            let mut picks_a: Vec<usize> = Vec::new();
            while picks_a.len() < k.min(len) {
                let idx = a.random_range(0..len);
                if !picks_a.contains(&idx) {
                    picks_a.push(idx);
                }
            }
            let mut picks_b: Vec<usize> = Vec::new();
            while picks_b.len() < k.min(len) {
                let idx = b.random_range(0..len);
                if !picks_b.contains(&idx) {
                    picks_b.push(idx);
                }
            }
            theirs.extend(picks_a);
            ours.extend(picks_b);
            theirs.push(a.random_range(0..len));
            ours.push(b.random_range(0..len));
        }
        kmeans.eq((seed, len, k), theirs, ours);
    }

    let mut os = Tally::new("OS source: 1 MiB byte histogram within 5 sigma");
    let mut bytes = vec![0_u8; 1 << 20];
    bruhs_random::fill(&mut bytes);
    let mut counts = [0_u32; 256];
    for byte in &bytes {
        counts[usize::from(*byte)] += 1;
    }
    for (value, count) in counts.iter().enumerate() {
        // Expected 4096 per value, sigma ~64.
        os.check((3_776..=4_416).contains(count), || {
            format!("byte {value} seen {count} times")
        });
    }

    print_goldens();
    vec![words, mixed, from_seed, ranges, kmeans, os]
}

/// The values bruhs-random's own unit tests pin.
fn print_goldens() {
    let mut a = Theirs::seed_from_u64(0);
    let first: Vec<u32> = (0..4).map(|_| a.next_u32()).collect();
    let mut a = Theirs::seed_from_u64(42);
    let picks: Vec<usize> = (0..8).map(|_| a.random_range(0..10)).collect();
    eprintln!("golden: seed 0 words {first:?}; seed 42 0..10 picks {picks:?}");
}
