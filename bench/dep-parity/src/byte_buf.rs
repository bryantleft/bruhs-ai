//! Parity: `bruhs_models::byte_buf` against `serde_bytes` 0.11.19 for a
//! `Vec<u8>` field: the serde data-model calls on serialize (recorded, so
//! formats such as serde-wasm-bindgen that tell bytes from sequences see the
//! same thing), serde_json both ways, and every visitor path on deserialize.

use std::fmt;

use serde::de::value::{
    BoolDeserializer, BorrowedBytesDeserializer, BytesDeserializer, Error as ValueError,
    MapDeserializer, SeqDeserializer, StrDeserializer, StringDeserializer, U64Deserializer,
    UnitDeserializer,
};
use serde::de::IntoDeserializer;
use serde::ser::{self, Impossible, Serialize, Serializer};
use serde::{Deserialize, Deserializer};

use crate::common::{Rng, Tally};

#[derive(Debug, PartialEq, serde::Serialize, Deserialize)]
struct Theirs {
    #[serde(with = "serde_bytes")]
    bytes: Vec<u8>,
}

#[derive(Debug, PartialEq, serde::Serialize, Deserialize)]
struct Ours {
    #[serde(with = "bruhs_models::byte_buf")]
    bytes: Vec<u8>,
}

/// A serializer that records which data-model method it was called with.
struct Recorder;

#[derive(Debug)]
struct RecordError(String);
impl fmt::Display for RecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for RecordError {}
impl ser::Error for RecordError {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        RecordError(msg.to_string())
    }
}

macro_rules! other {
    ($($name:ident($($ty:ty),*)),* $(,)?) => {
        $(fn $name(self, $(_: $ty),*) -> Result<String, RecordError> {
            Ok(stringify!($name).to_string())
        })*
    };
}

impl Serializer for Recorder {
    type Ok = String;
    type Error = RecordError;
    type SerializeSeq = Impossible<String, RecordError>;
    type SerializeTuple = Impossible<String, RecordError>;
    type SerializeTupleStruct = Impossible<String, RecordError>;
    type SerializeTupleVariant = Impossible<String, RecordError>;
    type SerializeMap = Impossible<String, RecordError>;
    type SerializeStruct = Impossible<String, RecordError>;
    type SerializeStructVariant = Impossible<String, RecordError>;

