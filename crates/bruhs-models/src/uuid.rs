//! 128-bit identifiers (RFC 9562 UUIDs) for threads, messages, tasks and the
//! rest of the app's records.
//!
//! [`Uuid`] keeps the behaviour of the `uuid` 1.x crate it replaced, so every
//! identifier already stored in SQLite, JSON files and IndexedDB reads back
//! unchanged:
//!
//! - text form: hyphenated lowercase hex (`Display`, `Debug`, `to_string`,
//!   serde in human-readable formats); [`Uuid::simple`] gives the 32-digit
//!   form without hyphens.
//! - parsing ([`Uuid::parse_str`], [`Uuid::try_parse`], `FromStr`) accepts
//!   exactly the simple, hyphenated, braced (`{…}`) and URN (`urn:uuid:…`,
//!   prefix in any case) forms with hex digits in either case, and nothing
//!   else; the error messages match too.
//! - serde: a string in human-readable formats; 16 bytes otherwise (bytes or
//!   a 16-element sequence accepted back).
//! - ordering compares the bytes; hashing feeds the 16 bytes to the hasher
//!   without a length prefix, as `uuid` did.
//!
//! [`Uuid::new_v4`] draws 122 bits from the operating system's secure
//! generator (`crypto.getRandomValues` in the browser) through bruhs-random.
//! `bench/native-parity` compares all of this with `uuid` 1.29.3.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::str::FromStr;

/// A 128-bit identifier, stored big-endian as its 16 bytes.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct Uuid([u8; 16]);

impl Hash for Uuid {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write(&self.0);
    }
}

impl Uuid {
    /// The all-zero UUID.
    #[must_use]
    pub const fn nil() -> Self {
        Self([0; 16])
    }

    /// A random (version 4, RFC variant) UUID from the operating system's
    /// secure generator.
    ///
    /// # Panics
    ///
    /// When the operating system cannot supply randomness.
    #[must_use]
    pub fn new_v4() -> Self {
        let mut bytes: [u8; 16] = bruhs_random::array();
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        Self(bytes)
    }

    /// The UUID with these 16 bytes, unchanged.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 16]) -> Self {
        Self(bytes)
    }

    /// The UUID whose big-endian bytes are `value`.
    #[must_use]
    pub const fn from_u128(value: u128) -> Self {
        Self(value.to_be_bytes())
    }

    /// A name-based version 5 UUID from the first 16 bytes of
    /// SHA-1(namespace bytes ‖ name), which the caller computes: the version
    /// and RFC variant bits are set, the rest kept (`uuid`'s
    /// `Builder::from_sha1_bytes`). bruhs-models carries no SHA-1, and the
    /// one caller (bruhs-core) already links RustCrypto's.
    #[must_use]
    pub const fn from_sha1_name_hash(hash: [u8; 16]) -> Self {
        let mut bytes = hash;
        bytes[6] = (bytes[6] & 0x0f) | 0x50;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        Self(bytes)
    }

    /// The UUID with these bytes.
    ///
    /// # Errors
    ///
    /// When `bytes` is not exactly 16 long.
    pub fn from_slice(bytes: &[u8]) -> Result<Self, Error> {
        <[u8; 16]>::try_from(bytes)
            .map(Self)
            .map_err(|_| Error(ErrorKind::ByteLength { len: bytes.len() }))
    }

    /// The 16 bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 16] {
        &self.0
    }

    /// The 16 bytes, by value.
    #[must_use]
    pub const fn into_bytes(self) -> [u8; 16] {
        self.0
    }

    /// The bytes read as a big-endian integer.
    #[must_use]
    pub const fn as_u128(&self) -> u128 {
        u128::from_be_bytes(self.0)
    }

    /// Whether every bit is zero.
    #[must_use]
    pub const fn is_nil(&self) -> bool {
        self.as_u128() == 0
    }

    /// The version number from the high nibble of byte 6 (4 for
    /// [`Uuid::new_v4`], 5 for name-based SHA-1 UUIDs).
    #[must_use]
    pub const fn get_version_num(&self) -> usize {
        (self.0[6] >> 4) as usize
    }

    /// Formats as 32 hex digits without hyphens.
    #[must_use]
    pub const fn simple(self) -> Simple {
        Simple(self)
    }

    /// Parses the simple, hyphenated, braced or URN form.
    ///
    /// # Errors
    ///
    /// When `input` is none of those forms, with the same message `uuid`
    /// gave.
    pub fn parse_str(input: &str) -> Result<Self, Error> {
        parse(input).map(Self).ok_or_else(|| diagnose(input))
    }

    /// The same as [`Uuid::parse_str`].
    ///
    /// # Errors
    ///
    /// When `input` is not a UUID.
    pub fn try_parse(input: &str) -> Result<Self, Error> {
        Self::parse_str(input)
    }

    /// Writes the hyphenated form into `buffer` and returns it.
    fn encode_hyphenated(self, buffer: &mut [u8; 36], upper: bool) -> &str {
        let digits = if upper { UPPER } else { LOWER };
        let mut at = 0;
        for (index, byte) in self.0.iter().enumerate() {
            if matches!(index, 4 | 6 | 8 | 10) {
                buffer[at] = b'-';
                at += 1;
            }
            buffer[at] = digits[usize::from(byte >> 4)];
            buffer[at + 1] = digits[usize::from(byte & 0x0f)];
            at += 2;
        }
        std::str::from_utf8(buffer).expect("hex digits and hyphens are ASCII")
    }
}

