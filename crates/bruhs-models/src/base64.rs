//! Base64 (RFC 4648) in the four forms the apps use.
//!
//! | engine | alphabet | encodes with `=` | decoding |
//! | --- | --- | --- | --- |
//! | [`STANDARD`] | `+/` | yes | requires canonical padding |
//! | [`STANDARD_NO_PAD`] | `+/` | no | rejects any `=` |
//! | [`URL_SAFE`] | `-_` | yes | requires canonical padding |
//! | [`URL_SAFE_NO_PAD`] | `-_` | no | rejects any `=` |
//!
//! Decoding is exactly as strict as the `base64` 0.22 crate's
//! `general_purpose` engines it replaced, error for error: no whitespace or
//! line breaks, no symbols from the other alphabet, no stray or misplaced
//! `=`, and no nonzero bits left over in the last symbol (so every byte
//! string has one accepted encoding per engine). [`DecodeError`] reports the
//! same variant, offset and message. `bench/native-parity` compares both
//! over random bytes, random strings and mutated encodings.

use std::fmt;

const STANDARD_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
const URL_SAFE_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const PAD: u8 = b'=';
const INVALID: u8 = 0xff;

#[expect(
    clippy::cast_possible_truncation,
    reason = "const fn: TryFrom is not const; index < 64 fits in u8"
)]
const fn decode_table(alphabet: &[u8; 64]) -> [u8; 256] {
    let mut table = [INVALID; 256];
    let mut index = 0;
    while index < 64 {
        table[alphabet[index] as usize] = index as u8;
        index += 1;
    }
    table
}

static STANDARD_DECODE: [u8; 256] = decode_table(STANDARD_ALPHABET);
static URL_SAFE_DECODE: [u8; 256] = decode_table(URL_SAFE_ALPHABET);

/// What decoding requires of trailing `=`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Padding {
    /// Exactly enough `=` to make the length a multiple of 4.
    Canonical,
    /// None at all.
    Forbidden,
}

/// One alphabet and padding rule; see the module table.
#[derive(Clone, Copy, Debug)]
pub struct Engine {
    alphabet: &'static [u8; 64],
    decode: &'static [u8; 256],
    padding: Padding,
}

/// `+/` alphabet, padded output, canonical padding required.
pub const STANDARD: Engine = Engine {
    alphabet: STANDARD_ALPHABET,
    decode: &STANDARD_DECODE,
    padding: Padding::Canonical,
};

/// `+/` alphabet, no padding written or accepted.
pub const STANDARD_NO_PAD: Engine = Engine {
    alphabet: STANDARD_ALPHABET,
    decode: &STANDARD_DECODE,
    padding: Padding::Forbidden,
};

/// `-_` alphabet, padded output, canonical padding required.
pub const URL_SAFE: Engine = Engine {
    alphabet: URL_SAFE_ALPHABET,
    decode: &URL_SAFE_DECODE,
    padding: Padding::Canonical,
};

/// `-_` alphabet, no padding written or accepted.
pub const URL_SAFE_NO_PAD: Engine = Engine {
    alphabet: URL_SAFE_ALPHABET,
    decode: &URL_SAFE_DECODE,
    padding: Padding::Forbidden,
};

/// The buffer size [`Engine::decode`] allocates for `encoded_len` input
/// bytes: 3 per started group of 4, at least the decoded length.
#[must_use]
pub const fn decoded_len_estimate(encoded_len: usize) -> usize {
    encoded_len.div_ceil(4) * 3
}

