//! The memchr replacement that was measured and NOT shipped (see README):
//! portable, auto-vectorised block scans were 2-20x slower than memchr's
//! hand-written NEON/SSE2/AVX2 on the apps' text sizes, far over the 10%
//! threshold. It stays here so the numbers can be reproduced; bruhs-models
//! keeps using memchr.
//!
//! [`memchr`], [`memchr2`], [`memchr2_iter`] and [`Finder`] return exactly
//! what the `memchr` crate's functions of the same names returned: the
//! first (or every) offset of a byte, and the first offset of a substring.
//!
//! The plan was to scan fixed 32-byte blocks with branch-free comparisons
//! for the compiler to vectorise, looking at single bytes only inside a
//! block with a hit; LLVM did not turn the reductions into competitive
//! vector code, and matching memchr would mean hand-written intrinsics per
//! architecture (unsafe code duplicating that crate's core). Substring search
//! filters candidate starts on two of the needle's bytes at once, chosen
//! to be rare in text, then verifies; if candidates keep failing (repetitive
//! input such as `aaaa…`), it switches to Knuth–Morris–Pratt, so the worst
//! case stays linear. `byte_search.rs` checks results against `memchr` and times
//! both on the apps' text sizes.

const BLOCK: usize = 32;

/// Whether any byte of `block` equals `a` or `b`. Written without early
/// exit so it vectorises.
#[inline(always)]
fn block_has2(block: &[u8; BLOCK], a: u8, b: u8) -> bool {
    block
        .iter()
        .fold(0_u8, |any, &x| any | u8::from(x == a) | u8::from(x == b))
        != 0
}

/// The first offset in `haystack` holding `needle`.
#[must_use]
#[inline]
pub fn memchr(needle: u8, haystack: &[u8]) -> Option<usize> {
    memchr2(needle, needle, haystack)
}

/// The first offset in `haystack` holding `a` or `b`.
#[must_use]
#[inline]
pub fn memchr2(a: u8, b: u8, haystack: &[u8]) -> Option<usize> {
    let (blocks, tail) = haystack.as_chunks::<BLOCK>();
    for (index, block) in blocks.iter().enumerate() {
        if block_has2(block, a, b) {
            let at = block.iter().position(|&x| x == a || x == b).unwrap_or(0);
            return Some(index * BLOCK + at);
        }
    }
    tail.iter()
        .position(|&x| x == a || x == b)
        .map(|at| blocks.len() * BLOCK + at)
}

/// Every offset in `haystack` holding `a` or `b`, in increasing order.
#[must_use]
pub fn memchr2_iter(a: u8, b: u8, haystack: &[u8]) -> Memchr2<'_> {
    Memchr2 {
        a,
        b,
        haystack,
        position: 0,
    }
}

/// The iterator [`memchr2_iter`] returns.
#[derive(Clone, Debug)]
pub struct Memchr2<'h> {
    a: u8,
    b: u8,
    haystack: &'h [u8],
    position: usize,
}

impl Iterator for Memchr2<'_> {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        let rest = self.haystack.get(self.position..)?;
        let found = self.position + memchr2(self.a, self.b, rest)?;
        self.position = found + 1;
        Some(found)
    }
}

/// A substring searcher for one needle, built once and reused.
#[derive(Clone, Debug)]
pub struct Finder<'n> {
    needle: &'n [u8],
    /// Offsets of the two needle bytes the prefilter compares (`first` <
    /// `second` unless the needle has one byte).
    first: usize,
    second: usize,
    /// Knuth–Morris–Pratt failure table, built on first need.
    failure: std::sync::OnceLock<Vec<usize>>,
}

