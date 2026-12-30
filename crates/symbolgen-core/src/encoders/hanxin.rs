//! Han Xin Code (GB/T 21049 / ISO/IEC 20830) encoder.
//!
//! Pure-Rust port of the ISO/IEC 20830 encoding pipeline: UTF-8 to GB 18030
//! glyph conversion, dynamic-programming mode selection across Numeric, Text,
//! Binary, Region One/Two, GB 18030 2-byte and 4-byte modes, bitstream and
//! terminator generation, Reed-Solomon error correction over GF(2^8) with
//! primitive polynomial 0x163, picket-fence codeword interleaving, symbol
//! layout with finder/alignment/assistant patterns, 34-bit function
//! information with GF(16) parity, and the four Han Xin data masks with
//! penalty evaluation.
//!
//! Structure and tables follow libzint `backend/hanxin.c` / `hanxin.h`
//! (BSD-3-Clause).

use crate::cjk;
use crate::common::push_bits;
use crate::error::{EncodeError, EncodeResult};
use crate::model::{
    CodewordInfo, EcLevelInput, EncodeOptions, Geometry, Segment, SegmentGroup, SegmentRole,
    Symbol, SymbolMeta, SymbologyId,
};
use crate::tables::hanxin::{
    HX_DATA_CODEWORDS_L1, HX_DATA_CODEWORDS_L2, HX_DATA_CODEWORDS_L3, HX_DATA_CODEWORDS_L4,
    HX_MODULE_K, HX_MODULE_M, HX_MODULE_R, HX_TABLE_D1, HX_TOTAL_CODEWORDS,
};

const HX_MULT: u32 = 6;
const HX_NUM_MODES: usize = 7;
const MODE_TYPES: [char; HX_NUM_MODES] = ['n', 't', 'b', '1', '2', 'd', 'f'];

fn data_codewords(level: usize, version: usize) -> usize {
    let table = match level {
        1 => &HX_DATA_CODEWORDS_L1,
        2 => &HX_DATA_CODEWORDS_L2,
        3 => &HX_DATA_CODEWORDS_L3,
        _ => &HX_DATA_CODEWORDS_L4,
    };
    table[version - 1] as usize
}

fn get_submode(input: u32) -> u32 {
    let ch = char::from_u32(input).unwrap_or('\0');
    if ch.is_ascii_digit() || ch.is_ascii_uppercase() || ch.is_ascii_lowercase() {
        1
    } else {
        2
    }
}

fn lookup_text1(input: u32) -> i32 {
    if (48..=57).contains(&input) {
        return (input - 48) as i32;
    }
    if (65..=90).contains(&input) {
        return (input - 65 + 10) as i32;
    }
    if (97..=122).contains(&input) {
        return (input - 97 + 36) as i32;
    }
    -1
}

fn lookup_text2(input: u32) -> i32 {
    if input <= 27 {
        return input as i32;
    }
    if (32..=47).contains(&input) {
        return (input - 32 + 28) as i32;
    }
    if (58..=64).contains(&input) {
        return (input - 58 + 44) as i32;
    }
    if (91..=96).contains(&input) {
        return (input - 91 + 51) as i32;
    }
    if (123..=127).contains(&input) {
        return (input - 123 + 57) as i32;
    }
    -1
}

fn is_region1(glyph: u32) -> bool {
    let hi = glyph >> 8;
    let lo = glyph & 0xFF;
    if (0xB0..=0xD7).contains(&hi) && (0xA1..=0xFE).contains(&lo) {
        return true;
    }
    if (0xA1..=0xA3).contains(&hi) && (0xA1..=0xFE).contains(&lo) {
        return true;
    }
    (0xA8A1..=0xA8C0).contains(&glyph)
}

fn is_region2(glyph: u32) -> bool {
    let hi = glyph >> 8;
    let lo = glyph & 0xFF;
    (0xD8..=0xF7).contains(&hi) && (0xA1..=0xFE).contains(&lo)
}

fn is_double_byte(glyph: u32) -> bool {
    let hi = glyph >> 8;
    let lo = glyph & 0xFF;
    (0x81..=0xFE).contains(&hi) && ((0x40..=0x7E).contains(&lo) || (0x80..=0xFE).contains(&lo))
}

fn is_four_byte(glyph: u32, glyph2: u32) -> bool {
    let hi = glyph >> 8;
    let lo = glyph & 0xFF;
    if (0x81..=0xFE).contains(&hi) && (0x30..=0x39).contains(&lo) {
        let hi2 = glyph2 >> 8;
        let lo2 = glyph2 & 0xFF;
        if (0x81..=0xFE).contains(&hi2) && (0x30..=0x39).contains(&lo2) {
            return true;
        }
    }
    false
}

/// Converts UTF-8 text to GB 18030 16-bit units (4-byte characters occupy two units).
fn to_gb18030_units(text: &str) -> EncodeResult<Vec<u32>> {
    let mut out = Vec::new();
    for (i, ch) in text.chars().enumerate() {
        let Some((d1, d2, len)) = cjk::unicode_to_gb18030(ch as u32) else {
            return Err(EncodeError::character(
                "hanxin",
                ch,
                i,
                "character cannot be represented in GB 18030",
            ));
        };
        match len {
            1 => out.push(d1 & 0xFF),
            2 => out.push(d1),
            _ => {
                out.push(d1);
                out.push(d2);
            }
        }
    }
    Ok(out)
}

