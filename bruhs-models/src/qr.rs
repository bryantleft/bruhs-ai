//! QR Code symbol encoder (ISO/IEC 18004), written for bruhs.
//!
//! Replaces `qrcodegen` 1.8.0's `QrCode::encode_text`. For every input text
//! the symbol is module-for-module identical to that crate's output, so it
//! keeps that crate's choices where the standard leaves room:
//!
//! - Mode: the whole text becomes one segment — numeric if every char is a
//!   digit, else alphanumeric if every char is in the alphanumeric set, else
//!   byte (UTF-8). Empty text has no segments and encodes as version 1.
//! - Version: the smallest of 1–40 that holds the segment. A version is
//!   skipped when the char count does not fit its count field.
//! - ECC boost: after picking the version, the level rises to Medium,
//!   Quartile, then High whenever the data still fits that level.
//! - Mask: the first of masks 0–7 with the strictly lowest penalty, scored
//!   with the format bits for that mask already drawn.
//! - Penalty: N1 = 3 + (run − 5) for each same-colour run of five or more in
//!   a row or column; N2 = 3 per 2×2 same-colour block (overlapping blocks
//!   all count); N3 = 40 per finder-like 1:1:3:1:1 dark/light pattern with
//!   four light modules on one side and at least one on the other, read
//!   from run lengths where the line is padded on both ends with a light
//!   border as wide as the symbol (a pattern meeting both conditions counts
//!   twice); N4 = 10 per full 5% step the dark share sits away from 50%.
//! - Remainder bits after the last codeword stay light before masking.

use std::fmt;

/// Error-correction level of a symbol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QrEcc {
    /// Recovers about 7% of codewords.
    Low,
    /// Recovers about 15% of codewords.
    Medium,
    /// Recovers about 25% of codewords.
    Quartile,
    /// Recovers about 30% of codewords.
    High,
}

impl QrEcc {
    const fn row(self) -> usize {
        match self {
            QrEcc::Low => 0,
            QrEcc::Medium => 1,
            QrEcc::Quartile => 2,
            QrEcc::High => 3,
        }
    }

    /// The two-bit level indicator in the format information.
    const fn indicator(self) -> u32 {
        match self {
            QrEcc::Low => 0b01,
            QrEcc::Medium => 0b00,
            QrEcc::Quartile => 0b11,
            QrEcc::High => 0b10,
        }
    }
}

/// The text does not fit a version 40 symbol at the requested level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DataTooLong;

impl fmt::Display for DataTooLong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("text is too long for a QR code")
    }
}

impl std::error::Error for DataTooLong {}

/// A finished QR Code symbol: a square grid of dark and light modules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QrCode {
    size: usize,
    version: u8,
    mask: u8,
    ecc: QrEcc,
    modules: Vec<bool>,
}

impl QrCode {
    /// Encodes `text` at the smallest version that fits, raising `ecc` when
    /// the data still fits a stronger level at that version.
    pub fn encode_text(text: &str, ecc: QrEcc) -> Result<QrCode, DataTooLong> {
        let segment = Segment::of(text);
        let version = (1..=MAX_VERSION)
            .find(|&v| segment.fits(v, ecc))
            .ok_or(DataTooLong)?;
        let used = segment.bits(version).unwrap_or(0);
        let mut ecc = ecc;
        for stronger in [QrEcc::Medium, QrEcc::Quartile, QrEcc::High] {
            if used <= data_codewords(version, stronger) * 8 {
                ecc = stronger;
            }
        }
        let data = segment.codewords(text, version, data_codewords(version, ecc));
        let stream = add_error_correction(&data, version, ecc);
        Ok(Canvas::new(version).finish(&stream, ecc))
    }

    /// Modules per side: `4 × version + 17`.
    pub fn size(&self) -> usize {
        self.size
    }

    /// True for a dark module; false for light and for any point outside the
    /// symbol.
    pub fn module(&self, x: usize, y: usize) -> bool {
        x < self.size && y < self.size && self.modules[y * self.size + x]
    }

    /// Symbol version, 1–40.
    pub fn version(&self) -> u8 {
        self.version
    }

    /// Data mask pattern applied, 0–7.
    pub fn mask(&self) -> u8 {
        self.mask
    }

    /// Error-correction level used, after any boost.
    pub fn ecc(&self) -> QrEcc {
        self.ecc
    }
}

const MAX_VERSION: u8 = 40;

