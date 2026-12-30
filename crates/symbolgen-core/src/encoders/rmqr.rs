//! Rectangular Micro QR Code (rMQR, ISO/IEC 23941:2022) encoder.
//!
//! Supports all 32 rMQR symbol sizes (R7x43 .. R17x139), error correction
//! levels M and H, Numeric/Alphanumeric/Byte/Kanji modes, automatic footprint
//! selection and an explicit version/height request. Layout, format-info tables
//! and error-correction block interleaving follow ISO/IEC 23941 and libzint.

use crate::cjk;
use crate::common::{bits_to_bytes, push_bits, Gf256Like};
use crate::error::{EncodeError, EncodeResult};
use crate::model::{
    CodewordInfo, EncodeOptions, Geometry, RsBlockInfo, Segment, SegmentGroup, SegmentRole, Symbol,
    SymbolMeta, SymbologyId,
};
use crate::tables::rmqr::{
    RMQR_ALPHANUM_CCI, RMQR_BLOCKS_H, RMQR_BLOCKS_M, RMQR_BYTE_CCI, RMQR_DATA_H, RMQR_DATA_M,
    RMQR_FORMAT_LEFT, RMQR_FORMAT_RIGHT, RMQR_HEIGHT, RMQR_KANJI_CCI, RMQR_NUMERIC_CCI,
    RMQR_TABLE_D1, RMQR_TOTAL, RMQR_WIDTH,
};

const VERSION_NAMES: [&str; 32] = [
    "R7x43", "R7x59", "R7x77", "R7x99", "R7x139", "R9x43", "R9x59", "R9x77", "R9x99", "R9x139",
    "R11x27", "R11x43", "R11x59", "R11x77", "R11x99", "R11x139", "R13x27", "R13x43", "R13x59",
    "R13x77", "R13x99", "R13x139", "R15x43", "R15x59", "R15x77", "R15x99", "R15x139", "R17x43",
    "R17x59", "R17x77", "R17x99", "R17x139",
];

const FINDER_PATTERN: [u8; 7] = [0x7F, 0x41, 0x5D, 0x5D, 0x5D, 0x41, 0x7F];
const ALIGN_PATTERN: [u8; 5] = [0x1F, 0x11, 0x15, 0x11, 0x1F];
const ALPHANUMERIC_CHARS: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Numeric,
    Alpha,
    Byte,
    Kanji,
}

impl Mode {
    /// rMQR mode indicator (3 bits): N=1, A=2, B=3, K=4.
    fn indicator(self) -> u32 {
        match self {
            Self::Numeric => 1,
            Self::Alpha => 2,
            Self::Byte => 3,
            Self::Kanji => 4,
        }
    }

    #[allow(dead_code)]
    fn name(self) -> &'static str {
        match self {
            Self::Numeric => "numeric",
            Self::Alpha => "alphanumeric",
            Self::Byte => "byte",
            Self::Kanji => "kanji",
        }
    }
}

fn cci_bits(mode: Mode, version_idx: usize) -> usize {
    let table = match mode {
        Mode::Numeric => &RMQR_NUMERIC_CCI,
        Mode::Alpha => &RMQR_ALPHANUM_CCI,
        Mode::Byte => &RMQR_BYTE_CCI,
        Mode::Kanji => &RMQR_KANJI_CCI,
    };
    table[version_idx] as usize
}

fn segment_bit_length(mode: Mode, unit_count: usize, version_idx: usize) -> usize {
    let cci = cci_bits(mode, version_idx);
    let payload = match mode {
        Mode::Numeric => {
            (unit_count / 3) * 10
                + match unit_count % 3 {
                    1 => 4,
                    2 => 7,
                    _ => 0,
                }
        }
        Mode::Alpha => (unit_count / 2) * 11 + (unit_count % 2) * 6,
        Mode::Byte => unit_count * 8,
        Mode::Kanji => unit_count * 13,
    };
    3 + cci + payload
}

fn detect_mode(text: &str) -> Mode {
    if text.bytes().all(|b| b.is_ascii_digit()) {
        Mode::Numeric
    } else if text.chars().all(|c| ALPHANUMERIC_CHARS.contains(c)) {
        Mode::Alpha
    } else {
        Mode::Byte
    }
}