struct NumericState {
    end: usize,
    cost: u32,
}

fn in_numeric(units: &[u32], pos: usize, state: &mut NumericState) -> bool {
    if pos < state.end {
        return true;
    }
    let mut i = pos;
    while i < units.len() && i < pos + 3 && (48..=57).contains(&units[i]) {
        i += 1;
    }
    let digit_cnt = i - pos;
    if digit_cnt == 0 {
        state.end = 0;
        return false;
    }
    state.end = i;
    state.cost = match digit_cnt {
        1 => 60,
        2 => 30,
        _ => 20,
    };
    true
}

struct FourByteState {
    end: usize,
    cost: u32,
}

fn in_fourbyte(units: &[u32], pos: usize, state: &mut FourByteState) -> bool {
    if pos < state.end {
        return true;
    }
    if pos + 1 >= units.len() || !is_four_byte(units[pos], units[pos + 1]) {
        state.end = 0;
        return false;
    }
    state.end = pos + 2;
    state.cost = 75;
    true
}

fn define_modes(units: &[u32]) -> Vec<char> {
    let length = units.len();
    if length == 0 {
        return Vec::new();
    }
    let m = HX_MULT;
    let head_costs: [u32; HX_NUM_MODES] = [4 * m, 4 * m, (4 + 13) * m, 4 * m, 4 * m, 4 * m, 0];
    let switch_costs: [[u32; HX_NUM_MODES]; HX_NUM_MODES] = [
        [0, 14 * m, 27 * m, 14 * m, 14 * m, 14 * m, 10 * m],
        [10 * m, 0, 23 * m, 10 * m, 10 * m, 10 * m, 6 * m],
        [4 * m, 4 * m, 0, 4 * m, 4 * m, 4 * m, 0],
        [16 * m, 16 * m, 29 * m, 0, 12 * m, 16 * m, 12 * m],
        [16 * m, 16 * m, 29 * m, 12 * m, 0, 16 * m, 12 * m],
        [19 * m, 19 * m, 32 * m, 19 * m, 19 * m, 0, 15 * m],
        [4 * m, 4 * m, 17 * m, 4 * m, 4 * m, 4 * m, 0],
    ];
    let eod_costs: [u32; HX_NUM_MODES] = [10 * m, 6 * m, 0, 12 * m, 12 * m, 15 * m, 0];

    let mut numeric_state = NumericState { end: 0, cost: 0 };
    let mut text_submode: u32 = 1;
    let mut fourbyte_state = FourByteState { end: 0, cost: 0 };
    let mut char_modes: Vec<[char; HX_NUM_MODES]> = vec![['\0'; HX_NUM_MODES]; length];
    let mut prev_costs = head_costs;

    for i in 0..length {
        let mut cur_costs = [0u32; HX_NUM_MODES];
        let numeric = in_numeric(units, i, &mut numeric_state);
        let (text1, text2);
        if numeric {
            cur_costs[0] = prev_costs[0] + numeric_state.cost;
            char_modes[i][0] = 'n';
            text1 = true;
            text2 = false;
        } else {
            text1 = lookup_text1(units[i]) != -1;
            text2 = lookup_text2(units[i]) != -1;
        }
        if text1 || text2 {
            if (text_submode == 1 && text2) || (text_submode == 2 && text1) {
                cur_costs[1] = prev_costs[1] + 72;
            } else {
                cur_costs[1] = prev_costs[1] + 36;
            }
            // zint updates text_submode after choosing the cost
            if (text_submode == 1 && text2) || (text_submode == 2 && text1) {
                text_submode = if text2 { 2 } else { 1 };
            }
            char_modes[i][1] = 't';
        } else {
            text_submode = 1;
        }
        cur_costs[2] = prev_costs[2] + if units[i] > 0xFF { 96 } else { 48 };
        char_modes[i][2] = 'b';
        let four = in_fourbyte(units, i, &mut fourbyte_state);
        if four {
            cur_costs[6] = prev_costs[6] + fourbyte_state.cost;
            char_modes[i][6] = 'f';
        } else if is_double_byte(units[i]) {
            cur_costs[5] = prev_costs[5] + 90;
            char_modes[i][5] = 'd';
            if is_region1(units[i]) {
                cur_costs[3] = prev_costs[3] + 72;
                char_modes[i][3] = '1';
            } else if is_region2(units[i]) {
                cur_costs[4] = prev_costs[4] + 72;
                char_modes[i][4] = '2';
            }
        }
        if i == length - 1 {
            for j in 0..HX_NUM_MODES {
                if char_modes[i][j] != '\0' {
                    cur_costs[j] += eod_costs[j];
                }
            }
        }
        // Allow switching modes at the end of each character.
        for j in 0..HX_NUM_MODES {
            for k in 0..HX_NUM_MODES {
                if j != k && char_modes[i][k] != '\0' {
                    let new_cost = cur_costs[k] + switch_costs[k][j];
                    if char_modes[i][j] == '\0' || new_cost < cur_costs[j] {
                        cur_costs[j] = new_cost;
                        char_modes[i][j] = MODE_TYPES[k];
                    }
                }
            }
        }
        prev_costs = cur_costs;
    }
    let mut min_cost = prev_costs[0];
    let mut cur_mode = MODE_TYPES[0];
    for i in 1..HX_NUM_MODES {
        if prev_costs[i] < min_cost {
            min_cost = prev_costs[i];
            cur_mode = MODE_TYPES[i];
        }
    }
    let mut modes = vec!['\0'; length];
    for i in (0..length).rev() {
        let j = MODE_TYPES.iter().position(|&c| c == cur_mode).unwrap_or(0);
        cur_mode = char_modes[i][j];
        modes[i] = cur_mode;
    }
    modes
}