    fn serialize_bytes(self, v: &[u8]) -> Result<String, RecordError> {
        Ok(format!("bytes {v:?}"))
    }
    fn serialize_seq(self, len: Option<usize>) -> Result<Self::SerializeSeq, RecordError> {
        Err(RecordError(format!("seq {len:?}")))
    }
    other!(
        serialize_bool(bool),
        serialize_i8(i8),
        serialize_i16(i16),
        serialize_i32(i32),
        serialize_i64(i64),
        serialize_u8(u8),
        serialize_u16(u16),
        serialize_u32(u32),
        serialize_u64(u64),
        serialize_f32(f32),
        serialize_f64(f64),
        serialize_char(char),
        serialize_str(&str),
        serialize_none(),
        serialize_unit(),
        serialize_unit_struct(&'static str),
        serialize_unit_variant(&'static str, u32, &'static str),
    );
    fn serialize_some<T: ?Sized + Serialize>(self, _: &T) -> Result<String, RecordError> {
        Ok("some".into())
    }
    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: &T,
    ) -> Result<String, RecordError> {
        Ok("newtype_struct".into())
    }
    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: &T,
    ) -> Result<String, RecordError> {
        Ok("newtype_variant".into())
    }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, RecordError> {
        Err(RecordError("tuple".into()))
    }
    fn serialize_tuple_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleStruct, RecordError> {
        Err(RecordError("tuple_struct".into()))
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, RecordError> {
        Err(RecordError("tuple_variant".into()))
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, RecordError> {
        Err(RecordError("map".into()))
    }
    fn serialize_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStruct, RecordError> {
        Err(RecordError("struct".into()))
    }
    fn serialize_struct_variant(
        self,
        _: &'static str,
        _: u32,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStructVariant, RecordError> {
        Err(RecordError("struct_variant".into()))
    }
}

fn record<T: ?Sized + Serialize>(
    f: impl Fn(&T, Recorder) -> Result<String, RecordError>,
    v: &T,
) -> String {
    match f(v, Recorder) {
        Ok(s) => s,
        Err(e) => format!("error {e}"),
    }
}

/// Deserializes with both `with` modules from the same deserializer kind.
fn both<'de, D, F>(make: F) -> (Result<Vec<u8>, String>, Result<Vec<u8>, String>)
where
    D: Deserializer<'de, Error = ValueError>,
    F: Fn() -> D,
{
    (
        serde_bytes::deserialize::<Vec<u8>, _>(make()).map_err(|e| e.to_string()),
        bruhs_models::byte_buf::deserialize(make()).map_err(|e| e.to_string()),
    )
}

pub fn run() -> Vec<Tally> {
    let mut rng = Rng(0xb7e5);
    let mut ser = Tally::new("serde_bytes: serialize");
    let mut json = Tally::new("serde_bytes: serde_json");
    let mut de = Tally::new("serde_bytes: visitors");
    for round in 0..20_000 {
        let len = if round < 300 { round } else { rng.below(4096) };
        let bytes = rng.bytes(len);
        ser.eq(
            len,
            record(|v: &Vec<u8>, s| serde_bytes::serialize(v, s), &bytes),
            record(
                |v: &Vec<u8>, s| bruhs_models::byte_buf::serialize(v, s),
                &bytes,
            ),
        );
        let theirs = serde_json::to_string(&Theirs {
            bytes: bytes.clone(),
        })
        .unwrap();
        let ours = serde_json::to_string(&Ours {
            bytes: bytes.clone(),
        })
        .unwrap();
        json.eq(len, &theirs, &ours);
        json.eq(
            len,
            serde_json::from_str::<Theirs>(&theirs)
                .map(|t| t.bytes)
                .ok(),
            serde_json::from_str::<Ours>(&ours).map(|o| o.bytes).ok(),
        );
        // Every visitor path.
        let (t, o) = both(|| BytesDeserializer::<ValueError>::new(&bytes));
        de.eq("bytes", t, o);
        let (t, o) = both(|| BorrowedBytesDeserializer::<ValueError>::new(&bytes));
        de.eq("borrowed bytes", t, o);
        let seq: Vec<u64> = bytes.iter().map(|b| u64::from(*b)).collect();
        let (t, o) = both(|| SeqDeserializer::<_, ValueError>::new(seq.clone().into_iter()));
        de.eq("seq of u8", t, o);
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let (t, o) = both(|| StrDeserializer::<ValueError>::new(&text));
        de.eq("str", t, o);
        let (t, o) = both(|| StringDeserializer::<ValueError>::new(text.clone()));
        de.eq("string", t, o);
    }
    // Inputs both must reject (or accept) alike.
    let cases: Vec<(&str, Vec<u64>)> = vec![
        ("256", vec![1, 256]),
        ("huge", vec![u64::MAX]),
        ("edge", vec![0, 255]),
        ("empty", vec![]),
    ];
    for (label, seq) in cases {
        let (t, o) = both(|| SeqDeserializer::<_, ValueError>::new(seq.clone().into_iter()));
        de.eq(label, t, o);
    }
    let (t, o) = both(|| U64Deserializer::<ValueError>::new(7));
    de.eq("u64", t, o);
    let (t, o) = both(|| BoolDeserializer::<ValueError>::new(true));
    de.eq("bool", t, o);
    let (t, o) = both(UnitDeserializer::<ValueError>::new);
    de.eq("unit", t, o);
    let (t, o) = both(|| MapDeserializer::<_, ValueError>::new(vec![("a", 1u8)].into_iter()));
    de.eq("map", t, o);
    let (t, o) = both(|| "x".into_deserializer());
    de.eq("into_deserializer str", t, o);
    for text in [
        r#"{"bytes":[1,2,256]}"#,
        r#"{"bytes":[-1]}"#,
        r#"{"bytes":[1.0]}"#,
        r#"{"bytes":"héllo"}"#,
        r#"{"bytes":null}"#,
        r#"{"bytes":{}}"#,
        r#"{"bytes":[]}"#,
        r#"{"bytes":"\u0000"}"#,
        r#"{}"#,
    ] {
        json.eq(
            text,
            serde_json::from_str::<Theirs>(text)
                .map(|t| t.bytes)
                .map_err(|e| e.to_string()),
            serde_json::from_str::<Ours>(text)
                .map(|o| o.bytes)
                .map_err(|e| e.to_string()),
        );
    }
    vec![ser, json, de]
}