fn convert_kanji(text: &str) -> EncodeResult<Vec<u32>> {
    let mut out = Vec::new();
    for (i, ch) in text.chars().enumerate() {
        let Some((code, len)) = cjk::unicode_to_sjis(ch as u32) else {
            return Err(EncodeError::character(
                "rmqr",
                ch,
                i,
                "kanji mode accepts Shift JIS double-byte characters only",
            ));
        };
        if len != 2 || !((0x8140..=0x9FFC).contains(&code) || (0xE040..=0xEBBF).contains(&code)) {
            return Err(EncodeError::character(
                "rmqr",
                ch,
                i,
                "kanji mode accepts Shift JIS double-byte characters only",
            ));
        }
        out.push(code);
    }
    Ok(out)
}

struct Prepared {
    mode: Mode,
    units: Vec<u32>,
}

fn prepare(text: &str, opts: &EncodeOptions) -> EncodeResult<Prepared> {
    let mode_text = opts
        .mode
        .as_deref()
        .unwrap_or("auto")
        .trim()
        .to_ascii_lowercase();
    let mode = match mode_text.as_str() {
        "auto" | "" => detect_mode(text),
        "numeric" => {
            if !text.bytes().all(|b| b.is_ascii_digit()) {
                return Err(EncodeError::payload(
                    "rmqr",
                    "numeric mode accepts digits only",
                ));
            }
            Mode::Numeric
        }
        "alphanumeric" => {
            if !text.chars().all(|c| ALPHANUMERIC_CHARS.contains(c)) {
                return Err(EncodeError::payload(
                    "rmqr",
                    "alphanumeric mode accepts digits, uppercase letters and ' $%*+-./:' only",
                ));
            }
            Mode::Alpha
        }
        "byte" => Mode::Byte,
        "kanji" => Mode::Kanji,
        other => {
            return Err(EncodeError::param(
                "mode",
                other,
                "rMQR mode must be auto, numeric, alphanumeric, byte or kanji",
            ))
        }
    };
    let units: Vec<u32> = match mode {
        Mode::Numeric | Mode::Alpha => text.chars().map(|c| c as u32).collect(),
        Mode::Byte => text.as_bytes().iter().map(|b| u32::from(*b)).collect(),
        Mode::Kanji => convert_kanji(text)?,
    };
    Ok(Prepared { mode, units })
}

fn parse_version(opts: &EncodeOptions) -> EncodeResult<Option<usize>> {
    let Some(raw) = opts
        .version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Ok(None);
    };
    if raw.eq_ignore_ascii_case("auto") {
        return Ok(None);
    }
    if let Some(idx) = VERSION_NAMES
        .iter()
        .position(|n| n.eq_ignore_ascii_case(raw))
    {
        return Ok(Some(idx));
    }
    if let Ok(num) = raw.parse::<usize>() {
        if (1..=32).contains(&num) {
            return Ok(Some(num - 1));
        }
    }
    Err(EncodeError::param(
        "version",
        raw,
        "rMQR version must be R7x43..R17x139 or a number 1..32",
    ))
}

fn ec_index(opts: &EncodeOptions) -> EncodeResult<usize> {
    let ec = opts.qr_ec_level_str().to_ascii_uppercase();
    match ec.as_str() {
        "M" => Ok(0),
        "H" => Ok(1),
        "L" | "Q" => Err(EncodeError::param(
            "eclevel",
            ec,
            "rMQR supports error correction levels M and H only",
        )),
        other => Err(EncodeError::param(
            "eclevel",
            other.to_string(),
            "rMQR error correction level must be M or H",
        )),
    }
}

fn data_codewords(ec: usize, version_idx: usize) -> usize {
    match ec {
        0 => RMQR_DATA_M[version_idx] as usize,
        _ => RMQR_DATA_H[version_idx] as usize,
    }
}

fn blocks_for(ec: usize, version_idx: usize) -> usize {
    match ec {
        0 => RMQR_BLOCKS_M[version_idx] as usize,
        _ => RMQR_BLOCKS_H[version_idx] as usize,
    }
}