fn build_binary(modes: &[char], units: &[u32]) -> Vec<u8> {
    let mut bits: Vec<u8> = Vec::new();
    let length = modes.len();
    let mut position = 0usize;
    while position < length {
        let mut block_length = 0usize;
        let mut double_byte = 0usize;
        loop {
            if modes[position] == 'b' && units[position + block_length] > 0xFF {
                double_byte += 1;
            }
            block_length += 1;
            if position + block_length >= length
                || modes[position + block_length] != modes[position]
            {
                break;
            }
        }
        match modes[position] {
            'n' => {
                push_bits(&mut bits, 1, 4);
                let mut i = 0usize;
                let mut count = 0usize;
                while i < block_length {
                    let first = units[position + i] - 48;
                    count = 1;
                    let mut encoding_value = first;
                    if i + 1 < block_length && modes[position + i + 1] == 'n' {
                        let second = units[position + i + 1] - 48;
                        count = 2;
                        encoding_value = encoding_value * 10 + second;
                        if i + 2 < block_length && modes[position + i + 2] == 'n' {
                            let third = units[position + i + 2] - 48;
                            count = 3;
                            encoding_value = encoding_value * 10 + third;
                        }
                    }
                    push_bits(&mut bits, encoding_value, 10);
                    i += count;
                }
                let term = match count {
                    1 => 1021,
                    2 => 1022,
                    _ => 1023,
                };
                push_bits(&mut bits, term, 10);
            }
            't' => {
                push_bits(&mut bits, 2, 4);
                let mut submode = 1u32;
                for i in 0..block_length {
                    let unit = units[position + i];
                    let sm = get_submode(unit);
                    if sm != submode {
                        push_bits(&mut bits, 62, 6);
                        submode = sm;
                    }
                    let value = if submode == 1 {
                        lookup_text1(unit)
                    } else {
                        lookup_text2(unit)
                    };
                    push_bits(&mut bits, value.max(0) as u32, 6);
                }
                push_bits(&mut bits, 63, 6);
            }
            'b' => {
                push_bits(&mut bits, 3, 4);
                push_bits(&mut bits, (block_length + double_byte) as u32, 13);
                for i in 0..block_length {
                    let v = units[position + i];
                    if v > 0xFF {
                        push_bits(&mut bits, v, 16);
                    } else {
                        push_bits(&mut bits, v, 8);
                    }
                }
            }
            '1' => {
                if position == 0 || modes[position - 1] != '2' {
                    push_bits(&mut bits, 4, 4);
                }
                for i in 0..block_length {
                    let glyph = units[position + i];
                    let first_byte = (glyph >> 8) & 0xFF;
                    let second_byte = glyph & 0xFF;
                    let mut value =
                        0x5E * (first_byte.wrapping_sub(0xB0)) + second_byte.wrapping_sub(0xA1);
                    if (0xA1..=0xA3).contains(&first_byte) && (0xA1..=0xFE).contains(&second_byte) {
                        value = 0x5E * (first_byte - 0xA1) + (second_byte - 0xA1) + 0xEB0;
                    }
                    if (0xA8A1..=0xA8C0).contains(&glyph) {
                        value = (second_byte - 0xA1) + 0xFCA;
                    }
                    push_bits(&mut bits, value, 12);
                }
                let term =
                    if position + block_length == length || modes[position + block_length] != '2' {
                        4095
                    } else {
                        4094
                    };
                push_bits(&mut bits, term, 12);
            }
            '2' => {
                if position == 0 || modes[position - 1] != '1' {
                    push_bits(&mut bits, 5, 4);
                }
                for i in 0..block_length {
                    let glyph = units[position + i];
                    let first_byte = (glyph >> 8) & 0xFF;
                    let second_byte = glyph & 0xFF;
                    let value = 0x5E * (first_byte - 0xD8) + (second_byte - 0xA1);
                    push_bits(&mut bits, value, 12);
                }
                let term =
                    if position + block_length == length || modes[position + block_length] != '1' {
                        4095
                    } else {
                        4094
                    };
                push_bits(&mut bits, term, 12);
            }
            'd' => {
                push_bits(&mut bits, 6, 4);
                for i in 0..block_length {
                    let glyph = units[position + i];
                    let first_byte = (glyph >> 8) & 0xFF;
                    let second_byte = glyph & 0xFF;
                    let value = if second_byte <= 0x7E {
                        0xBE * (first_byte - 0x81) + (second_byte - 0x40)
                    } else {
                        0xBE * (first_byte - 0x81) + (second_byte - 0x41)
                    };
                    push_bits(&mut bits, value, 15);
                }
                push_bits(&mut bits, 32767, 15);
            }
            'f' => {
                let mut i = 0usize;
                while i < block_length {
                    push_bits(&mut bits, 7, 4);
                    let first = units[position + i];
                    let second = units[position + i + 1];
                    let first_byte = (first >> 8) & 0xFF;
                    let second_byte = first & 0xFF;
                    let third_byte = (second >> 8) & 0xFF;
                    let fourth_byte = second & 0xFF;
                    let value = 0x3138 * (first_byte - 0x81)
                        + 0x04EC * (second_byte - 0x30)
                        + 0x0A * (third_byte - 0x81)
                        + (fourth_byte - 0x30);
                    push_bits(&mut bits, value, 21);
                    i += 2;
                }
            }
            _ => {}
        }
        position += block_length;
    }
    bits
}

