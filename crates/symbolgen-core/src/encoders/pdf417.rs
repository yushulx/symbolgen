//! PDF417 encoder (ISO/IEC 15438) in pure Rust with full codeword and row-cell structure metadata.

use crate::common::rs_encode_prime_field;
use crate::error::{EncodeError, EncodeResult};
use crate::model::{
    CodewordInfo, Geometry, Segment, SegmentGroup, SegmentRole, Symbol, SymbolMeta, SymbologyId,
};
use crate::tables::pdf417::CLUSTERS;

const START_PATTERN: &str = "11111111010101000";
const STOP_PATTERN: &str = "111111101000101001";
const MAX_TOTAL: usize = 928;
const MAX_ROWS: usize = 90;
const MAX_COLUMNS: usize = 30;

#[derive(Clone, Copy, PartialEq, Eq)]
enum TextSubMode {
    Alpha,
    Lower,
    Mixed,
    Punct,
}

fn submode_value(m: TextSubMode, ch: char) -> Option<u32> {
    match m {
        TextSubMode::Alpha => match ch {
            'A'..='Z' => Some(ch as u32 - 'A' as u32),
            ' ' => Some(26),
            _ => None,
        },
        TextSubMode::Lower => match ch {
            'a'..='z' => Some(ch as u32 - 'a' as u32),
            ' ' => Some(26),
            _ => None,
        },
        TextSubMode::Mixed => match ch {
            '0'..='9' => Some(ch as u32 - '0' as u32),
            ' ' => Some(26),
            '&' => Some(10),
            '\r' => Some(11),
            '\t' => Some(12),
            ',' => Some(13),
            ':' => Some(14),
            '#' => Some(15),
            '-' => Some(16),
            '.' => Some(17),
            '$' => Some(18),
            '/' => Some(19),
            '+' => Some(20),
            '%' => Some(21),
            '*' => Some(22),
            '=' => Some(23),
            '^' => Some(24),
            _ => None,
        },
        TextSubMode::Punct => {
            const PUNCT: [char; 29] = [
                ';', '<', '>', '@', '[', '\\', ']', '_', '`', '~', '!', '\r', '\t', ',', ':', '\n',
                '-', '.', '$', '/', '"', '|', '*', '(', ')', '?', '{', '}', '\'',
            ];
            PUNCT.iter().position(|&c| c == ch).map(|i| i as u32)
        }
    }
}

fn preferred_mode(ch: char) -> TextSubMode {
    if submode_value(TextSubMode::Alpha, ch).is_some() {
        TextSubMode::Alpha
    } else if submode_value(TextSubMode::Lower, ch).is_some() {
        TextSubMode::Lower
    } else if submode_value(TextSubMode::Mixed, ch).is_some() {
        TextSubMode::Mixed
    } else {
        TextSubMode::Punct
    }
}

fn latch_sequence(from: TextSubMode, to: TextSubMode) -> Vec<u32> {
    use TextSubMode::*;
    match (from, to) {
        (Alpha, Lower) => vec![27],
        (Alpha, Mixed) => vec![28],
        (Alpha, Punct) => vec![28, 25],
        (Lower, Mixed) => vec![28],
        (Lower, Alpha) => vec![28, 28],
        (Lower, Punct) => vec![28, 25],
        (Mixed, Alpha) => vec![28],
        (Mixed, Lower) => vec![27],
        (Mixed, Punct) => vec![25],
        (Punct, Alpha) => vec![29],
        (Punct, Mixed) => vec![29, 28],
        (Punct, Lower) => vec![29, 28, 27],
        _ => Vec::new(),
    }
}

fn in_text_set(ch: char) -> bool {
    submode_value(TextSubMode::Alpha, ch).is_some()
        || submode_value(TextSubMode::Lower, ch).is_some()
        || submode_value(TextSubMode::Mixed, ch).is_some()
        || submode_value(TextSubMode::Punct, ch).is_some()
}

