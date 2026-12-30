//! Long-tail 1D and postal encoders: USPS FIM, Pharmacode Two-Track, Telepen
//! and Japan Post 4-state customer barcode.
//!
//! Algorithms follow the specifications and reproduce libzint / BWIPP module
//! and bar-geometry output.

use crate::error::{EncodeError, EncodeResult};
use crate::model::{
    EncodeOptions, Geometry, Segment, SegmentGroup, SegmentRole, Symbol, SymbolMeta, SymbologyId,
};
use crate::tables::telepen::TELE_TABLE;

fn make_linear_symbol(
    sym: SymbologyId,
    runs: Vec<u16>,
    hri: String,
    segments: Vec<Segment>,
    quiet_zone: u32,
) -> Symbol {
    Symbol {
        symbology: sym,
        geometry: Geometry::Linear {
            runs,
            bar_heights: Vec::new(),
        },
        segments,
        codewords: None,
        meta: SymbolMeta {
            symbology: sym,
            version: None,
            ec_level: None,
            mask: None,
            rows: Some(1),
            columns: None,
            eci: None,
            symbology_identifier: sym.symbology_identifier().to_string(),
            hri,
            quiet_zone,
        },
    }
}

/// Encodes a USPS Facing Identification Mark (FIM A-E).
pub fn encode_fim(text: &str, _opts: &EncodeOptions) -> EncodeResult<Symbol> {
    let trimmed = text.trim().to_ascii_uppercase();
    let pattern: &[u16] = match trimmed.as_str() {
        "A" => &[1, 1, 1, 5, 1, 5, 1, 1, 1],
        "B" => &[1, 3, 1, 1, 1, 3, 1, 1, 1, 3, 1],
        "C" => &[1, 1, 1, 3, 1, 3, 1, 3, 1, 1, 1],
        "D" => &[1, 1, 1, 1, 1, 3, 1, 3, 1, 1, 1, 1, 1],
        "E" => &[1, 3, 1, 7, 1, 3, 1],
        "" => return Err(EncodeError::EmptyInput),
        other => {
            return Err(EncodeError::payload(
                "fim",
                format!("FIM accepts a single letter A, B, C, D or E (got \"{other}\")"),
            ))
        }
    };
    let segments = vec![Segment {
        id: "fim-bars".into(),
        label: format!("FIM {trimmed} bars"),
        role: SegmentRole::Data,
        group: SegmentGroup::Data,
        runs: (0..pattern.len()).collect(),
        cells: Vec::new(),
        text: Some(trimmed.clone()),
    }];
    Ok(make_linear_symbol(
        SymbologyId::Fim,
        pattern.to_vec(),
        trimmed,
        segments,
        10,
    ))
}

fn pharma_two_calc(mut tester: u32) -> String {
    let mut digits: Vec<char> = Vec::new();
    loop {
        match tester % 3 {
            0 => {
                digits.push('3');
                tester = (tester - 3) / 3;
            }
            1 => {
                digits.push('1');
                tester = (tester - 1) / 3;
            }
            _ => {
                digits.push('2');
                tester = (tester - 2) / 3;
            }
        }
        if tester == 0 {
            break;
        }
    }
    digits.iter().rev().collect()
}

/// Encodes a Pharmacode Two-Track symbol (value 4..=64570080) as a 2-row matrix.
pub fn encode_pharmacode_two(text: &str, _opts: &EncodeOptions) -> EncodeResult<Symbol> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if !trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::payload(
            "pharmacode2",
            "Pharmacode Two-Track accepts digits only",
        ));
    }
    if trimmed.len() > 8 {
        return Err(EncodeError::length(
            "pharmacode2",
            trimmed.len(),
            "Pharmacode Two-Track accepts at most 8 digits (4 to 64570080)",
        ));
    }
    let value: u32 = trimmed
        .parse()
        .map_err(|_| EncodeError::payload("pharmacode2", "invalid Pharmacode Two-Track value"))?;
    if !(4..=64_570_080).contains(&value) {
        return Err(EncodeError::payload(
            "pharmacode2",
            format!("Pharmacode Two-Track value {value} is out of range (4 to 64570080)"),
        ));
    }
    let pattern = pharma_two_calc(value);
    let bars = pattern.chars().count();
    let width = (bars * 2 - 1) as u32;
    let mut dark = vec![0u8; (width as usize) * 2];
    let mut segments = Vec::with_capacity(bars);
    for (i, ch) in pattern.chars().enumerate() {
        let col = i * 2;
        let mut cells = Vec::new();
        // Track 0 (top) carries digits 2 and 3; track 1 (bottom) carries 1 and 3.
        if ch == '2' || ch == '3' {
            dark[col] = 1;
            cells.push([0usize, col]);
        }
        if ch == '1' || ch == '3' {
            dark[width as usize + col] = 1;
            cells.push([1usize, col]);
        }
        segments.push(Segment {
            id: format!("bar-{i}"),
            label: format!("Bar {} — track code {ch}", i + 1),
            role: SegmentRole::Data,
            group: SegmentGroup::Data,
            runs: Vec::new(),
            cells,
            text: Some(ch.to_string()),
        });
    }
    Ok(Symbol {
        symbology: SymbologyId::PharmacodeTwoTrack,
        geometry: Geometry::Matrix {
            width,
            height: 2,
            dark,
        },
        segments,
        codewords: None,
        meta: SymbolMeta {
            symbology: SymbologyId::PharmacodeTwoTrack,
            version: None,
            ec_level: None,
            mask: None,
            rows: Some(2),
            columns: Some(width),
            eci: None,
            symbology_identifier: SymbologyId::PharmacodeTwoTrack
                .symbology_identifier()
                .to_string(),
            hri: trimmed.to_string(),
            quiet_zone: 10,
        },
    })
}