// ---------------------------------------------------------------------------
// Finite-field Reed-Solomon helpers (custom m / primitive / root index)
// ---------------------------------------------------------------------------

struct SmallGf {
    size: usize,
    exp: Vec<u16>,
    log: Vec<u16>,
}

impl SmallGf {
    fn new(m: u32, primitive: u32) -> Self {
        let size = 1usize << m;
        let mut exp = vec![0u16; size * 2];
        let mut log = vec![0u16; size];
        let mut x: u32 = 1;
        for i in 0..(size - 1) {
            exp[i] = x as u16;
            log[x as usize] = i as u16;
            x <<= 1;
            if x & (size as u32) != 0 {
                x ^= primitive;
            }
        }
        for i in (size - 1)..(size * 2) {
            exp[i] = exp[i - (size - 1)];
        }
        Self { size, exp, log }
    }

    fn mul(&self, a: u16, b: u16) -> u16 {
        if a == 0 || b == 0 {
            return 0;
        }
        self.exp[(self.log[a as usize] + self.log[b as usize]) as usize]
    }

    fn rs_encode(&self, data: &[u8], degree: usize, index: usize) -> Vec<u8> {
        if degree == 0 {
            return Vec::new();
        }
        let order = self.size - 1;
        let mut poly: Vec<u16> = vec![1];
        for i in 0..degree {
            let factor = self.exp[(index + i) % order];
            let mut next = vec![0u16; poly.len() + 1];
            for (j, &c) in poly.iter().enumerate() {
                next[j] ^= c;
                next[j + 1] ^= self.mul(c, factor);
            }
            poly = next;
        }
        let mut rem = vec![0u16; degree];
        for &d in data {
            let factor = u16::from(d) ^ rem[0];
            rem.rotate_left(1);
            rem[degree - 1] = 0;
            if factor != 0 {
                for g in 0..degree {
                    rem[g] ^= self.mul(poly[g + 1], factor);
                }
            }
        }
        rem.into_iter().map(|v| v as u8).collect()
    }
}

fn add_ecc(datastream: &[u8], data_cw: usize, version: usize, level: usize) -> Vec<u8> {
    let total = HX_TOTAL_CODEWORDS[version - 1] as usize;
    let table_pos = (version - 1) * 36 + (level - 1) * 9;
    let gf = SmallGf::new(8, 0x163);
    let mut fullstream = Vec::with_capacity(total);
    let mut input_position = 0usize;
    for i in 0..3 {
        let batch_size = HX_TABLE_D1[table_pos + 3 * i] as usize;
        let data_length = HX_TABLE_D1[table_pos + 3 * i + 1] as usize;
        let ecc_length = HX_TABLE_D1[table_pos + 3 * i + 2] as usize;
        for _ in 0..batch_size {
            let mut data_block = vec![0u8; data_length];
            for j in 0..data_length {
                data_block[j] = if input_position < data_cw {
                    datastream[input_position]
                } else {
                    0
                };
                fullstream.push(data_block[j]);
                input_position += 1;
            }
            let ecc = gf.rs_encode(&data_block, ecc_length, 1);
            fullstream.extend_from_slice(&ecc);
        }
    }
    fullstream.resize(total, 0);
    fullstream
}

// ---------------------------------------------------------------------------
// Symbol layout
// ---------------------------------------------------------------------------

const FINDER_TL: [u8; 7] = [0x7F, 0x40, 0x5F, 0x50, 0x57, 0x57, 0x57];
const FINDER_TR_BL: [u8; 7] = [0x7F, 0x01, 0x7D, 0x05, 0x75, 0x75, 0x75];
const FINDER_BR: [u8; 7] = [0x75, 0x75, 0x75, 0x05, 0x7D, 0x01, 0x7F];

fn place_finder_pattern(grid: &mut [u8], size: usize, x: i32, y: i32, pattern: &[u8; 7]) {
    for xp in 0..7i32 {
        for yp in 0..7i32 {
            let bit = (pattern[yp as usize] & (0x40 >> xp)) != 0;
            let idx = ((yp + y) as usize) * size + (xp + x) as usize;
            grid[idx] = if bit { 0x11 } else { 0x10 };
        }
    }
}

fn safe_plot(grid: &mut [u8], size: i32, x: i32, y: i32, value: u8) {
    if x >= 0 && x < size && y >= 0 && y < size {
        let idx = (y * size + x) as usize;
        if grid[idx] == 0 {
            grid[idx] = value;
        }
    }
}