fn text_to_values(text: &[char]) -> Vec<u32> {
    let mut values = Vec::new();
    let mut mode = TextSubMode::Alpha;
    for i in 0..text.len() {
        let ch = text[i];
        if let Some(v) = submode_value(mode, ch) {
            values.push(v);
            continue;
        }
        let target = preferred_mode(ch);
        let next = text.get(i + 1).copied();
        if target == TextSubMode::Punct && next.is_some_and(|n| submode_value(mode, n).is_some()) {
            values.push(29); // Punctuation shift (PS)
            values.push(submode_value(TextSubMode::Punct, ch).unwrap());
            continue;
        }
        if mode == TextSubMode::Lower
            && target == TextSubMode::Alpha
            && next.is_some_and(|n| submode_value(TextSubMode::Lower, n).is_some())
        {
            values.push(27); // Alpha shift (AS)
            values.push(submode_value(TextSubMode::Alpha, ch).unwrap());
            continue;
        }
        let mut path = latch_sequence(mode, target);
        if path.is_empty() && mode != target {
            path = latch_sequence(mode, TextSubMode::Alpha);
            path.extend(latch_sequence(TextSubMode::Alpha, target));
        }
        values.extend(path);
        mode = target;
        values.push(submode_value(mode, ch).unwrap());
    }
    values
}

fn values_to_codewords(values: &[u32]) -> Vec<u16> {
    let mut out = Vec::new();
    for pair in values.chunks(2) {
        let hi = pair[0];
        let lo = if pair.len() > 1 { pair[1] } else { 29 };
        out.push((hi * 30 + lo) as u16);
    }
    out
}

fn bytes_to_codewords(bytes: &[u8]) -> Vec<u16> {
    if bytes.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    out.push(if bytes.len() % 6 == 0 { 924 } else { 901 });
    let mut i = 0;
    while i + 6 <= bytes.len() {
        let mut n: u64 = 0;
        for k in 0..6 {
            n = n * 256 + u64::from(bytes[i + k]);
        }
        let mut group = [0u16; 5];
        for d in (0..5).rev() {
            group[d] = (n % 900) as u16;
            n /= 900;
        }
        out.extend_from_slice(&group);
        i += 6;
    }
    while i < bytes.len() {
        out.push(u16::from(bytes[i]));
        i += 1;
    }
    out
}

/// Numeric compaction using latch 902: groups of up to 38 digits packed via base-900 conversion in u128.
/// (38 digits prefixed with sentinel '1' form a 39-digit integer below u128::MAX = 3.4e38.)
fn numeric_to_codewords(digits: &[u8]) -> Vec<u16> {
    let mut out = vec![902];
    let mut pos = 0;
    while pos < digits.len() {
        let end = (pos + 38).min(digits.len());
        let mut s = String::from("1");
        for &b in &digits[pos..end] {
            s.push(b as char);
        }
        let mut n: u128 = s.parse().unwrap();
        let mut group = Vec::new();
        while n > 0 {
            group.push((n % 900) as u16);
            n /= 900;
        }
        group.reverse();
        out.extend(group);
        pos = end;
    }
    out
}

fn count_leading_digits(chars: &[char], from: usize) -> usize {
    let mut n = 0;
    while from + n < chars.len() && chars[from + n].is_ascii_digit() {
        n += 1;
    }
    n
}

/// Compaction strategy selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfCompaction {
    /// ISO high-level compaction (numeric runs, text sub-modes, byte runs).
    Auto,
    /// Text/byte only (matches legacy structure diagram encoder output bit-for-bit).
    TextByte,
}

