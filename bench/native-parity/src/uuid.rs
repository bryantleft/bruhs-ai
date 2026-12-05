//! uuid 1.29.3 against `bruhs_models::Uuid`: parsing (accept, reject and
//! the error text), every text form, serde in JSON and in a binary format,
//! ordering, hashing, v4 bit layout and v5.

use crate::common::{Rng, Tally};
use bruhs_models::Uuid as Ours;
use sha1::{Digest, Sha1};
use std::hash::{DefaultHasher, Hash, Hasher};
use uuid::Uuid as Theirs;

const HEX: &[u8] = b"0123456789abcdefABCDEF";
const NOISE: &[&str] = &[
    "-",
    "{",
    "}",
    "g",
    "G",
    " ",
    "x",
    ":",
    "urn:uuid:",
    "URN:",
    "é",
    "😀",
    "\u{0}",
    "0",
    "f",
    "--",
];

fn hex_string(rng: &mut Rng, len: usize) -> String {
    (0..len).map(|_| char::from(*rng.pick(HEX))).collect()
}

/// A valid UUID string in a random form and case, possibly mutated.
fn candidate(rng: &mut Rng) -> String {
    let bytes: [u8; 16] = rng.bytes(16).try_into().unwrap();
    let id = Theirs::from_bytes(bytes);
    let mut text = match rng.below(6) {
        0 => id.simple().to_string(),
        1 => id.hyphenated().to_string(),
        2 => id.braced().to_string(),
        3 => id.urn().to_string(),
        4 => format!("UrN:UuId:{}", id.hyphenated()),
        _ => {
            let len = rng.below(50);
            hex_string(rng, len)
        }
    };
    if rng.chance(50) {
        text = text.to_uppercase();
    }
    // Mutate: replace, insert or delete characters, or move a hyphen.
    for _ in 0..rng.below(3) {
        let chars: Vec<char> = text.chars().collect();
        let at = if chars.is_empty() {
            0
        } else {
            rng.below(chars.len())
        };
        let noise = *rng.pick(NOISE);
        let mut out: String = chars[..at].iter().collect();
        match rng.below(3) {
            0 => {
                out.push_str(noise);
                out.extend(chars.iter().skip(at + 1));
            }
            1 => {
                out.push_str(noise);
                out.extend(chars.iter().skip(at));
            }
            _ => out.extend(chars.iter().skip(at + 1)),
        }
        text = out;
    }
    text
}

fn sip<T: Hash>(value: &T) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