impl Engine {
    /// `input` encoded, with `=` padding when this engine writes it.
    pub fn encode<T: AsRef<[u8]>>(&self, input: T) -> String {
        let input = input.as_ref();
        let padded = self.padding == Padding::Canonical;
        let len = input.len() / 3 * 4
            + match (input.len() % 3, padded) {
                (0, _) => 0,
                (_, true) => 4,
                (1, false) => 2,
                _ => 3,
            };
        let mut out = vec![0_u8; len];
        let symbol = |index: u8| self.alphabet[usize::from(index & 0x3f)];
        let (whole, rest) = input.as_chunks::<3>();
        let (slots, tail) = out.as_chunks_mut::<4>();
        // Written into a sized buffer (no per-group capacity checks), which
        // the compiler unrolls well.
        for (&[a, b, c], slot) in whole.iter().zip(slots.iter_mut()) {
            *slot = [
                symbol(a >> 2),
                symbol((a << 4) | (b >> 4)),
                symbol((b << 2) | (c >> 6)),
                symbol(c),
            ];
        }
        let last = slots
            .get_mut(whole.len())
            .map_or(&mut *tail, |slot| &mut slot[..]);
        match *rest {
            [a] => {
                last[..2].copy_from_slice(&[symbol(a >> 2), symbol(a << 4)]);
                if padded {
                    last[2..].copy_from_slice(&[PAD, PAD]);
                }
            }
            [a, b] => {
                last[..3].copy_from_slice(&[
                    symbol(a >> 2),
                    symbol((a << 4) | (b >> 4)),
                    symbol(b << 2),
                ]);
                if padded {
                    last[3] = PAD;
                }
            }
            _ => {}
        }
        debug_assert_eq!(out.len(), len);
        String::from_utf8(out).expect("base64 symbols are ASCII")
    }

    /// The bytes `input` encodes.
    ///
    /// # Errors
    ///
    /// When `input` is not this engine's encoding of any byte string.
    pub fn decode<T: AsRef<[u8]>>(&self, input: T) -> Result<Vec<u8>, DecodeError> {
        let input = input.as_ref();
        let mut out = vec![0; decoded_len_estimate(input.len())];
        let len = self
            .decode_into(input, &mut out)
            .map_err(DecodeError::from_slice_error)?;
        out.truncate(len);
        Ok(out)
    }

    /// Appends the bytes `input` encodes to `buffer`.
    ///
    /// # Errors
    ///
    /// When `input` is not a valid encoding; `buffer` then holds its old
    /// contents followed by zeros and partly decoded bytes, as with `base64`.
    pub fn decode_vec<T: AsRef<[u8]>>(
        &self,
        input: T,
        buffer: &mut Vec<u8>,
    ) -> Result<(), DecodeError> {
        let input = input.as_ref();
        let start = buffer.len();
        buffer.resize(start + decoded_len_estimate(input.len()), 0);
        let len = self
            .decode_into(input, &mut buffer[start..])
            .map_err(DecodeError::from_slice_error)?;
        buffer.truncate(start + len);
        Ok(())
    }

    /// Decodes into `output` and returns how many bytes were written.
    ///
    /// # Errors
    ///
    /// When `input` is not a valid encoding, or `output` is too short.
    pub fn decode_slice<T: AsRef<[u8]>>(
        &self,
        input: T,
        output: &mut [u8],
    ) -> Result<usize, DecodeSliceError> {
        self.decode_into(input.as_ref(), output)
    }

    /// The decoder: whole groups of four first, then the last one to four
    /// symbols with the padding and leftover-bit rules. Errors are checked in
    /// the order `base64` 0.22 checks them, so the same input fails the same
    /// way.
    fn decode_into(&self, input: &[u8], output: &mut [u8]) -> Result<usize, DecodeSliceError> {
        let table = self.decode;
        let remainder = input.len() % 4;
        // A lone trailing symbol is checked before anything else.
        if remainder == 1 {
            let last = input[input.len() - 1];
            if last != PAD && table[usize::from(last)] == INVALID {
                return Err(DecodeError::InvalidByte(input.len() - 1, last).into());
            }
        }
        // Every group but the last is complete and holds no padding.
        let complete = input
            .len()
            .saturating_sub(remainder)
            .saturating_sub(if remainder == 0 { 4 } else { 0 });
        let complete_output = complete / 4 * 3;
        if output.len() < complete_output {
            return Err(DecodeSliceError::OutputSliceTooSmall);
        }
        // Two groups (8 symbols → 6 bytes) per step, then at most one more.
        let (pairs, single) = input[..complete].as_chunks::<8>();
        let (pair_outputs, single_output) = output[..complete_output].as_chunks_mut::<6>();
        for (index, (symbols, out)) in pairs.iter().zip(pair_outputs).enumerate() {
            let mut n = 0_u64;
            for (at, &byte) in symbols.iter().enumerate() {
                let morsel = table[usize::from(byte)];
                if morsel == INVALID {
                    return Err(DecodeError::InvalidByte(index * 8 + at, byte).into());
                }
                n = (n << 6) | u64::from(morsel);
            }
            let [_, _, bytes @ ..] = n.to_be_bytes();
            *out = bytes;
        }
        if let [a, b, c, d] = *single {
            let mut n = 0_u32;
            for (at, byte) in [a, b, c, d].into_iter().enumerate() {
                let morsel = table[usize::from(byte)];
                if morsel == INVALID {
                    return Err(DecodeError::InvalidByte(pairs.len() * 8 + at, byte).into());
                }
                n = (n << 6) | u32::from(morsel);
            }
            let [_, bytes @ ..] = n.to_be_bytes();
            single_output.copy_from_slice(&bytes);
        }
        self.decode_last_group(input, complete, output, complete_output)
    }