impl<'n> Finder<'n> {
    /// Prepares to search for `needle`.
    pub fn new<B: ?Sized + AsRef<[u8]>>(needle: &'n B) -> Finder<'n> {
        let needle = needle.as_ref();
        let (first, second) = rare_pair(needle);
        Finder {
            needle,
            first,
            second,
            failure: std::sync::OnceLock::new(),
        }
    }

    /// The needle this finder searches for.
    #[must_use]
    pub fn needle(&self) -> &[u8] {
        self.needle
    }

    /// The offset of the first occurrence of the needle in `haystack`. An
    /// empty needle is found at 0.
    #[must_use]
    pub fn find(&self, haystack: &[u8]) -> Option<usize> {
        let needle = self.needle;
        match needle.len() {
            0 => return Some(0),
            1 => return memchr(needle[0], haystack),
            n if n > haystack.len() => return None,
            _ => {}
        }
        let last_start = haystack.len() - needle.len();
        let (b1, b2) = (needle[self.first], needle[self.second]);
        // Candidate starts s satisfy haystack[s + first] == b1 and
        // haystack[s + second] == b2; compare 32 starts per step.
        let lane1 = &haystack[self.first..=last_start + self.first];
        let lane2 = &haystack[self.second..=last_start + self.second];
        // Verification work allowed before switching to KMP: generous
        // enough that ordinary text never switches.
        let mut budget = 64 + haystack.len() / 4;
        let mut start = 0;
        let starts = last_start + 1;
        while start + BLOCK <= starts {
            let one: &[u8; BLOCK] = lane1[start..start + BLOCK]
                .try_into()
                .expect("BLOCK bytes");
            let two: &[u8; BLOCK] = lane2[start..start + BLOCK]
                .try_into()
                .expect("BLOCK bytes");
            let any = one
                .iter()
                .zip(two)
                .fold(0_u8, |any, (&x, &y)| any | (u8::from(x == b1) & u8::from(y == b2)));
            if any != 0 {
                for offset in 0..BLOCK {
                    if one[offset] == b1 && two[offset] == b2 {
                        let candidate = start + offset;
                        if &haystack[candidate..candidate + needle.len()] == needle {
                            return Some(candidate);
                        }
                        budget = budget.saturating_sub(needle.len());
                        if budget == 0 {
                            return self.kmp(haystack, candidate + 1);
                        }
                    }
                }
            }
            start += BLOCK;
        }
        (start..starts).find(|&candidate| {
            lane1[candidate] == b1
                && lane2[candidate] == b2
                && &haystack[candidate..candidate + needle.len()] == needle
        })
    }

    /// Linear-time search from `from`, for inputs that defeat the prefilter.
    #[cold]
    fn kmp(&self, haystack: &[u8], from: usize) -> Option<usize> {
        let needle = self.needle;
        let failure = self.failure.get_or_init(|| failure_table(needle));
        let mut matched = 0;
        for (index, &byte) in haystack.iter().enumerate().skip(from) {
            while matched > 0 && byte != needle[matched] {
                matched = failure[matched - 1];
            }
            if byte == needle[matched] {
                matched += 1;
                if matched == needle.len() {
                    return Some(index + 1 - needle.len());
                }
            }
        }
        None
    }
}

fn failure_table(needle: &[u8]) -> Vec<usize> {
    let mut table = vec![0; needle.len()];
    let mut length = 0;
    for index in 1..needle.len() {
        while length > 0 && needle[index] != needle[length] {
            length = table[length - 1];
        }
        if needle[index] == needle[length] {
            length += 1;
        }
        table[index] = length;
    }
    table
}

/// The offsets of the two rarest bytes of `needle` (by [`rank`]), in order.
fn rare_pair(needle: &[u8]) -> (usize, usize) {
    if needle.len() < 2 {
        return (0, 0);
    }
    let mut best = 0;
    for (index, &byte) in needle.iter().enumerate() {
        if rank(byte) < rank(needle[best]) {
            best = index;
        }
    }
    let mut second = usize::from(best == 0);
    for (index, &byte) in needle.iter().enumerate() {
        if index != best && needle[index] != needle[best] && rank(byte) < rank(needle[second]) {
            second = index;
        }
    }
    // Prefer a second byte that differs from the first, so the pair filters.
    if needle[second] == needle[best] {
        if let Some(other) = needle.iter().position(|&byte| byte != needle[best]) {
            second = other;
        }
    }
    (best.min(second), best.max(second))
}

/// How common a byte is in English prose, code and UTF-8 text (lower is
/// rarer). Only speed depends on it.
fn rank(byte: u8) -> u8 {
    match byte {
        b' ' => 255,
        b'e' | b't' | b'a' | b'o' | b'i' | b'n' | b's' | b'r' | b'h' => 240,
        b'l' | b'd' | b'c' | b'u' | b'm' | b'\n' => 220,
        b'f' | b'p' | b'g' | b'w' | b'y' | b'b' | b',' | b'.' => 200,
        b'v' | b'k' | b'_' | b'(' | b')' | b'"' | b'-' | b':' | b'/' | b'=' => 160,
        b'a'..=b'z' | b'0'..=b'9' => 120,
        b'A'..=b'Z' => 100,
        0x80..=0xff => 60,
        _ => 80,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn naive(needle: &[u8], haystack: &[u8]) -> Option<usize> {
        if needle.is_empty() {
            return Some(0);
        }
        haystack.windows(needle.len()).position(|window| window == needle)
    }

    #[test]
    fn byte_search_across_block_edges() {
        let mut haystack = vec![b'.'; 100];
        for at in [0, 31, 32, 33, 63, 64, 95, 99] {
            haystack[at] = b'x';
            assert_eq!(memchr(b'x', &haystack), Some(at));
            assert_eq!(memchr2(b'y', b'x', &haystack), Some(at));
            haystack[at] = b'.';
        }
        assert_eq!(memchr(b'x', &haystack), None);
        assert_eq!(memchr(b'x', &[]), None);
        haystack[5] = b'a';
        haystack[70] = b'A';
        haystack[71] = b'a';
        assert_eq!(memchr2_iter(b'a', b'A', &haystack).collect::<Vec<_>>(), [5, 70, 71]);
    }

    #[test]
    fn finder_matches_naive_search() {
        let text = b"the quick brown fox jumps over the lazy dog; aaaaaaaaab abab ababab \xc3\xa9t\xc3\xa9".repeat(5);
        let needles: [&[u8]; 10] =
            [b"", b"t", b"the", b"lazy dog", b"aaab", b"ababab", b"\xc3\xa9t", b"zzz", b"dog; a", b"g;"];
        for needle in needles {
            for start in 0..text.len() {
                let finder = Finder::new(needle);
                assert_eq!(finder.find(&text[start..]), naive(needle, &text[start..]), "{needle:?} @ {start}");
            }
        }
    }

    #[test]
    fn repetitive_input_stays_correct_after_switching_to_kmp() {
        let haystack = [b"a".repeat(10_000), b"b".to_vec()].concat();
        let needle = [b"a".repeat(200), b"b".to_vec()].concat();
        assert_eq!(Finder::new(&needle).find(&haystack), Some(10_000 - 200));
        let missing = [b"a".repeat(200), b"c".to_vec()].concat();
        assert_eq!(Finder::new(&missing).find(&haystack), None);
    }
}