fn plot_alignment(grid: &mut [u8], size: i32, x: i32, y: i32, w: i32, h: i32) {
    safe_plot(grid, size, x, y, 0x11);
    safe_plot(grid, size, x - 1, y + 1, 0x10);
    for i in 1..=w {
        safe_plot(grid, size, x - i, y, 0x11);
        safe_plot(grid, size, x - i - 1, y + 1, 0x10);
    }
    for i in 1..h {
        safe_plot(grid, size, x, y + i, 0x11);
        safe_plot(grid, size, x - 1, y + i + 1, 0x10);
    }
}

fn plot_assistant(grid: &mut [u8], size: i32, x: i32, y: i32) {
    safe_plot(grid, size, x - 1, y - 1, 0x10);
    safe_plot(grid, size, x, y - 1, 0x10);
    safe_plot(grid, size, x + 1, y - 1, 0x10);
    safe_plot(grid, size, x - 1, y, 0x10);
    safe_plot(grid, size, x, y, 0x11);
    safe_plot(grid, size, x + 1, y, 0x10);
    safe_plot(grid, size, x - 1, y + 1, 0x10);
    safe_plot(grid, size, x, y + 1, 0x10);
    safe_plot(grid, size, x + 1, y + 1, 0x10);
}

fn setup_grid(size: usize, version: usize) -> Vec<u8> {
    let mut grid = vec![0u8; size * size];
    place_finder_pattern(&mut grid, size, 0, 0, &FINDER_TL);
    place_finder_pattern(&mut grid, size, 0, size as i32 - 7, &FINDER_TR_BL);
    place_finder_pattern(&mut grid, size, size as i32 - 7, 0, &FINDER_TR_BL);
    place_finder_pattern(
        &mut grid,
        size,
        size as i32 - 7,
        size as i32 - 7,
        &FINDER_BR,
    );
    let sz = size as i32;
    for i in 0..8usize {
        let ii = i as i32;
        grid[7 * size + i] = 0x10;
        grid[i * size + 7] = 0x10;
        grid[7 * size + (size - i - 1)] = 0x10;
        grid[(size - i - 1) * size + 7] = 0x10;
        grid[i * size + (size - 8)] = 0x10;
        grid[(size - 8) * size + i] = 0x10;
        grid[(size - 8) * size + (size - i - 1)] = 0x10;
        grid[(size - i - 1) * size + (size - 8)] = 0x10;
        let _ = ii;
    }
    for i in 0..9usize {
        // Function information region reservation (8/9 offsets).
        grid[8 * size + i] = 0x10;
        grid[i * size + 8] = 0x10;
        grid[8 * size + (size - i - 1)] = 0x10;
        grid[(size - i - 1) * size + 8] = 0x10;
        grid[i * size + (size - 9)] = 0x10;
        grid[(size - 9) * size + i] = 0x10;
        grid[(size - 9) * size + (size - i - 1)] = 0x10;
        grid[(size - i - 1) * size + (size - 9)] = 0x10;
    }
    if version > 3 {
        let k = HX_MODULE_K[version - 1] as i32;
        let r = HX_MODULE_R[version - 1] as i32;
        let m = HX_MODULE_M[version - 1] as i32;

        let mut y = 0i32;
        let mut mod_y = 0i32;
        loop {
            let module_height = if mod_y < m { k } else { r - 1 };
            if (mod_y & 1) == 0 {
                if (m & 1) == 1 {
                    plot_assistant(&mut grid, sz, 0, y);
                }
            } else {
                if (m & 1) == 0 {
                    plot_assistant(&mut grid, sz, 0, y);
                }
                plot_assistant(&mut grid, sz, sz - 1, y);
            }
            mod_y += 1;
            y += module_height;
            if y >= sz {
                break;
            }
        }

        let mut x = sz - 1;
        let mut mod_x = 0i32;
        loop {
            let module_width = if mod_x < m { k } else { r - 1 };
            if (mod_x & 1) == 0 {
                if (m & 1) == 1 {
                    plot_assistant(&mut grid, sz, x, sz - 1);
                }
            } else {
                if (m & 1) == 0 {
                    plot_assistant(&mut grid, sz, x, sz - 1);
                }
                plot_assistant(&mut grid, sz, x, 0);
            }
            mod_x += 1;
            x -= module_width;
            if x < 0 {
                break;
            }
        }

        let mut column_switch = 1i32;
        let mut y = 0i32;
        let mut mod_y = 0i32;
        loop {
            let module_height = if mod_y < m { k } else { r - 1 };
            let mut row_switch;
            if column_switch == 1 {
                row_switch = 1;
                column_switch = 0;
            } else {
                row_switch = 0;
                column_switch = 1;
            }
            let mut x = sz - 1;
            let mut mod_x = 0i32;
            loop {
                let module_width = if mod_x < m { k } else { r - 1 };
                if row_switch == 1 {
                    if !(y == 0 && x == sz - 1) {
                        plot_alignment(&mut grid, sz, x, y, module_width, module_height);
                    }
                    row_switch = 0;
                } else {
                    row_switch = 1;
                }
                mod_x += 1;
                x -= module_width;
                if x < 0 {
                    break;
                }
            }
            mod_y += 1;
            y += module_height;
            if y >= sz {
                break;
            }
        }
    }
    grid
}