    fn decode_last_group(
        &self,
        input: &[u8],
        start: usize,
        output: &mut [u8],
        mut written: usize,
    ) -> Result<usize, DecodeSliceError> {
        let mut morsels = [0_u8; 4];
        let mut count = 0;
        let mut pads = 0;
        let mut first_pad = 0;
        let mut last_symbol = 0;
        for (offset, &byte) in input[start..].iter().enumerate() {
            if byte == PAD {
                // `=` may only follow at least two symbols.
                if offset < 2 {
                    return Err(DecodeError::InvalidByte(start + offset, byte).into());
                }
                if pads == 0 {
                    first_pad = offset;
                }
                pads += 1;
                continue;
            }
            // A symbol after padding: the padding was in the wrong place.
            if pads > 0 {
                return Err(DecodeError::InvalidByte(start + first_pad, PAD).into());
            }
            last_symbol = byte;
            let morsel = self.decode[usize::from(byte)];
            if morsel == INVALID {
                return Err(DecodeError::InvalidByte(start + offset, byte).into());
            }
            morsels[count] = morsel;
            count += 1;
        }
        // One symbol carries 6 bits, too few for a byte.
        if !input.is_empty() && count < 2 {
            return Err(DecodeError::InvalidLength(start + count).into());
        }
        let padding_ok = match self.padding {
            Padding::Canonical => (pads + count) % 4 == 0,
            Padding::Forbidden => pads == 0,
        };
        if !padding_ok {
            return Err(DecodeError::InvalidPadding.into());
        }
        let bytes = count * 6 / 8;
        let mut bits = (u32::from(morsels[0]) << 26)
            | (u32::from(morsels[1]) << 20)
            | (u32::from(morsels[2]) << 14)
            | (u32::from(morsels[3]) << 8);
        // Bits past the last whole byte must be zero (canonical encoding).
        let leftover = match bytes {
            0 => u32::MAX,
            1 => 0x00ff_ffff,
            2 => 0x0000_ffff,
            _ => 0x0000_00ff,
        };
        if bits & leftover != 0 {
            return Err(DecodeError::InvalidLastSymbol(start + count - 1, last_symbol).into());
        }
        for _ in 0..bytes {
            let [high, ..] = bits.to_be_bytes();
            *output
                .get_mut(written)
                .ok_or(DecodeSliceError::OutputSliceTooSmall)? = high;
            bits <<= 8;
            written += 1;
        }
        Ok(written)
    }
}

/// Why input is not valid base64 for an engine. Variants, offsets and
/// messages match the `base64` crate's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodeError {
    /// A byte outside the alphabet (or a misplaced `=`) at this offset.
    InvalidByte(usize, u8),
    /// The input ends with a single symbol; the value is where it ends.
    InvalidLength(usize),
    /// The last symbol at this offset leaves nonzero bits over.
    InvalidLastSymbol(usize, u8),
    /// Padding is missing, excess, or present where the engine forbids it.
    InvalidPadding,
}

