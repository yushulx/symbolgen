//! Grid Matrix (GB/T 27766 / AIMD014) encoder.
//!
//! Pure-Rust port of the AIMD014 pipeline: UTF-8 to GB 2312 glyph conversion,
//! DP mode selection across Chinese / Numeral / Lower / Upper / Mixed / Byte
//! modes, 6-bit/5-bit/13-bit/10-bit symbol character encoding, 7-bit codeword
//! packing, Reed-Solomon ECC over GF(2^8) with polynomial 0x89, butterfly
//! codeword placement in macromodules, layer IDs and macromodule frames.
//!
//! Structure and tables follow libzint `backend/gridmtx.c` / `gridmtx.h`
//! (BSD-3-Clause).

use crate::cjk;
use crate::common::push_bits;
use crate::error::{EncodeError, EncodeResult};
use crate::model::{
    CodewordInfo, EcLevelInput, EncodeOptions, Geometry, Segment, SegmentGroup, SegmentRole,
    Symbol, SymbolMeta, SymbologyId,
};
use crate::tables::gridmtx::{
    GM_B1, GM_B2, GM_DATA_CWS, GM_E1B3E2, GM_MAX_CWS, GM_MODE_LEN, GM_MODE_SWITCH, GM_N1,
    GM_RECOMMEND_CWS,
};

const GM_MULT: u32 = 6;
const GM_NUM_MODES: usize = 6;
const GM_CHINESE: char = '\u{1}';
const GM_NUMERAL: char = '\u{2}';
const GM_LOWER: char = '\u{3}';
const GM_UPPER: char = '\u{4}';
const GM_MIXED: char = '\u{5}';
const GM_BYTE: char = '\u{6}';
const MODE_TYPES: [char; GM_NUM_MODES] = [
    GM_CHINESE, GM_NUMERAL, GM_LOWER, GM_UPPER, GM_MIXED, GM_BYTE,
];

fn is_digit(v: u32) -> bool {
    (48..=57).contains(&v)
}
fn is_lower(v: u32) -> bool {
    (97..=122).contains(&v)
}
fn is_upper(v: u32) -> bool {
    (65..=90).contains(&v)
}
fn is_alpha(v: u32) -> bool {
    is_lower(v) || is_upper(v)
}

fn numeral_nondigit_index(v: u32) -> Option<usize> {
    if v > 0xFF {
        return None;
    }
    " +-.,".chars().position(|c| c as u32 == v)
}

struct NumeralState {
    end: usize,
    cost: u32,
}

fn in_numeral(units: &[u32], pos: usize, state: &mut NumeralState) -> bool {
    if pos < state.end {
        return true;
    }
    let length = units.len();
    let mut i = pos;
    let mut digit_cnt = 0usize;
    let mut nondigit = 0usize;
    let mut nondigit_posn = 0usize;
    while i < length && i < pos + 4 && digit_cnt < 3 {
        if is_digit(units[i]) {
            digit_cnt += 1;
        } else if numeral_nondigit_index(units[i]).is_some() {
            if nondigit != 0 {
                state.end = 0;
                return false;
            }
            nondigit = 1;
            nondigit_posn = i;
        } else if i + 1 < length && units[i] == 13 && units[i + 1] == 10 {
            if nondigit != 0 {
                state.end = 0;
                return false;
            }
            i += 1;
            nondigit = 2;
            nondigit_posn = i;
        } else {
            break;
        }
        i += 1;
    }
    if digit_cnt == 0 {
        state.end = 0;
        return false;
    }
    if nondigit != 0 && nondigit_posn == i - 1 {
        nondigit = 0;
    }
    state.end = pos + digit_cnt + nondigit;
    state.cost = match digit_cnt {
        3 => match nondigit {
            2 => 24,
            1 => 30,
            _ => 20,
        },
        2 => match nondigit {
            2 => 30,
            1 => 40,
            _ => 30,
        },
        _ => match nondigit {
            2 => 40,
            1 => 60,
            _ => 60,
        },
    };
    true
}