const LOWER: &[u8; 16] = b"0123456789abcdef";
const UPPER: &[u8; 16] = b"0123456789ABCDEF";

impl fmt::Display for Uuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::LowerHex::fmt(self, f)
    }
}

impl fmt::Debug for Uuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::LowerHex::fmt(self, f)
    }
}

/// Hyphenated lowercase. Width, fill and other flags are ignored, as `uuid`
/// ignored them.
impl fmt::LowerHex for Uuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.encode_hyphenated(&mut [0; 36], false))
    }
}

/// Hyphenated uppercase.
impl fmt::UpperHex for Uuid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.encode_hyphenated(&mut [0; 36], true))
    }
}

impl FromStr for Uuid {
    type Err = Error;

    fn from_str(input: &str) -> Result<Self, Error> {
        Self::parse_str(input)
    }
}

impl From<Uuid> for String {
    fn from(uuid: Uuid) -> Self {
        uuid.to_string()
    }
}

impl AsRef<[u8]> for Uuid {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// A [`Uuid`] formatted as 32 lowercase hex digits, from [`Uuid::simple`].
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct Simple(Uuid);

impl fmt::Display for Simple {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut buffer = [0_u8; 32];
        for (pair, byte) in buffer.as_chunks_mut::<2>().0.iter_mut().zip(self.0 .0) {
            *pair = [
                LOWER[usize::from(byte >> 4)],
                LOWER[usize::from(byte & 0x0f)],
            ];
        }
        f.write_str(std::str::from_utf8(&buffer).expect("hex digits are ASCII"))
    }
}

/// Why a string or byte slice is not a UUID. The messages are the ones the
/// `uuid` crate wrote, because API errors and logs show them.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Error(ErrorKind);

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
enum ErrorKind {
    Char { character: char, index: usize },
    ByteLength { len: usize },
    GroupCount { count: usize },
    GroupLength { group: usize, len: usize },
    Length { len: usize },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            ErrorKind::Char { character, index } => {
                write!(f, "invalid character: found `{character}` at {index}")
            }
            ErrorKind::ByteLength { len } => {
                write!(f, "invalid length: expected 16 bytes, found {len}")
            }
            ErrorKind::GroupCount { count } => {
                write!(f, "invalid group count: expected 5, found {count}")
            }
            ErrorKind::GroupLength { group, len } => {
                let expected = GROUP_LENGTHS[group];
                write!(
                    f,
                    "invalid group length in group {group}: expected {expected}, found {len}"
                )
            }
            ErrorKind::Length { len } => write!(f, "invalid length: found {len}"),
        }
    }
}