pub fn run() -> Vec<Tally> {
    let mut parse = Tally::new("parse_str/FromStr: accept + value + error text");
    let mut forms = Tally::new("Display/Debug/{:x}/{:X}/simple/to_string/as_u128");
    let mut json = Tally::new("serde_json: serialize + deserialize (+ error text)");
    let mut binary = Tally::new("bincode (non-human-readable): bytes + errors");
    let mut order = Tally::new("Ord/Eq/Hash (SipHash-1-3 zero keys)");
    let mut v4 = Tally::new("new_v4: version/variant bits, distinct");
    let mut v5 = Tally::new("v5 via sha1 + from_sha1_name_hash vs new_v5");
    let mut gen = Rng(0x0001_0bad_cafe);
    let mut accepted = 0_u64;
    let mut messages = std::collections::BTreeSet::new();

    for _ in 0..2_000_000 {
        let text = candidate(&mut gen);
        let theirs = Theirs::parse_str(&text)
            .map(|u| *u.as_bytes())
            .map_err(|e| e.to_string());
        let ours = Ours::parse_str(&text)
            .map(|u| *u.as_bytes())
            .map_err(|e| e.to_string());
        let try_ours = Ours::try_parse(&text)
            .map(|u| *u.as_bytes())
            .map_err(|e| e.to_string());
        let from_str = text
            .parse::<Ours>()
            .map(|u| *u.as_bytes())
            .map_err(|e| e.to_string());
        match &theirs {
            Ok(_) => accepted += 1,
            Err(message) => {
                messages.insert(message.clone());
            }
        }
        parse.check(
            theirs == ours && ours == try_ours && ours == from_str,
            || format!("{text:?}: original {theirs:?}, ours {ours:?}"),
        );

        let json_text = serde_json::to_string(&text).unwrap();
        let theirs = serde_json::from_str::<Theirs>(&json_text)
            .map(|u| *u.as_bytes())
            .map_err(|e| e.to_string());
        let ours = serde_json::from_str::<Ours>(&json_text)
            .map(|u| *u.as_bytes())
            .map_err(|e| e.to_string());
        json.eq(&text, theirs, ours);
    }

    for _ in 0..500_000 {
        let raw: [u8; 16] = gen.bytes(16).try_into().unwrap();
        let a = Theirs::from_bytes(raw);
        let b = Ours::from_bytes(raw);
        let theirs = (
            a.to_string(),
            format!("{a:?}"),
            format!("{a:x}"),
            format!("{a:X}"),
            a.simple().to_string(),
            format!("{:>50}|{:<3}", a, a.simple()),
            a.as_u128(),
            a.get_version_num(),
            a.is_nil(),
            String::from(a),
        );
        let ours = (
            b.to_string(),
            format!("{b:?}"),
            format!("{b:x}"),
            format!("{b:X}"),
            b.simple().to_string(),
            format!("{:>50}|{:<3}", b, b.simple()),
            b.as_u128(),
            b.get_version_num(),
            b.is_nil(),
            String::from(b),
        );
        forms.eq(raw, theirs, ours);
        forms.eq(
            raw,
            Theirs::from_u128(a.as_u128()).as_bytes(),
            Ours::from_u128(b.as_u128()).as_bytes(),
        );

        let theirs = serde_json::to_string(&a).unwrap();
        let ours = serde_json::to_string(&b).unwrap();
        json.eq(raw, theirs, ours);
        let as_seq = serde_json::to_string(&raw.to_vec()).unwrap();
        json.eq(
            &as_seq,
            serde_json::from_str::<Theirs>(&as_seq)
                .map(|u| u.into_bytes())
                .map_err(|e| e.to_string()),
            serde_json::from_str::<Ours>(&as_seq)
                .map(|u| u.into_bytes())
                .map_err(|e| e.to_string()),
        );
        let as_value = serde_json::json!(raw.to_vec());
        json.eq(
            &as_seq,
            serde_json::from_value::<Theirs>(as_value.clone())
                .map(|u| u.into_bytes())
                .map_err(|e| e.to_string()),
            serde_json::from_value::<Ours>(as_value)
                .map(|u| u.into_bytes())
                .map_err(|e| e.to_string()),
        );

        let theirs = bincode::serialize(&a).unwrap();
        let ours = bincode::serialize(&b).unwrap();
        binary.eq(raw, &theirs, &ours);
        binary.eq(
            raw,
            bincode::deserialize::<Theirs>(&theirs)
                .map(|u| u.into_bytes())
                .map_err(|e| e.to_string()),
            bincode::deserialize::<Ours>(&ours)
                .map(|u| u.into_bytes())
                .map_err(|e| e.to_string()),
        );

        let other: [u8; 16] = if gen.chance(20) {
            raw
        } else {
            gen.bytes(16).try_into().unwrap()
        };
        let (c, d) = (Theirs::from_bytes(other), Ours::from_bytes(other));
        order.eq(
            (raw, other),
            (a.cmp(&c), a == c, sip(&a), sip(&c)),
            (b.cmp(&d), b == d, sip(&b), sip(&d)),
        );

        // v5: the caller hashes namespace ‖ name with SHA-1.
        let name_len = gen.below(40);
        let name = gen.bytes(name_len);
        let theirs = Theirs::new_v5(&a, &name);
        let digest = Sha1::new()
            .chain_update(b.as_bytes())
            .chain_update(&name)
            .finalize();
        let ours = Ours::from_sha1_name_hash(digest[..16].try_into().unwrap());
        v5.eq((raw, &name), theirs.into_bytes(), ours.into_bytes());
    }

    // Binary inputs of the wrong length, and byte sequences of every length.
    for len in 0..40 {
        let bytes = gen.bytes(len);
        let encoded = bincode::serialize(&serde_bytes_like(&bytes)).unwrap();
        binary.eq(
            len,
            bincode::deserialize::<Theirs>(&encoded)
                .map(|u| u.into_bytes())
                .map_err(|e| e.to_string()),
            bincode::deserialize::<Ours>(&encoded)
                .map(|u| u.into_bytes())
                .map_err(|e| e.to_string()),
        );
        let seq = serde_json::to_string(&bytes).unwrap();
        json.eq(
            &seq,
            serde_json::from_str::<Theirs>(&seq)
                .map(|u| u.into_bytes())
                .map_err(|e| e.to_string()),
            serde_json::from_str::<Ours>(&seq)
                .map(|u| u.into_bytes())
                .map_err(|e| e.to_string()),
        );
        let slice_theirs = Theirs::from_slice(&bytes)
            .map(|u| u.into_bytes())
            .map_err(|e| e.to_string());
        let slice_ours = Ours::from_slice(&bytes)
            .map(|u| u.into_bytes())
            .map_err(|e| e.to_string());
        parse.eq(("from_slice", len), slice_theirs, slice_ours);
    }
    for value in ["3", "null", "{}", "true", "\"\"", "[1,2]"] {
        json.eq(
            value,
            serde_json::from_str::<Theirs>(value)
                .map(|u| u.into_bytes())
                .map_err(|e| e.to_string()),
            serde_json::from_str::<Ours>(value)
                .map(|u| u.into_bytes())
                .map_err(|e| e.to_string()),
        );
    }

    parse.notes.push(format!(
        "{accepted} of 2000000 generated strings were valid UUIDs; the rejections produced {} distinct messages across kinds {:?}",
        messages.len(),
        messages
            .iter()
            .map(|m| m.split(':').next().unwrap_or(""))
            .collect::<std::collections::BTreeSet<_>>()
    ));
    let mut seen = std::collections::HashSet::new();
    for _ in 0..200_000 {
        let id = Ours::new_v4();
        let theirs = Theirs::from_bytes(id.into_bytes());
        v4.check(
            theirs.get_version() == Some(uuid::Version::Random)
                && theirs.get_variant() == uuid::Variant::RFC4122
                && seen.insert(id),
            || format!("{id}"),
        );
    }

    eprintln!(
        "golden: v5(credits NAMESPACE, \"identity:credit\") = {}",
        Theirs::new_v5(
            &Theirs::from_u128(0x6f1c2a9e_2d4b_4c1e_9a7f_3b8d5e0c1a42),
            b"identity:credit"
        )
    );
    vec![parse, forms, json, binary, order, v4, v5]
}

/// Serializes as serde bytes (a length-prefixed byte string in bincode).
fn serde_bytes_like(bytes: &[u8]) -> impl serde::Serialize + '_ {
    struct Bytes<'a>(&'a [u8]);
    impl serde::Serialize for Bytes<'_> {
        fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            s.serialize_bytes(self.0)
        }
    }
    Bytes(bytes)
}