fn define_modes(units: &[u32]) -> Vec<char> {
    let length = units.len();
    if length == 0 {
        return Vec::new();
    }
    let m = GM_MULT;
    let head_costs: [u32; GM_NUM_MODES] = [4 * m, (4 + 2) * m, 4 * m, 4 * m, 4 * m, (4 + 9) * m];
    let switch_costs: [[u32; GM_NUM_MODES]; GM_NUM_MODES] = [
        [0, 15 * m, 13 * m, 13 * m, 13 * m, 22 * m],
        [10 * m, 0, 10 * m, 10 * m, 10 * m, 19 * m],
        [5 * m, 7 * m, 0, 5 * m, 7 * m, 16 * m],
        [5 * m, 7 * m, 5 * m, 0, 7 * m, 16 * m],
        [10 * m, 12 * m, 10 * m, 10 * m, 0, 19 * m],
        [4 * m, 6 * m, 4 * m, 4 * m, 4 * m, 0],
    ];
    let eod_costs: [u32; GM_NUM_MODES] = [13 * m, 10 * m, 5 * m, 5 * m, 10 * m, 4 * m];

    let mut numeral_state = NumeralState { end: 0, cost: 0 };
    let mut byte_count = 0u32;
    let mut double_digit = false;
    let mut eol = false;
    let mut char_modes: Vec<[char; GM_NUM_MODES]> = vec![['\0'; GM_NUM_MODES]; length];
    let mut prev_costs = head_costs;

    for i in 0..length {
        let mut cur_costs = [0u32; GM_NUM_MODES];
        let in_double = double_digit || eol;
        let mut space = false;
        let mut digit = false;
        let mut lower = false;
        let mut upper = false;
        let mut control = false;
        let mut double_byte = false;
        double_digit = false;
        eol = false;
        let v = units[i];
        if v > 0xFF {
            double_byte = true;
        } else if v == b' ' as u32 {
            space = true;
        } else if is_digit(v) {
            digit = true;
            if i + 1 < length {
                double_digit = !in_double && is_digit(units[i + 1]);
            }
        } else if is_lower(v) {
            lower = true;
        } else if is_upper(v) {
            upper = true;
        } else {
            control = v < 0x7F;
            eol = i + 1 < length && v == 13 && units[i + 1] == 10;
        }

        // Hanzi mode can encode anything.
        cur_costs[0] = prev_costs[0]
            + if double_digit || eol || in_double {
                39
            } else {
                78
            };
        char_modes[i][0] = GM_CHINESE;

        // Byte mode can encode anything.
        if byte_count == 512 || (double_byte && byte_count == 511) {
            cur_costs[5] = head_costs[5];
            if double_byte && byte_count == 511 {
                cur_costs[5] += 48;
                double_byte = false;
            }
            byte_count = 0;
        }
        cur_costs[5] += prev_costs[5] + if double_byte { 96 } else { 48 };
        char_modes[i][5] = GM_BYTE;
        byte_count += if double_byte { 2 } else { 1 };

        if in_numeral(units, i, &mut numeral_state) {
            cur_costs[1] = prev_costs[1] + numeral_state.cost;
            char_modes[i][1] = GM_NUMERAL;
        }

        if control {
            cur_costs[2] = prev_costs[2] + 78;
            char_modes[i][2] = GM_LOWER;
            cur_costs[3] = prev_costs[3] + 78;
            char_modes[i][3] = GM_UPPER;
            cur_costs[4] = prev_costs[4] + 96;
            char_modes[i][4] = GM_MIXED;
        } else {
            if lower || space {
                cur_costs[2] = prev_costs[2] + 30;
                char_modes[i][2] = GM_LOWER;
            }
            if upper || space {
                cur_costs[3] = prev_costs[3] + 30;
                char_modes[i][3] = GM_UPPER;
            }
            if digit || lower || upper || space {
                cur_costs[4] = prev_costs[4] + 36;
                char_modes[i][4] = GM_MIXED;
            }
        }

        if i + 1 == length {
            for j in 0..GM_NUM_MODES {
                if char_modes[i][j] != '\0' {
                    cur_costs[j] += eod_costs[j];
                }
            }
        }
        for j in 0..GM_NUM_MODES {
            for k in 0..GM_NUM_MODES {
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
    for i in 1..GM_NUM_MODES {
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

fn append_shift_char(bits: &mut Vec<u8>, shifty: u32) {
    let glyph = if shifty < b' ' as u32 {
        shifty
    } else if shifty < b'0' as u32 {
        shifty - 1
    } else if shifty < b'A' as u32 {
        shifty - 11
    } else if shifty < b'a' as u32 {
        shifty - 46
    } else {
        shifty - 63
    };
    push_bits(bits, glyph, 6);
}

fn patch_bits(bits: &mut [u8], posn: usize, value: u32, width: usize) {
    for i in 0..width {
        bits[posn + i] = ((value >> (width - 1 - i)) & 1) as u8;
    }
}

fn mode_switch_bits(from: usize, to_col: usize) -> (u32, usize) {
    let idx = from * 6 + to_col;
    (
        u32::from(GM_MODE_SWITCH[idx]),
        usize::from(GM_MODE_LEN[idx]),
    )
}

/// Encodes units using Grid Matrix high-level compaction and returns the
/// 7-bit-padded bitstream.
fn encode_bits(units: &[u32], reader_init: bool) -> EncodeResult<Vec<u8>> {
    let length = units.len();
    let modes = define_modes(units);
    let mut bits: Vec<u8> = Vec::new();
    let mut sp = 0usize;
    if reader_init {
        push_bits(&mut bits, 10, 4); // FNC3 reader initialisation
    }
    // current_mode: 0 = initial (none yet), 1..=6 = modes, 7 = EOD.
    let mut current_mode: u8 = 0;
    let mut last_mode: u8;
    let mut numeral_cnt = 0usize;
    let mut numeral_pad_posn = 0usize;
    let mut byte_count_posn = 0usize;
    let mut byte_count = 0usize;

    let mode_code = |c: char| -> u8 { c as u32 as u8 };
    let mode_len_index = |mode: u8| -> usize {
        // index into tables: modes 1..6 map to columns 0..5; initial 0..? row 0 handles initial -> mode
        mode as usize
    };

    loop {
        if sp >= length {
            break;
        }
        let next_mode = mode_code(modes[sp]);
        if next_mode != current_mode {
            if current_mode == 6 {
                if byte_count == 0 {
                    return Err(EncodeError::payload("gridmatrix", "empty byte block"));
                }
                patch_bits(&mut bits, byte_count_posn, (byte_count - 1) as u32, 9);
                byte_count = 0;
            } else if current_mode == 2 && numeral_cnt > 0 {
                patch_bits(&mut bits, numeral_pad_posn, (3 - numeral_cnt) as u32, 2);
            }
            let from_row = if current_mode == 0 {
                0usize
            } else {
                usize::from(current_mode)
            };
            let (value, width) = mode_switch_bits(from_row, usize::from(next_mode - 1));
            push_bits(&mut bits, value, width);
            if bits.len() > 9191 {
                return Err(EncodeError::capacity(
                    "gridmatrix",
                    bits.len(),
                    9191,
                    "input too long, requires too many codewords (maximum 1313)",
                ));
            }
        }
        last_mode = current_mode;
        current_mode = next_mode;

        match current_mode {
            1 => {
                // GM_CHINESE
                let v = units[sp];
                let glyph: u32;
                if v > 0xFF {
                    let c1 = (v >> 8) & 0xFF;
                    let c2 = v & 0xFF;
                    if (0xA1..=0xA9).contains(&c1) {
                        glyph = 0x60 * (c1 - 0xA1) + (c2 - 0xA0);
                    } else if (0xB0..=0xF7).contains(&c1) {
                        glyph = 0x60 * (c1 - 0xB0 + 9) + (c2 - 0xA0);
                    } else {
                        return Err(EncodeError::payload(
                            "gridmatrix",
                            format!(
                                "GB 2312 code 0x{v:04X} is outside the Grid Matrix Chinese ranges"
                            ),
                        ));
                    }
                    push_bits(&mut bits, glyph, 13);
                    sp += 1;
                } else if sp + 1 < length && v == 13 && units[sp + 1] == 10 {
                    push_bits(&mut bits, 7776, 13);
                    sp += 2;
                } else if sp + 1 < length && is_digit(v) && is_digit(units[sp + 1]) {
                    let g = 8033 + 10 * (v - 48) + (units[sp + 1] - 48);
                    push_bits(&mut bits, g, 13);
                    sp += 2;
                } else {
                    push_bits(&mut bits, 7777 + v, 13);
                    sp += 1;
                }
            }
            2 => {
                // GM_NUMERAL
                if last_mode != current_mode {
                    numeral_pad_posn = bits.len();
                    push_bits(&mut bits, 0, 2);
                }
                numeral_cnt = 0;
                let mut nondigit_posn: i32 = -1;
                let mut punt: u32 = 0;
                let mut numbuf = [b'0' as u32; 3];
                loop {
                    let v = units[sp];
                    if is_digit(v) {
                        if numeral_cnt < 3 {
                            numbuf[numeral_cnt] = v;
                        }
                        numeral_cnt += 1;
                    } else if numeral_nondigit_index(v).is_some() {
                        if nondigit_posn != -1 {
                            break;
                        }
                        punt = v;
                        nondigit_posn = numeral_cnt as i32;
                    } else if sp + 1 < length && v == 13 && units[sp + 1] == 10 {
                        if nondigit_posn != -1 {
                            break;
                        }
                        punt = v;
                        sp += 1;
                        nondigit_posn = numeral_cnt as i32;
                    } else {
                        break;
                    }
                    sp += 1;
                    if !(numeral_cnt < 3 && sp < length && mode_code(modes[sp]) == 2) {
                        break;
                    }
                }
                if nondigit_posn != -1 {
                    let mut glyph = if punt == 13 {
                        15
                    } else {
                        numeral_nondigit_index(punt).unwrap_or(0) as u32 * 3
                    };
                    glyph += nondigit_posn as u32;
                    glyph += 1000;
                    push_bits(&mut bits, glyph, 10);
                }
                let glyph = 100 * (numbuf[0] - 48) + 10 * (numbuf[1] - 48) + (numbuf[2] - 48);
                push_bits(&mut bits, glyph, 10);
            }
            6 => {
                // GM_BYTE
                if last_mode != current_mode {
                    byte_count_posn = bits.len();
                    push_bits(&mut bits, 0, 9);
                }
                let mut glyph = units[sp];
                if byte_count == 512 || (glyph > 0xFF && byte_count == 511) {
                    if glyph > 0xFF && byte_count == 511 {
                        push_bits(&mut bits, glyph >> 8, 8);
                        glyph &= 0xFF;
                        byte_count += 1;
                    }
                    patch_bits(&mut bits, byte_count_posn, (byte_count - 1) as u32, 9);
                    push_bits(&mut bits, 7, 4);
                    byte_count_posn = bits.len();
                    push_bits(&mut bits, 0, 9);
                    byte_count = 0;
                }
                if glyph > 0xFF {
                    push_bits(&mut bits, glyph, 16);
                } else {
                    push_bits(&mut bits, glyph, 8);
                }
                sp += 1;
                byte_count += 1;
                if glyph > 0xFF {
                    byte_count += 1;
                }
            }
            5 => {
                // GM_MIXED
                let v = units[sp];
                if v == b' ' as u32 || is_digit(v) || is_alpha(v) {
                    let glyph = if v == b' ' as u32 {
                        62
                    } else if is_digit(v) {
                        v - b'0' as u32
                    } else if is_upper(v) {
                        v - (b'A' as u32 - 10)
                    } else {
                        v - (b'a' as u32 - 36)
                    };
                    push_bits(&mut bits, glyph, 6);
                } else {
                    push_bits(&mut bits, 1014, 10);
                    append_shift_char(&mut bits, v);
                }
                sp += 1;
            }
            4 => {
                // GM_UPPER
                let v = units[sp];
                if v == b' ' as u32 || is_upper(v) {
                    let glyph = if v == b' ' as u32 {
                        26
                    } else {
                        v - b'A' as u32
                    };
                    push_bits(&mut bits, glyph, 5);
                } else {
                    push_bits(&mut bits, 125, 7);
                    append_shift_char(&mut bits, v);
                }
                sp += 1;
            }
            3 => {
                // GM_LOWER
                let v = units[sp];
                if v == b' ' as u32 || is_lower(v) {
                    let glyph = if v == b' ' as u32 {
                        26
                    } else {
                        v - b'a' as u32
                    };
                    push_bits(&mut bits, glyph, 5);
                } else {
                    push_bits(&mut bits, 125, 7);
                    append_shift_char(&mut bits, v);
                }
                sp += 1;
            }
            _ => return Err(EncodeError::payload("gridmatrix", "invalid mode")),
        }
        if bits.len() > 9191 {
            return Err(EncodeError::capacity(
                "gridmatrix",
                bits.len(),
                9191,
                "input too long, requires too many codewords (maximum 1313)",
            ));
        }
    }

    if current_mode == 6 {
        patch_bits(&mut bits, byte_count_posn, (byte_count - 1) as u32, 9);
    } else if current_mode == 2 && numeral_cnt > 0 {
        patch_bits(&mut bits, numeral_pad_posn, (3 - numeral_cnt) as u32, 2);
    }
    // End-of-data mode conversion character.
    let (value, width) = mode_switch_bits(7, usize::from(current_mode - 1));
    push_bits(&mut bits, value, width);
    if bits.len() > 9191 {
        return Err(EncodeError::capacity(
            "gridmatrix",
            bits.len(),
            9191,
            "input too long, requires too many codewords (maximum 1313)",
        ));
    }
    let _ = mode_len_index;
    // Pad to a multiple of 7 bits.
    let padding = 7 - (bits.len() % 7);
    if padding % 7 != 0 {
        push_bits(&mut bits, 0, padding);
    }
    Ok(bits)
}

// ---------------------------------------------------------------------------
// GF(2^7) RS with primitive polynomial 0x89 and first consecutive root 1
// ---------------------------------------------------------------------------

struct Gf89 {
    exp: Vec<u16>,
    log: Vec<u16>,
}

impl Gf89 {
    fn new() -> Self {
        // 0x89 = x^7 + x^3 + 1 is primitive over GF(2), so the field has
        // 2^7 - 1 = 127 non-zero elements.
        let size = 128usize;
        let order = size - 1;
        let mut exp = vec![0u16; order * 2];
        let mut log = vec![0u16; size];
        let mut x: u32 = 1;
        for i in 0..order {
            exp[i] = x as u16;
            log[x as usize] = i as u16;
            x <<= 1;
            if x & 0x80 != 0 {
                x ^= 0x89;
            }
        }
        for i in order..(order * 2) {
            exp[i] = exp[i - order];
        }
        Self { exp, log }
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
        let order = 127usize;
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

fn add_ecc(bits: &[u8], num_data_cws: usize, layers: usize, ecc_level: usize) -> Vec<u8> {
    let mut data = vec![0u8; 1313];
    for i in 0..num_data_cws {
        let mut v = 0u8;
        for j in 0..7 {
            let bit = bits.get(i * 7 + j).copied().unwrap_or(0) & 1;
            v |= bit << (6 - j);
        }
        data[i] = v;
    }
    let tot_data_cws = GM_DATA_CWS[(layers - 1) * 5 + (ecc_level - 1)] as usize;
    let mut i = num_data_cws + 1;
    while i < tot_data_cws {
        if i & 1 == 1 {
            data[i] = 0x7E;
        }
        i += 1;
    }
    let n1 = usize::from(GM_N1[layers - 1]);
    let b1 = usize::from(GM_B1[layers - 1]);
    let n2 = n1 - 1;
    let b2 = usize::from(GM_B2[layers - 1]);
    let base = (layers - 1) * 5 * 3 + (ecc_level - 1) * 3;
    let e1 = usize::from(GM_E1B3E2[base]);
    let b3 = usize::from(GM_E1B3E2[base + 1]);
    let e2 = usize::from(GM_E1B3E2[base + 2]);
    let num_blocks = b1 + b2;
    let gf = Gf89::new();
    let mut cws = vec![0u8; 1458];
    let mut wp = 0usize;
    for block_idx in 0..num_blocks {
        let block_size = if block_idx < b1 { n1 } else { n2 };
        let ecc_size = if block_idx < b3 { e1 } else { e2 };
        let data_size = block_size - ecc_size;
        let mut block = vec![0u8; block_size];
        block[..data_size].copy_from_slice(&data[wp..wp + data_size]);
        wp += data_size;
        let ecc = gf.rs_encode(&block[..data_size], ecc_size, 1);
        block[data_size..].copy_from_slice(&ecc);
        for j in 0..block_size {
            cws[num_blocks * j + block_idx] = block[j];
        }
    }
    cws
}

fn place_macromodule(dark: &mut [u8], size: usize, x: usize, y: usize, cw: u32) {
    let i = x * 6 + 1;
    let j = (y * 6 + 1) * size;
    if cw & 0x2000 != 0 {
        dark[j + i + 2] = 1;
    }
    if cw & 0x1000 != 0 {
        dark[j + i + 3] = 1;
    }
    for r in 1..4 {
        for c in 0..4 {
            if (cw >> (15 - r * 4 - c)) & 1 != 0 {
                dark[j + r * size + i + c] = 1;
            }
        }
    }
}

fn macromodule_index(macromodules_per_dim: usize, x: usize, y: usize) -> usize {
    let mpm = macromodules_per_dim;
    let r = if x < y {
        if x < mpm - y - 1 {
            x
        } else {
            mpm - y - 1
        }
    } else if y < mpm - x - 1 {
        y
    } else {
        mpm - x - 1
    };
    let m = ((mpm - 1) >> 1) * 2 - r * 2 + 1;
    let b = (m * m) as isize - 1;
    let (xi, yi, ri, mi) = (x as isize, y as isize, r as isize, m as isize);
    let idx = if x == r {
        b - yi + ri
    } else if y == r {
        b - (mi - 1) * 4 + (xi - ri)
    } else if x == mpm - r - 1 {
        b - (mi - 1) * 3 + (yi - ri)
    } else {
        b - (mi - 1) - (xi - ri)
    };
    (idx << 1) as usize
}

fn place_data_in_grid(cws: &[u8], dark: &mut [u8], size: usize, layers: usize) {
    let mpm = 1 + layers * 2;
    for y in 0..mpm {
        for x in 0..mpm {
            let idx = macromodule_index(mpm, x, y);
            let cw = (u32::from(cws[idx + 1]) << 7) | u32::from(cws[idx]);
            place_macromodule(dark, size, x, y, cw);
        }
    }
}

fn place_layer_id(dark: &mut [u8], size: usize, layers: usize, ecc_level: usize) {
    let mpm = 1 + layers * 2;
    let mut layer_ids = vec![0i32; layers + 1];
    for i in 0..=layers {
        layer_ids[i] = if ecc_level == 1 {
            3 - ((i & 0x03) as i32)
        } else {
            ((i + 5 - ecc_level) & 0x03) as i32
        };
    }
    let mut ids = vec![0i32; mpm * mpm];
    let mut start = (mpm >> 1) as i32;
    let mut stop = start;
    let mut layer = 0usize;
    while layer <= layers {
        for i in start..=stop {
            let ui = i as usize;
            let su = start as usize;
            let right = mpm - su - 1;
            ids[su * mpm + ui] = layer_ids[layer];
            ids[ui * mpm + su] = layer_ids[layer];
            ids[right * mpm + ui] = layer_ids[layer];
            ids[ui * mpm + right] = layer_ids[layer];
        }
        start -= 1;
        stop += 1;
        layer += 1;
    }
    for i in 0..mpm {
        for j in 0..mpm {
            let id = ids[i * mpm + j];
            if id & 0x02 != 0 {
                dark[(i * 6 + 1) * size + j * 6 + 1] = 1;
            }
            if id & 0x01 != 0 {
                dark[(i * 6 + 1) * size + j * 6 + 2] = 1;
            }
        }
    }
}

/// Encodes text as a Grid Matrix symbol.
pub fn encode_gridmtx(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    // Convert UTF-8 to GB 2312 units (ASCII stays single-byte, CJK becomes 16-bit).
    let mut units: Vec<u32> = Vec::new();
    for (i, ch) in text.chars().enumerate() {
        let Some((value, len)) = cjk::unicode_to_gb2312(ch as u32) else {
            return Err(EncodeError::character(
                "gridmatrix",
                ch,
                i,
                "character cannot be represented in GB 2312",
            ));
        };
        if len == 1 {
            units.push(value & 0xFF);
        } else {
            units.push(value);
        }
    }
    let reader_init = opts.readerinit.unwrap_or(false);
    let bits = encode_bits(&units, reader_init)?;
    if bits.len() % 7 != 0 {
        return Err(EncodeError::payload(
            "gridmatrix",
            "internal bitstream padding error",
        ));
    }
    let num_data_cws = bits.len() / 7;

    // Determine layers.
    let mut auto_layers = 13usize;
    for i in (1..=12usize).rev() {
        if usize::from(GM_RECOMMEND_CWS[i - 1]) >= num_data_cws {
            auto_layers = i;
        }
    }
    let mut min_layers = 13usize;
    for i in (1..=12usize).rev() {
        if usize::from(GM_MAX_CWS[i - 1]) >= num_data_cws {
            min_layers = i;
        }
    }
    let mut layers = auto_layers;
    if let Some(raw) = opts
        .version
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let requested: usize = raw
            .parse()
            .map_err(|_| EncodeError::param("version", raw, "Grid Matrix version must be 1..13"))?;
        if !(1..=13).contains(&requested) {
            return Err(EncodeError::param(
                "version",
                raw,
                "Grid Matrix version must be 1..13",
            ));
        }
        if requested < min_layers {
            return Err(EncodeError::capacity(
                "gridmatrix",
                num_data_cws,
                usize::from(GM_MAX_CWS[requested - 1]),
                format!("input too long for Grid Matrix version {requested}"),
            ));
        }
        layers = requested;
    }

    // Error correction level (1..5), with recommended defaults per Table 11.
    let rec_ecc_level = if layers == 1 {
        5
    } else if layers <= 3 {
        4
    } else {
        3
    };
    let min_rec_ecc_level = if layers == 1 {
        4
    } else if layers == 2 {
        2
    } else {
        1
    };
    let mut ecc_level = rec_ecc_level;
    let requested_ecc: Option<usize> = match &opts.ec_level {
        Some(EcLevelInput::Number(n)) => Some(*n as usize),
        Some(EcLevelInput::Letter(s)) => {
            let t = s.trim().to_ascii_uppercase();
            if let Ok(n) = t.parse::<usize>() {
                Some(n)
            } else {
                match t.as_str() {
                    "L1" | "L" => Some(1),
                    "L2" | "M" => Some(2),
                    "L3" | "Q" => Some(3),
                    "L4" => Some(4),
                    "L5" | "H" => Some(5),
                    _ => {
                        return Err(EncodeError::param(
                            "eclevel",
                            s,
                            "Grid Matrix EC level must be 1..5",
                        ))
                    }
                }
            }
        }
        None => None,
    };
    if let Some(req) = requested_ecc {
        if !(1..=5).contains(&req) {
            return Err(EncodeError::param(
                "eclevel",
                req.to_string(),
                "Grid Matrix EC level must be 1..5",
            ));
        }
        ecc_level = if req >= min_rec_ecc_level {
            req
        } else {
            min_rec_ecc_level
        };
    }
    if num_data_cws > usize::from(GM_DATA_CWS[(layers - 1) * 5 + (ecc_level - 1)]) {
        let min_ecc_level = if layers > 1 { 1 } else { 2 };
        loop {
            ecc_level -= 1;
            if !(num_data_cws > usize::from(GM_DATA_CWS[(layers - 1) * 5 + (ecc_level - 1)])
                && ecc_level > min_ecc_level)
            {
                break;
            }
        }
        if num_data_cws > usize::from(GM_DATA_CWS[(layers - 1) * 5 + (ecc_level - 1)]) {
            return Err(EncodeError::capacity(
                "gridmatrix",
                num_data_cws,
                usize::from(GM_DATA_CWS[(layers - 1) * 5 + (ecc_level - 1)]),
                "input too long for the selected Grid Matrix layer/ECC level",
            ));
        }
    }

    let cws = add_ecc(&bits, num_data_cws, layers, ecc_level);
    let size = 6 + layers * 12;
    let mpm = 1 + layers * 2;
    let mut dark = vec![0u8; size * size];
    place_data_in_grid(&cws, &mut dark, size, layers);
    place_layer_id(&mut dark, size, layers, ecc_level);
    // Macromodule frames.
    for x in 0..mpm {
        let x_offset = x * 6;
        let mut dark_cell = x & 1 == 0;
        for y in 0..mpm {
            if dark_cell {
                let y_offset = y * 6 * size;
                for i in 0..5 {
                    dark[y_offset + x_offset + i] = 1;
                    dark[y_offset + 5 * size + x_offset + i] = 1;
                    dark[y_offset + i * size + x_offset] = 1;
                    dark[y_offset + i * size + x_offset + 5] = 1;
                }
                dark[y_offset + 5 * size + x_offset + 5] = 1;
            }
            dark_cell = !dark_cell;
        }
    }

    // Structural segments: finders/macromodule frames and data region.
    let mut frame_cells = Vec::new();
    let mut data_cells = Vec::new();
    for y in 0..size {
        for x in 0..size {
            let bx = x % 6;
            let by = y % 6;
            let in_frame = bx == 0 || bx == 5 || by == 0 || by == 5;
            if in_frame {
                frame_cells.push([y, x]);
            } else {
                data_cells.push([y, x]);
            }
        }
    }
    let mut segments = Vec::new();
    if !frame_cells.is_empty() {
        segments.push(Segment {
            id: "macromodule-frames".into(),
            label: "Finder / macromodule frame patterns".into(),
            role: SegmentRole::Finder,
            group: SegmentGroup::Function,
            runs: frame_cells.iter().map(|c| c[0] * size + c[1]).collect(),
            cells: frame_cells,
            text: None,
        });
    }
    if !data_cells.is_empty() {
        segments.push(Segment {
            id: "data".into(),
            label: "Macromodule data, layer IDs and ECC".into(),
            role: SegmentRole::PayloadCodeword,
            group: SegmentGroup::Data,
            runs: data_cells.iter().map(|c| c[0] * size + c[1]).collect(),
            cells: data_cells,
            text: None,
        });
    }
    let total_cws = cws.len();
    Ok(Symbol {
        symbology: SymbologyId::GridMatrix,
        geometry: Geometry::Matrix {
            width: size as u32,
            height: size as u32,
            dark,
        },
        segments,
        codewords: Some(CodewordInfo {
            codewords: cws.iter().map(|b| u16::from(*b)).collect(),
            data_codewords: usize::from(GM_DATA_CWS[(layers - 1) * 5 + (ecc_level - 1)]),
            payload_codewords: num_data_cws,
            pad_codewords: usize::from(GM_DATA_CWS[(layers - 1) * 5 + (ecc_level - 1)])
                .saturating_sub(num_data_cws),
            ec_codewords: total_cws
                .saturating_sub(usize::from(GM_DATA_CWS[(layers - 1) * 5 + (ecc_level - 1)])),
            parity_start: usize::from(GM_DATA_CWS[(layers - 1) * 5 + (ecc_level - 1)]),
            num_blocks: usize::from(GM_B1[layers - 1]) + usize::from(GM_B2[layers - 1]),
            blocks: Vec::new(),
            placement: Vec::new(),
            repair_budget: 0,
        }),
        meta: SymbolMeta {
            symbology: SymbologyId::GridMatrix,
            version: Some(layers.to_string()),
            ec_level: Some(ecc_level.to_string()),
            mask: None,
            rows: Some(size as u32),
            columns: Some(size as u32),
            eci: None,
            symbology_identifier: SymbologyId::GridMatrix.symbology_identifier().to_string(),
            hri: text.to_string(),
            quiet_zone: SymbologyId::GridMatrix.default_quiet_zone(),
        },
    })
}