impl std::error::Error for Error {}

const GROUP_LENGTHS: [usize; 5] = [8, 4, 4, 4, 12];
/// Where each group of the hyphenated form starts.
const GROUP_STARTS: [usize; 5] = [0, 9, 14, 19, 24];
const URN_PREFIX: &[u8; 9] = b"urn:uuid:";

/// The bytes of a well-formed UUID string, or `None`.
fn parse(input: &str) -> Option<[u8; 16]> {
    let bytes = input.as_bytes();
    match bytes.len() {
        32 => decode_hex(bytes.iter().copied()),
        36 => parse_hyphenated(bytes),
        38 if bytes[0] == b'{' && bytes[37] == b'}' => parse_hyphenated(&bytes[1..37]),
        45 if bytes[..9].eq_ignore_ascii_case(URN_PREFIX) => parse_hyphenated(&bytes[9..]),
        _ => None,
    }
}

/// 36 bytes with hyphens at 8, 13, 18 and 23 and hex digits elsewhere.
fn parse_hyphenated(bytes: &[u8]) -> Option<[u8; 16]> {
    if bytes.len() != 36 || [8, 13, 18, 23].iter().any(|&at| bytes[at] != b'-') {
        return None;
    }
    decode_hex(
        bytes
            .iter()
            .enumerate()
            .filter(|(at, _)| !matches!(at, 8 | 13 | 18 | 23))
            .map(|(_, &byte)| byte),
    )
}

/// Exactly 32 hex digits, either case.
fn decode_hex(mut digits: impl Iterator<Item = u8>) -> Option<[u8; 16]> {
    let mut out = [0_u8; 16];
    for byte in &mut out {
        let high = hex_value(digits.next()?)?;
        let low = hex_value(digits.next()?)?;
        *byte = (high << 4) | low;
    }
    digits.next().is_none().then_some(out)
}

fn hex_value(digit: u8) -> Option<u8> {
    match digit {
        b'0'..=b'9' => Some(digit - b'0'),
        b'a'..=b'f' => Some(digit - b'a' + 10),
        b'A'..=b'F' => Some(digit - b'A' + 10),
        _ => None,
    }
}

/// The shape `uuid` expected when it rejected the input. It reports
/// positions relative to the part it was parsing at the time, so a bad
/// digit inside a 38-character braced or 45-character URN form is counted
/// from just after the `{` or `urn:uuid:`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Any,
    Hyphenated,
    Braced,
    Urn,
}