fn tele_pattern_to_runs(pattern: &str) -> Vec<u16> {
    pattern.bytes().map(|b| u16::from(b - b'0')).collect()
}

/// Encodes Telepen ASCII (default) or compressed numeric (`mode: "numeric"`).
pub fn encode_telepen(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if !text.is_ascii() {
        return Err(EncodeError::payload(
            "telepen",
            "Telepen accepts 7-bit ASCII characters only",
        ));
    }
    let numeric = matches!(
        opts.mode
            .as_deref()
            .map(str::trim)
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("numeric") | Some("compressed") | Some("num")
    );
    let mut runs: Vec<u16> = Vec::new();
    let mut sum: usize = 0;
    if numeric {
        if !text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(EncodeError::payload(
                "telepen",
                "Telepen compressed numeric mode accepts digits only",
            ));
        }
        let digits = if text.len() % 2 == 1 {
            format!("0{text}")
        } else {
            text.to_string()
        };
        let start = tele_pattern_to_runs(TELE_TABLE[0x5F]);
        runs.extend(start);
        let bytes = digits.as_bytes();
        let mut i = 0;
        while i + 1 < bytes.len() {
            let d1 = usize::from(bytes[i] - b'0');
            let d2 = usize::from(bytes[i + 1] - b'0');
            let glyph = 10 * d1 + d2 + 27;
            sum += glyph;
            runs.extend(tele_pattern_to_runs(TELE_TABLE[glyph]));
            i += 2;
        }
    } else {
        let start = tele_pattern_to_runs(TELE_TABLE[0x5F]);
        runs.extend(start);
        for b in text.bytes() {
            let idx = usize::from(b);
            if idx > 0x7F {
                return Err(EncodeError::payload(
                    "telepen",
                    "Telepen accepts 7-bit ASCII characters only",
                ));
            }
            sum += idx;
            runs.extend(tele_pattern_to_runs(TELE_TABLE[idx]));
        }
    }
    let mut check = 127 - (sum % 127);
    if check == 127 {
        check = 0;
    }
    runs.extend(tele_pattern_to_runs(TELE_TABLE[check]));
    runs.extend(tele_pattern_to_runs(TELE_TABLE[0x7A]));
    let segments = vec![Segment {
        id: "telepen-body".into(),
        label: "Telepen symbol characters".into(),
        role: SegmentRole::Data,
        group: SegmentGroup::Data,
        runs: (0..runs.len()).collect(),
        cells: Vec::new(),
        text: None,
    }];
    Ok(make_linear_symbol(
        SymbologyId::Telepen,
        runs,
        text.to_string(),
        segments,
        10,
    ))
}

const JP_TABLE: [(u8, u8, u8); 19] = [
    (0, 0, 3),
    (0, 2, 1),
    (2, 0, 1),
    (0, 1, 2),
    (0, 3, 0),
    (2, 1, 0),
    (1, 0, 2),
    (1, 2, 0),
    (3, 0, 0),
    (0, 3, 3),
    (3, 0, 3),
    (2, 1, 3),
    (2, 3, 1),
    (1, 2, 3),
    (3, 2, 1),
    (1, 3, 2),
    (3, 1, 2),
    (3, 3, 0),
    (0, 0, 0),
];
const KASUTSET: &[u8] = b"1234567890-abcdefgh";
const CHKASUTSET: &[u8] = b"0123456789-abcdefgh";

fn kasu_posn(ch: u8) -> EncodeResult<usize> {
    KASUTSET.iter().position(|&c| c == ch).ok_or_else(|| {
        EncodeError::payload(
            "japanpost",
            format!("invalid KASUT character '{}'", ch as char),
        )
    })
}

fn chk_posn(ch: u8) -> EncodeResult<usize> {
    CHKASUTSET.iter().position(|&c| c == ch).ok_or_else(|| {
        EncodeError::payload(
            "japanpost",
            format!("invalid KASUT character '{}'", ch as char),
        )
    })
}