fn build_bitstream(
    prepared: &Prepared,
    version_idx: usize,
    target_codewords: usize,
) -> (Vec<u8>, usize) {
    let mut bits: Vec<u8> = Vec::new();
    push_bits(&mut bits, prepared.mode.indicator(), 3);
    push_bits(
        &mut bits,
        prepared.units.len() as u32,
        cci_bits(prepared.mode, version_idx),
    );
    match prepared.mode {
        Mode::Numeric => {
            let digits: Vec<u32> = prepared.units.iter().map(|v| v - u32::from(b'0')).collect();
            let mut i = 0;
            while i + 3 <= digits.len() {
                let v = digits[i] * 100 + digits[i + 1] * 10 + digits[i + 2];
                push_bits(&mut bits, v, 10);
                i += 3;
            }
            match digits.len() - i {
                2 => push_bits(&mut bits, digits[i] * 10 + digits[i + 1], 7),
                1 => push_bits(&mut bits, digits[i], 4),
                _ => {}
            }
        }
        Mode::Alpha => {
            let mut vals: Vec<u32> = Vec::with_capacity(prepared.units.len());
            for &u in &prepared.units {
                let ch = char::from_u32(u).unwrap_or(' ');
                vals.push(ALPHANUMERIC_CHARS.find(ch).unwrap_or(0) as u32);
            }
            let mut i = 0;
            while i + 1 < vals.len() {
                push_bits(&mut bits, vals[i] * 45 + vals[i + 1], 11);
                i += 2;
            }
            if i < vals.len() {
                push_bits(&mut bits, vals[i], 6);
            }
        }
        Mode::Byte => {
            for &u in &prepared.units {
                push_bits(&mut bits, u & 0xFF, 8);
            }
        }
        Mode::Kanji => {
            for &code in &prepared.units {
                let adjusted = if (0x8140..=0x9FFC).contains(&code) {
                    code - 0x8140
                } else {
                    code - 0xC140
                };
                let value = ((adjusted >> 8) * 0xC0) + (adjusted & 0xFF);
                push_bits(&mut bits, value, 13);
            }
        }
    }

    // Terminator and padding (ISO/IEC 23941; matches libzint qr_binary_segs).
    let mut termbits = 8 - bits.len() % 8;
    if termbits == 8 {
        termbits = 0;
    }
    let current_bytes = (bits.len() + termbits) / 8;
    if termbits != 0 || current_bytes < target_codewords {
        let max_termbits = 3;
        let termbits = if termbits < max_termbits && current_bytes == target_codewords {
            termbits
        } else {
            max_termbits
        };
        push_bits(&mut bits, 0, termbits);
    }
    let mut padbits = 8 - bits.len() % 8;
    if padbits == 8 {
        padbits = 0;
    }
    if padbits > 0 {
        push_bits(&mut bits, 0, padbits);
    }
    let mut data = bits_to_bytes(&bits);
    let payload_codewords = data.len();
    let mut toggle = 0u8;
    while data.len() < target_codewords {
        data.push(if toggle == 0 { 0xEC } else { 0x11 });
        toggle ^= 1;
    }
    (data, payload_codewords)
}

fn setup_grid(h: usize, v: usize) -> Vec<u8> {
    let mut grid = vec![0u8; h * v];
    // Timing patterns: top/bottom rows and left/right columns (dark on even index).
    for i in 0..h {
        let value = 0x20 + u8::from(i % 2 == 0);
        grid[i] = value;
        grid[(v - 1) * h + i] = value;
    }
    for i in 0..v {
        let value = 0x20 + u8::from(i % 2 == 0);
        grid[i * h] = value;
        grid[i * h + h - 1] = value;
    }
    // Top-left finder pattern.
    for xp in 0..7 {
        for yp in 0..7 {
            let bit = u8::from((FINDER_PATTERN[yp] & (0x40 >> xp)) != 0);
            grid[yp * h + xp] = 0x10 + bit;
        }
    }
    // Bottom-right finder sub-pattern (5x5).
    for i in 0..5 {
        for j in 0..5 {
            let bit = u8::from((ALIGN_PATTERN[j] & (0x10 >> i)) != 0);
            grid[(i + v - 5) * h + (h - 5) + j] = 0x10 + bit;
        }
    }
    // Corner finder patterns: bottom-left and top-right.
    grid[(v - 2) * h] = 0x11;
    grid[(v - 2) * h + 1] = 0x10;
    grid[(v - 1) * h + 1] = 0x11;
    grid[h - 2] = 0x11;
    grid[h * 2 - 2] = 0x10;
    grid[h * 2 - 1] = 0x11;
    // Separators.
    for i in 0..7 {
        grid[i * h + 7] = 0x20;
    }
    if v > 7 {
        for i in 0..8 {
            grid[7 * h + i] = 0x20;
        }
    }
    // Alignment patterns (vertical timing segments and corner squares).
    if h > 27 {
        let h_version = RMQR_WIDTH[..5]
            .iter()
            .position(|&w| w as usize == h)
            .unwrap_or(0);
        for i in 0..4 {
            let pos = RMQR_TABLE_D1[h_version * 4 + i] as usize;
            if pos != 0 {
                for j in 0..v {
                    grid[j * h + pos] = 0x10 + u8::from(j % 2 == 0);
                }
                grid[h + pos - 1] = 0x11;
                grid[h * 2 + pos - 1] = 0x11;
                grid[h + pos + 1] = 0x11;
                grid[h * 2 + pos + 1] = 0x11;
                grid[h * (v - 3) + pos - 1] = 0x11;
                grid[h * (v - 2) + pos - 1] = 0x11;
                grid[h * (v - 3) + pos + 1] = 0x11;
                grid[h * (v - 2) + pos + 1] = 0x11;
            }
        }
    }
    // Reserve format information areas (left beside the finder, right near bottom).
    for i in 0..5 {
        for j in 0..3 {
            grid[(i + 1) * h + j + 8] = 0x20;
            grid[(v - 6 + i) * h + j + (h - 8)] = 0x20;
        }
    }
    grid[h + 11] = 0x20;
    grid[2 * h + 11] = 0x20;
    grid[3 * h + 11] = 0x20;
    grid[(v - 6) * h + (h - 5)] = 0x20;
    grid[(v - 6) * h + (h - 4)] = 0x20;
    grid[(v - 6) * h + (h - 3)] = 0x20;
    grid
}