/// The error for an input [`parse`] rejected, as `uuid` 1.x words it.
fn diagnose(input: &str) -> Error {
    let bytes = input.as_bytes();
    // Which part was being parsed when the fast path failed.
    let (part, requested) = match bytes.len() {
        36 => (input, Shape::Hyphenated),
        38 if bytes[0] == b'{' && bytes[37] == b'}' => (&input[1..37], Shape::Hyphenated),
        45 if bytes[..9].eq_ignore_ascii_case(URN_PREFIX) => (&input[9..], Shape::Hyphenated),
        _ => (input, Shape::Any),
    };
    if part.is_empty() || part.len() > 45 {
        return Error(ErrorKind::Length { len: part.len() });
    }
    let part_bytes = part.as_bytes();
    let (start, end, mut shape) = if requested == Shape::Any
        && part_bytes.len() >= 2
        && part_bytes[0] == b'{'
        && part_bytes[part_bytes.len() - 1] == b'}'
    {
        (1, part.len() - 1, Shape::Braced)
    } else if requested == Shape::Any
        && part_bytes.len() >= 9
        && part_bytes[..9].eq_ignore_ascii_case(URN_PREFIX)
    {
        (9, part.len(), Shape::Urn)
    } else {
        (0, part.len(), requested)
    };

    let mut hyphens = 0;
    let mut group_ends = [0_usize; 4];
    for (index, character) in part[start..end].char_indices() {
        if character.is_ascii_hexdigit() {
            continue;
        }
        if character != '-' {
            return Error(ErrorKind::Char {
                character,
                index: index + start,
            });
        }
        if shape == Shape::Any {
            shape = Shape::Hyphenated;
        }
        if hyphens < 4 {
            group_ends[hyphens] = index;
        }
        hyphens += 1;
    }

    if shape == Shape::Any {
        // Every character was a hex digit, so only the length can be wrong.
        return Error(ErrorKind::Length { len: part.len() });
    }
    if hyphens != 4 {
        return Error(ErrorKind::GroupCount { count: hyphens + 1 });
    }
    for group in 0..4 {
        if group_ends[group] != GROUP_STARTS[group + 1] - 1 {
            return Error(ErrorKind::GroupLength {
                group,
                len: group_ends[group] - GROUP_STARTS[group],
            });
        }
    }
    Error(ErrorKind::GroupLength {
        group: 4,
        len: (end - start) - GROUP_STARTS[4],
    })
}

impl serde::Serialize for Uuid {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if serializer.is_human_readable() {
            serializer.serialize_str(self.encode_hyphenated(&mut [0; 36], false))
        } else {
            serializer.serialize_bytes(&self.0)
        }
    }
}

impl<'de> serde::Deserialize<'de> for Uuid {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        if deserializer.is_human_readable() {
            deserializer.deserialize_str(TextVisitor)
        } else {
            deserializer.deserialize_bytes(BytesVisitor)
        }
    }
}

fn parse_error<E: serde::de::Error>(error: Error) -> E {
    E::custom(format_args!("UUID parsing failed: {error}"))
}

/// Human-readable formats: the string, or (as `uuid` allowed) 16 bytes.
struct TextVisitor;

impl<'de> serde::de::Visitor<'de> for TextVisitor {
    type Value = Uuid;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a formatted UUID string")
    }

    fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<Uuid, E> {
        Uuid::parse_str(value).map_err(parse_error)
    }

    fn visit_bytes<E: serde::de::Error>(self, value: &[u8]) -> Result<Uuid, E> {
        Uuid::from_slice(value).map_err(parse_error)
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, seq: A) -> Result<Uuid, A::Error> {
        BytesVisitor.visit_seq(seq)
    }
}

/// Binary formats: 16 bytes, or a sequence of 16 byte values.
struct BytesVisitor;