fn jp_postal_sbs(n_bars: usize) -> Vec<f32> {
    let mut sbs = Vec::with_capacity(n_bars * 2);
    for _ in 1..n_bars {
        sbs.push(1.44);
        sbs.push(1.872);
    }
    sbs.push(1.44);
    sbs
}

fn jp_four_state_metrics(encoded: &[u8], height: f32) -> (Vec<f32>, Vec<f32>) {
    let mut bhs = Vec::with_capacity(encoded.len());
    let mut bbs = Vec::with_capacity(encoded.len());
    for &e in encoded {
        let (bb, bh) = match e {
            b'0' => (3.0 * height / 8.0, 2.0 * height / 8.0),
            b'1' => (0.0, 5.0 * height / 8.0),
            b'2' => (3.0 * height / 8.0, 5.0 * height / 8.0),
            b'3' => (0.0, 8.0 * height / 8.0),
            _ => unreachable!(),
        };
        bbs.push(bb);
        bhs.push(bh);
    }
    (bhs, bbs)
}

/// Encodes a Japan Post customer barcode (Kasutama 4-state).
pub fn encode_japanpost(text: &str, _opts: &EncodeOptions) -> EncodeResult<Symbol> {
    let source = text.trim().to_ascii_uppercase();
    if source.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if source.len() > 20 {
        return Err(EncodeError::length(
            "japanpost",
            source.len(),
            "Japan Post barcode accepts at most 20 characters",
        ));
    }
    let bytes: Vec<u8> = source.bytes().collect();
    if let Some(bad) = bytes
        .iter()
        .find(|b| !(b.is_ascii_digit() || **b == b'-' || b.is_ascii_uppercase()))
    {
        return Err(EncodeError::character(
            "japanpost",
            *bad as char,
            0,
            "Japan Post accepts digits, uppercase letters and '-' only",
        ));
    }
    let mut inter = vec![b'd'; 20];
    let mut pos = 0usize;
    let mut src_i = 0usize;
    while src_i < bytes.len() && pos < 20 {
        let c = bytes[src_i];
        if c.is_ascii_digit() || c == b'-' {
            inter[pos] = c;
            pos += 1;
        } else {
            let (prefix, digit) = if c <= b'J' {
                (b'a', c - b'A')
            } else if c <= b'T' {
                (b'b', c - b'K')
            } else {
                (b'c', c - b'U')
            };
            if pos + 1 >= 20 {
                return Err(EncodeError::length(
                    "japanpost",
                    source.len(),
                    "Japan Post input expands to more than 20 symbol characters",
                ));
            }
            inter[pos] = prefix;
            inter[pos + 1] = b'0' + digit;
            pos += 2;
        }
        src_i += 1;
    }
    if src_i != bytes.len() {
        return Err(EncodeError::length(
            "japanpost",
            source.len(),
            "Japan Post input expands to more than 20 symbol characters",
        ));
    }
    let mut dest: Vec<u8> = Vec::with_capacity(67);
    let start_stop: [u8; 3] = [0, 2, 0];
    dest.push(start_stop[0]);
    dest.push(start_stop[1]);
    let mut sum = 0usize;
    for &ch in &inter {
        let idx = kasu_posn(ch)?;
        let t = JP_TABLE[idx];
        dest.extend_from_slice(&[t.0, t.1, t.2]);
        sum += chk_posn(ch)?;
    }
    let mut check = 19 - (sum % 19);
    if check == 19 {
        check = 0;
    }
    let check_char = if check <= 9 {
        b'0' + check as u8
    } else if check == 10 {
        b'-'
    } else {
        b'a' + (check - 11) as u8
    };
    let check_idx = kasu_posn(check_char)?;
    let t = JP_TABLE[check_idx];
    dest.extend_from_slice(&[t.0, t.1, t.2]);
    dest.push(start_stop[1]);
    dest.push(start_stop[2]);
    // Convert zint 4-state codes (0 full, 1 ascender, 2 descender, 3 tracker)
    // to the shared BWIPP-style codes (0 tracker, 1 descender, 2 ascender, 3 full).
    let encoded: Vec<u8> = dest
        .iter()
        .map(|&v| match v {
            0 => b'3',
            1 => b'2',
            2 => b'1',
            _ => b'0',
        })
        .collect();
    let height = 0.175f32;
    let (bhs, bbs) = jp_four_state_metrics(&encoded, height);
    let n = bhs.len();
    Ok(Symbol {
        symbology: SymbologyId::JapanPost,
        geometry: Geometry::LinearVariable {
            widths: jp_postal_sbs(n),
            bar_heights_in: bhs,
            bar_baselines_in: bbs,
            height_in: height,
        },
        segments: Vec::new(),
        codewords: None,
        meta: SymbolMeta {
            symbology: SymbologyId::JapanPost,
            version: None,
            ec_level: None,
            mask: None,
            rows: Some(1),
            columns: None,
            eci: None,
            symbology_identifier: SymbologyId::JapanPost.symbology_identifier().to_string(),
            hri: source,
            quiet_zone: 10,
        },
    })
}
