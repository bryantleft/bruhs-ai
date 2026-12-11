//! Property-based tests for the BRUHSBAK encrypted container format:
//! header fuzzing, roundtrip bijection, chunk-boundary streaming, tamper
//! detection at every byte offset, and truncation/trailing-byte rejection.

use std::io::{Read, Write};

use bruhs_backup::{
    seal, unseal, Decryptor, Encryptor, FormatError, Header, Kdf, KdfParams, Key, Kind, Secret,
    HEADER_LEN,
};
use proptest::prelude::*;

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 128,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    /// Arbitrary 64-byte inputs never panic `Header::parse`, and any accepted
    /// header round-trips through `to_bytes()` byte-for-byte.
    #[test]
    fn prop_header_parse_never_panics_and_roundtrips(raw in prop::array::uniform32(any::<u8>()), tail in prop::array::uniform32(any::<u8>())) {
        let mut bytes = [0u8; HEADER_LEN];
        bytes[..32].copy_from_slice(&raw);
        bytes[32..].copy_from_slice(&tail);
        if let Ok(header) = Header::parse(&bytes) {
            prop_assert_eq!(header.to_bytes(), bytes);
        }
    }

    /// Valid headers for every `Kind` round-trip through `to_bytes`/`parse`
    /// identically, and flipping any single byte either fails validation or
    /// changes the parsed header.
    #[test]
    fn prop_valid_header_roundtrip_and_bitflip_sensitivity(
        kind_idx in 0usize..3,
        random in prop::collection::vec(any::<u8>(), 23..=23),
        chunk_bytes in 65_536u32..=8_388_608u32,
        flip_idx in 0usize..HEADER_LEN,
        flip_bit in 0u8..8u8,
    ) {
        let random: [u8; 23] = random.try_into().expect("23 bytes");
        let (kind, kdf) = match kind_idx {
            0 => (Kind::Full, Kdf::Argon2id(KdfParams::FLOOR)),
            1 => (Kind::WebPart, Kdf::Argon2id(KdfParams::FLOOR)),
            _ => (Kind::Sealed, Kdf::RawKey),
        };
        let mut header = Header::new(kind, kdf, random);
        header.chunk_bytes = chunk_bytes;
        let encoded = header.to_bytes();
        let parsed = Header::parse(&encoded).expect("valid header");
        prop_assert_eq!(&parsed, &header);

        let mut mutated = encoded;
        mutated[flip_idx] ^= 1u8 << flip_bit;
        if let Ok(other) = Header::parse(&mutated) {
            prop_assert_ne!(&other, &header);
        }
    }

    /// `seal` / `unseal` roundtrips arbitrary payloads with random keys, and
    /// rejects any single-bit flip, truncation, or trailing byte.
    #[test]
    fn prop_seal_unseal_roundtrip_and_tamper_rejection(
        payload in prop::collection::vec(any::<u8>(), 0..4096),
        key_bytes in prop::array::uniform32(any::<u8>()),
        random in prop::collection::vec(any::<u8>(), 23..=23),
        flip_pos_seed in any::<usize>(),
        flip_bit in 0u8..8u8,
        trailing in any::<u8>(),
    ) {
        let random: [u8; 23] = random.try_into().expect("23 bytes");
        let key = Key::from_bytes(key_bytes);
        let blob = seal(&payload, &key, random);
        let opened = unseal(&blob, &key).expect("unseal");
        prop_assert_eq!(opened.as_slice(), payload.as_slice());

        // Single-bit flip anywhere in header or ciphertext MUST fail.
        let mut flipped = blob.clone();
        let idx = flip_pos_seed % flipped.len();
        flipped[idx] ^= 1u8 << flip_bit;
        prop_assert!(unseal(&flipped, &key).is_err(), "bit flip at {idx} must fail");

        // Truncating by at least 1 byte MUST fail.
        let cut = flip_pos_seed % blob.len();
        prop_assert!(unseal(&blob[..cut], &key).is_err(), "truncation to {cut} must fail");

        // Appending a trailing byte MUST fail.
        let mut extended = blob;
        extended.push(trailing);
        prop_assert!(unseal(&extended, &key).is_err(), "trailing byte must fail");
    }

    /// Streaming `Encryptor` + `Decryptor` across multi-chunk boundaries
    /// (64 KiB chunks) round-trips arbitrary payloads and write/read chunk sizes.
    #[test]
    fn prop_stream_encrypt_decrypt_multi_chunk(
        seed in any::<u8>(),
        len in 0usize..140_000,
        write_step in 1usize..4096,
        read_step in 1usize..4096,
        key_bytes in prop::array::uniform32(any::<u8>()),
        random in prop::collection::vec(any::<u8>(), 23..=23),
    ) {
        let payload: Vec<u8> = (0..len)
            .map(|i| seed.wrapping_add(u8::try_from(i % 251).expect("mod 251 fits in u8")))
            .collect();
        let random: [u8; 23] = random.try_into().expect("23 bytes");
        let mut header = Header::new(Kind::Sealed, Kdf::RawKey, random);
        header.chunk_bytes = 65_536;
        let key = Key::from_bytes(key_bytes);

        let mut enc = Encryptor::new(Vec::new(), &header, &key).expect("encryptor");
        for piece in payload.chunks(write_step) {
            enc.write_all(piece).expect("write");
        }
        let blob = enc.finish().expect("finish");

        let mut dec = Decryptor::open(blob.as_slice(), Secret::Key(&key), Kind::Sealed)
            .expect("open");
        let mut out = Vec::new();
        let mut buf = vec![0u8; read_step];
        loop {
            let n = dec.read(&mut buf).expect("read");
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buf[..n]);
        }
        dec.finish().expect("finish decrypt");
        prop_assert_eq!(out, payload);

        // Wrong expected kind fails before reading payload.
        let wrong_kind = Decryptor::open(blob.as_slice(), Secret::Key(&key), Kind::Full);
        prop_assert!(matches!(wrong_kind, Err(FormatError::NotABackup)));
    }
}