impl<'de> serde::de::Visitor<'de> for BytesVisitor {
    type Value = Uuid;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a 16 byte array")
    }

    fn visit_bytes<E: serde::de::Error>(self, value: &[u8]) -> Result<Uuid, E> {
        Uuid::from_slice(value).map_err(parse_error)
    }

    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Uuid, A::Error> {
        let mut bytes = [0_u8; 16];
        let mut count = 0;
        for byte in &mut bytes {
            let Some(value) = seq.next_element()? else {
                break;
            };
            *byte = value;
            count += 1;
        }
        while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {
            count += 1;
        }
        if count != 16 {
            return Err(serde::de::Error::invalid_length(count, &self));
        }
        Ok(Uuid(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "67e55044-10b1-426f-9247-bb680e5fe0c8";

    #[test]
    fn formats_round_trip() {
        let id = Uuid::parse_str(TEXT).unwrap();
        assert_eq!(id.to_string(), TEXT);
        assert_eq!(format!("{id:?}"), TEXT);
        assert_eq!(format!("{id:X}"), TEXT.to_uppercase());
        assert_eq!(format!("{:>40}", id), TEXT, "flags are ignored");
        assert_eq!(id.simple().to_string(), TEXT.replace('-', ""));
        assert_eq!(id.as_u128(), 0x67e5_5044_10b1_426f_9247_bb68_0e5f_e0c8);
        assert_eq!(Uuid::from_u128(id.as_u128()), id);
        assert_eq!(id.get_version_num(), 4);
        assert_eq!(String::from(id), TEXT);
    }

    #[test]
    fn parses_every_accepted_form() {
        let id = Uuid::parse_str(TEXT).unwrap();
        for form in [
            TEXT.to_string(),
            TEXT.to_uppercase(),
            TEXT.replace('-', ""),
            format!("{{{TEXT}}}"),
            format!("urn:uuid:{TEXT}"),
            format!("URN:UUID:{TEXT}"),
        ] {
            assert_eq!(Uuid::parse_str(&form).unwrap(), id, "{form}");
        }
    }

    #[test]
    fn rejects_with_uuid_crate_messages() {
        let cases = [
            ("", "invalid length: found 0"),
            (
                "67e5504410b1426f9247bb680e5fe0c",
                "invalid length: found 31",
            ),
            (
                "67e55044-10b1-426f-9247-bb680e5fe0cg",
                "invalid character: found `g` at 35",
            ),
            (
                "{67e55044-10b1-426f-9247-bb680e5fe0cg}",
                "invalid character: found `g` at 35",
            ),
            (
                "67e55044-10b1-426f-9247bb680e5fe0c8",
                "invalid group count: expected 5, found 4",
            ),
            (
                "67e5504-410b1-426f-9247-bb680e5fe0c8",
                "invalid group length in group 0: expected 8, found 7",
            ),
            ("{67e55044}", "invalid group count: expected 5, found 1"),
            ("urn:uuid:x", "invalid character: found `x` at 9"),
            (
                "{67e55044-10b1-426f-9247-bb680e5fe0c8",
                "invalid character: found `{` at 0",
            ),
        ];
        for (input, message) in cases {
            assert_eq!(
                Uuid::parse_str(input).unwrap_err().to_string(),
                message,
                "{input}"
            );
        }
        assert_eq!(
            Uuid::from_slice(&[0; 3]).unwrap_err().to_string(),
            "invalid length: expected 16 bytes, found 3"
        );
    }

    #[test]
    fn v4_sets_version_and_variant() {
        let a = Uuid::new_v4();
        assert_eq!(a.get_version_num(), 4);
        assert_eq!(a.as_bytes()[8] & 0xc0, 0x80);
        assert_ne!(a, Uuid::new_v4());
    }

    #[test]
    fn serde_text_and_errors() {
        let id = Uuid::parse_str(TEXT).unwrap();
        assert_eq!(serde_json::to_string(&id).unwrap(), format!("\"{TEXT}\""));
        assert_eq!(
            serde_json::from_str::<Uuid>(&format!("\"{TEXT}\"")).unwrap(),
            id
        );
        let error = serde_json::from_str::<Uuid>("\"0123\"")
            .unwrap_err()
            .to_string();
        assert!(
            error.starts_with("UUID parsing failed: invalid length: found 4"),
            "{error}"
        );
        // Like uuid: a human-readable format asks for a string, so a JSON
        // array of the 16 bytes is refused.
        let bytes: Vec<u8> = id.as_bytes().to_vec();
        let error = serde_json::from_value::<Uuid>(serde_json::json!(bytes))
            .unwrap_err()
            .to_string();
        assert_eq!(
            error,
            "invalid type: sequence, expected a formatted UUID string"
        );
    }

    #[test]
    fn nil_and_default() {
        assert!(Uuid::nil().is_nil());
        assert_eq!(Uuid::default(), Uuid::nil());
        assert_eq!(
            Uuid::nil().to_string(),
            "00000000-0000-0000-0000-000000000000"
        );
    }
}
