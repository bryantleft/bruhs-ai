//! The embedded IANA tz database (`data/tzdb.bin`, written by
//! `scripts/update-tzdata.sh`), indexed on first use and parsed one zone at
//! a time.

use std::sync::OnceLock;

use super::tzif::Rules;

/// The IANA release `data/tzdb.bin` was compiled from.
pub const TZDATA_VERSION: &str = "2025b";

static DATA: &[u8] = include_bytes!("../../data/tzdb.bin");

struct Index {
    version: &'static str,
    /// `(name, blob)` sorted by name.
    names: Vec<(&'static str, usize)>,
    blobs: Vec<&'static [u8]>,
    /// Parsed rules per blob, filled on first use and kept for the process.
    rules: Vec<OnceLock<Option<Rules>>>,
}

struct Bytes {
    rest: &'static [u8],
}

impl Bytes {
    fn take(&mut self, len: usize) -> Option<&'static [u8]> {
        if self.rest.len() < len {
            return None;
        }
        let (head, rest) = self.rest.split_at(len);
        self.rest = rest;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(*self.take(1)?.first()?)
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn text(&mut self) -> Option<&'static str> {
        let len = usize::from(self.u8()?);
        core::str::from_utf8(self.take(len)?).ok()
    }
}

fn read_index() -> Option<Index> {
    let mut bytes = Bytes { rest: DATA };
    if bytes.take(4)? != b"BRTZ" || bytes.u8()? != 1 {
        return None;
    }
    let version = bytes.text()?;
    let name_count = usize::from(bytes.u16()?);
    let mut names = Vec::with_capacity(name_count);
    for _ in 0..name_count {
        let name = bytes.text()?;
        names.push((name, usize::from(bytes.u16()?)));
    }
    let blob_count = usize::from(bytes.u16()?);
    let mut blobs = Vec::with_capacity(blob_count);
    for _ in 0..blob_count {
        let len = usize::try_from(bytes.u32()?).ok()?;
        blobs.push(bytes.take(len)?);
    }
    if names.iter().any(|(_, blob)| *blob >= blob_count)
        || names.windows(2).any(|pair| pair[0].0 >= pair[1].0)
    {
        return None;
    }
    Some(Index {
        version,
        names,
        rules: (0..blob_count).map(|_| OnceLock::new()).collect(),
        blobs,
    })
}

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        read_index().unwrap_or_else(|| panic!("bruhs-time: data/tzdb.bin is malformed"))
    })
}

/// The canonical spelling of `name` and its rules, when the database has
/// the zone. Names match exactly, as the IANA spells them.
pub(crate) fn lookup(name: &str) -> Option<(&'static str, &'static Rules)> {
    let index = index();
    let at = index
        .names
        .binary_search_by(|(known, _)| (*known).cmp(name))
        .ok()?;
    let (name, blob) = index.names[at];
    let rules = index.rules[blob]
        .get_or_init(|| Rules::from_tzif(index.blobs[blob]))
        .as_ref()?;
    Some((name, rules))
}

/// Every zone and link name in the database, sorted.
pub fn zone_names() -> impl Iterator<Item = &'static str> {
    index().names.iter().map(|(name, _)| *name)
}

/// The release recorded inside the data file.
pub(crate) fn data_version() -> &'static str {
    index().version
}