fn payload_codewords(text: &str, strategy: PdfCompaction) -> Vec<u16> {
    if text.is_empty() {
        return Vec::new();
    }
    if strategy == PdfCompaction::TextByte {
        if text.chars().all(in_text_set) {
            return values_to_codewords(&text_to_values(&text.chars().collect::<Vec<_>>()));
        }
        return bytes_to_codewords(text.as_bytes());
    }

    // Auto strategy: segment numeric runs (>= 13 digits -> numeric compaction), text runs and non-text byte runs.
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<u16> = Vec::new();
    let mut i = 0;
    let mut last_mode = 0u8; // 0 = initial/text, 1 = byte, 2 = numeric
    while i < chars.len() {
        let dr = count_leading_digits(&chars, i);
        if dr >= 13 {
            let end = i + dr;
            let digits: Vec<u8> = chars[i..end].iter().map(|&c| c as u8).collect();
            if last_mode != 2 {
                out.push(902);
                last_mode = 2;
            }
            // numeric_to_codewords emits its own leading 902; strip duplicate header.
            let nc = numeric_to_codewords(&digits);
            out.extend_from_slice(&nc[1..]);
            i = end;
            continue;
        }
        if in_text_set(chars[i]) {
            // Consume consecutive text characters (stopping before long numeric runs handled next).
            let start = i;
            let mut t_end = i;
            while t_end < chars.len()
                && in_text_set(chars[t_end])
                && count_leading_digits(&chars, t_end) < 13
            {
                t_end += 1;
            }
            if last_mode != 0 {
                out.push(900); // Text compaction latch
                last_mode = 0;
            }
            let seg: String = chars[start..t_end].iter().collect();
            if last_mode == 0 {
                out.extend(values_to_codewords(&text_to_values(
                    &seg.chars().collect::<Vec<_>>(),
                )));
            }
            i = t_end;
            continue;
        }
        // Non-text byte run until next long digit run (>=13 digits).
        let start = i;
        let mut b_end = i;
        while b_end < chars.len() && count_leading_digits(&chars, b_end) < 13 {
            // Also switch back to text if a long run of text characters accumulates? Keeping simple byte run is valid.
            b_end += 1;
        }
        let seg: String = chars[start..b_end].iter().collect();
        if last_mode == 1 {
            // Already in byte compaction: cannot append raw bytes without 901/924 latch unless previous ended raw.
            // Use latch 901 followed by 924? Simplest safe: always emit explicit 901/924 latch per byte run.
        }
        out.extend(bytes_to_codewords(seg.as_bytes()));
        last_mode = 1;
        i = b_end;
    }
    out
}

/// Rich PDF417 output with full codeword and row structure metadata.
#[derive(Debug, Clone)]
pub struct Pdf417Output {
    pub ec_level: u8,
    pub ec_codewords: usize,
    pub columns: usize,
    pub rows: usize,
    pub total_codewords: usize,
    pub data_codewords: usize,
    pub payload_codewords: usize,
    pub pad_codewords: usize,
    pub codewords: Vec<u16>,
    pub parity_start: usize,
    /// Core module rows (height = `rows`, width = `17*columns + 69`), 1 module per bit.
    pub matrix: Vec<u8>,
    pub width: usize,
    /// Row indicator values per row (`(left_indicator, right_indicator, cluster_base)`).
    pub indicators: Vec<(usize, usize, usize)>,
    pub repair_budget: usize,
    pub truncated: bool,
}

fn bits_of17(value: u32) -> Vec<u8> {
    (0..17).rev().map(|i| ((value >> i) & 1) as u8).collect()
}

pub fn encode_pdf417_rich(
    text: &str,
    ec_level_opt: Option<u8>,
    columns_opt: Option<u32>,
    rows_opt: Option<u32>,
    strategy: PdfCompaction,
) -> EncodeResult<Pdf417Output> {
    encode_pdf417_rich_opts(
        text,
        ec_level_opt,
        columns_opt,
        rows_opt,
        strategy,
        false,
        &[],
    )
}

