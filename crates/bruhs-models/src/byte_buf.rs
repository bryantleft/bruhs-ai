//! Serde `with` module for `Vec<u8>` fields that should be bytes, not a
//! sequence of numbers: `#[serde(with = "crate::byte_buf")]`.
//!
//! Replaces `serde_bytes` (0.11) for `Vec<u8>` with the same data-model
//! calls: it serializes with `serialize_bytes`, and deserializes with
//! `deserialize_byte_buf`, accepting bytes, a byte buffer, a string (its
//! UTF-8 bytes) or a sequence of `u8` (the plain arrays older records hold).

use std::fmt;

use serde::de::{Error, SeqAccess, Visitor};
use serde::{Deserializer, Serializer};

/// Writes the bytes as one byte string.
pub fn serialize<T, S>(bytes: &T, serializer: S) -> Result<S::Ok, S::Error>
where
    T: AsRef<[u8]> + ?Sized,
    S: Serializer,
{
    serializer.serialize_bytes(bytes.as_ref())
}

/// Reads bytes, a string or a sequence of `u8`.
pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<u8>, D::Error> {
    deserializer.deserialize_byte_buf(ByteBufVisitor)
}

struct ByteBufVisitor;

impl<'de> Visitor<'de> for ByteBufVisitor {
    type Value = Vec<u8>;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("byte array")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<u8>, A::Error> {
        // The hint comes from the input: cap it rather than trust it.
        let mut bytes = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(4096));
        while let Some(byte) = seq.next_element::<u8>()? {
            bytes.push(byte);
        }
        Ok(bytes)
    }

    fn visit_bytes<E: Error>(self, bytes: &[u8]) -> Result<Vec<u8>, E> {
        Ok(bytes.to_vec())
    }

    fn visit_byte_buf<E: Error>(self, bytes: Vec<u8>) -> Result<Vec<u8>, E> {
        Ok(bytes)
    }

    fn visit_str<E: Error>(self, text: &str) -> Result<Vec<u8>, E> {
        Ok(text.as_bytes().to_vec())
    }

    fn visit_string<E: Error>(self, text: String) -> Result<Vec<u8>, E> {
        Ok(text.into_bytes())
    }
}

#[cfg(test)]
mod tests {
    use serde::{Deserialize, Serialize};

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Blob {
        #[serde(with = "super")]
        bytes: Vec<u8>,
    }

    #[test]
    fn json_round_trips_and_reads_legacy_forms() {
        let blob = Blob {
            bytes: vec![0, 1, 254, 255],
        };
        let json = serde_json::to_string(&blob).unwrap();
        // serde_json writes bytes as an array of numbers.
        assert_eq!(json, r#"{"bytes":[0,1,254,255]}"#);
        assert_eq!(serde_json::from_str::<Blob>(&json).unwrap(), blob);
        let text: Blob = serde_json::from_str(r#"{"bytes":"hé"}"#).unwrap();
        assert_eq!(text.bytes, "hé".as_bytes());
        assert!(serde_json::from_str::<Blob>(r#"{"bytes":[256]}"#).is_err());
        assert!(serde_json::from_str::<Blob>(r#"{"bytes":[-1]}"#).is_err());
        assert!(serde_json::from_str::<Blob>(r#"{"bytes":{}}"#).is_err());
        let empty: Blob = serde_json::from_str(r#"{"bytes":[]}"#).unwrap();
        assert!(empty.bytes.is_empty());
    }
}