fn set_function_info(
    grid: &mut [u8],
    size: usize,
    version: usize,
    ecc_level: usize,
    bitmask: usize,
) {
    let mut fi_bits: Vec<u8> = Vec::with_capacity(34);
    push_bits(&mut fi_bits, (version + 20) as u32, 8);
    push_bits(&mut fi_bits, (ecc_level - 1) as u32, 2);
    push_bits(&mut fi_bits, bitmask as u32, 2);
    let mut fi_cw = [0u8; 3];
    for i in 0..3 {
        for j in 0..4 {
            if fi_bits[(i * 4) + j] == 1 {
                fi_cw[i] += 0x08 >> j;
            }
        }
    }
    let gf16 = SmallGf::new(4, 0x13);
    let cw_slice: Vec<u8> = fi_cw.iter().map(|v| v & 0x0F).collect();
    let fi_ecc = gf16.rs_encode(&cw_slice, 4, 1);
    for &e in &fi_ecc {
        push_bits(&mut fi_bits, u32::from(e & 0x0F), 4);
    }
    // Reserved filler bits: 0 1 0 1 0 1 (matching BWIPP and the AIM/Han Xin examples).
    while fi_bits.len() < 34 {
        fi_bits.push(if fi_bits.len() % 2 == 1 { 1 } else { 0 });
    }
    for i in 0..9 {
        if fi_bits[i] == 1 {
            grid[8 * size + i] = 0x01;
            grid[(size - 8 - 1) * size + (size - i - 1)] = 0x01;
        }
        if fi_bits[i + 8] == 1 {
            grid[(8 - i) * size + 8] = 0x01;
            grid[(size - 8 - 1 + i) * size + (size - 8 - 1)] = 0x01;
        }
        if fi_bits[i + 17] == 1 {
            grid[i * size + (size - 1 - 8)] = 0x01;
            grid[(size - 1 - i) * size + 8] = 0x01;
        }
        if fi_bits[i + 25] == 1 {
            grid[8 * size + (size - 1 - 8 + i)] = 0x01;
            grid[(size - 1 - 8) * size + (8 - i)] = 0x01;
        }
    }
}

/// Run-length encodes a binary line starting with the light run (zero length
/// allowed when the line starts dark), matching BWIPP's Han Xin evaluator.
fn rle_line(bits: &[u8], size: usize, column: Option<usize>) -> Vec<u32> {
    let mut runs: Vec<u32> = Vec::new();
    let mut current_state = 0u8; // light first
    let mut count: u32 = 0;
    for idx in 0..size {
        let v = match column {
            Some(col) => bits[idx * size + col] & 1,
            None => bits[idx] & 1,
        };
        if v == current_state {
            count += 1;
        } else {
            runs.push(count);
            count = 1;
            current_state = v;
        }
    }
    runs.push(count);
    runs
}

fn evaluate_line(runs: &[u32]) -> (u32, u32) {
    let len = runs.len();
    // n1: runs of 3 or more modules of the same colour.
    let mut n1: u32 = 0;
    for &r in runs {
        if r >= 3 {
            n1 += r * 4;
        }
    }
    // n3: 1:1:1:1:3 and 3:1:1:1:1 ratio patterns next to 3 modules of light.
    let mut n3: u32 = 0;
    let mut j = 5usize;
    while j < len {
        if runs[j] % 3 == 0 {
            let fact = runs[j] / 3;
            if j >= 4 && runs[j - 4..j].iter().all(|&r| r == fact) {
                if j == 5 || j + 2 >= len {
                    n3 += 50;
                } else if runs[j - 5] >= 3 || runs[j + 1] >= 3 {
                    n3 += 50;
                }
            }
        }
        j += 2;
    }
    let mut j = 1usize;
    while j + 5 <= len {
        if runs[j] % 3 == 0 {
            let fact = runs[j] / 3;
            if runs[j + 1..j + 5].iter().all(|&r| r == fact) {
                if j == 1 || j + 6 >= len {
                    n3 += 50;
                } else if runs[j - 1] >= 3 || runs[j + 5] >= 3 {
                    n3 += 50;
                }
            }
        }
        j += 2;
    }
    (n1, n3)
}

/// Evaluates a candidate mask layout using the BWIPP / AIM Han Xin scoring.
fn evaluate(grid: &[u8], size: usize) -> u32 {
    let mut total: u32 = 0;
    for i in 0..size {
        let col_runs = rle_line(grid, size, Some(i));
        let (n1, n3) = evaluate_line(&col_runs);
        total += n1 + n3;
        let row_runs = rle_line(&grid[i * size..(i + 1) * size], size, None);
        let (n1, n3) = evaluate_line(&row_runs);
        total += n1 + n3;
    }
    total
}

