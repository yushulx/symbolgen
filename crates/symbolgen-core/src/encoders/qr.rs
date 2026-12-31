//! QR Code Model 2 encoder (ISO/IEC 18004) written in pure Rust with full structural metadata.
//!
//! Supports versions 1..=40, error correction levels L/M/Q/H, numeric/alphanumeric/byte modes,
//! forced or automatic mask selection, ECI and FNC1 first/second position headers for GS1 QR Code.
//! Also returns `placement`, `blocks`, `segments` and `components`-equivalent metadata so structure
//! diagrams and Reed-Solomon damage visualizers can interrogate every module.

use crate::common::{bits_to_bytes, push_bits, Gf256Like};
use crate::error::{EncodeError, EncodeResult};
use crate::gs1;
use crate::model::{
    CodewordInfo, Geometry, RsBlockInfo, Segment, SegmentGroup, SegmentRole, Symbol, SymbolMeta,
    SymbologyId,
};
// SegmentGroup is used when mapping segments in `encode_qr_symbol`.
use crate::tables::qr::{
    ALIGNMENT_POSITIONS, EC_BLOCK_COUNT, EC_CODEWORDS_PER_BLOCK, TOTAL_CODEWORDS,
};

const ALPHANUMERIC_CHARS: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";
const EC_LEVEL_NAMES: [&str; 4] = ["L", "M", "Q", "H"];
const EC_LEVEL_BITS: [u32; 4] = [1, 0, 3, 2]; // L=01, M=00, Q=11, H=10
#[allow(dead_code)]
const MASK_FORMULAS: [&str; 8] = [
    "(row + col) % 2 == 0",
    "row % 2 == 0",
    "col % 3 == 0",
    "(row + col) % 3 == 0",
    "(floor(row / 2) + floor(col / 3)) % 2 == 0",
    "(row * col) % 2 + (row * col) % 3 == 0",
    "((row * col) % 2 + (row * col) % 3) % 2 == 0",
    "((row + col) % 2 + (row * col) % 3) % 2 == 0",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QrMode {
    Numeric,
    Alphanumeric,
    Byte,
    Kanji,
}

impl QrMode {
    pub fn indicator(self) -> u32 {
        match self {
            Self::Numeric => 1,
            Self::Alphanumeric => 2,
            Self::Byte => 4,
            Self::Kanji => 8,
        }
    }

    pub fn cc_bits(self, version: u32) -> usize {
        let band = if version <= 9 {
            0
        } else if version <= 26 {
            1
        } else {
            2
        };
        match self {
            Self::Numeric => [10, 12, 14][band],
            Self::Alphanumeric => [9, 11, 13][band],
            Self::Byte => [8, 16, 16][band],
            Self::Kanji => [8, 10, 12][band],
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Numeric => "numeric",
            Self::Alphanumeric => "alphanumeric",
            Self::Byte => "byte",
            Self::Kanji => "kanji",
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
enum QrPart {
    Fnc1First,
    Fnc1Second,
    Eci(u32),
    StructuredAppend {
        index: u8,
        total: u8,
        parity: u8,
    },
    Data {
        mode: QrMode,
        text: String,
    },
    /// Raw byte payload encoded as one byte-mode segment without any UTF-8 transformation.
    Bytes(Vec<u8>),
}

fn kanji_shift_jis_value(ch: char) -> Option<u16> {
    let (code, len) = crate::cjk::unicode_to_sjis(ch as u32)?;
    if len != 2 {
        return None;
    }
    let code = code as u16;
    let adjusted = if (0x8140..=0x9FFC).contains(&code) {
        code - 0x8140
    } else if (0xE040..=0xEBBF).contains(&code) {
        code - 0xC140
    } else {
        return None;
    };
    let high = u16::from((adjusted >> 8) as u8);
    let low = u16::from((adjusted & 0xFF) as u8);
    Some(high * 0xC0 + low)
}

/// Rich QR encoding result exposing every internal structure map used by visualizers.
#[derive(Debug, Clone)]
pub struct QrOutput {
    pub size: usize,
    pub matrix: Vec<u8>,
    pub function_mask: Vec<u8>,
    pub reserved_mask: Vec<u8>,
    pub placement: Vec<Option<usize>>,
    pub module_colors: Vec<usize>,
    pub components: Vec<QrComponent>,
    pub version: u32,
    pub ec_level: String,
    pub mask: u8,
    pub mode_name: String,
    pub data_codewords: usize,
    pub ec_codewords: usize,
    pub total_codewords: usize,
    pub blocks_json: serde_json::Value,
    pub summary: QrSummary,
    pub interleaved: Vec<u8>,
    pub payload_codewords: usize,
}

#[derive(Debug, Clone)]
pub struct QrComponent {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub group: String,
    pub description: String,
    pub cells: Vec<[usize; 2]>,
}

#[derive(Debug, Clone)]
pub struct QrSummary {
    pub module_count: usize,
    pub data_modules: usize,
    pub ec_modules: usize,
    pub function_modules: usize,
    pub data_capacity_bytes: usize,
}

fn detect_mode(text: &str) -> QrMode {
    if text.bytes().all(|b| b.is_ascii_digit()) {
        QrMode::Numeric
    } else if text.chars().all(|c| ALPHANUMERIC_CHARS.contains(c)) {
        QrMode::Alphanumeric
    } else {
        QrMode::Byte
    }
}

fn alpha_index(c: char) -> Option<u32> {
    ALPHANUMERIC_CHARS.find(c).map(|i| i as u32)
}

fn segment_char_count_for(mode: QrMode, text: &str, gs1_alpha: bool) -> usize {
    match mode {
        QrMode::Byte => text.len(),
        QrMode::Alphanumeric if gs1_alpha => text.chars().count() + text.matches('%').count(),
        _ => text.chars().count(),
    }
}

fn segment_payload_bits(mode: QrMode, text: &str, gs1_alpha: bool) -> Vec<u8> {
    let mut bits = Vec::new();
    match mode {
        QrMode::Numeric => {
            let b = text.as_bytes();
            let mut i = 0;
            while i + 3 <= b.len() {
                let v = u32::from(b[i] - b'0') * 100
                    + u32::from(b[i + 1] - b'0') * 10
                    + u32::from(b[i + 2] - b'0');
                push_bits(&mut bits, v, 10);
                i += 3;
            }
            let rest = b.len() - i;
            if rest == 2 {
                let v = u32::from(b[i] - b'0') * 10 + u32::from(b[i + 1] - b'0');
                push_bits(&mut bits, v, 7);
            } else if rest == 1 {
                push_bits(&mut bits, u32::from(b[i] - b'0'), 4);
            }
        }
        QrMode::Alphanumeric => {
            let mut vals: Vec<u32> = Vec::new();
            for c in text.chars() {
                if gs1_alpha && c == '%' {
                    vals.push(alpha_index('%').unwrap());
                    vals.push(alpha_index('%').unwrap());
                } else {
                    vals.push(alpha_index(c).unwrap_or(0));
                }
            }
            let mut it = vals.into_iter();
            while let Some(a) = it.next() {
                if let Some(b) = it.next() {
                    push_bits(&mut bits, a * 45 + b, 11);
                } else {
                    push_bits(&mut bits, a, 6);
                }
            }
        }
        QrMode::Byte => {
            for &b in text.as_bytes() {
                push_bits(&mut bits, u32::from(b), 8);
            }
        }
        QrMode::Kanji => {
            for ch in text.chars() {
                let v = kanji_shift_jis_value(ch).unwrap_or(0);
                push_bits(&mut bits, u32::from(v), 13);
            }
        }
    }
    bits
}

fn part_bit_count(part: &QrPart, version: u32, gs1: bool) -> usize {
    match part {
        QrPart::Fnc1First | QrPart::Fnc1Second => 4,
        QrPart::StructuredAppend { .. } => 20,
        QrPart::Eci(v) => {
            4 + if *v < 128 {
                8
            } else if *v < 16384 {
                16
            } else {
                24
            }
        }
        QrPart::Data { mode, text } => {
            4 + mode.cc_bits(version) + segment_payload_bits(*mode, text, gs1).len()
        }
        QrPart::Bytes(bytes) => 4 + QrMode::Byte.cc_bits(version) + bytes.len() * 8,
    }
}

fn total_parts_bit_count(parts: &[QrPart], version: u32, gs1: bool) -> usize {
    parts.iter().map(|p| part_bit_count(p, version, gs1)).sum()
}

#[allow(dead_code)]
struct BlockStructure {
    version: u32,
    ec_index: usize,
    ec_per_block: usize,
    num_blocks: usize,
    total_codewords: usize,
    data_codewords: usize,
    ec_codewords: usize,
    data_counts: Vec<usize>,
    short_length: usize,
    num_short: usize,
}

fn block_structure(version: u32, ec_index: usize) -> BlockStructure {
    let v = version as usize;
    let ec_per_block = EC_CODEWORDS_PER_BLOCK[ec_index][v] as usize;
    let num_blocks = EC_BLOCK_COUNT[ec_index][v] as usize;
    let total_codewords = TOTAL_CODEWORDS[v] as usize;
    let data_codewords = total_codewords - ec_per_block * num_blocks;
    let num_short = num_blocks - (data_codewords % num_blocks);
    let short_length = data_codewords / num_blocks;
    let data_counts = (0..num_blocks)
        .map(|b| {
            if b < num_short {
                short_length
            } else {
                short_length + 1
            }
        })
        .collect();
    BlockStructure {
        version,
        ec_index,
        ec_per_block,
        num_blocks,
        total_codewords,
        data_codewords,
        ec_codewords: ec_per_block * num_blocks,
        data_counts,
        short_length,
        num_short,
    }
}

fn choose_version(
    parts: &[QrPart],
    ec_index: usize,
    requested: Option<u32>,
    max_auto_byte: u32,
    gs1: bool,
) -> EncodeResult<u32> {
    if let Some(v) = requested {
        if !(1..=40).contains(&v) {
            return Err(EncodeError::param(
                "version",
                v.to_string(),
                "QR version must be 1..40",
            ));
        }
        let need = total_parts_bit_count(parts, v, gs1);
        let avail = block_structure(v, ec_index).data_codewords * 8;
        if need > avail {
            return Err(EncodeError::capacity(
                "qrcode",
                need,
                avail,
                format!("does not fit version {v}"),
            ));
        }
        return Ok(v);
    }
    for candidate in 1u32..=40 {
        let need = total_parts_bit_count(parts, candidate, gs1);
        let avail = block_structure(candidate, ec_index).data_codewords * 8;
        if need <= avail {
            // Respect max_auto_byte_version cap only when payload is byte-dominated and cap was explicitly set below 40.
            if candidate <= max_auto_byte
                || !parts.iter().any(|p| {
                    matches!(
                        p,
                        QrPart::Data {
                            mode: QrMode::Byte,
                            ..
                        } | QrPart::Bytes(_)
                    )
                })
            {
                return Ok(candidate);
            }
        }
    }
    let need = total_parts_bit_count(parts, 40, gs1);
    let avail = block_structure(40, ec_index).data_codewords * 8;
    Err(EncodeError::capacity(
        "qrcode",
        need,
        avail,
        "payload too large for QR version 40 at this error correction level",
    ))
}

fn build_data_codewords(
    parts: &[QrPart],
    version: u32,
    data_codewords: usize,
    gs1: bool,
) -> EncodeResult<(Vec<u8>, usize)> {
    let capacity_bits = data_codewords * 8;
    let mut bits: Vec<u8> = Vec::with_capacity(capacity_bits);
    for part in parts {
        match part {
            QrPart::Fnc1First => push_bits(&mut bits, 0x5, 4), // 0101
            QrPart::Fnc1Second => push_bits(&mut bits, 0x9, 4), // 1001
            QrPart::StructuredAppend {
                index,
                total,
                parity,
            } => {
                push_bits(&mut bits, 0x3, 4); // 0011 Structured Append mode indicator
                let seq = (u32::from(*index) << 4) | u32::from((*total).saturating_sub(1));
                push_bits(&mut bits, seq, 8);
                push_bits(&mut bits, u32::from(*parity), 8);
            }
            QrPart::Eci(v) => {
                push_bits(&mut bits, 0x7, 4);
                if *v < 128 {
                    push_bits(&mut bits, *v, 8);
                } else if *v < 16384 {
                    push_bits(&mut bits, 0x8000 | *v, 16);
                } else {
                    push_bits(&mut bits, 0xC00000 | (*v & 0x3fffff), 24);
                }
            }
            QrPart::Data { mode, text } => {
                push_bits(&mut bits, mode.indicator(), 4);
                let cc = segment_char_count_for(*mode, text, gs1 && *mode == QrMode::Alphanumeric);
                push_bits(&mut bits, cc as u32, mode.cc_bits(version));
                bits.extend(segment_payload_bits(
                    *mode,
                    text,
                    gs1 && *mode == QrMode::Alphanumeric,
                ));
            }
            QrPart::Bytes(bytes) => {
                push_bits(&mut bits, QrMode::Byte.indicator(), 4);
                push_bits(&mut bits, bytes.len() as u32, QrMode::Byte.cc_bits(version));
                for &b in bytes {
                    push_bits(&mut bits, u32::from(b), 8);
                }
            }
        }
        if bits.len() > capacity_bits {
            return Err(EncodeError::capacity(
                "qrcode",
                bits.len(),
                capacity_bits,
                "bit stream exceeds version capacity",
            ));
        }
    }

    let terminator = 4usize.min(capacity_bits - bits.len());
    bits.extend(std::iter::repeat_n(0, terminator));
    while bits.len() % 8 != 0 {
        bits.push(0);
    }
    let payload_cw_len = bits.len().div_ceil(8);
    let pads = [0xECu8, 0x11u8];
    let mut pi = 0;
    while bits.len() < capacity_bits {
        push_bits(&mut bits, u32::from(pads[pi % 2]), 8);
        pi += 1;
    }
    Ok((bits_to_bytes(&bits), payload_cw_len))
}

#[allow(dead_code)]
fn rs_encode_qr(data: &[u8], degree: usize) -> Vec<u8> {
    // QR Code field GF(256) with primitive polynomial 0x11D.
    // Tables computed once per call (tiny cost, zero global mutable state).
    let mut exp = [0u8; 512];
    let mut log = [0u8; 256];
    let mut x: u16 = 1;
    for i in 0..255 {
        exp[i] = x as u8;
        log[x as usize] = i as u8;
        x <<= 1;
        if x & 0x100 != 0 {
            x ^= 0x11d;
        }
    }
    for i in 255..512 {
        exp[i] = exp[i - 255];
    }
    let mul = |a: u8, b: u8| -> u8 {
        if a == 0 || b == 0 {
            0
        } else {
            exp[usize::from(log[a as usize]) + usize::from(log[b as usize])]
        }
    };
    let mut poly: Vec<u8> = vec![1];
    for i in 0..degree {
        let factor = exp[i];
        let mut next = vec![0u8; poly.len() + 1];
        for (j, &c) in poly.iter().enumerate() {
            next[j] ^= c;
            next[j + 1] ^= mul(c, factor);
        }
        poly = next;
    }
    let mut rem = vec![0u8; degree];
    for &d in data {
        let factor = d ^ rem[0];
        rem.rotate_left(1);
        rem[degree - 1] = 0;
        if factor != 0 {
            for g in 0..degree {
                rem[g] ^= mul(poly[g + 1], factor);
            }
        }
    }
    rem
}

fn format_bits(ec_index: usize, mask: u8) -> u32 {
    let data = (EC_LEVEL_BITS[ec_index] << 3) | u32::from(mask);
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ ((rem >> 9) * 0x537);
    }
    ((data << 10) | (rem & 0x3FF)) ^ 0x5412
}

fn version_bits(version: u32) -> u32 {
    let mut rem = version;
    for _ in 0..12 {
        rem = (rem << 1) ^ ((rem >> 11) * 0x1F25);
    }
    (version << 12) | (rem & 0xFFF)
}

fn is_mask(mask: u8, r: usize, c: usize) -> bool {
    match mask {
        0 => (r + c) % 2 == 0,
        1 => r % 2 == 0,
        2 => c % 3 == 0,
        3 => (r + c) % 3 == 0,
        4 => (r / 2 + c / 3) % 2 == 0,
        5 => (r * c) % 2 + (r * c) % 3 == 0,
        6 => ((r * c) % 2 + (r * c) % 3) % 2 == 0,
        7 => ((r + c) % 2 + (r * c) % 3) % 2 == 0,
        _ => false,
    }
}

fn penalty_score(matrix: &[Vec<u8>]) -> usize {
    let size = matrix.len();
    let n1 = 3usize;
    let n2 = 3usize;
    let n3 = 40usize;
    let n4 = 10usize;
    let mut s1 = 0;
    let mut s2 = 0;
    let mut s3 = 0;

    for r in 0..size {
        let mut run = 1;
        for c in 1..size {
            if matrix[r][c] == matrix[r][c - 1] {
                run += 1;
            } else {
                if run >= 5 {
                    s1 += n1 + (run - 5);
                }
                run = 1;
            }
        }
        if run >= 5 {
            s1 += n1 + (run - 5);
        }
    }
    for c in 0..size {
        let mut run = 1;
        for r in 1..size {
            if matrix[r][c] == matrix[r - 1][c] {
                run += 1;
            } else {
                if run >= 5 {
                    s1 += n1 + (run - 5);
                }
                run = 1;
            }
        }
        if run >= 5 {
            s1 += n1 + (run - 5);
        }
    }
    for r in 0..size.saturating_sub(1) {
        for c in 0..size.saturating_sub(1) {
            let v = matrix[r][c];
            if v == matrix[r][c + 1] && v == matrix[r + 1][c] && v == matrix[r + 1][c + 1] {
                s2 += n2;
            }
        }
    }
    let finder_like = [1u8, 0, 1, 1, 1, 0, 1];
    let is_light = |get: &dyn Fn(usize) -> u8, from: isize, to: isize| -> bool {
        let mut i = from.max(0) as usize;
        let end = (to as usize).min(size);
        while i < end {
            if get(i) != 0 {
                return false;
            }
            i += 1;
        }
        true
    };
    let count_fl = |get: &dyn Fn(usize) -> u8| -> usize {
        let mut cnt = 0;
        for x in 0..size.saturating_sub(6) {
            if (0..7).all(|k| get(x + k) == finder_like[k])
                && (is_light(get, x as isize - 4, x as isize)
                    || is_light(get, x as isize + 7, x as isize + 11))
            {
                cnt += 1;
            }
        }
        cnt
    };
    for r in 0..size {
        s3 += n3 * count_fl(&|i| matrix[r][i]);
    }
    for c in 0..size {
        s3 += n3 * count_fl(&|i| matrix[i][c]);
    }
    let dark: usize = matrix
        .iter()
        .flat_map(|row| row.iter())
        .map(|&v| v as usize)
        .sum();
    let total = size * size;
    // Exact ISO N4 penalty: floor(|dark*20 - total*10| / total) * N4.
    let n4_exact = ((dark * 20).abs_diff(total * 10) / total) * n4;
    s1 + s2 + s3 + n4_exact
}

fn apply_mask(matrix: &mut [Vec<u8>], slots: &[Vec<Option<usize>>], mask: u8) {
    let size = matrix.len();
    for r in 0..size {
        for c in 0..size {
            if slots[r][c].is_none() && is_mask(mask, r, c) {
                matrix[r][c] ^= 1;
            }
        }
    }
}

fn write_format_bits(matrix: &mut [Vec<u8>], ec_index: usize, mask: u8) {
    let size = matrix.len();
    let bits = format_bits(ec_index, mask);
    for i in 0..=5 {
        matrix[i][8] = ((bits >> i) & 1) as u8;
    }
    matrix[7][8] = ((bits >> 6) & 1) as u8;
    matrix[8][8] = ((bits >> 7) & 1) as u8;
    matrix[8][7] = ((bits >> 8) & 1) as u8;
    for i in 9..15 {
        matrix[8][14 - i] = ((bits >> i) & 1) as u8;
    }
    for i in 0..8 {
        matrix[8][size - 1 - i] = ((bits >> i) & 1) as u8;
    }
    for i in 8..15 {
        matrix[size - 15 + i][8] = ((bits >> i) & 1) as u8;
    }
}

fn write_version_bits(matrix: &mut [Vec<u8>], version: u32) {
    if version < 7 {
        return;
    }
    let size = matrix.len();
    let bits = version_bits(version);
    for i in 0..18 {
        let bit = ((bits >> i) & 1) as u8;
        let a = size - 11 + (i % 3);
        let b = i / 3;
        matrix[b][a] = bit;
        matrix[a][b] = bit;
    }
}

fn bounds_of(cells: &[[usize; 2]]) -> (usize, usize) {
    let min_r = cells.iter().map(|c| c[0]).min().unwrap_or(0);
    let min_c = cells.iter().map(|c| c[1]).min().unwrap_or(0);
    let max_r = cells.iter().map(|c| c[0]).max().unwrap_or(0);
    let max_c = cells.iter().map(|c| c[1]).max().unwrap_or(0);
    (max_r - min_r + 1, max_c - min_c + 1)
}

/// Encodes text into a full QR structure result.
pub fn encode_qr_rich(
    text: &str,
    opts: &crate::model::EncodeOptions,
    force_gs1: Option<bool>,
) -> EncodeResult<QrOutput> {
    let raw_bytes = opts.bytes.as_deref().filter(|b| !b.is_empty());
    if text.is_empty() && raw_bytes.is_none() {
        return Err(EncodeError::EmptyInput);
    }
    let gs1 = force_gs1.unwrap_or(false);
    let ec_str = opts.qr_ec_level_str();
    let ec_index = match ec_str.as_str() {
        "L" => 0,
        "M" => 1,
        "Q" => 2,
        "H" => 3,
        other => {
            return Err(EncodeError::param(
                "eclevel",
                other.to_string(),
                "QR EC level must be L, M, Q or H",
            ));
        }
    };

    if gs1 && opts.structured_append.is_some() {
        return Err(EncodeError::param(
            "structuredAppend",
            "",
            "QR Structured Append cannot be combined with GS1/FNC1 mode",
        ));
    }

    // Build high-level parts.
    let mut parts: Vec<QrPart> = Vec::new();
    let mode_name;
    if let Some(raw) = raw_bytes {
        if gs1 {
            return Err(EncodeError::param(
                "bytes",
                "",
                "the bytes option cannot be combined with GS1 QR/FNC1 mode",
            ));
        }
        parts.push(QrPart::Bytes(raw.to_vec()));
        mode_name = "byte".to_string();
    } else if gs1 {
        // GS1 QR Code (ISO/IEC 18004 + GS1 General Specifications):
        // FNC1 first position (0101) precedes the data; data FNC1 separators are encoded as ASCII GS (0x1D)
        // in byte mode. (FNC1 second position 1001 is reserved for an AIM application indicator at start.)
        let elements = if text.trim_start().starts_with('(') {
            gs1::parse_ai_elements(text)?
        } else if text.contains('\u{1d}') {
            text.split('\u{1d}')
                .filter(|s| !s.is_empty())
                .map(|s| gs1::Gs1Element {
                    ai: String::new(),
                    value: s.to_string(),
                })
                .collect()
        } else {
            return Err(EncodeError::payload(
                "gs1qrcode",
                "GS1 QR requires (AI)value syntax or GS-separated element string",
            ));
        };
        let flags = gs1::separator_flags(&elements);
        let mut stream_text = String::new();
        for (i, el) in elements.iter().enumerate() {
            stream_text.push_str(&el.ai);
            stream_text.push_str(&el.value);
            if flags[i] {
                stream_text.push('\u{1d}');
            }
        }
        parts.push(QrPart::Fnc1First);
        parts.push(QrPart::Data {
            mode: QrMode::Byte,
            text: stream_text,
        });
        mode_name = "gs1".to_string();
    } else {
        // Support leading ^FNC1 token if present in input (parsefnc convention).
        if text.contains("^FNC1") {
            let mut rest = text;
            if let Some(stripped) = rest.strip_prefix("^FNC1") {
                parts.push(QrPart::Fnc1First);
                rest = stripped;
            }
            // Any further ^FNC1 tokens inside an already-FNC1 stream are represented as GS bytes (0x1D).
            let cleaned = rest.replace("^FNC1", "\u{1d}");
            parts.push(QrPart::Data {
                mode: QrMode::Byte,
                text: cleaned,
            });
            mode_name = "fnc1".to_string();
        } else {
            let mode = match opts
                .mode
                .as_deref()
                .unwrap_or("auto")
                .to_ascii_lowercase()
                .as_str()
            {
                "auto" | "" => detect_mode(text),
                "numeric" => {
                    if !text.bytes().all(|b| b.is_ascii_digit()) {
                        return Err(EncodeError::payload(
                            "qrcode",
                            "numeric mode accepts digits only",
                        ));
                    }
                    QrMode::Numeric
                }
                "alphanumeric" => {
                    if !text.chars().all(|c| ALPHANUMERIC_CHARS.contains(c)) {
                        return Err(EncodeError::payload("qrcode", "alphanumeric mode accepts digits, uppercase letters and ' $%*+-./:' only"));
                    }
                    QrMode::Alphanumeric
                }
                "byte" => QrMode::Byte,
                "kanji" => {
                    if let Some(bad) = text.chars().find(|c| kanji_shift_jis_value(*c).is_none()) {
                        return Err(EncodeError::character(
                            "qrcode",
                            bad,
                            text.chars().position(|c| c == bad).unwrap_or(0),
                            "kanji mode accepts Shift JIS double-byte characters only (no ASCII or unmappable code points)",
                        ));
                    }
                    QrMode::Kanji
                }
                other => {
                    return Err(EncodeError::param(
                        "mode",
                        other.to_string(),
                        "QR mode must be auto, numeric, alphanumeric, byte or kanji",
                    ))
                }
            };
            mode_name = mode.name().to_string();
            parts.push(QrPart::Data {
                mode,
                text: text.to_string(),
            });
        }
    }
    if let Some(sa) = &opts.structured_append {
        if mode_name == "fnc1" {
            return Err(EncodeError::param(
                "structuredAppend",
                "",
                "QR Structured Append cannot be combined with GS1/FNC1 mode",
            ));
        }
        if !(2..=16).contains(&sa.total) {
            return Err(EncodeError::param(
                "structuredAppend.total",
                sa.total.to_string(),
                "Structured Append total must be 2..=16",
            ));
        }
        if sa.index >= sa.total {
            return Err(EncodeError::param(
                "structuredAppend.index",
                sa.index.to_string(),
                "Structured Append index must be 0..total-1",
            ));
        }
        parts.insert(
            0,
            QrPart::StructuredAppend {
                index: sa.index,
                total: sa.total,
                parity: sa.parity,
            },
        );
    }

    let max_auto_byte = opts.max_auto_byte_version.unwrap_or(40);
    let forced_version = opts
        .version
        .as_deref()
        .and_then(|s| s.trim().parse::<u32>().ok());
    let version = choose_version(&parts, ec_index, forced_version, max_auto_byte, gs1)?;
    let size = (version * 4 + 17) as usize;
    let structure = block_structure(version, ec_index);
    let (data_cw, payload_cw_count) =
        build_data_codewords(&parts, version, structure.data_codewords, gs1)?;
    debug_assert_eq!(data_cw.len(), structure.data_codewords);

    // Split into RS blocks, compute parity and interleave.
    let gf = Gf256Like::new(8, 0x11d);
    let mut data_blocks: Vec<Vec<u8>> = Vec::new();
    let mut ec_blocks: Vec<Vec<u8>> = Vec::new();
    let mut offset = 0;
    for b in 0..structure.num_blocks {
        let cnt = structure.data_counts[b];
        let block = data_cw[offset..offset + cnt].to_vec();
        offset += cnt;
        let ec = gf.rs_encode(&block, structure.ec_per_block);
        data_blocks.push(block);
        ec_blocks.push(ec);
    }
    let mut interleaved: Vec<u8> = Vec::with_capacity(structure.total_codewords);
    let max_data = structure.short_length
        + if structure.num_short < structure.num_blocks {
            1
        } else {
            0
        };
    for i in 0..max_data {
        for b in 0..structure.num_blocks {
            if i < data_blocks[b].len() {
                interleaved.push(data_blocks[b][i]);
            }
        }
    }
    for i in 0..structure.ec_per_block {
        for b in 0..structure.num_blocks {
            interleaved.push(ec_blocks[b][i]);
        }
    }

    // Build slot map (function patterns claim their modules).
    let mut slots: Vec<Vec<Option<usize>>> = vec![vec![None; size]; size];
    let mut slot_keys: Vec<Vec<String>> = vec![vec![String::new(); size]; size];
    let mut alignment_slugs: Vec<String> = Vec::new();
    let claim = |r: isize,
                 c: isize,
                 slots: &mut Vec<Vec<Option<usize>>>,
                 keys: &mut Vec<Vec<String>>,
                 key: &str| {
        if r < 0 || c < 0 || r >= size as isize || c >= size as isize {
            return;
        }
        let (ru, cu) = (r as usize, c as usize);
        if slots[ru][cu].is_none() {
            slots[ru][cu] = Some(0);
            keys[ru][cu] = key.to_string();
        }
    };

    let corners = [
        ("tl", 0usize, 0usize, 0usize, 0usize),
        ("tr", 0usize, size - 8, 0usize, 1usize),
        ("bl", size - 8, 0usize, 1usize, 0usize),
    ];
    for (slug, top, left, ftop, fleft) in corners {
        for r in 0..8 {
            for c in 0..8 {
                let inside = r >= ftop && r < ftop + 7 && c >= fleft && c < fleft + 7;
                let key = format!("{}{}", if inside { "finder-" } else { "separator-" }, slug);
                claim(
                    (top + r) as isize,
                    (left + c) as isize,
                    &mut slots,
                    &mut slot_keys,
                    &key,
                );
            }
        }
    }
    let positions = &ALIGNMENT_POSITIONS[version as usize];
    for (i, &pr) in positions.iter().enumerate() {
        for (j, &pc) in positions.iter().enumerate() {
            let last = positions.len() - 1;
            if (i == 0 && j == 0) || (i == 0 && j == last) || (i == last && j == 0) {
                continue;
            }
            let slug = format!("alignment-{}-{}", pr, pc);
            for r in (pr as isize - 2)..=(pr as isize + 2) {
                for c in (pc as isize - 2)..=(pc as isize + 2) {
                    claim(r, c, &mut slots, &mut slot_keys, &slug);
                }
            }
            alignment_slugs.push(slug);
        }
    }
    for i in 8..=(size.saturating_sub(9)) {
        claim(6, i as isize, &mut slots, &mut slot_keys, "timing-row");
        claim(i as isize, 6, &mut slots, &mut slot_keys, "timing-col");
    }
    for i in 0..=5 {
        claim(i as isize, 8, &mut slots, &mut slot_keys, "format-1");
    }
    claim(7, 8, &mut slots, &mut slot_keys, "format-1");
    claim(8, 8, &mut slots, &mut slot_keys, "format-1");
    claim(8, 7, &mut slots, &mut slot_keys, "format-1");
    for i in 0..=5 {
        claim(8, i as isize, &mut slots, &mut slot_keys, "format-1");
    }
    for i in 0..8 {
        claim(
            8,
            (size - 1 - i) as isize,
            &mut slots,
            &mut slot_keys,
            "format-2",
        );
    }
    for i in 8..15 {
        claim(
            (size - 15 + i) as isize,
            8,
            &mut slots,
            &mut slot_keys,
            "format-2",
        );
    }
    if version >= 7 {
        for i in 0..18 {
            let a = size - 11 + (i % 3);
            let b = i / 3;
            claim(
                a as isize,
                b as isize,
                &mut slots,
                &mut slot_keys,
                "version-1",
            );
            claim(
                b as isize,
                a as isize,
                &mut slots,
                &mut slot_keys,
                "version-2",
            );
        }
    }
    claim(
        (size - 8) as isize,
        8,
        &mut slots,
        &mut slot_keys,
        "dark-module",
    );

    // Draw fixed patterns.
    let mut base = vec![vec![0u8; size]; size];
    for r in 0..size {
        for c in 0..size {
            let key = &slot_keys[r][c];
            if key.is_empty() {
                continue;
            }
            if let Some(corner_slug) = key.strip_prefix("finder-") {
                let (_, top, left, ftop, fleft) = corners
                    .iter()
                    .find(|x| x.0 == corner_slug)
                    .copied()
                    .unwrap();
                let rr = (r - top - ftop) as isize - 3;
                let cc = (c - left - fleft) as isize - 3;
                base[r][c] = if rr.abs().max(cc.abs()) == 2 { 0 } else { 1 };
            } else if key.starts_with("separator-") {
                base[r][c] = 0;
            } else if let Some(rest) = key.strip_prefix("alignment-") {
                let parts: Vec<usize> = rest.split('-').map(|s| s.parse().unwrap()).collect();
                let d = (r as isize - parts[0] as isize)
                    .abs()
                    .max((c as isize - parts[1] as isize).abs());
                base[r][c] = if d == 1 { 0 } else { 1 };
            } else if key == "timing-row" {
                base[r][c] = if c % 2 == 0 { 1 } else { 0 };
            } else if key == "timing-col" {
                base[r][c] = if r % 2 == 0 { 1 } else { 0 };
            } else if key == "dark-module" {
                base[r][c] = 1;
            } else {
                base[r][c] = 0;
            }
        }
    }

    // Place codeword bits in zig-zag order.
    let mut bits = Vec::with_capacity(interleaved.len() * 8);
    for &b in &interleaved {
        push_bits(&mut bits, u32::from(b), 8);
    }
    let mut placement: Vec<Vec<Option<usize>>> = vec![vec![None; size]; size];
    let mut bit_idx = 0usize;
    let mut right: isize = size as isize - 1;
    while right >= 1 {
        if right == 6 {
            right = 5;
        }
        let upward = ((right + 1) & 2) == 0;
        for vert in 0..size {
            for col in 0..2isize {
                let c = (right - col) as usize;
                let r = if upward { size - 1 - vert } else { vert };
                if slot_keys[r][c].is_empty() && bit_idx < bits.len() {
                    base[r][c] = bits[bit_idx];
                    placement[r][c] = Some(bit_idx / 8);
                    bit_idx += 1;
                }
            }
        }
        right -= 2;
    }

    // Choose mask (forced or best penalty score).
    let best_mask = if let Some(m) = opts.mask {
        if m > 7 {
            return Err(EncodeError::param(
                "mask",
                m.to_string(),
                "mask must be 0..7",
            ));
        }
        m
    } else {
        let mut best = 0u8;
        let mut best_score = usize::MAX;
        for m in 0..8u8 {
            let mut cand = base.clone();
            apply_mask(&mut cand, &slots, m);
            write_format_bits(&mut cand, ec_index, m);
            let score = penalty_score(&cand);
            if score < best_score {
                best_score = score;
                best = m;
            }
        }
        best
    };

    let mut final_matrix = base.clone();
    apply_mask(&mut final_matrix, &slots, best_mask);
    write_format_bits(&mut final_matrix, ec_index, best_mask);
    write_version_bits(&mut final_matrix, version);

    // Flatten matrix and build structural maps and components.
    let mut flat_matrix = Vec::with_capacity(size * size);
    let mut function_mask = Vec::with_capacity(size * size);
    let mut reserved_mask = Vec::with_capacity(size * size);
    let mut flat_placement = Vec::with_capacity(size * size);
    for r in 0..size {
        for c in 0..size {
            flat_matrix.push(final_matrix[r][c]);
            flat_placement.push(placement[r][c]);
            let fm = if !slot_keys[r][c].is_empty() || placement[r][c].is_none() {
                1
            } else {
                0
            };
            function_mask.push(fm);
            reserved_mask.push(fm);
        }
    }

    // Components list in deterministic order matching the structure diagram convention.
    let fixed_order = [
        (
            "finder-tl",
            "Finder pattern (top left)",
            "fixed",
            "function",
        ),
        ("separator-tl", "Separator (top left)", "fixed", "function"),
        (
            "finder-tr",
            "Finder pattern (top right)",
            "fixed",
            "function",
        ),
        ("separator-tr", "Separator (top right)", "fixed", "function"),
        (
            "finder-bl",
            "Finder pattern (bottom left)",
            "fixed",
            "function",
        ),
        (
            "separator-bl",
            "Separator (bottom left)",
            "fixed",
            "function",
        ),
        ("timing-row", "Timing pattern (row 6)", "timing", "function"),
        (
            "timing-col",
            "Timing pattern (column 6)",
            "timing",
            "function",
        ),
    ];
    let mut components: Vec<QrComponent> = Vec::new();
    let mut key_to_comp_idx = std::collections::HashMap::new();
    let add_comp = |components: &mut Vec<QrComponent>,
                    map: &mut std::collections::HashMap<String, usize>,
                    key: String,
                    label: String,
                    kind: &str,
                    group: &str,
                    desc: &str,
                    cells: Vec<[usize; 2]>| {
        map.insert(key.clone(), components.len());
        let _ = bounds_of(&cells);
        components.push(QrComponent {
            id: key,
            label,
            kind: kind.to_string(),
            group: group.to_string(),
            description: desc.to_string(),
            cells,
        });
    };
    for (key, label, kind, group) in fixed_order {
        let mut cells = Vec::new();
        for r in 0..size {
            for c in 0..size {
                if slot_keys[r][c] == key {
                    cells.push([r, c]);
                }
            }
        }
        add_comp(
            &mut components,
            &mut key_to_comp_idx,
            key.to_string(),
            label.to_string(),
            kind,
            group,
            label,
            cells,
        );
    }
    for slug in &alignment_slugs {
        let mut cells = Vec::new();
        for r in 0..size {
            for c in 0..size {
                if &slot_keys[r][c] == slug {
                    cells.push([r, c]);
                }
            }
        }
        add_comp(
            &mut components,
            &mut key_to_comp_idx,
            slug.clone(),
            format!("Alignment pattern {slug}"),
            "alignment",
            "function",
            "5x5 alignment bullseye for local geometric reference.",
            cells,
        );
    }
    for key in ["format-1", "format-2"] {
        let mut cells = Vec::new();
        for r in 0..size {
            for c in 0..size {
                if slot_keys[r][c] == key {
                    cells.push([r, c]);
                }
            }
        }
        add_comp(
            &mut components,
            &mut key_to_comp_idx,
            key.to_string(),
            format!("Format information ({key})"),
            "format",
            "header",
            "15-bit BCH-protected EC level and mask field.",
            cells,
        );
    }
    if version >= 7 {
        for key in ["version-1", "version-2"] {
            let mut cells = Vec::new();
            for r in 0..size {
                for c in 0..size {
                    if slot_keys[r][c] == key {
                        cells.push([r, c]);
                    }
                }
            }
            add_comp(
                &mut components,
                &mut key_to_comp_idx,
                key.to_string(),
                format!("Version information ({key})"),
                "version",
                "header",
                "18-bit BCH-protected version field.",
                cells,
            );
        }
    }
    {
        let mut cells = Vec::new();
        for r in 0..size {
            for c in 0..size {
                if slot_keys[r][c] == "dark-module" {
                    cells.push([r, c]);
                }
            }
        }
        add_comp(
            &mut components,
            &mut key_to_comp_idx,
            "dark-module".to_string(),
            "Dark module".to_string(),
            "dark",
            "function",
            "Fixed dark module required by ISO/IEC 18004.",
            cells,
        );
    }
    /* Bucket every placed module by codeword index in one pass; walking the
    whole matrix once per codeword would be quadratic in the symbol size. */
    let mut cells_by_cw: Vec<Vec<[usize; 2]>> = vec![Vec::new(); structure.total_codewords];
    for r in 0..size {
        for c in 0..size {
            if let Some(cw_idx) = placement[r][c] {
                if let Some(bucket) = cells_by_cw.get_mut(cw_idx) {
                    bucket.push([r, c]);
                }
            }
        }
    }
    for cw_idx in 0..structure.total_codewords {
        let cells = std::mem::take(&mut cells_by_cw[cw_idx]);
        let is_data = cw_idx < structure.data_codewords;
        add_comp(
            &mut components,
            &mut key_to_comp_idx,
            format!("cw-{cw_idx}"),
            format!(
                "{} codeword {}",
                if is_data { "Data" } else { "Error correction" },
                cw_idx
            ),
            if is_data { "data" } else { "ec" },
            "data",
            if is_data {
                "Eight bits of encoded message data."
            } else {
                "Eight Reed-Solomon parity bits."
            },
            cells,
        );
    }
    {
        let mut cells = Vec::new();
        for r in 0..size {
            for c in 0..size {
                if slot_keys[r][c].is_empty() && placement[r][c].is_none() {
                    cells.push([r, c]);
                }
            }
        }
        add_comp(
            &mut components,
            &mut key_to_comp_idx,
            "remainder-bits".to_string(),
            "Remainder bits".to_string(),
            "fixed",
            "function",
            "Unused light modules at end of encoding region.",
            cells,
        );
    }

    let mut module_colors = vec![0usize; size * size];
    for (comp_idx, comp) in components.iter().enumerate() {
        for cell in &comp.cells {
            module_colors[cell[0] * size + cell[1]] = comp_idx;
        }
    }

    // RS block metadata in interleaved index space.
    let mut blocks_info = Vec::new();
    let mut blocks_json_arr = Vec::new();
    let mut idx_for_json = 0;
    for b in 0..structure.num_blocks {
        blocks_info.push(RsBlockInfo {
            index: b,
            data_len: structure.data_counts[b],
            ec_len: structure.ec_per_block,
            data_start: b,
            ec_start: structure.data_codewords + b,
        });
        blocks_json_arr.push(serde_json::json!({
            "index": idx_for_json, "kind": "data", "ecBlockIndex": b,
            "startCodeword": b, "codewordCount": structure.data_counts[b],
            "dataCodewords": structure.data_counts[b], "ecCodewords": structure.ec_per_block,
            "totalCodewords": structure.data_counts[b] + structure.ec_per_block
        }));
        idx_for_json += 1;
        blocks_json_arr.push(serde_json::json!({
            "index": idx_for_json, "kind": "ec", "ecBlockIndex": b,
            "startCodeword": structure.data_codewords + b, "codewordCount": structure.ec_per_block,
            "dataCodewords": structure.data_counts[b], "ecCodewords": structure.ec_per_block,
            "totalCodewords": structure.data_counts[b] + structure.ec_per_block
        }));
        idx_for_json += 1;
    }
    let blocks_json = serde_json::Value::Array(blocks_json_arr);

    let data_modules = structure.data_codewords * 8;
    let ec_modules = structure.ec_codewords * 8;
    let byte_cc = if version <= 9 { 8 } else { 16 };
    let summary = QrSummary {
        module_count: size * size,
        data_modules,
        ec_modules,
        function_modules: size * size - data_modules - ec_modules,
        data_capacity_bytes: (structure.data_codewords * 8 - (4 + byte_cc)) / 8,
    };

    Ok(QrOutput {
        size,
        matrix: flat_matrix,
        function_mask,
        reserved_mask,
        placement: flat_placement,
        module_colors,
        components,
        version,
        ec_level: EC_LEVEL_NAMES[ec_index].to_string(),
        mask: best_mask,
        mode_name,
        data_codewords: structure.data_codewords,
        ec_codewords: structure.ec_codewords,
        total_codewords: structure.total_codewords,
        blocks_json,
        summary,
        interleaved: interleaved.clone(),
        payload_codewords: payload_cw_count,
    })
}

/// Encodes a QR symbol into the unified `Symbol` model.
pub fn encode_qr_symbol(
    sym: SymbologyId,
    text: &str,
    opts: &crate::model::EncodeOptions,
) -> EncodeResult<Symbol> {
    let is_gs1 = sym == SymbologyId::Gs1QrCode;
    let effective_text = if matches!(sym, SymbologyId::Gs1QrDigitalLink) {
        // Digital Link QR carries the plain URI (no FNC1).
        text
    } else {
        text
    };
    let q = encode_qr_rich(effective_text, opts, Some(is_gs1))?;
    let segments: Vec<Segment> = q
        .components
        .iter()
        .map(|c| {
            let role = match c.kind.as_str() {
                "fixed" if c.id.starts_with("finder") => SegmentRole::Finder,
                "fixed" => SegmentRole::Separator,
                "alignment" => SegmentRole::Alignment,
                "timing" => SegmentRole::Timing,
                "format" => SegmentRole::FormatInfo,
                "version" => SegmentRole::VersionInfo,
                "dark" => SegmentRole::DarkModule,
                "ec" => SegmentRole::EcCodeword,
                _ => SegmentRole::PayloadCodeword,
            };
            let group = match c.group.as_str() {
                "function" => SegmentGroup::Function,
                "header" => SegmentGroup::Header,
                _ => {
                    if role == SegmentRole::EcCodeword {
                        SegmentGroup::ErrorCorrection
                    } else {
                        SegmentGroup::Data
                    }
                }
            };
            Segment {
                id: c.id.clone(),
                label: c.label.clone(),
                role,
                group,
                runs: c
                    .cells
                    .iter()
                    .map(|cell| cell[0] * q.size + cell[1])
                    .collect(),
                cells: c.cells.clone(),
                text: None,
            }
        })
        .collect();

    // Build RS block layout info for CodewordInfo.
    let structure = block_structure(
        q.version,
        match q.ec_level.as_str() {
            "L" => 0,
            "M" => 1,
            "Q" => 2,
            _ => 3,
        },
    );
    let mut rs_blocks = Vec::new();
    for b in 0..structure.num_blocks {
        rs_blocks.push(RsBlockInfo {
            index: b,
            data_len: structure.data_counts[b],
            ec_len: structure.ec_per_block,
            data_start: b,
            ec_start: structure.data_codewords + b,
        });
    }
    let codeword_info = CodewordInfo {
        codewords: q.interleaved.iter().map(|&b| u16::from(b)).collect(),
        data_codewords: structure.data_codewords,
        payload_codewords: q.payload_codewords,
        pad_codewords: structure.data_codewords.saturating_sub(q.payload_codewords),
        ec_codewords: structure.ec_codewords,
        parity_start: structure.data_codewords,
        num_blocks: structure.num_blocks,
        blocks: rs_blocks,
        placement: q.placement.clone(),
        repair_budget: structure.ec_per_block / 2,
    };

    Ok(Symbol {
        symbology: sym,
        geometry: Geometry::Matrix {
            width: q.size as u32,
            height: q.size as u32,
            dark: q.matrix,
        },
        segments,
        codewords: Some(codeword_info),
        meta: SymbolMeta {
            symbology: sym,
            version: Some(q.version.to_string()),
            ec_level: Some(q.ec_level),
            mask: Some(q.mask),
            rows: Some(q.size as u32),
            columns: Some(q.size as u32),
            eci: None,
            symbology_identifier: sym.symbology_identifier().to_string(),
            hri: text.to_string(),
            quiet_zone: sym.default_quiet_zone(),
        },
    })
}