/// Rich PDF417 encoding with optional Compact/Truncated layout and a pre-built
/// Macro PDF417 control block appended to the payload codewords.
pub fn encode_pdf417_rich_opts(
    text: &str,
    ec_level_opt: Option<u8>,
    columns_opt: Option<u32>,
    rows_opt: Option<u32>,
    strategy: PdfCompaction,
    truncated: bool,
    macro_codewords: &[u16],
) -> EncodeResult<Pdf417Output> {
    let level = ec_level_opt.unwrap_or(2);
    if level > 8 {
        return Err(EncodeError::param(
            "eclevel",
            level.to_string(),
            "PDF417 EC level must be 0..8",
        ));
    }
    let k = 1usize << (level as usize + 1);
    let mut payload = payload_codewords(text, strategy);
    payload.extend_from_slice(macro_codewords);
    let m = payload.len();
    if m + k + 1 > MAX_TOTAL {
        return Err(EncodeError::capacity(
            "pdf417",
            m + k + 1,
            MAX_TOTAL,
            format!("{m} payload codewords plus {k} error correction codewords exceed limit"),
        ));
    }

    let (columns, rows) = if let Some(r) = rows_opt {
        let c = columns_opt
            .map(|c| c as usize)
            .unwrap_or_else(|| ((m + k + r as usize - 1) / r as usize).max(1));
        let c = c.min(MAX_COLUMNS).max(1);
        (c, r as usize)
    } else if let Some(c) = columns_opt {
        let c = (c as usize).min(MAX_COLUMNS).max(1);
        let r = ((m + k + 1).div_ceil(c)).max(3);
        (c, r)
    } else {
        let c = (((m + k) as f64 / 3.0).sqrt().round() as usize)
            .min(MAX_COLUMNS)
            .max(1);
        let r = ((m + k + 1).div_ceil(c)).max(3);
        (c, r)
    };
    if rows > MAX_ROWS {
        return Err(EncodeError::capacity(
            "pdf417",
            rows,
            MAX_ROWS,
            "symbol would exceed 90-row PDF417 limit",
        ));
    }
    if rows < 2 {
        return Err(EncodeError::param(
            "rows",
            rows.to_string(),
            "PDF417 requires at least 2 rows",
        ));
    }

    let total = rows * columns;
    let n = total - k; // data codewords including length descriptor and padding
    if n < m + 1 {
        return Err(EncodeError::capacity(
            "pdf417",
            m + 1 + k,
            total,
            "requested rows/columns too small for payload",
        ));
    }

    let mut data: Vec<u16> = vec![n as u16];
    data.extend_from_slice(&payload);
    while data.len() < n {
        data.push(900); // padding codeword
    }
    let parity = rs_encode_prime_field(&data, k, 929, 3);
    let mut codewords = data.clone();
    codewords.extend_from_slice(&parity);

    let width = if truncated {
        17 * columns + 35
    } else {
        17 * columns + 69
    };
    let mut matrix = Vec::with_capacity(rows * width);
    let mut indicators = Vec::with_capacity(rows);
    for r in 0..rows {
        let cluster = r % 3;
        let third = r / 3;
        let (lri, rri) = match cluster {
            0 => (third * 30 + (rows - 1) / 3, third * 30 + (columns - 1)),
            1 => (
                third * 30 + usize::from(level) * 3 + (rows - 1) % 3,
                third * 30 + (rows - 1) / 3,
            ),
            _ => (
                third * 30 + (columns - 1),
                third * 30 + usize::from(level) * 3 + (rows - 1) % 3,
            ),
        };
        indicators.push((lri, rri, cluster * 3));

        matrix.extend(START_PATTERN.bytes().map(|b| b - b'0'));
        matrix.extend(bits_of17(CLUSTERS[cluster][lri]));
        for c in 0..columns {
            let idx = r * columns + c;
            matrix.extend(bits_of17(CLUSTERS[cluster][codewords[idx] as usize]));
        }
        if truncated {
            matrix.push(1);
        } else {
            matrix.extend(bits_of17(CLUSTERS[cluster][rri]));
            matrix.extend(STOP_PATTERN.bytes().map(|b| b - b'0'));
        }
    }

    Ok(Pdf417Output {
        ec_level: level,
        ec_codewords: k,
        columns,
        rows,
        total_codewords: total,
        data_codewords: n,
        payload_codewords: m,
        pad_codewords: n - 1 - m,
        codewords,
        parity_start: n,
        matrix,
        width,
        indicators,
        repair_budget: k / 2,
        truncated,
    })
}