/// Error-correction codewords per block, by level then version (ISO/IEC
/// 18004 Table 9). Column 0 is unused.
const ECC_PER_BLOCK: [[u8; 41]; 4] = [
    [
        0, 7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28, 28, 28,
        30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
    [
        0, 10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24, 28, 28, 26, 26, 26, 26, 28,
        28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28, 28,
    ],
    [
        0, 13, 22, 18, 26, 18, 24, 18, 22, 20, 24, 28, 26, 24, 20, 30, 24, 28, 28, 26, 30, 28, 30,
        30, 30, 30, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
    [
        0, 17, 28, 22, 16, 22, 28, 26, 26, 24, 28, 24, 28, 22, 24, 24, 30, 28, 28, 26, 28, 30, 24,
        30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    ],
];

/// Error-correction blocks, by level then version (ISO/IEC 18004 Table 9).
const BLOCKS: [[u8; 41]; 4] = [
    [
        0, 1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8, 8, 9, 9, 10, 12, 12, 12, 13,
        14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25,
    ],
    [
        0, 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10, 10, 11, 13, 14, 16, 17, 17, 18, 20, 21,
        23, 25, 26, 28, 29, 31, 33, 35, 37, 38, 40, 43, 45, 47, 49,
    ],
    [
        0, 1, 1, 2, 2, 4, 4, 6, 6, 8, 8, 8, 10, 12, 16, 12, 17, 16, 18, 21, 20, 23, 23, 25, 27, 29,
        34, 34, 35, 38, 40, 43, 45, 48, 51, 53, 56, 59, 62, 65, 68,
    ],
    [
        0, 1, 1, 2, 4, 4, 4, 5, 6, 8, 8, 11, 11, 16, 16, 18, 16, 19, 21, 25, 25, 25, 34, 30, 32,
        35, 37, 40, 42, 45, 48, 51, 54, 57, 60, 63, 66, 70, 74, 77, 81,
    ],
];

fn side(version: u8) -> usize {
    usize::from(version) * 4 + 17
}

fn ecc_per_block(version: u8, ecc: QrEcc) -> usize {
    usize::from(ECC_PER_BLOCK[ecc.row()][usize::from(version)])
}

fn block_count(version: u8, ecc: QrEcc) -> usize {
    usize::from(BLOCKS[ecc.row()][usize::from(version)])
}

/// Modules left for codewords once every function pattern is drawn.
fn raw_modules(version: u8) -> usize {
    let size = side(version);
    // Finders with separators, timing, both format copies + the dark module.
    let mut taken = 3 * 64 + 2 * (size - 16) + 31;
    if version >= 2 {
        let per_axis = usize::from(version) / 7 + 2;
        // n² − 3 alignment patterns, less the 5 timing modules each of the
        // 2(n − 2) patterns on row or column 6 already shares.
        taken += 25 * (per_axis * per_axis - 3) - 10 * (per_axis - 2);
    }
    if version >= 7 {
        taken += 36;
    }
    size * size - taken
}

fn data_codewords(version: u8, ecc: QrEcc) -> usize {
    raw_modules(version) / 8 - ecc_per_block(version, ecc) * block_count(version, ecc)
}

// ---- Segment ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Numeric,
    Alphanumeric,
    Byte,
}

const ALPHANUMERIC: &[u8; 45] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

fn alphanumeric_value(byte: u8) -> Option<u32> {
    ALPHANUMERIC
        .iter()
        .position(|&c| c == byte)
        .and_then(|i| u32::try_from(i).ok())
}

impl Mode {
    fn indicator(self) -> u32 {
        match self {
            Mode::Numeric => 0b0001,
            Mode::Alphanumeric => 0b0010,
            Mode::Byte => 0b0100,
        }
    }

    /// Width of the character count field.
    fn count_bits(self, version: u8) -> u32 {
        let tier = match version {
            1..=9 => 0,
            10..=26 => 1,
            _ => 2,
        };
        let widths = match self {
            Mode::Numeric => [10, 12, 14],
            Mode::Alphanumeric => [9, 11, 13],
            Mode::Byte => [8, 16, 16],
        };
        widths[tier]
    }

    fn payload_bits(self, len: usize) -> usize {
        match self {
            Mode::Numeric => len / 3 * 10 + [0, 4, 7][len % 3],
            Mode::Alphanumeric => len / 2 * 11 + len % 2 * 6,
            Mode::Byte => len * 8,
        }
    }
}

/// The single segment `encode_text` makes, or none for empty text.
#[derive(Clone, Copy, Debug)]
struct Segment {
    /// Mode and char count (bytes, for every mode: numeric and alphanumeric
    /// text is ASCII).
    part: Option<(Mode, usize)>,
}

impl Segment {
    fn of(text: &str) -> Segment {
        if text.is_empty() {
            return Segment { part: None };
        }
        let bytes = text.as_bytes();
        let mode = if bytes.iter().all(u8::is_ascii_digit) {
            Mode::Numeric
        } else if bytes.iter().all(|&b| alphanumeric_value(b).is_some()) {
            Mode::Alphanumeric
        } else {
            Mode::Byte
        };
        Segment {
            part: Some((mode, bytes.len())),
        }
    }

    /// Bits the segment takes at `version`, or `None` when its char count
    /// overflows that version's count field.
    fn bits(self, version: u8) -> Option<usize> {
        let Some((mode, len)) = self.part else {
            return Some(0);
        };
        let count_bits = mode.count_bits(version);
        if len >> count_bits != 0 {
            return None;
        }
        Some(4 + usize::try_from(count_bits).ok()? + mode.payload_bits(len))
    }

    fn fits(self, version: u8, ecc: QrEcc) -> bool {
        self.bits(version)
            .is_some_and(|bits| bits <= data_codewords(version, ecc) * 8)
    }

    /// Header, payload, terminator, byte padding and pad codewords, filling
    /// exactly `capacity` data codewords.
    fn codewords(self, text: &str, version: u8, capacity: usize) -> Vec<u8> {
        let mut out = BitWriter::with_capacity(capacity);
        if let Some((mode, len)) = self.part {
            out.push(mode.indicator(), 4);
            out.push(
                u32::try_from(len).unwrap_or(u32::MAX),
                mode.count_bits(version),
            );
            let bytes = text.as_bytes();
            match mode {
                Mode::Numeric => {
                    for group in bytes.chunks(3) {
                        let value = group
                            .iter()
                            .fold(0, |acc, &d| acc * 10 + u32::from(d - b'0'));
                        // 1, 2 or 3 digits take 4, 7 or 10 bits.
                        out.push(value, [0, 4, 7, 10][group.len()]);
                    }
                }
                Mode::Alphanumeric => {
                    for pair in bytes.chunks(2) {
                        let value = pair
                            .iter()
                            .fold(0, |acc, &c| acc * 45 + alphanumeric_value(c).unwrap_or(0));
                        out.push(value, if pair.len() == 2 { 11 } else { 6 });
                    }
                }
                Mode::Byte => {
                    for &b in bytes {
                        out.push(u32::from(b), 8);
                    }
                }
            }
        }
        let room = capacity * 8 - out.len;
        out.push(0, u32::try_from(room.min(4)).unwrap_or(4));
        let mut bytes = out.bytes;
        for pad in [0xEC, 0x11].into_iter().cycle() {
            if bytes.len() >= capacity {
                break;
            }
            bytes.push(pad);
        }
        bytes
    }
}

/// Big-endian bit packer; a partial last byte is zero-filled.
struct BitWriter {
    bytes: Vec<u8>,
    len: usize,
}

impl BitWriter {
    fn with_capacity(bytes: usize) -> BitWriter {
        BitWriter {
            bytes: Vec::with_capacity(bytes),
            len: 0,
        }
    }

    /// Appends the low `count` bits of `value`, most significant first.
    fn push(&mut self, value: u32, count: u32) {
        for shift in (0..count).rev() {
            if self.len.is_multiple_of(8) {
                self.bytes.push(0);
            }
            if (value >> shift) & 1 != 0 {
                if let Some(last) = self.bytes.last_mut() {
                    *last |= 0x80 >> (self.len % 8);
                }
            }
            self.len += 1;
        }
    }
}

// ---- Reed–Solomon over GF(256), polynomial x⁸ + x⁴ + x³ + x² + 1 ----

/// `EXP[i]` = αⁱ; `LOG[EXP[i]]` = i. `LOG[0]` is unused.
struct Field {
    exp: [u8; 255],
    log: [u8; 256],
}

const FIELD: Field = {
    let mut exp = [0u8; 255];
    let mut log = [0u8; 256];
    let mut value: usize = 1;
    let mut i: usize = 0;
    while i < 255 {
        exp[i] = value.to_le_bytes()[0];
        log[value] = i.to_le_bytes()[0];
        value <<= 1;
        if value & 0x100 != 0 {
            value ^= 0x11D;
        }
        i += 1;
    }
    Field { exp, log }
};

fn gf_mul(a: u8, b: u8) -> u8 {
    if a == 0 || b == 0 {
        return 0;
    }
    let sum = usize::from(FIELD.log[usize::from(a)]) + usize::from(FIELD.log[usize::from(b)]);
    FIELD.exp[sum % 255]
}

/// Generator ∏(x − αⁱ) for i in 0..degree, highest power first, without
/// its leading 1.
fn generator(degree: usize) -> Vec<u8> {
    let mut poly = Vec::with_capacity(degree + 1);
    poly.push(1u8);
    for i in 0..degree {
        let root = FIELD.exp[i % 255];
        poly.push(0);
        for j in (1..poly.len()).rev() {
            poly[j] ^= gf_mul(poly[j - 1], root);
        }
    }
    poly.remove(0);
    poly
}

/// Remainder of `data · x^degree` divided by the generator.
fn remainder(data: &[u8], generator: &[u8]) -> Vec<u8> {
    let mut rem = vec![0u8; generator.len()];
    for &byte in data {
        let factor = byte ^ rem[0];
        rem.copy_within(1.., 0);
        if let Some(last) = rem.last_mut() {
            *last = 0;
        }
        if factor != 0 {
            for (r, &g) in rem.iter_mut().zip(generator) {
                *r ^= gf_mul(g, factor);
            }
        }
    }
    rem
}

/// Splits data into blocks, appends each block's ECC, and interleaves them.
fn add_error_correction(data: &[u8], version: u8, ecc: QrEcc) -> Vec<u8> {
    let blocks = block_count(version, ecc);
    let ecc_len = ecc_per_block(version, ecc);
    let total = raw_modules(version) / 8;
    let long_blocks = total % blocks;
    let short_data = total / blocks - ecc_len;
    let generator = generator(ecc_len);

    let mut pieces: Vec<(&[u8], Vec<u8>)> = Vec::with_capacity(blocks);
    let mut rest = data;
    for index in 0..blocks {
        let len = short_data + usize::from(index >= blocks - long_blocks);
        let (block, tail) = rest.split_at(len);
        rest = tail;
        pieces.push((block, remainder(block, &generator)));
    }

    let mut out = Vec::with_capacity(total);
    for i in 0..=short_data {
        out.extend(pieces.iter().filter_map(|(block, _)| block.get(i)));
    }
    for i in 0..ecc_len {
        out.extend(pieces.iter().map(|(_, check)| check[i]));
    }
    out
}

// ---- Module placement ----

/// A symbol under construction: module colours plus which are reserved for
/// function patterns.
struct Canvas {
    size: usize,
    version: u8,
    dark: Vec<bool>,
    reserved: Vec<bool>,
}

impl Canvas {
    fn new(version: u8) -> Canvas {
        let size = side(version);
        let mut canvas = Canvas {
            size,
            version,
            dark: vec![false; size * size],
            reserved: vec![false; size * size],
        };
        for i in 0..size {
            canvas.fix(6, i, i % 2 == 0);
            canvas.fix(i, 6, i % 2 == 0);
        }
        for (cx, cy) in [(3, 3), (size - 4, 3), (3, size - 4)] {
            canvas.finder(cx, cy);
        }
        let centers = alignment_centers(version);
        if let (Some(&first), Some(&last)) = (centers.first(), centers.last()) {
            for &cy in &centers {
                for &cx in &centers {
                    let near_finder = (cx == first && cy == first)
                        || (cx == first && cy == last)
                        || (cx == last && cy == first);
                    if !near_finder {
                        canvas.alignment(cx, cy);
                    }
                }
            }
        }
        // Reserve both format copies now; the real bits go in per mask.
        for (x, y) in format_positions(size).into_iter().flatten() {
            canvas.fix(x, y, false);
        }
        canvas.fix(8, size - 8, true);
        if version >= 7 {
            let bits = version_bits(version);
            for i in 0..18 {
                let on = (bits >> i) & 1 != 0;
                let a = size - 11 + i % 3;
                let b = i / 3;
                canvas.fix(a, b, on);
                canvas.fix(b, a, on);
            }
        }
        canvas
    }

    fn fix(&mut self, x: usize, y: usize, dark: bool) {
        let at = y * self.size + x;
        self.dark[at] = dark;
        self.reserved[at] = true;
    }

    /// 7×7 finder centred on (cx, cy) plus its light separator, clipped to
    /// the symbol.
    fn finder(&mut self, cx: usize, cy: usize) {
        for y in cy.saturating_sub(4)..=(cy + 4).min(self.size - 1) {
            for x in cx.saturating_sub(4)..=(cx + 4).min(self.size - 1) {
                let ring = cx.abs_diff(x).max(cy.abs_diff(y));
                self.fix(x, y, ring != 2 && ring != 4);
            }
        }
    }

    fn alignment(&mut self, cx: usize, cy: usize) {
        for y in cy - 2..=cy + 2 {
            for x in cx - 2..=cx + 2 {
                let ring = cx.abs_diff(x).max(cy.abs_diff(y));
                self.fix(x, y, ring != 1);
            }
        }
    }

    /// Places codeword bits in the two-column zigzag from the bottom right,
    /// skipping column 6 and reserved modules.
    fn place(&mut self, stream: &[u8]) {
        let size = self.size;
        let mut bits = stream
            .iter()
            .flat_map(|&byte| (0..8).rev().map(move |s| (byte >> s) & 1 != 0));
        let mut right = size - 1;
        let mut upward = true;
        loop {
            if right == 6 {
                right = 5;
            }
            for step in 0..size {
                let y = if upward { size - 1 - step } else { step };
                for x in [right, right - 1] {
                    let at = y * size + x;
                    if !self.reserved[at] {
                        // Remainder bits past the stream stay light.
                        self.dark[at] = bits.next().unwrap_or(false);
                    }
                }
            }
            if right < 3 {
                break;
            }
            right -= 2;
            upward = !upward;
        }
    }

    /// Places the stream, then keeps the first mask with the lowest penalty.
    fn finish(mut self, stream: &[u8], ecc: QrEcc) -> QrCode {
        self.place(stream);
        let size = self.size;
        let mut trial = self.dark.clone();
        let mut best = self.dark.clone();
        let mut best_mask = 0u8;
        let mut best_score = u32::MAX;
        let mut scratch = Scratch {
            columns: vec![false; size * size],
            runs: Vec::with_capacity(size + 2),
        };
        for mask in 0u8..8 {
            trial.copy_from_slice(&self.dark);
            apply_mask(&mut trial, &self.reserved, size, mask);
            draw_format(&mut trial, size, ecc, mask);
            let score = penalty(&trial, size, &mut scratch);
            if score < best_score {
                best_score = score;
                best_mask = mask;
                std::mem::swap(&mut best, &mut trial);
            }
        }
        QrCode {
            size,
            version: self.version,
            mask: best_mask,
            ecc,
            modules: best,
        }
    }
}

/// Alignment pattern centre coordinates, the same list on both axes.
fn alignment_centers(version: u8) -> Vec<usize> {
    if version < 2 {
        return Vec::new();
    }
    let count = usize::from(version) / 7 + 2;
    let last = side(version) - 7;
    // Even spacing from the last centre back towards 6, rounded up to even;
    // version 32 is the one table entry the rule misses.
    let step = if version == 32 {
        26
    } else {
        (usize::from(version) * 4 + count * 2 + 1) / (count * 2 - 2) * 2
    };
    let mut centers = Vec::with_capacity(count);
    centers.push(6);
    centers.extend((0..count - 1).rev().map(|i| last - i * step));
    centers
}

/// Coordinates of format bit i (LSB first) in its two copies.
fn format_positions(size: usize) -> [[(usize, usize); 15]; 2] {
    let mut near = [(0, 0); 15];
    let mut split = [(0, 0); 15];
    for (i, (a, b)) in near.iter_mut().zip(split.iter_mut()).enumerate() {
        *a = match i {
            0..=5 => (8, i),
            6 => (8, 7),
            7 => (8, 8),
            8 => (7, 8),
            _ => (14 - i, 8),
        };
        *b = if i < 8 {
            (size - 1 - i, 8)
        } else {
            (8, size - 15 + i)
        };
    }
    [near, split]
}

/// 15-bit format word: level and mask, BCH(15,5) check, XOR 0x5412.
fn format_bits(ecc: QrEcc, mask: u8) -> u32 {
    let data = ecc.indicator() << 3 | u32::from(mask);
    (data << 10 | bch_remainder(data << 10, 0x537, 10)) ^ 0x5412
}

/// 18-bit version word: version and its BCH(18,6) check.
fn version_bits(version: u8) -> usize {
    let data = u32::from(version) << 12;
    let word = data | bch_remainder(data, 0x1F25, 12);
    usize::try_from(word).unwrap_or(0)
}

/// Remainder of `value` divided by `generator` (degree `degree`) over GF(2).
fn bch_remainder(value: u32, generator: u32, degree: u32) -> u32 {
    let mut rem = value;
    for shift in (degree..32).rev() {
        if (rem >> shift) & 1 != 0 {
            rem ^= generator << (shift - degree);
        }
    }
    rem
}

fn draw_format(grid: &mut [bool], size: usize, ecc: QrEcc, mask: u8) {
    let bits = format_bits(ecc, mask);
    for copy in format_positions(size) {
        for (i, (x, y)) in copy.into_iter().enumerate() {
            grid[y * size + x] = (bits >> i) & 1 != 0;
        }
    }
}

/// XORs data mask `mask` over every module not reserved for a function
/// pattern; x is the column and y the row.
fn apply_mask(grid: &mut [bool], reserved: &[bool], size: usize, mask: u8) {
    fn flip(
        grid: &mut [bool],
        reserved: &[bool],
        size: usize,
        rule: impl Fn(usize, usize) -> bool,
    ) {
        let rows = grid.chunks_exact_mut(size).zip(reserved.chunks_exact(size));
        for (y, (row, fixed)) in rows.enumerate() {
            for (x, (cell, &fixed)) in row.iter_mut().zip(fixed).enumerate() {
                *cell ^= !fixed && rule(x, y);
            }
        }
    }
    match mask {
        0 => flip(grid, reserved, size, |x, y| (x + y) % 2 == 0),
        1 => flip(grid, reserved, size, |_, y| y % 2 == 0),
        2 => flip(grid, reserved, size, |x, _| x % 3 == 0),
        3 => flip(grid, reserved, size, |x, y| (x + y) % 3 == 0),
        4 => flip(grid, reserved, size, |x, y| (x / 3 + y / 2) % 2 == 0),
        5 => flip(grid, reserved, size, |x, y| (x * y) % 2 + (x * y) % 3 == 0),
        6 => flip(grid, reserved, size, |x, y| {
            ((x * y) % 2 + (x * y) % 3) % 2 == 0
        }),
        _ => flip(grid, reserved, size, |x, y| {
            ((x + y) % 2 + (x * y) % 3) % 2 == 0
        }),
    }
}

// ---- Penalty ----

const RUN_PENALTY: u32 = 3;
const BLOCK_PENALTY: u32 = 3;
const FINDER_PENALTY: u32 = 40;
const BALANCE_PENALTY: u32 = 10;

/// Buffers reused across the eight mask trials.
struct Scratch {
    /// The grid transposed, so columns scan as contiguous slices.
    columns: Vec<bool>,
    runs: Vec<usize>,
}

fn penalty(grid: &[bool], size: usize, scratch: &mut Scratch) -> u32 {
    let mut score = 0;
    for (y, row) in grid.chunks_exact(size).enumerate() {
        for (x, &cell) in row.iter().enumerate() {
            scratch.columns[x * size + y] = cell;
        }
        score += line_penalty(row, size, &mut scratch.runs);
    }
    for column in scratch.columns.chunks_exact(size) {
        score += line_penalty(column, size, &mut scratch.runs);
    }
    let mut blocks = 0;
    for (top, bottom) in grid.chunks_exact(size).zip(grid.chunks_exact(size).skip(1)) {
        for (t, b) in top.windows(2).zip(bottom.windows(2)) {
            let c = t[0];
            blocks += u32::from((t[1] == c) & (b[0] == c) & (b[1] == c));
        }
    }
    score += BLOCK_PENALTY * blocks;
    let cells = size * size;
    let dark = grid.iter().filter(|&&d| d).count();
    // Full 5% steps away from half dark; `cells` is odd so the gap is never 0.
    let steps = (dark * 20).abs_diff(cells * 10).div_ceil(cells) - 1;
    score + BALANCE_PENALTY * u32::try_from(steps).unwrap_or(u32::MAX / 16)
}

/// N1 and N3 for one row or column.
fn line_penalty(cells: &[bool], size: usize, runs: &mut Vec<usize>) -> u32 {
    // Run lengths alternating light, dark, light, …; the first light run may
    // be empty, and the list always ends on a light run. Colour changes are
    // collected without a data-dependent branch: every index is written, but
    // the cursor only advances past a change.
    runs.clear();
    runs.resize(cells.len() + 2, 0);
    let mut changes = 0;
    let mut previous = false;
    for (i, &cell) in cells.iter().enumerate() {
        runs[changes] = i;
        changes += usize::from(cell != previous);
        previous = cell;
    }
    runs[changes] = cells.len();
    for j in (1..=changes).rev() {
        runs[j] -= runs[j - 1];
    }
    // An odd number of changes ends on dark: add the empty final light run.
    let count = changes + 1 + changes % 2;
    runs[count - 1] = if changes % 2 == 1 { 0 } else { runs[count - 1] };
    runs.truncate(count);

    let mut score = 0;
    for &run in runs.iter() {
        if run >= 5 {
            score += RUN_PENALTY + u32::try_from(run - 5).unwrap_or(0);
        }
    }

    // The light border on both sides joins the outer light runs.
    runs[0] += size;
    if let Some(last) = runs.last_mut() {
        *last += size;
    }
    // Check each light run with the six runs before it: dark n, light n,
    // dark 3n, light n, dark n between two light runs.
    for end in (6..runs.len()).step_by(2) {
        let w = &runs[end - 6..=end];
        let n = w[5];
        if n > 0 && w[4] == n && w[3] == 3 * n && w[2] == n && w[1] == n {
            if w[6] >= 4 * n && w[0] >= n {
                score += FINDER_PENALTY;
            }
            if w[0] >= 4 * n && w[6] >= n {
                score += FINDER_PENALTY;
            }
        }
    }
    score
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_of(len: usize, unit: &str) -> String {
        unit.repeat(len)
    }

    #[test]
    fn raw_modules_match_unreserved_cells() {
        for version in 1..=MAX_VERSION {
            let canvas = Canvas::new(version);
            let free = canvas.reserved.iter().filter(|&&r| !r).count();
            assert_eq!(free, raw_modules(version), "version {version}");
        }
        assert_eq!(raw_modules(1), 208);
        assert_eq!(raw_modules(40), 29648);
    }

    #[test]
    fn alignment_centers_match_the_standard_table() {
        assert!(alignment_centers(1).is_empty());
        assert_eq!(alignment_centers(2), [6, 18]);
        assert_eq!(alignment_centers(7), [6, 22, 38]);
        assert_eq!(alignment_centers(14), [6, 26, 46, 66]);
        assert_eq!(alignment_centers(22), [6, 26, 50, 74, 98]);
        assert_eq!(alignment_centers(32), [6, 34, 60, 86, 112, 138]);
        assert_eq!(alignment_centers(36), [6, 24, 50, 76, 102, 128, 154]);
        assert_eq!(alignment_centers(40), [6, 30, 58, 86, 114, 142, 170]);
    }

    #[test]
    fn format_and_version_words_match_the_standard() {
        assert_eq!(format_bits(QrEcc::Medium, 0), 0b101_0100_0001_0010);
        assert_eq!(format_bits(QrEcc::Low, 4), 0b110_0110_0010_1111);
        assert_eq!(format_bits(QrEcc::High, 7), 0b000_1000_0011_1011);
        assert_eq!(version_bits(7), 0x07C94);
        assert_eq!(version_bits(40), 0x28C69);
    }

    #[test]
    fn hello_world_codewords_match_the_worked_example() {
        let text = "HELLO WORLD";
        let segment = Segment::of(text);
        let data = segment.codewords(text, 1, data_codewords(1, QrEcc::Medium));
        assert_eq!(
            data,
            [32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17]
        );
        let stream = add_error_correction(&data, 1, QrEcc::Medium);
        assert_eq!(
            &stream[16..],
            [196, 35, 39, 119, 235, 215, 231, 226, 93, 23]
        );
    }

    #[test]
    fn single_block_interleave_keeps_order() {
        let data: Vec<u8> = (0..19).collect();
        let stream = add_error_correction(&data, 1, QrEcc::Low);
        assert_eq!(&stream[..19], &data[..]);
        assert_eq!(stream.len(), 26);
    }

    #[test]
    fn version_one_capacities() {
        // (level, numeric, alphanumeric, byte) chars that fit version 1.
        let table = [
            (QrEcc::Low, 41, 25, 17),
            (QrEcc::Medium, 34, 20, 14),
            (QrEcc::Quartile, 27, 16, 11),
            (QrEcc::High, 17, 10, 7),
        ];
        for (ecc, numeric, alnum, byte) in table {
            for (unit, len) in [("7", numeric), ("A", alnum), ("a", byte)] {
                let fits = QrCode::encode_text(&text_of(len, unit), ecc).expect("fits");
                assert_eq!(fits.version(), 1, "{ecc:?} {unit} {len}");
                let over = QrCode::encode_text(&text_of(len + 1, unit), ecc).expect("fits");
                assert_eq!(over.version(), 2, "{ecc:?} {unit} {}", len + 1);
            }
        }
    }

    #[test]
    fn version_forty_limits() {
        let table = [
            (QrEcc::Low, 7089, 4296, 2953),
            (QrEcc::High, 3057, 1852, 1273),
        ];
        for (ecc, numeric, alnum, byte) in table {
            for (unit, len) in [("1", numeric), ("Z", alnum), ("z", byte)] {
                let code = QrCode::encode_text(&text_of(len, unit), ecc).expect("fits");
                assert_eq!((code.version(), code.size()), (40, 177));
                assert_eq!(
                    QrCode::encode_text(&text_of(len + 1, unit), ecc),
                    Err(DataTooLong)
                );
            }
        }
    }

    #[test]
    fn empty_text_is_version_one_boosted_to_high() {
        let code = QrCode::encode_text("", QrEcc::Low).expect("fits");
        assert_eq!(
            (code.version(), code.size(), code.ecc()),
            (1, 21, QrEcc::High)
        );
    }

    #[test]
    fn ecc_boosts_only_while_data_fits() {
        // 17 bytes fill version 1 at Low, so nothing stronger fits.
        let full = QrCode::encode_text(&text_of(17, "a"), QrEcc::Low).expect("fits");
        assert_eq!(full.ecc(), QrEcc::Low);
        // 7 bytes fit version 1 at High.
        let short = QrCode::encode_text(&text_of(7, "a"), QrEcc::Low).expect("fits");
        assert_eq!(short.ecc(), QrEcc::High);
    }

    #[test]
    fn function_patterns_are_drawn() {
        let code = QrCode::encode_text("https://example.com", QrEcc::Medium).expect("fits");
        let size = code.size();
        for (cx, cy) in [(3, 3), (size - 4, 3), (3, size - 4)] {
            assert!(code.module(cx, cy));
            assert!(!code.module(cx + 2, cy));
            assert!(code.module(cx + 3, cy));
        }
        assert!(code.module(8, size - 8));
        for i in 8..size - 8 {
            assert_eq!(code.module(6, i), i % 2 == 0);
            assert_eq!(code.module(i, 6), i % 2 == 0);
        }
        assert!(!code.module(size, 0));
        assert!(!code.module(0, size));
    }

    #[test]
    fn format_bits_decode_to_level_and_mask() {
        for ecc in [QrEcc::Low, QrEcc::Medium, QrEcc::Quartile, QrEcc::High] {
            let code = QrCode::encode_text("bruhs pairing", ecc).expect("fits");
            let size = code.size();
            let [near, split] = format_positions(size);
            let read = |copy: [(usize, usize); 15]| {
                copy.iter().enumerate().fold(0u32, |acc, (i, &(x, y))| {
                    acc | u32::from(code.module(x, y)) << i
                })
            };
            assert_eq!(read(near), read(split));
            assert_eq!(read(near), format_bits(code.ecc(), code.mask()));
        }
    }

    #[test]
    fn mode_choice_follows_the_text() {
        assert_eq!(Segment::of("0123").part, Some((Mode::Numeric, 4)));
        assert_eq!(Segment::of("AB:12").part, Some((Mode::Alphanumeric, 5)));
        assert_eq!(Segment::of("Ab").part, Some((Mode::Byte, 2)));
        assert_eq!(Segment::of("é").part, Some((Mode::Byte, 2)));
        assert_eq!(Segment::of("").part, None);
    }

    #[test]
    fn line_penalty_counts_runs_and_finder_shapes() {
        let mut runs = Vec::new();
        // A lone 1:1:3:1:1 shape with light border on both sides scores
        // twice, plus N1 for nothing (no run reaches five).
        let line = [true, false, true, true, true, false, true];
        assert_eq!(line_penalty(&line, 7, &mut runs), 80);
        // A run of seven light modules scores 3 + 2.
        assert_eq!(line_penalty(&[false; 7], 7, &mut runs), 5);
    }

    #[test]
    fn generator_has_the_known_degree_seven_coefficients() {
        // α exponents 87, 229, 146, 149, 238, 102, 21 (worked example).
        let expected: Vec<u8> = [87, 229, 146, 149, 238, 102, 21]
            .iter()
            .map(|&e| FIELD.exp[e])
            .collect();
        assert_eq!(generator(7), expected);
    }
}