fn populate_grid(grid: &mut [u8], h: usize, v: usize, fullstream: &[u8], codewords: usize) {
    let total_bits = codewords * 8;
    let x_start = h as i32 - 3;
    let mut direction_up = true;
    let mut row = 0usize;
    let mut y: i32 = v as i32 - 1;
    let mut bit_idx = 0usize;
    let bit_at = |idx: usize| -> u8 { (fullstream[idx >> 3] >> (7 - (idx & 7))) & 1 };
    while bit_idx < total_bits {
        let x = x_start - (row * 2) as i32;
        if x < 0 {
            break;
        }
        let r = (y as usize) * h;
        for dx in [1i32, 0i32] {
            if bit_idx >= total_bits {
                break;
            }
            let cx = x + dx;
            if cx < 0 || cx as usize >= h {
                continue;
            }
            let idx = r + cx as usize;
            if grid[idx] & 0xF0 == 0 {
                grid[idx] = bit_at(bit_idx);
                bit_idx += 1;
            }
        }
        if direction_up {
            y -= 1;
            if y == -1 {
                row += 1;
                y = 0;
                direction_up = false;
            }
        } else {
            y += 1;
            if y == v as i32 {
                row += 1;
                y = v as i32 - 1;
                direction_up = true;
            }
        }
    }
}

