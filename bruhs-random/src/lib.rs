//! Random numbers for the bruhs apps.
//!
//! - The free functions ([`fill`], [`try_fill`], [`u64()`], [`u128()`],
//!   [`array()`], [`below`]) read the operating system's cryptographically
//!   secure generator directly on every call: `getentropy` on Apple platforms
//!   and the BSDs, `getrandom(2)` on Linux and Android, `BCryptGenRandom` with
//!   the system-preferred generator on Windows, and `crypto.getRandomValues` in
//!   the browser. Nothing is buffered or reseeded in user space, so there is no
//!   generator state to fork, leak or rewind.
//! - [`seeded::StdRng`] is a deterministic ChaCha12 generator for reproducible
//!   choices (the speaker re-clustering restarts). Its output, and the range
//!   sampling it offers, match rand 0.9's `StdRng` bit for bit.
//!
//! The functions that return a value panic if the operating system cannot
//! supply randomness, as `rand::rng()` and `rand::random` did; [`try_fill`]
//! reports the failure instead.

mod os;
pub mod seeded;

use std::fmt;

/// The operating system could not supply random bytes.
#[derive(Debug)]
pub struct Error(std::io::Error);

impl Error {
    /// The underlying operating-system error.
    #[must_use]
    pub fn io(&self) -> &std::io::Error {
        &self.0
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the operating system's random source failed: {}", self.0)
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

impl From<Error> for std::io::Error {
    fn from(error: Error) -> Self {
        std::io::Error::new(error.0.kind(), error)
    }
}

/// Fills `dest` from the operating system's secure random source.
///
/// # Errors
///
/// When the operating system reports a failure (no entropy source, a sandbox
/// refusing the call, or a browser without `crypto.getRandomValues`).
pub fn try_fill(dest: &mut [u8]) -> Result<(), Error> {
    if dest.is_empty() {
        return Ok(());
    }
    os::fill(dest).map_err(Error)
}

/// Fills `dest` from the operating system's secure random source.
///
/// # Panics
///
/// When the operating system cannot supply randomness.
pub fn fill(dest: &mut [u8]) {
    if let Err(error) = try_fill(dest) {
        panic!("{error}");
    }
}

/// `N` fresh random bytes.
///
/// # Panics
///
/// When the operating system cannot supply randomness.
#[must_use]
pub fn array<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    fill(&mut bytes);
    bytes
}

/// A uniformly random `u64`.
///
/// # Panics
///
/// When the operating system cannot supply randomness.
#[must_use]
pub fn u64() -> u64 {
    u64::from_le_bytes(array())
}

/// A uniformly random `u128`.
///
/// # Panics
///
/// When the operating system cannot supply randomness.
#[must_use]
pub fn u128() -> u128 {
    u128::from_le_bytes(array())
}

/// A uniformly random index in `0..n`, without modulo bias.
///
/// # Panics
///
/// When `n` is zero, or the operating system cannot supply randomness.
#[must_use]
pub fn below(n: usize) -> usize {
    assert!(n > 0, "bruhs_random::below(0): the range is empty");
    let n = u64::try_from(n).expect("usize fits in u64");
    // Lemire's multiply-and-reject: the high half of `x * n` is uniform in
    // `0..n` once the low half clears the `2^64 mod n` biased zone.
    let threshold = n.wrapping_neg() % n;
    loop {
        let product = u128::from(u64()) * u128::from(n);
        let (high, low) = seeded::split_u128(product);
        if low >= threshold {
            return usize::try_from(high).expect("high < n, which came from a usize");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_large_and_empty_buffers() {
        // Large enough to cross every backend's per-call limit (getentropy
        // takes 256 bytes, getRandomValues 65536).
        let mut big = vec![0_u8; 200_000];
        fill(&mut big);
        let zeros = big.iter().filter(|&&byte| byte == 0).count();
        // Expected ~781; a buffer the generator never touched is all zeros.
        assert!(zeros < 2_000, "{zeros} zero bytes in 200000");
        fill(&mut []);
        try_fill(&mut []).unwrap();
    }

    #[test]
    fn values_differ_between_calls() {
        assert_ne!(u128(), u128());
        assert_ne!(array::<32>(), array::<32>());
    }

    #[test]
    fn below_stays_in_range_and_covers_it() {
        let mut seen = [0_u32; 66];
        for _ in 0..20_000 {
            seen[below(66)] += 1;
        }
        // Each bucket expects ~303; none may be empty or wildly off.
        assert!(
            seen.iter().all(|&count| (150..500).contains(&count)),
            "{seen:?}"
        );
        assert_eq!(below(1), 0);
    }

    #[test]
    #[should_panic(expected = "range is empty")]
    fn below_zero_panics() {
        let _ = below(0);
    }

    #[test]
    fn error_converts_to_io_error_with_its_kind() {
        let error = Error(std::io::Error::from(std::io::ErrorKind::Unsupported));
        let io: std::io::Error = error.into();
        assert_eq!(io.kind(), std::io::ErrorKind::Unsupported);
        assert!(io.to_string().contains("random source failed"));
    }
}
