//! Shared pieces of the parity harness: a seeded PRNG and a per-category tally.

/// Deterministic splitmix64, so every run checks the same inputs.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `lo..=hi`.
    pub fn range(&mut self, lo: i64, hi: i64) -> i64 {
        let span = (hi as i128 - lo as i128 + 1) as u128;
        (lo as i128 + (self.next() as u128 % span) as i128) as i64
    }

    /// Uniform in `0..n`; `n` must be nonzero.
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// True `percent` times in a hundred.
    pub fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }

    /// Uniform `f64` in `[0, 1)`.
    pub fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }
}

/// Cases and mismatches for one category, with the first few examples.
pub struct Tally {
    pub name: &'static str,
    pub cases: u64,
    pub mismatches: u64,
    pub examples: Vec<String>,
    /// Differences that are listed and justified rather than counted.
    pub notes: Vec<String>,
}

impl Tally {
    pub fn new(name: &'static str) -> Tally {
        Tally {
            name,
            cases: 0,
            mismatches: 0,
            examples: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// Count one case; `describe` runs only for a mismatch.
    pub fn check(&mut self, same: bool, describe: impl FnOnce() -> String) {
        self.cases += 1;
        if !same {
            self.mismatches += 1;
            if self.examples.len() < 8 {
                self.examples.push(describe());
            }
        }
    }

    /// Count one case comparing two `Debug` values.
    pub fn eq<T: PartialEq + std::fmt::Debug>(
        &mut self,
        input: impl std::fmt::Debug,
        theirs: T,
        ours: T,
    ) {
        let same = theirs == ours;
        self.check(same, || {
            format!("{input:?}: original {theirs:?}, ours {ours:?}")
        });
    }
}
