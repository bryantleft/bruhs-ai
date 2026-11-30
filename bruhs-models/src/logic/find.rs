//! Case-insensitive search over labeled texts.
//!
//! Offsets are Unicode scalar indexes, so a match never splits a character.
//! An empty query matches nothing. Matches do not overlap.

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextHit {
    pub source_id: String,
    /// Inclusive start, as a scalar index into that source.
    pub start: usize,
    /// Exclusive end, as a scalar index.
    pub end: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffHit {
    pub path: String,
    /// Flattened hunk-line index. `None` when the match is in the path.
    pub line: Option<usize>,
    pub start: usize,
    pub end: usize,
}

/// Hits for `query` across `(id, text)` pairs, in source order.
pub fn search_texts(query: &str, sources: &[(&str, &str)]) -> Vec<TextHit> {
    let Some(needle) = CompiledNeedle::new(query) else {
        return Vec::new();
    };
    let mut hits = Vec::new();
    for (id, text) in sources {
        needle.find_in(text, |start, end| {
            hits.push(TextHit {
                source_id: (*id).to_string(),
                start,
                end,
            });
        });
    }
    hits
}

/// Hits in file paths, then in each file's hunk lines, in the order given.
///
/// `lines` is the flattened hunk text. Hidden unmodified lines are absent
/// here, so they are not searched.
pub fn search_diff(query: &str, files: &[(&str, &[&str])]) -> Vec<DiffHit> {
    let Some(needle) = CompiledNeedle::new(query) else {
        return Vec::new();
    };
    let mut hits = Vec::new();
    for (path, lines) in files {
        needle.find_in(path, |start, end| {
            hits.push(DiffHit {
                path: (*path).to_string(),
                line: None,
                start,
                end,
            });
        });
        for (line_index, line) in lines.iter().enumerate() {
            needle.find_in(line, |start, end| {
                hits.push(DiffHit {
                    path: (*path).to_string(),
                    line: Some(line_index),
                    start,
                    end,
                });
            });
        }
    }
    hits
}

/// The next index, wrapping. An empty list stays at 0.
pub fn cycle(len: usize, index: usize, forward: bool) -> usize {
    if len == 0 {
        return 0;
    }
    let index = index % len;
    if forward {
        (index + 1) % len
    } else {
        (index + len - 1) % len
    }
}

/// Lowercased expansion of one Unicode scalar (at most 3 chars in Unicode).
#[derive(Clone, Copy, PartialEq, Eq)]
struct FoldedChar {
    buf: [char; 3],
    len: u8,
}

impl FoldedChar {
    #[inline]
    fn of(ch: char) -> Self {
        if ch.is_ascii() {
            return Self {
                buf: [ch.to_ascii_lowercase(), '\0', '\0'],
                len: 1,
            };
        }
        let mut buf = ['\0'; 3];
        let mut len = 0u8;
        for c in ch.to_lowercase() {
            let idx = usize::from(len);
            if idx < buf.len() {
                buf[idx] = c;
                len += 1;
            }
        }
        Self { buf, len }
    }
}

/// Precompiled case-insensitive KMP matcher:
/// - Pure ASCII needle + pure ASCII haystack runs zero-allocation SIMD
///   `memchr2` skips combined with an O(N + M) KMP prefix table.
/// - Any Unicode needle or haystack streams `text.chars()` through a KMP
///   table over inline `FoldedChar` keys (zero haystack `Vec<char>` allocation).
struct CompiledNeedle {
    ascii: Option<AsciiNeedle>,
    unicode: Vec<FoldedChar>,
    unicode_lps: Vec<usize>,
}

struct AsciiNeedle {
    lower: Vec<u8>,
    lps: Vec<usize>,
    first_lo: u8,
    first_hi: u8,
}

fn build_lps<T: Eq>(pat: &[T]) -> Vec<usize> {
    let mut lps = vec![0usize; pat.len()];
    let mut len = 0usize;
    let mut i = 1usize;
    while i < pat.len() {
        if pat[i] == pat[len] {
            len += 1;
            lps[i] = len;
            i += 1;
        } else if len != 0 {
            len = lps[len - 1];
        } else {
            lps[i] = 0;
            i += 1;
        }
    }
    lps
}

impl CompiledNeedle {
    fn new(query: &str) -> Option<Self> {
        if query.is_empty() {
            return None;
        }
        let unicode: Vec<FoldedChar> = query.chars().map(FoldedChar::of).collect();
        let unicode_lps = build_lps(&unicode);
        let ascii = query.is_ascii().then(|| {
            let lower: Vec<u8> = query.bytes().map(|b| b.to_ascii_lowercase()).collect();
            let lps = build_lps(&lower);
            let first_lo = lower[0];
            let first_hi = first_lo.to_ascii_uppercase();
            AsciiNeedle {
                lower,
                lps,
                first_lo,
                first_hi,
            }
        });
        Some(Self {
            ascii,
            unicode,
            unicode_lps,
        })
    }

    fn find_in(&self, text: &str, mut on_hit: impl FnMut(usize, usize)) {
        // When both needle and haystack are pure ASCII, no non-ASCII fold peers
        // (such as Kelvin sign U+212A for 'k') can appear, and byte indices equal
        // Unicode scalar indices.
        if let Some(ascii) = &self.ascii {
            if text.is_ascii() {
                let bytes = text.as_bytes();
                let m = ascii.lower.len();
                if m > bytes.len() {
                    return;
                }
                let mut i = 0usize;
                let mut j = 0usize;
                while i < bytes.len() {
                    if j == 0 {
                        let found = if ascii.first_lo == ascii.first_hi {
                            memchr::memchr(ascii.first_lo, &bytes[i..])
                        } else {
                            memchr::memchr2(ascii.first_lo, ascii.first_hi, &bytes[i..])
                        };
                        let Some(rel) = found else {
                            break;
                        };
                        i += rel;
                        if i + m > bytes.len() {
                            break;
                        }
                        if m == 1 {
                            on_hit(i, i + 1);
                            i += 1;
                        } else {
                            i += 1;
                            j = 1;
                        }
                    } else if bytes[i].to_ascii_lowercase() == ascii.lower[j] {
                        i += 1;
                        j += 1;
                        if j == m {
                            on_hit(i - m, i);
                            j = 0;
                        }
                    } else {
                        j = ascii.lps[j - 1];
                    }
                }
                return;
            }
        }

        let m = self.unicode.len();
        let mut j = 0usize;
        for (scalar_idx, ch) in text.chars().enumerate() {
            let folded = FoldedChar::of(ch);
            while j > 0 && folded != self.unicode[j] {
                j = self.unicode_lps[j - 1];
            }
            if folded == self.unicode[j] {
                j += 1;
                if j == m {
                    on_hit(scalar_idx + 1 - m, scalar_idx + 1);
                    j = 0;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_matches_nothing() {
        assert!(search_texts("", &[("a", "hello")]).is_empty());
        assert!(search_diff("", &[("src/a.rs", &["let x = 1"][..])]).is_empty());
    }

    #[test]
    fn unicode_case_expansion_keeps_original_scalar_offsets() {
        let hits = search_texts("İÉ🦀", &[("unicode", "aİé🦀b")]);
        assert_eq!(
            hits,
            vec![TextHit {
                source_id: "unicode".into(),
                start: 1,
                end: 4
            }]
        );
        assert!(search_texts("i\u{307}", &[("unicode", "İ")]).is_empty());
        assert_eq!(search_texts("K", &[("unicode", "KkK")]).len(), 3);
    }

    #[test]
    fn search_is_case_insensitive_and_keeps_source_order() {
        let hits = search_texts("Rust", &[("m1", "rust and"), ("m2", "no"), ("m3", "RUST")]);
        assert_eq!(
            hits,
            vec![
                TextHit {
                    source_id: "m1".into(),
                    start: 0,
                    end: 4
                },
                TextHit {
                    source_id: "m3".into(),
                    start: 0,
                    end: 4
                },
            ]
        );
    }

    #[test]
    fn matches_do_not_overlap() {
        let hits = search_texts("aa", &[("m", "aaaa")]);
        assert_eq!(
            hits,
            vec![
                TextHit {
                    source_id: "m".into(),
                    start: 0,
                    end: 2
                },
                TextHit {
                    source_id: "m".into(),
                    start: 2,
                    end: 4
                },
            ]
        );
    }

    #[test]
    fn cycle_wraps_both_ways() {
        assert_eq!(cycle(0, 3, true), 0);
        assert_eq!(cycle(3, 2, true), 0);
        assert_eq!(cycle(3, 0, false), 2);
    }

    #[test]
    fn diff_search_checks_the_path_then_each_line() {
        let lines = ["fn untouched() {}", "fn renamed() {}"];
        let hits = search_diff("renam", &[("src/renamed.rs", &lines[..])]);
        assert_eq!(hits[0].path, "src/renamed.rs");
        assert_eq!(hits[0].line, None);
        assert_eq!(hits[1].line, Some(1));
        assert_eq!(hits[1].start, 3);
    }

    #[test]
    fn scalar_indexes_do_not_split_a_character() {
        let hits = search_texts("é", &[("m", "café")]);
        assert_eq!(hits[0].start, 3);
        assert_eq!(hits[0].end, 4);
    }
}