/// Builds the Macro PDF417 control block codewords from options (empty when
/// no macro option is supplied).
fn macro_pdf417_codewords(opts: &crate::model::EncodeOptions) -> EncodeResult<Vec<u16>> {
    let requested = opts.macro_segment_index.is_some()
        || opts.macro_file_id.is_some()
        || opts.macro_last.is_some()
        || opts.macro_segment_count.is_some();
    if !requested {
        return Ok(Vec::new());
    }
    let index = opts.macro_segment_index.ok_or_else(|| {
        EncodeError::param(
            "macroSegmentIndex",
            "",
            "Micro/Macro PDF417 requires macroSegmentIndex when any macro option is set",
        )
    })?;
    if index > 99_998 {
        return Err(EncodeError::param(
            "macroSegmentIndex",
            index.to_string(),
            "Macro PDF417 segment index must be 0..=99998",
        ));
    }
    let file_id = opts.macro_file_id.as_deref().map(str::trim).unwrap_or("");
    if file_id.is_empty() {
        return Err(EncodeError::param(
            "macroFileId",
            "",
            "Macro PDF417 requires a numeric macroFileId",
        ));
    }
    if !file_id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::param(
            "macroFileId",
            file_id,
            "Macro PDF417 file ID must contain digits only (grouped as 3-digit codewords)",
        ));
    }
    if file_id.len() > 12 {
        return Err(EncodeError::param(
            "macroFileId",
            file_id,
            "Macro PDF417 file ID is limited to 12 digits",
        ));
    }
    let mut out: Vec<u16> = Vec::new();
    out.push(928); // Macro PDF417 marker
                   // Segment index: 100000 + index encoded as two base-900 codewords.
    let encoded_index = 100_000u32 + index;
    out.push((encoded_index / 900) as u16);
    out.push((encoded_index % 900) as u16);
    // File ID: left-pad to a multiple of 3 digits, each group is one codeword 0..899.
    let pad = (3 - file_id.len() % 3) % 3;
    let padded = format!("{}{}", "0".repeat(pad), file_id);
    for chunk in padded.as_bytes().chunks(3) {
        let text = std::str::from_utf8(chunk).unwrap_or("000");
        let value: u32 = text.parse().unwrap_or(999);
        if value >= 900 {
            return Err(EncodeError::param(
                "macroFileId",
                file_id,
                format!("Macro PDF417 file ID group \"{text}\" must be 000..899"),
            ));
        }
        out.push(value as u16);
    }
    if opts.macro_last.unwrap_or(false) {
        if let Some(count) = opts.macro_segment_count {
            if count == 0 || count > 99_999 {
                return Err(EncodeError::param(
                    "macroSegmentCount",
                    count.to_string(),
                    "Macro PDF417 segment count must be 1..=99999",
                ));
            }
            out.push(923); // Begin optional field
            out.push(1); // Segment count field ID
            let digits = count.to_string();
            out.extend(numeric_to_codewords(digits.as_bytes()));
        }
        out.push(922); // Macro PDF417 terminator (last segment)
    }
    Ok(out)
}