impl DecodeError {
    fn from_slice_error(error: DecodeSliceError) -> Self {
        match error {
            DecodeSliceError::DecodeError(error) => error,
            DecodeSliceError::OutputSliceTooSmall => {
                unreachable!("decode buffers are sized for the input")
            }
        }
    }
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::InvalidByte(index, byte) => write!(f, "Invalid symbol {byte}, offset {index}."),
            Self::InvalidLength(len) => write!(f, "Invalid input length: {len}"),
            Self::InvalidLastSymbol(index, byte) => {
                write!(f, "Invalid last symbol {byte}, offset {index}.")
            }
            Self::InvalidPadding => f.write_str("Invalid padding"),
        }
    }
}

impl std::error::Error for DecodeError {}

/// [`Engine::decode_slice`]'s error: bad input or too little room.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DecodeSliceError {
    /// The input is not valid.
    DecodeError(DecodeError),
    /// The output slice cannot hold the decoded bytes.
    OutputSliceTooSmall,
}

impl From<DecodeError> for DecodeSliceError {
    fn from(error: DecodeError) -> Self {
        Self::DecodeError(error)
    }
}

impl fmt::Display for DecodeSliceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DecodeError(error) => write!(f, "DecodeError: {error}"),
            Self::OutputSliceTooSmall => f.write_str("Output slice too small"),
        }
    }
}

impl std::error::Error for DecodeSliceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::DecodeError(error) => Some(error),
            Self::OutputSliceTooSmall => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc_4648_vectors() {
        let vectors = [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ];
        for (plain, encoded) in vectors {
            assert_eq!(STANDARD.encode(plain), encoded);
            assert_eq!(STANDARD.decode(encoded).unwrap(), plain.as_bytes());
            let bare = encoded.trim_end_matches('=');
            assert_eq!(STANDARD_NO_PAD.encode(plain), bare);
            assert_eq!(STANDARD_NO_PAD.decode(bare).unwrap(), plain.as_bytes());
        }
        assert_eq!(URL_SAFE.encode([0xfb, 0xff]), "-_8=");
        assert_eq!(URL_SAFE_NO_PAD.encode([0xfb, 0xff]), "-_8");
        assert_eq!(STANDARD.encode([0xfb, 0xff]), "+/8=");
    }

    #[test]
    fn strictness_matches_base64_crate() {
        use DecodeError::*;
        let cases: [(&Engine, &str, DecodeError); 9] = [
            (&STANDARD, "Zg", InvalidPadding),
            (&STANDARD_NO_PAD, "Zg==", InvalidPadding),
            (&STANDARD, "Zh==", InvalidLastSymbol(1, b'h')),
            (&STANDARD, "Z", InvalidLength(1)),
            (&STANDARD, "Zm9v\n", InvalidByte(4, b'\n')),
            (&STANDARD, "-_8=", InvalidByte(0, b'-')),
            (&URL_SAFE, "+/8=", InvalidByte(0, b'+')),
            (&STANDARD, "Zg=a", InvalidByte(2, b'=')),
            (&STANDARD, "=Zg=", InvalidByte(0, b'=')),
        ];
        for (engine, input, error) in cases {
            assert_eq!(engine.decode(input), Err(error), "{input:?}");
        }
        assert_eq!(
            STANDARD.decode("Zh==").unwrap_err().to_string(),
            "Invalid last symbol 104, offset 1."
        );
    }

    #[test]
    fn slice_and_vec_forms() {
        let mut out = [0_u8; 3];
        assert_eq!(STANDARD.decode_slice("Zm9v", &mut out), Ok(3));
        assert_eq!(&out, b"foo");
        let mut short = [0_u8; 2];
        assert_eq!(
            STANDARD.decode_slice("Zm9v", &mut short),
            Err(DecodeSliceError::OutputSliceTooSmall)
        );
        let mut buffer = b"x".to_vec();
        STANDARD.decode_vec("Zm9v", &mut buffer).unwrap();
        assert_eq!(buffer, b"xfoo");
        assert_eq!(decoded_len_estimate(5), 6);
        assert_eq!(decoded_len_estimate(8), 6);
    }
}