fn apply_bitmask(
    grid: &mut [u8],
    size: usize,
    version: usize,
    ecc_level: usize,
    user_mask: Option<usize>,
) -> usize {
    let size_squared = size * size;
    let mut mask_bits = vec![0u8; size_squared];
    for y in 0..size {
        for x in 0..size {
            let k = y * size + x;
            if grid[k] & 0xF0 == 0 {
                let j = x + 1;
                let i = y + 1;
                if ((i + j) & 1) == 0 {
                    mask_bits[k] |= 0x02;
                }
                if (((i + j) % 3 + j % 3) & 1) == 0 {
                    mask_bits[k] |= 0x04;
                }
                if ((i % j + j % i + i % 3 + j % 3) & 1) == 0 {
                    mask_bits[k] |= 0x08;
                }
            }
        }
    }
    let best_pattern: usize;
    if let Some(user) = user_mask {
        best_pattern = user;
    } else {
        let mut penalties = [0u32; 4];
        let mut local = vec![0u8; size_squared];
        // Pattern 0 (no data mask). Function info cells are evaluated as light,
        // matching BWIPP (function information is written after mask selection).
        for k in 0..size_squared {
            local[k] = grid[k] & 0x0F;
        }
        penalties[0] = evaluate(&local, size);
        let mut best = 0usize;
        for pattern in 1..4usize {
            let bit = 1u8 << pattern;
            for k in 0..size_squared {
                if mask_bits[k] & bit != 0 {
                    local[k] = (grid[k] ^ 0x01) & 0x01;
                } else {
                    local[k] = grid[k] & 0x0F;
                }
            }
            penalties[pattern] = evaluate(&local, size);
            if penalties[pattern] < penalties[best] {
                best = pattern;
            }
        }
        best_pattern = best;
    }
    if best_pattern != 0 {
        let bit = 1u8 << best_pattern;
        for k in 0..size_squared {
            if mask_bits[k] & bit != 0 {
                grid[k] ^= 0x01;
            }
        }
    }
    set_function_info(grid, size, version, ecc_level, best_pattern);
    best_pattern
}

fn parse_hanxin_level(opts: &EncodeOptions) -> EncodeResult<Option<usize>> {
    let Some(input) = &opts.ec_level else {
        return Ok(None);
    };
    let level = match input {
        EcLevelInput::Number(n) => *n as usize,
        EcLevelInput::Letter(s) => {
            let t = s.trim().to_ascii_uppercase();
            match t.as_str() {
                "L1" | "1" => 1,
                "L2" | "2" => 2,
                "L3" | "3" => 3,
                "L4" | "4" => 4,
                "L" => 1,
                "M" => 2,
                "Q" => 3,
                "H" => 4,
                other => {
                    return Err(EncodeError::param(
                        "eclevel",
                        other,
                        "Han Xin EC level must be 1..4 or L1..L4",
                    ))
                }
            }
        }
    };
    if !(1..=4).contains(&level) {
        return Err(EncodeError::param(
            "eclevel",
            level.to_string(),
            "Han Xin EC level must be 1..4 or L1..L4",
        ));
    }
    Ok(Some(level))
}