/// Encodes PDF417 into the unified `Symbol` model.
pub fn encode_pdf417_symbol(
    sym: SymbologyId,
    text: &str,
    opts: &crate::model::EncodeOptions,
) -> EncodeResult<Symbol> {
    let strategy = match opts
        .extra
        .as_ref()
        .and_then(|m| m.get("compaction"))
        .and_then(|v| v.as_str())
    {
        Some("text_byte") | Some("text-byte") => PdfCompaction::TextByte,
        _ => PdfCompaction::Auto,
    };
    let truncated = opts.truncated.unwrap_or(false);
    let macro_cw = macro_pdf417_codewords(opts)?;
    let p = encode_pdf417_rich_opts(
        text,
        Some(opts.numeric_ec_level(2)),
        opts.columns,
        opts.rows,
        strategy,
        truncated,
        &macro_cw,
    )?;

    // Build fine-grained segments for start pattern, indicators, codewords and stop pattern per row.
    let mut segments: Vec<Segment> = Vec::new();
    let push_seg = |segments: &mut Vec<Segment>,
                    id: String,
                    label: String,
                    role: SegmentRole,
                    group: SegmentGroup,
                    cols: Vec<usize>| {
        let cells: Vec<[usize; 2]> = cols
            .iter()
            .map(|&c| {
                let _ = c;
                [0usize, c]
            })
            .collect();
        let _ = cells;
        segments.push(Segment {
            id,
            label,
            role,
            group,
            runs: cols,
            cells: Vec::new(),
            text: None,
        });
    };
    for r in 0..p.rows {
        let row_offset = r * p.width;
        push_seg(
            &mut segments,
            format!("start-{r}"),
            format!("Row {r} start pattern"),
            SegmentRole::Start,
            SegmentGroup::Function,
            ((row_offset)..(row_offset + 17)).collect(),
        );
        push_seg(
            &mut segments,
            format!("lri-{r}"),
            format!("Row {r} left row indicator"),
            SegmentRole::RowIndicator,
            SegmentGroup::Header,
            ((row_offset + 17)..(row_offset + 34)).collect(),
        );
        for c in 0..p.columns {
            let cw_idx = r * p.columns + c;
            let (role, group) = if cw_idx == 0 {
                (SegmentRole::PayloadCodeword, SegmentGroup::Header)
            } else if cw_idx < p.parity_start {
                (SegmentRole::PayloadCodeword, SegmentGroup::Data)
            } else {
                (SegmentRole::EcCodeword, SegmentGroup::ErrorCorrection)
            };
            let start = row_offset + 34 + c * 17;
            push_seg(
                &mut segments,
                format!("cw-{cw_idx}"),
                format!("Codeword {} (row {}, col {})", cw_idx, r, c),
                role,
                group,
                (start..start + 17).collect(),
            );
        }
        if p.truncated {
            push_seg(
                &mut segments,
                format!("stop-{r}"),
                format!("Row {r} compact stop module"),
                SegmentRole::Stop,
                SegmentGroup::Function,
                ((row_offset + 34 + p.columns * 17)..(row_offset + 35 + p.columns * 17)).collect(),
            );
        } else {
            push_seg(
                &mut segments,
                format!("rri-{r}"),
                format!("Row {r} right row indicator"),
                SegmentRole::RowIndicator,
                SegmentGroup::Header,
                ((row_offset + 34 + p.columns * 17)..(row_offset + 51 + p.columns * 17)).collect(),
            );
            push_seg(
                &mut segments,
                format!("stop-{r}"),
                format!("Row {r} stop pattern"),
                SegmentRole::Stop,
                SegmentGroup::Function,
                ((row_offset + 51 + p.columns * 17)..(row_offset + 69 + p.columns * 17)).collect(),
            );
        }
    }

    Ok(Symbol {
        symbology: sym,
        geometry: Geometry::Matrix {
            width: p.width as u32,
            height: p.rows as u32,
            dark: p.matrix,
        },
        segments,
        codewords: Some(CodewordInfo {
            codewords: p.codewords.clone(),
            data_codewords: p.data_codewords,
            payload_codewords: p.payload_codewords,
            pad_codewords: p.pad_codewords,
            ec_codewords: p.ec_codewords,
            parity_start: p.parity_start,
            num_blocks: 1,
            blocks: Vec::new(),
            placement: Vec::new(),
            repair_budget: p.repair_budget,
        }),
        meta: SymbolMeta {
            symbology: sym,
            version: None,
            ec_level: Some(p.ec_level.to_string()),
            mask: None,
            rows: Some(p.rows as u32),
            columns: Some(p.columns as u32),
            eci: None,
            symbology_identifier: sym.symbology_identifier().to_string(),
            hri: String::new(), // PDF417 typically carries no HRI unless explicitly requested by caller
            quiet_zone: sym.default_quiet_zone(),
        },
    })
}

/// Built CC-C compact composite component rows for GS1 composite symbols.
#[allow(dead_code)]
pub(crate) struct Pdf417CcCore {
    pub matrix: Vec<u8>,
    pub width: usize,
    pub rows: usize,
    pub rowmult: usize,
    pub ec_level: u8,
    pub columns: usize,
    pub codewords: Vec<u16>,
    pub parity_start: usize,
    pub data_codewords: usize,
    pub payload_codewords: usize,
    pub ec_codewords: usize,
}