/// Encodes text as an rMQR symbol.
pub fn encode_rmqr(
    _symbology: SymbologyId,
    text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<Symbol> {
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    let ec = ec_index(opts)?;
    let prepared = prepare(text, opts)?;
    let requested = parse_version(opts)?;
    let unit_count = prepared.units.len();

    let version_idx = match requested {
        Some(v) => {
            let need = segment_bit_length(prepared.mode, unit_count, v);
            let avail = data_codewords(ec, v) * 8;
            if need > avail {
                return Err(EncodeError::capacity(
                    "rmqr",
                    need,
                    avail,
                    format!(
                        "does not fit {} at error correction level {}",
                        VERSION_NAMES[v],
                        if ec == 0 { "M" } else { "H" }
                    ),
                ));
            }
            v
        }
        None => {
            let max_need = segment_bit_length(prepared.mode, unit_count, 31);
            let max_avail = data_codewords(ec, 31) * 8;
            if max_need > max_avail {
                return Err(EncodeError::capacity(
                    "rmqr",
                    max_need,
                    max_avail,
                    format!(
                        "input too long for rMQR at error correction level {}",
                        if ec == 0 { "M" } else { "H" }
                    ),
                ));
            }
            let mut best = 31usize;
            let mut best_footprint = usize::from(RMQR_HEIGHT[31]) * usize::from(RMQR_WIDTH[31]);
            for v in (0..31).rev() {
                let need = segment_bit_length(prepared.mode, unit_count, v);
                if need <= data_codewords(ec, v) * 8 {
                    let footprint = usize::from(RMQR_HEIGHT[v]) * usize::from(RMQR_WIDTH[v]);
                    if footprint < best_footprint {
                        best = v;
                        best_footprint = footprint;
                    }
                }
            }
            best
        }
    };

    let v = version_idx;
    let h_size = RMQR_WIDTH[v] as usize;
    let v_size = RMQR_HEIGHT[v] as usize;
    let total = RMQR_TOTAL[v] as usize;
    let data_cw = data_codewords(ec, v);
    let ecc_cw = total - data_cw;
    let blocks = blocks_for(ec, v);
    let (data, payload_cw) = build_bitstream(&prepared, v, data_cw);

    // Reed-Solomon blocks + interleaving.
    let short_data_len = data_cw / blocks;
    let qty_short_blocks = blocks - data_cw % blocks;
    let ecc_len = ecc_cw / blocks;
    let gf = Gf256Like::new(8, 0x11d);
    let mut interleaved_data = vec![0u8; data_cw];
    let mut interleaved_ecc = vec![0u8; ecc_cw];
    let mut in_pos = 0usize;
    let mut block_infos = Vec::with_capacity(blocks);
    for b in 0..blocks {
        let len = short_data_len + usize::from(b >= qty_short_blocks);
        let block = &data[in_pos..in_pos + len];
        let ecc = gf.rs_encode(block, ecc_len);
        for j in 0..short_data_len {
            interleaved_data[j * blocks + b] = block[j];
        }
        if b >= qty_short_blocks {
            interleaved_data[short_data_len * blocks + (b - qty_short_blocks)] =
                block[short_data_len];
        }
        for j in 0..ecc_len {
            interleaved_ecc[j * blocks + b] = ecc[j];
        }
        block_infos.push(RsBlockInfo {
            index: b,
            data_len: len,
            ec_len: ecc_len,
            data_start: b,
            ec_start: data_cw + b,
        });
        in_pos += len;
    }
    let mut fullstream = interleaved_data;
    fullstream.extend_from_slice(&interleaved_ecc);

    // Grid setup, data placement, fixed mask, format information.
    let mut grid = setup_grid(h_size, v_size);
    let is_function: Vec<bool> = grid.iter().map(|&cell| (cell & 0xF0) != 0).collect();
    populate_grid(&mut grid, h_size, v_size, &fullstream, total);
    for i in 0..v_size {
        for j in 0..h_size {
            let idx = i * h_size + j;
            if grid[idx] & 0xF0 == 0 && (i / 2 + j / 3) % 2 == 0 {
                grid[idx] ^= 1;
            }
        }
    }
    let mut format_data = version_idx;
    if ec == 1 {
        format_data += 32;
    }
    let left_format = RMQR_FORMAT_LEFT[format_data];
    let right_format = RMQR_FORMAT_RIGHT[format_data];
    for i in 0..5 {
        for j in 0..3 {
            grid[(i + 1) * h_size + j + 8] = ((left_format >> (j * 5 + i)) & 1) as u8;
            grid[(i + v_size - 6) * h_size + j + (h_size - 8)] =
                ((right_format >> (j * 5 + i)) & 1) as u8;
        }
    }
    grid[h_size + 11] = ((left_format >> 15) & 1) as u8;
    grid[2 * h_size + 11] = ((left_format >> 16) & 1) as u8;
    grid[3 * h_size + 11] = ((left_format >> 17) & 1) as u8;
    grid[(v_size - 6) * h_size + (h_size - 5)] = ((right_format >> 15) & 1) as u8;
    grid[(v_size - 6) * h_size + (h_size - 4)] = ((right_format >> 16) & 1) as u8;
    grid[(v_size - 6) * h_size + (h_size - 3)] = ((right_format >> 17) & 1) as u8;

    let dark: Vec<u8> = grid.iter().map(|&cell| cell & 1).collect();

    // Segments: finder, sub-finder, corner finders, timing, format info, data.
    let mut segments: Vec<Segment> = Vec::new();
    let mut assigned = vec![false; h_size * v_size];
    let mut push_region = |id: &str,
                           label: &str,
                           role: SegmentRole,
                           group: SegmentGroup,
                           cells: Vec<[usize; 2]>,
                           assigned: &mut Vec<bool>| {
        let mut filtered = Vec::new();
        for cell in cells {
            let idx = cell[0] * h_size + cell[1];
            if idx < assigned.len() && !assigned[idx] {
                assigned[idx] = true;
                filtered.push(cell);
            }
        }
        if !filtered.is_empty() {
            segments.push(Segment {
                id: id.to_string(),
                label: label.to_string(),
                role,
                group,
                runs: filtered.iter().map(|c| c[0] * h_size + c[1]).collect(),
                cells: filtered,
                text: None,
            });
        }
    };
    let finder_cells: Vec<[usize; 2]> = (0..7).flat_map(|r| (0..7).map(move |c| [r, c])).collect();
    push_region(
        "finder-tl",
        "Top-left finder pattern",
        SegmentRole::Finder,
        SegmentGroup::Function,
        finder_cells,
        &mut assigned,
    );
    let sub_finder: Vec<[usize; 2]> = ((v_size - 5)..v_size)
        .flat_map(|r| ((h_size - 5)..h_size).map(move |c| [r, c]))
        .collect();
    push_region(
        "finder-br",
        "Bottom-right finder sub-pattern",
        SegmentRole::Finder,
        SegmentGroup::Function,
        sub_finder,
        &mut assigned,
    );
    let corners = vec![
        [v_size - 2, 0],
        [v_size - 2, 1],
        [v_size - 1, 1],
        [0, h_size - 2],
        [1, h_size - 2],
        [1, h_size - 1],
    ];
    push_region(
        "corner-finders",
        "Corner finder patterns",
        SegmentRole::Finder,
        SegmentGroup::Function,
        corners,
        &mut assigned,
    );
    let mut timing = Vec::new();
    for c in 0..h_size {
        timing.push([0, c]);
        timing.push([v_size - 1, c]);
    }
    for r in 0..v_size {
        timing.push([r, 0]);
        timing.push([r, h_size - 1]);
    }
    push_region(
        "timing",
        "Timing patterns",
        SegmentRole::Timing,
        SegmentGroup::Function,
        timing,
        &mut assigned,
    );
    let mut format_cells = Vec::new();
    for i in 0..5 {
        for j in 0..3 {
            format_cells.push([i + 1, j + 8]);
            format_cells.push([i + v_size - 6, j + h_size - 8]);
        }
    }
    format_cells.extend([
        [1, 11],
        [2, 11],
        [3, 11],
        [v_size - 6, h_size - 5],
        [v_size - 6, h_size - 4],
        [v_size - 6, h_size - 3],
    ]);
    push_region(
        "format",
        "Format information",
        SegmentRole::FormatInfo,
        SegmentGroup::Header,
        format_cells,
        &mut assigned,
    );
    let mut data_cells = Vec::new();
    for r in 0..v_size {
        for c in 0..h_size {
            let idx = r * h_size + c;
            if !is_function[idx] && !assigned[idx] {
                data_cells.push([r, c]);
            }
        }
    }
    push_region(
        "data",
        "Encoding region (codewords + masked remainder)",
        SegmentRole::PayloadCodeword,
        SegmentGroup::Data,
        data_cells,
        &mut assigned,
    );

    let ec_name = if ec == 0 { "M" } else { "H" };
    Ok(Symbol {
        symbology: SymbologyId::Rmqr,
        geometry: Geometry::Matrix {
            width: h_size as u32,
            height: v_size as u32,
            dark,
        },
        segments,
        codewords: Some(CodewordInfo {
            codewords: fullstream.iter().map(|b| u16::from(*b)).collect(),
            data_codewords: data_cw,
            payload_codewords: payload_cw,
            pad_codewords: data_cw.saturating_sub(payload_cw),
            ec_codewords: ecc_cw,
            parity_start: data_cw,
            num_blocks: blocks,
            blocks: block_infos,
            placement: Vec::new(),
            repair_budget: ecc_len / 2,
        }),
        meta: SymbolMeta {
            symbology: SymbologyId::Rmqr,
            version: Some(VERSION_NAMES[v].to_string()),
            ec_level: Some(ec_name.to_string()),
            mask: Some(0),
            rows: Some(v_size as u32),
            columns: Some(h_size as u32),
            eci: None,
            symbology_identifier: SymbologyId::Rmqr.symbology_identifier().to_string(),
            hri: text.to_string(),
            quiet_zone: SymbologyId::Rmqr.default_quiet_zone(),
        },
    })
}