/// Encodes text as a Han Xin Code symbol.
pub fn encode_hanxin(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    let explicit_level = parse_hanxin_level(opts)?;
    let units = to_gb18030_units(text)?;
    if units.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    let modes = define_modes(&units);
    let binary = build_binary(&modes, &units);
    let bin_len = binary.len();
    let codewords = bin_len.div_ceil(8);
    // Default error correction level is L2 (matching BWIPP's Han Xin default).
    let level = explicit_level.unwrap_or(2);

    // Version selection.
    let mut auto_version: Option<usize> = None;
    for v in 1..=84usize {
        if data_codewords(level, v) >= codewords {
            auto_version = Some(v);
            break;
        }
    }
    let auto_version = auto_version.ok_or_else(|| {
        EncodeError::capacity(
            "hanxin",
            codewords,
            data_codewords(level, 84),
            format!("input too long, requires {codewords} codewords"),
        )
    })?;
    let mut version = auto_version;
    if let Some(raw) = opts
        .version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let requested: usize = raw.parse().map_err(|_| {
            EncodeError::param("version", raw, "Han Xin version must be a number 1..84")
        })?;
        if !(1..=84).contains(&requested) {
            return Err(EncodeError::param(
                "version",
                raw,
                "Han Xin version must be a number 1..84",
            ));
        }
        if requested < auto_version {
            return Err(EncodeError::capacity(
                "hanxin",
                codewords,
                data_codewords(level, requested),
                format!("input does not fit Han Xin version {requested}"),
            ));
        }
        version = requested;
    }

    let data_cw = data_codewords(level, version);
    let total_cw = HX_TOTAL_CODEWORDS[version - 1] as usize;
    let size = version * 2 + 21;
    let size_sq = size * size;

    let mut datastream = vec![0u8; data_cw];
    for (i, &bit) in binary.iter().enumerate() {
        if bit == 1 {
            datastream[i >> 3] |= 0x80 >> (i & 0x07);
        }
    }

    let fullstream = add_ecc(&datastream, data_cw, version, level);
    // Picket-fence rearrangement (batches of 13 codewords).
    let mut picket_fence = vec![0u8; total_cw];
    let mut out_pos = 0usize;
    for start in 0..13usize {
        let mut i = start;
        while i < total_cw {
            picket_fence[out_pos] = fullstream[i];
            out_pos += 1;
            i += 13;
        }
    }

    let mut grid = setup_grid(size, version);
    let is_function: Vec<bool> = grid.iter().map(|&v| (v & 0xF0) != 0).collect();
    let j_max = total_cw * 8;
    let mut j = 0usize;
    for i in 0..size_sq {
        if grid[i] == 0x00 {
            if j < j_max {
                if picket_fence[j >> 3] & (0x80 >> (j & 7)) != 0 {
                    grid[i] = 0x01;
                }
                j += 1;
            } else {
                break;
            }
        }
    }
    let user_mask = match opts.mask {
        Some(m) if m <= 3 => Some(m as usize),
        Some(m) => {
            return Err(EncodeError::param(
                "mask",
                m.to_string(),
                "Han Xin mask must be 0..3",
            ))
        }
        None => None,
    };
    let bitmask = apply_bitmask(&mut grid, size, version, level, user_mask);
    let dark: Vec<u8> = grid.iter().map(|&v| v & 1).collect();

    // Structural segments.
    let mut segments: Vec<Segment> = Vec::new();
    let push_cells = |segments: &mut Vec<Segment>,
                      id: &str,
                      label: &str,
                      role: SegmentRole,
                      group: SegmentGroup,
                      cells: Vec<[usize; 2]>,
                      text: Option<String>| {
        if !cells.is_empty() {
            segments.push(Segment {
                id: id.to_string(),
                label: label.to_string(),
                role,
                group,
                runs: cells.iter().map(|c| c[0] * size + c[1]).collect(),
                cells,
                text,
            });
        }
    };
    let mut finder_tl = Vec::new();
    let mut finder_tr = Vec::new();
    let mut finder_bl = Vec::new();
    let mut finder_br = Vec::new();
    for r in 0..size {
        for c in 0..size {
            if r < 7 && c < 7 {
                finder_tl.push([r, c]);
            } else if r < 7 && c >= size - 7 {
                finder_tr.push([r, c]);
            } else if r >= size - 7 && c < 7 {
                finder_bl.push([r, c]);
            } else if r >= size - 7 && c >= size - 7 {
                finder_br.push([r, c]);
            }
        }
    }
    push_cells(
        &mut segments,
        "finder-tl",
        "Top-left finder pattern",
        SegmentRole::Finder,
        SegmentGroup::Function,
        finder_tl,
        None,
    );
    push_cells(
        &mut segments,
        "finder-tr",
        "Top-right finder pattern",
        SegmentRole::Finder,
        SegmentGroup::Function,
        finder_tr,
        None,
    );
    push_cells(
        &mut segments,
        "finder-bl",
        "Bottom-left finder pattern",
        SegmentRole::Finder,
        SegmentGroup::Function,
        finder_bl,
        None,
    );
    push_cells(
        &mut segments,
        "finder-br",
        "Bottom-right finder pattern",
        SegmentRole::Finder,
        SegmentGroup::Function,
        finder_br,
        None,
    );
    let mut function_cells = Vec::new();
    let mut data_cells = Vec::new();
    for r in 0..size {
        for c in 0..size {
            let in_finder = (r < 7 && c < 7)
                || (r < 7 && c >= size - 7)
                || (r >= size - 7 && c < 7)
                || (r >= size - 7 && c >= size - 7);
            if in_finder {
                continue;
            }
            if is_function[r * size + c] {
                function_cells.push([r, c]);
            } else {
                data_cells.push([r, c]);
            }
        }
    }
    push_cells(
        &mut segments,
        "function-patterns",
        "Separators, function information, alignment and assistant patterns",
        SegmentRole::Alignment,
        SegmentGroup::Function,
        function_cells,
        None,
    );
    push_cells(
        &mut segments,
        "data",
        "Data and error-correction codewords",
        SegmentRole::PayloadCodeword,
        SegmentGroup::Data,
        data_cells,
        None,
    );

    let blocks = {
        let table_pos = (version - 1) * 36 + (level - 1) * 9;
        let mut count = 0usize;
        for i in 0..3 {
            count += HX_TABLE_D1[table_pos + 3 * i] as usize;
        }
        count
    };
    let ec_cw = total_cw - data_cw;
    Ok(Symbol {
        symbology: SymbologyId::HanXin,
        geometry: Geometry::Matrix {
            width: size as u32,
            height: size as u32,
            dark,
        },
        segments,
        codewords: Some(CodewordInfo {
            codewords: fullstream.iter().map(|b| u16::from(*b)).collect(),
            data_codewords: data_cw,
            payload_codewords: codewords,
            pad_codewords: data_cw.saturating_sub(codewords),
            ec_codewords: ec_cw,
            parity_start: data_cw,
            num_blocks: blocks,
            blocks: Vec::new(),
            placement: Vec::new(),
            repair_budget: 0,
        }),
        meta: SymbolMeta {
            symbology: SymbologyId::HanXin,
            version: Some(version.to_string()),
            ec_level: Some(format!("L{level}")),
            mask: Some(bitmask as u8),
            rows: Some(size as u32),
            columns: Some(size as u32),
            eci: None,
            symbology_identifier: SymbologyId::HanXin.symbology_identifier().to_string(),
            hri: text.to_string(),
            quiet_zone: SymbologyId::HanXin.default_quiet_zone(),
        },
    })
}