/// Builds a CC-C composite component from raw bytes using PDF417 compact-component framing.
pub(crate) fn encode_pdf417_ccc_bytes(
    bytes: &[u8],
    columns: u32,
    ec_level: u8,
    rowmult: u32,
) -> EncodeResult<Pdf417CcCore> {
    if bytes.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if ec_level > 8 {
        return Err(EncodeError::param(
            "eclevel",
            ec_level.to_string(),
            "Valid error correction levels are 0 to 8",
        ));
    }
    let c = columns as usize;
    if !(1..=30).contains(&c) {
        return Err(EncodeError::param(
            "columns",
            columns.to_string(),
            "There must be between 1 and 30 columns",
        ));
    }
    if rowmult == 0 || rowmult > 50 {
        return Err(EncodeError::param(
            "rowmult",
            rowmult.to_string(),
            "The row multiplier must be greater than 0 and at most 50",
        ));
    }
    // Compact-component payload: 920 latch followed by byte-compaction groups.
    let mut datcws: Vec<u16> = Vec::with_capacity(2 + bytes.len() / 6 * 5 + bytes.len() % 6);
    datcws.push(920);
    let body = bytes_to_codewords(bytes);
    if !body.is_empty() {
        datcws.extend_from_slice(&body);
    }
    let m = datcws.len();
    if m > 926 {
        return Err(EncodeError::capacity(
            "pdf417",
            m,
            926,
            "The data is too long",
        ));
    }
    let mut level = ec_level;
    let mut k = 1usize << (level as usize + 1);
    let rows = (m + k + 1).div_ceil(c).max(3);
    if rows > MAX_ROWS {
        return Err(EncodeError::capacity(
            "pdf417",
            rows,
            MAX_ROWS,
            "Insufficient capacity in the symbol",
        ));
    }
    // Opportunistically raise the error correction level when the matrix has spare capacity.
    let cap = c * rows - 1 - m;
    let floor_log2 = (usize::BITS - 1 - cap.leading_zeros()) as usize;
    let maxec = (floor_log2.saturating_sub(1)).min(8);
    if maxec > level as usize {
        level = maxec as u8;
        k = 1usize << (level as usize + 1);
    }
    let n = c * rows - k;
    if n > MAX_TOTAL - 1 {
        return Err(EncodeError::capacity(
            "pdf417",
            n,
            MAX_TOTAL - 1,
            "Insufficient capacity in the symbol",
        ));
    }
    if n < m + 1 {
        return Err(EncodeError::capacity(
            "pdf417",
            m + 1 + k,
            c * rows,
            "Insufficient capacity in the symbol",
        ));
    }
    let mut data: Vec<u16> = vec![n as u16];
    data.extend_from_slice(&datcws);
    while data.len() < n {
        data.push(900);
    }
    let parity = rs_encode_prime_field(&data, k, 929, 3);
    let mut codewords = data.clone();
    codewords.extend_from_slice(&parity);

    let width = 17 * c + 69;
    let mut matrix = Vec::with_capacity(rows * width);
    for r in 0..rows {
        let cluster = r % 3;
        let third = r / 3;
        let (lri, rri) = match cluster {
            0 => (third * 30 + (rows - 1) / 3, third * 30 + (c - 1)),
            1 => (
                third * 30 + usize::from(level) * 3 + (rows - 1) % 3,
                third * 30 + (rows - 1) / 3,
            ),
            _ => (
                third * 30 + (c - 1),
                third * 30 + usize::from(level) * 3 + (rows - 1) % 3,
            ),
        };
        matrix.extend(START_PATTERN.bytes().map(|b| b - b'0'));
        matrix.extend(bits_of17(CLUSTERS[cluster][lri]));
        for col in 0..c {
            matrix.extend(bits_of17(
                CLUSTERS[cluster][codewords[r * c + col] as usize],
            ));
        }
        matrix.extend(bits_of17(CLUSTERS[cluster][rri]));
        matrix.extend(STOP_PATTERN.bytes().map(|b| b - b'0'));
    }
    Ok(Pdf417CcCore {
        matrix,
        width,
        rows,
        rowmult: rowmult as usize,
        ec_level: level,
        columns: c,
        codewords,
        parity_start: n,
        data_codewords: n,
        payload_codewords: m,
        ec_codewords: k,
    })
}
