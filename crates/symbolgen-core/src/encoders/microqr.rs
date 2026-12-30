//! Micro QR Code encoder (ISO/IEC 18004) for M1..M4 symbols.
//!
//! The high-level mode selection (numeric/alphanumeric/byte runs with lookahead thresholds),
//! bitstream packing including the 4-bit final data codeword of M1/M3 symbols, GF(256)
//! Reed-Solomon error correction, module placement, masking and BCH-protected format
//! information follow ISO/IEC 18004.

use crate::error::{EncodeError, EncodeResult};
use crate::model::{
    EcLevelInput, EncodeOptions, Geometry, Segment, SegmentGroup, SegmentRole, Symbol, SymbolMeta,
    SymbologyId,
};

use super::datamatrix::parse_symbol_input;

const MODE_N: i32 = 0;
const MODE_A: i32 = 1;
const MODE_B: i32 = 2;

const ALPHA_CHARS: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

// Mode selection lookahead thresholds for Micro QR versions M1..M4.
const MODE0FORCEKB: [i32; 4] = [10000, 10000, 1, 1];
const MODE0FORCEA: [i32; 4] = [10000, 1, 1, 1];
const MODE0FORCEN: [i32; 4] = [1, 1, 1, 1];
const MODE0NBEFOREB: [i32; 4] = [10000, 10000, 2, 3];
#[allow(dead_code)]
const MODEBKBEFOREB: [i32; 4] = [10000, 10000, 4, 6];
#[allow(dead_code)]
const MODEBKBEFOREA: [i32; 4] = [10000, 10000, 4, 5];
#[allow(dead_code)]
const MODEBKBEFOREN: [i32; 4] = [10000, 10000, 3, 5];
#[allow(dead_code)]
const MODEBKBEFOREE: [i32; 4] = [10000, 10000, 2, 3];
const MODEBABEFOREK: [i32; 4] = [10000, 10000, 5, 7];
const MODEBABEFOREB: [i32; 4] = [10000, 10000, 6, 7];
const MODEBABEFOREN: [i32; 4] = [10000, 10000, 6, 8];
const MODEBABEFOREE: [i32; 4] = [10000, 10000, 3, 4];
#[allow(dead_code)]
const MODEBNBEFOREK: [i32; 4] = [10000, 10000, 3, 4];
const MODEBNBEFOREB: [i32; 4] = [10000, 10000, 3, 4];
const MODEBNBEFOREA: [i32; 4] = [10000, 10000, 3, 4];
const MODEBNBEFOREE: [i32; 4] = [10000, 10000, 2, 3];
const MODEANBEFOREA: [i32; 4] = [10000, 5, 7, 9];
const MODEANBEFOREB: [i32; 4] = [10000, 10000, 7, 9];
const MODEANBEFOREE: [i32; 4] = [10000, 3, 4, 5];

/// Character count indicator bit lengths for M1..M4 (N, A, B).
const CCLENS: [[usize; 3]; 4] = [[3, 0, 0], [4, 3, 0], [5, 4, 4], [6, 5, 5]];
/// Terminator bit lengths for M1..M4.
const TERMLENS: [usize; 4] = [3, 5, 7, 9];
/// Total data+EC bit counts (`modules`) for M1..M4.
const NMODS: [usize; 4] = [36, 80, 132, 192];
/// Error correction codeword counts for L, M, Q, H (99 = unsupported).
const ECWS_TABLE: [[usize; 4]; 4] = [
    [2, 99, 99, 99],
    [5, 6, 99, 99],
    [6, 8, 99, 99],
    [8, 10, 14, 99],
];
/// Error correction block layout (two entries per level: blocks1, blocks2; -1 invalid).
const ECB_TABLE: [[i32; 8]; 4] = [
    [1, 0, -1, -1, -1, -1, -1, -1],
    [1, 0, 1, 0, -1, -1, -1, -1],
    [1, 0, 1, 0, -1, -1, -1, -1],
    [1, 0, 1, 0, 1, 0, -1, -1],
];
/// Symbol numbers for the format information per version (M1..M4) and EC level (L, M, Q).
const ECIDMICROSYM: [[u32; 3]; 4] = [[0, 99, 99], [1, 2, 99], [3, 4, 99], [5, 6, 7]];

const FPAT: [[u8; 8]; 8] = [
    [1, 1, 1, 1, 1, 1, 1, 0],
    [1, 0, 0, 0, 0, 0, 1, 0],
    [1, 0, 1, 1, 1, 0, 1, 0],
    [1, 0, 1, 1, 1, 0, 1, 0],
    [1, 0, 1, 1, 1, 0, 1, 0],
    [1, 0, 0, 0, 0, 0, 1, 0],
    [1, 1, 1, 1, 1, 1, 1, 0],
    [0, 0, 0, 0, 0, 0, 0, 0],
];

/// Mask function bit indices used by Micro QR, in format-information mask-value order.
const MICRO_MASK_FUNCS: [usize; 4] = [1, 4, 6, 7];

fn mode_indicator(vi: usize, mode: i32) -> Option<(u32, usize)> {
    match (vi, mode) {
        (0, MODE_N) => Some((0, 0)),
        (1, MODE_N) => Some((0, 1)),
        (1, MODE_A) => Some((1, 1)),
        (2, MODE_N) => Some((0, 2)),
        (2, MODE_A) => Some((1, 2)),
        (2, MODE_B) => Some((2, 2)),
        (3, MODE_N) => Some((0, 3)),
        (3, MODE_A) => Some((1, 3)),
        (3, MODE_B) => Some((2, 3)),
        _ => None,
    }
}

fn push_bits(out: &mut Vec<u8>, value: u32, count: usize) {
    for k in (0..count).rev() {
        out.push(((value >> k) & 1) as u8);
    }
}

fn is_num_excl(ch: i32) -> bool {
    (48..=57).contains(&ch)
}

fn is_a_excl(ch: i32) -> bool {
    matches!(ch, 32 | 36 | 37 | 42 | 43 | 45 | 46 | 47 | 58 | -1) || (65..=90).contains(&ch)
}

fn alpha_value(ch: i32) -> Option<u32> {
    // An FNC1 escape away from the first position is classified as alphanumeric-exclusive
    // and its character-map lookup resolves to value 0.
    if ch == -1 {
        return Some(0);
    }
    if !(0..=127).contains(&ch) {
        return None;
    }
    let c = char::from_u32(ch as u32)?;
    ALPHA_CHARS.find(c).map(|idx| idx as u32)
}

struct MicroTables {
    nmods: [usize; 4],
    ecws: [[usize; 4]; 4],
    ecb: [[i32; 8]; 4],
    ecid: [[u32; 3]; 4],
}

fn tables() -> MicroTables {
    MicroTables {
        nmods: NMODS,
        ecws: ECWS_TABLE,
        ecb: ECB_TABLE,
        ecid: ECIDMICROSYM,
    }
}

fn bch_rem(mut val: u32, gen: u32) -> u32 {
    let gen_deg = 31 - gen.leading_zeros();
    loop {
        if val == 0 {
            break;
        }
        let vdeg = 31 - val.leading_zeros();
        if vdeg < gen_deg {
            break;
        }
        val ^= gen << (vdeg - gen_deg);
    }
    val
}

fn fmtvals_micro() -> [u32; 32] {
    let mut out = [0u32; 32];
    for (k, slot) in out.iter_mut().enumerate() {
        let data = (k as u32) << 10;
        let rem = bch_rem(data, 0x537);
        *slot = ((data | rem) ^ 0x4445) & 0x7FFF;
    }
    out
}

struct Gf256 {
    alog: [u8; 256],
    log: [u8; 256],
}

impl Gf256 {
    fn new() -> Self {
        let mut alog = [0u8; 256];
        let mut log = [0u8; 256];
        let mut v: u32 = 1;
        for slot in alog.iter_mut().take(255) {
            *slot = v as u8;
            v <<= 1;
            if v >= 256 {
                v ^= 0x11D;
            }
        }
        for i in 0..255usize {
            log[alog[i] as usize] = i as u8;
        }
        Gf256 { alog, log }
    }
    fn mul(&self, a: u8, b: u8) -> u8 {
        if a == 0 || b == 0 {
            return 0;
        }
        let s = self.log[a as usize] as usize + self.log[b as usize] as usize;
        self.alog[s % 255]
    }
}

/// Generator polynomial for QR Code: `prod_{i=0..k-1} (x - alpha^i)` (low order coeffs).
fn qr_gencoeffs(k: usize, gf: &Gf256) -> Vec<u8> {
    if k == 0 {
        return Vec::new();
    }
    let mut coeffs = vec![0u8; k + 1];
    coeffs[0] = 1;
    for i in 0..k {
        let ai = gf.alog[i % 255];
        coeffs[i + 1] = coeffs[i];
        for j in (1..=i).rev() {
            let p = gf.mul(coeffs[j], ai);
            coeffs[j] = p ^ coeffs[j - 1];
        }
        coeffs[0] = gf.mul(coeffs[0], ai);
    }
    coeffs.truncate(k);
    coeffs
}

fn qr_rs_codes(data: &[u8], ecpb: usize, gf: &Gf256) -> Vec<u8> {
    if ecpb == 0 {
        return Vec::new();
    }
    let coeffs = qr_gencoeffs(ecpb, gf);
    let mut lfsr = vec![0u8; ecpb];
    for &d in data {
        let fb = d ^ lfsr[0];
        for j in 0..ecpb - 1 {
            lfsr[j] = lfsr[j + 1] ^ gf.mul(coeffs[ecpb - 1 - j], fb);
        }
        lfsr[ecpb - 1] = gf.mul(coeffs[0], fb);
    }
    lfsr
}

fn mask_func(col: usize, row: usize, m: usize) -> usize {
    match m {
        0 => (col + row) % 2,
        1 => row % 2,
        2 => col % 3,
        3 => (col + row) % 3,
        4 => (row / 2 + col / 3) % 2,
        5 => (col * row) % 2 + (col * row) % 3,
        6 => ((col * row) % 2 + (col * row) % 3) % 2,
        _ => ((col * row) % 3 + (col + row) % 2) % 2,
    }
}

fn funcpat_bits(col: usize, row: usize) -> u8 {
    let mut bits = 0u8;
    for m in 0..8 {
        if mask_func(col, row, m) == 0 {
            bits |= 1 << m;
        }
    }
    bits
}

fn fmt_coord(i: usize) -> (usize, usize) {
    // Returns (col, row).
    if i < 8 {
        (i + 1, 8)
    } else {
        (8, 15 - i)
    }
}

/// Builds the high-level mode/run sequence for one Micro QR version (vi = 0..3 for M1..M4).
fn build_sequence(msg: &[i32], vi: usize) -> Vec<(i32, Vec<i32>)> {
    let n = msg.len();
    let mut num_n = vec![0i32; n + 1];
    let mut num_a = vec![0i32; n + 1];
    let mut num_an = vec![0i32; n + 1];
    let mut num_b = vec![0i32; n + 1];
    let mut next_n = vec![9999i32; n + 1];
    let mut next_a = vec![9999i32; n + 1];
    let mut next_b = vec![9999i32; n + 1];
    let mut is_eci = vec![false; n + 1];
    for i in (0..n).rev() {
        let ch = msg[i];
        if is_num_excl(ch) {
            next_n[i] = 0;
            num_n[i] = num_n[i + 1] + 1;
            num_an[i] = num_an[i + 1] + 1;
        } else {
            next_n[i] = next_n[i + 1] + 1;
        }
        if is_a_excl(ch) {
            next_a[i] = 0;
            num_a[i] = num_a[i + 1] + 1;
            num_an[i] = num_an[i + 1] + 1;
        } else {
            next_a[i] = next_a[i + 1] + 1;
        }
        is_eci[i] = ch <= -1_000_000;
    }
    for i in (0..n).rev() {
        if num_n[i] == 0 && num_a[i] == 0 && !is_eci[i] {
            next_b[i] = 0;
            num_b[i] = num_b[i + 1] + 1;
        } else {
            next_b[i] = next_b[i + 1] + 1;
        }
    }

    let mut seq: Vec<(i32, Vec<i32>)> = Vec::new();
    let mut mode: i32 = -1;
    let mut i = 0usize;
    while i < n {
        let num_n_i = num_n[i];
        let num_a_i = num_a[i];
        let num_b_i = num_b[i];
        let num_an_i = num_an[i];
        let eci = is_eci[i];
        // Version restrictions.
        if vi == 0 && (num_a_i >= 1 || num_b_i >= 1 || eci) {
            return Vec::new();
        }
        if vi == 1 && (num_b_i >= 1 || eci) {
            return Vec::new();
        }
        if vi >= 2 && eci {
            return Vec::new();
        }

        let nbefore_b =
            |t: &[i32; 4]| -> bool { num_n_i >= t[vi] && next_b[i + num_n_i as usize] == 0 };
        let nbefore_a =
            |t: &[i32; 4]| -> bool { num_n_i >= t[vi] && next_a[i + num_n_i as usize] == 0 };
        let nbefore_e = |t: &[i32; 4]| -> bool { num_n_i >= t[vi] && i + num_n_i as usize == n };
        let abefore_k = |_t: &[i32; 4]| -> bool { false };
        let abefore_b =
            |t: &[i32; 4]| -> bool { num_a_i >= t[vi] && next_b[i + num_a_i as usize] == 0 };
        let abefore_n =
            |t: &[i32; 4]| -> bool { num_a_i >= t[vi] && next_n[i + num_a_i as usize] == 0 };
        let abefore_e = |t: &[i32; 4]| -> bool { num_a_i >= t[vi] && i + num_a_i as usize == n };
        let aorn_before_b =
            |t: &[i32; 4]| -> bool { num_an_i >= t[vi] && next_b[i + num_an_i as usize] == 0 };
        let aorn_before_e =
            |t: &[i32; 4]| -> bool { num_an_i >= t[vi] && i + num_an_i as usize == n };
        let next_n_slt = |t: &[i32; 4]| -> bool {
            let off = next_n[i];
            if off >= n as i32 {
                true
            } else {
                let idx = i + off as usize;
                idx <= n && num_n[idx] < t[vi]
            }
        };

        let newmode: i32;
        if mode == -1 {
            if nbefore_b(&MODE0NBEFOREB) {
                newmode = MODE_N;
            } else if nbefore_b(&MODE0FORCEKB) {
                newmode = MODE_B;
            } else if nbefore_a(&MODEANBEFOREE) {
                newmode = MODE_N;
            } else if nbefore_e(&MODE0FORCEN) {
                newmode = MODE_N;
            } else if abefore_k(&MODEBABEFOREE) {
                newmode = MODE_A;
            } else if aorn_before_b(&MODEBABEFOREE) {
                newmode = MODE_A;
            } else if aorn_before_e(&MODE0FORCEA) {
                newmode = MODE_A;
            } else {
                newmode = MODE_B;
            }
        } else if mode == MODE_B {
            if abefore_k(&MODEBABEFOREK) {
                newmode = MODE_A;
            } else if abefore_b(&MODEBABEFOREB) {
                newmode = MODE_A;
            } else if abefore_n(&MODEBABEFOREN) {
                newmode = MODE_A;
            } else if abefore_e(&MODEBABEFOREE) {
                newmode = MODE_A;
            } else if nbefore_b(&MODEBNBEFOREB) {
                newmode = MODE_N;
            } else if nbefore_a(&MODEBNBEFOREA) {
                newmode = MODE_N;
            } else if nbefore_e(&MODEBNBEFOREE) {
                newmode = MODE_N;
            } else if aorn_before_e(&MODEBABEFOREE)
                && num_an_i <= MODEBABEFOREN[vi]
                && next_n_slt(&MODEBNBEFOREA)
            {
                newmode = MODE_A;
            } else {
                newmode = MODE_B;
            }
        } else if mode == MODE_A {
            if num_b_i >= 1 {
                newmode = MODE_B;
            } else if nbefore_a(&MODEANBEFOREA) {
                newmode = MODE_N;
            } else if nbefore_b(&MODEANBEFOREB) {
                newmode = MODE_N;
            } else if nbefore_e(&MODEANBEFOREE) {
                newmode = MODE_N;
            } else if num_a_i >= 1 || num_n_i >= 1 {
                newmode = MODE_A;
            } else {
                newmode = MODE_B;
            }
        } else {
            // MODE_N
            if num_b_i >= 1 {
                newmode = MODE_B;
            } else if num_a_i >= 1 {
                newmode = MODE_A;
            } else if num_n_i >= 1 {
                newmode = MODE_N;
            } else {
                newmode = MODE_B;
            }
        }

        if newmode == mode {
            let dat = &msg[i..i + 1];
            if let Some(last) = seq.last_mut() {
                last.1.extend_from_slice(dat);
            } else {
                seq.push((newmode, dat.to_vec()));
            }
            i += 1;
        } else {
            mode = newmode;
            let len = match mode {
                MODE_N => num_n_i as usize,
                MODE_A => num_a_i as usize,
                _ => num_b_i as usize,
            };
            let end = (i + len).min(n);
            let dat: Vec<i32> = msg[i..end].to_vec();
            seq.push((mode, dat));
            i = end;
        }
    }
    seq
}

fn encode_sequence(vi: usize, seq: &[(i32, Vec<i32>)]) -> Option<Vec<u8>> {
    let mut bits: Vec<u8> = Vec::new();
    for (mode, chars) in seq {
        let (mval, mbits) = mode_indicator(vi, *mode)?;
        push_bits(&mut bits, mval, mbits);
        let cclen = CCLENS[vi][*mode as usize];
        if chars.len() >= (1usize << cclen) {
            return None;
        }
        push_bits(&mut bits, chars.len() as u32, cclen);
        match *mode {
            MODE_N => {
                let mut k = 0usize;
                while k < chars.len() {
                    let rem = chars.len() - k;
                    if rem > 2 {
                        let v =
                            (chars[k] - 48) * 100 + (chars[k + 1] - 48) * 10 + (chars[k + 2] - 48);
                        if v < 0 {
                            return None;
                        }
                        push_bits(&mut bits, v as u32, 10);
                        k += 3;
                    } else if rem == 2 {
                        let v = (chars[k] - 48) * 10 + (chars[k + 1] - 48);
                        if v < 0 {
                            return None;
                        }
                        push_bits(&mut bits, v as u32, 7);
                        k += 2;
                    } else {
                        let v = chars[k] - 48;
                        if v < 0 {
                            return None;
                        }
                        push_bits(&mut bits, v as u32, 4);
                        k += 1;
                    }
                }
            }
            MODE_A => {
                let mut k = 0usize;
                while k < chars.len() {
                    if k + 1 < chars.len() {
                        let v = alpha_value(chars[k])? * 45 + alpha_value(chars[k + 1])?;
                        push_bits(&mut bits, v, 11);
                        k += 2;
                    } else {
                        push_bits(&mut bits, alpha_value(chars[k])?, 6);
                        k += 1;
                    }
                }
            }
            _ => {
                for &ch in chars {
                    if !(0..=255).contains(&ch) {
                        return None;
                    }
                    push_bits(&mut bits, ch as u32, 8);
                }
            }
        }
    }
    Some(bits)
}

#[allow(dead_code)]
struct MicroPlacement {
    rows: usize,
    cols: usize,
    pixs: Vec<u8>,
}

fn build_micro_matrix(
    vi: usize,
    cws: &[u8],
    eclval: usize,
    bestmaskval: usize,
    mask_only: bool,
) -> MicroPlacement {
    let size = 11 + 2 * vi;
    let rows = size;
    let cols = size;
    let mut pixs: Vec<i32> = vec![-1; rows * cols];

    // Timing patterns along row 0 and column 0 starting at index 8.
    for i in 8..cols {
        let v = ((i + 1) % 2) as i32;
        pixs[i] = v;
        pixs[i * cols] = v;
    }
    // Finder pattern (TL, including separator).
    for y in 0..8 {
        for x in 0..8 {
            if y < rows {
                pixs[x + y * cols] = i32::from(FPAT[y][x]);
            }
        }
    }
    // Reserve format information modules.
    for i in 0..15 {
        let (c, r) = fmt_coord(i);
        if c < cols && r < rows {
            pixs[c + r * cols] = 1;
        }
    }

    // Build mask layers: for free modules the bitmask of mask functions that evaluate to zero,
    // for function modules 0 or 255.
    let mut masklayers: Vec<u8> = vec![0u8; rows * cols];
    for r in 0..rows {
        for c in 0..cols {
            let pos = c + r * cols;
            masklayers[pos] = if pixs[pos] == -1 {
                funcpat_bits(c, r)
            } else if pixs[pos] != 0 {
                255
            } else {
                0
            };
        }
    }

    // Walk the symbol placing the bitstream into free modules.
    let mut posx: isize = cols as isize - 1;
    let mut posy: isize = rows as isize - 1;
    let mut dir: isize = -1;
    let mut col_side = 1; // 0 left bit, 1 right bit
    let mut num = 0usize;
    loop {
        if posx < 0 {
            break;
        }
        let pos = (posx + posy * cols as isize) as usize;
        if pixs[pos] == -1 {
            let byte = cws.get(num / 8).copied().unwrap_or(0);
            let bit = (byte >> (7 - (num % 8))) & 1;
            masklayers[pos] ^= bit.wrapping_mul(255);
            num += 1;
        }
        if col_side == 1 {
            col_side = 0;
            posx -= 1;
        } else {
            col_side = 1;
            posx += 1;
            posy += dir;
            if posy < 0 || posy >= rows as isize {
                dir = -dir;
                posy += dir;
                posx -= 2;
            }
        }
    }

    // Evaluate masks and select the best one.
    let candidates: Vec<usize> = if mask_only {
        vec![bestmaskval]
    } else {
        (0..4).collect()
    };
    let mut bestsym: Vec<u8> = Vec::new();
    let mut bestmask = bestmaskval;
    let mut bestscore = i64::MAX;
    for m in candidates {
        let func = MICRO_MASK_FUNCS[m];
        let mut masksym = vec![0u8; rows * cols];
        for idx in 0..rows * cols {
            masksym[idx] = (masklayers[idx] >> func) & 1;
        }
        if mask_only {
            bestsym = masksym;
            bestmask = m;
            break;
        }
        let mut dkrhs: i64 = 0;
        let mut dkbot: i64 = 0;
        for i in 1..cols {
            dkrhs += i64::from(masksym[(cols - 1) + i * cols]);
            dkbot += i64::from(masksym[i + (cols - 1) * cols]);
        }
        let score = if dkrhs <= dkbot {
            -(dkrhs * 16 + dkbot)
        } else {
            -(dkbot * 16 + dkrhs)
        };
        if score < bestscore {
            bestscore = score;
            bestsym = masksym;
            bestmask = m;
        }
    }
    if bestsym.is_empty() {
        bestsym = vec![0u8; rows * cols];
    }

    // Write the format information.
    let tbl = tables();
    let symid = tbl.ecid[vi][eclval.min(2)];
    let fmtvals = fmtvals_micro();
    let fmtval = fmtvals[((symid << 2) | bestmask as u32) as usize];
    for i in 0..15 {
        let bit = ((fmtval >> (14 - i)) & 1) as u8;
        let (c, r) = fmt_coord(i);
        if c < cols && r < rows {
            bestsym[c + r * cols] = bit;
        }
    }
    let _ = eclval;
    MicroPlacement {
        rows,
        cols,
        pixs: bestsym,
    }
}

fn resolve_ec_index(opts: &EncodeOptions) -> EncodeResult<usize> {
    let letter: Option<String> = match &opts.ec_level {
        Some(EcLevelInput::Letter(s)) => Some(s.trim().to_uppercase()),
        Some(EcLevelInput::Number(n)) => Some(match n {
            0 => "L".to_string(),
            1 => "M".to_string(),
            2 => "Q".to_string(),
            _ => "H".to_string(),
        }),
        None => None,
    };
    if let Some(ref up) = letter {
        if !matches!(up.as_str(), "L" | "M" | "Q" | "H") {
            return Err(EncodeError::param(
                "ecLevel",
                up,
                "Error correction level must be either L, M, Q, or H",
            ));
        }
    }
    let lv = letter.unwrap_or_else(|| "L".to_string());
    match lv.as_str() {
        "L" => Ok(0),
        "M" => Ok(1),
        "Q" => Ok(2),
        "H" => Ok(3),
        other => Err(EncodeError::param(
            "eclevel",
            other,
            "Error correction level must be either L, M, Q, or H",
        )),
    }
}

/// Encodes a Micro QR Code (M1..M4) symbol.
pub fn encode_microqr_symbol(
    sym: SymbologyId,
    text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<Symbol> {
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if text.len() > 30000 {
        return Err(EncodeError::length(
            "microqrcode",
            text.len(),
            "The input data is too long",
        ));
    }
    if let Some(f) = opts.format.as_deref() {
        if !f.is_empty() && f != "micro" && f != "unset" {
            return Err(EncodeError::param(
                "format",
                f,
                "The format must be either full, micro or rmqr",
            ));
        }
    }

    // Requested version (M1..M4) or all versions.
    let mut versions: Vec<usize> = vec![0, 1, 2, 3];
    if let Some(v) = opts
        .version
        .as_deref()
        .filter(|s| !s.is_empty() && *s != "unset")
    {
        let up = v.trim().to_uppercase();
        versions = match up.as_str() {
            "M1" => vec![0],
            "M2" => vec![1],
            "M3" => vec![2],
            "M4" => vec![3],
            _ => {
                return Err(EncodeError::param(
                    "version",
                    v,
                    "Valid versions for Micro QR Code symbols are M1 to M4",
                ));
            }
        };
    }

    let initial_ecl = resolve_ec_index(opts)?;
    if opts.mask.map(|m| m > 3).unwrap_or(false) {
        return Err(EncodeError::param(
            "mask",
            opts.mask.unwrap_or(0).to_string(),
            "mask must be 0..3",
        ));
    }

    let parse = opts.parse.unwrap_or(false);
    let parsefnc = opts.parsefnc.unwrap_or(false);
    let msg = if parse || parsefnc {
        parse_symbol_input(text.as_bytes(), parse, parsefnc, false)?
    } else {
        text.bytes().map(i32::from).collect()
    };
    if msg.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if msg.len() > 7089 {
        return Err(EncodeError::length(
            "microqrcode",
            msg.len(),
            "The input data is too long",
        ));
    }
    // FNC1 in first position is not available in Micro QR symbols.
    if msg[0] == -1 {
        return Err(EncodeError::capacity(
            "microqrcode",
            msg.len(),
            0,
            "Maximum length exceeded or invalid content",
        ));
    }

    // Build bitstreams for all candidate versions.
    let mut bits: [Option<Vec<u8>>; 4] = [None, None, None, None];
    for &vi in &versions {
        let seq = build_sequence(&msg, vi);
        if seq.is_empty() {
            continue;
        }
        bits[vi] = encode_sequence(vi, &seq);
        if let Some(s) = &bits[vi] {
            if s.len() > 23648 {
                return Err(EncodeError::length(
                    "microqrcode",
                    s.len(),
                    "The input data is too long",
                ));
            }
        }
    }

    // Select the smallest symbol that fits.
    let tbl = tables();
    struct Chosen {
        vi: usize,
        eclval: usize,
        ncws: usize,
        lc4b: bool,
        ecws: usize,
        dcws: usize,
        dmod: usize,
    }
    let mut chosen: Option<Chosen> = None;
    for &vi in &versions {
        let Some(bits) = &bits[vi] else { continue };
        let nmod = tbl.nmods[vi];
        let ncws0 = nmod / 8;
        let lc4b = vi == 0 || vi == 2;
        let ncws = ncws0 + if lc4b { 1 } else { 0 };
        let ecws = tbl.ecws[vi][initial_ecl];
        let ecb1 = tbl.ecb[vi][initial_ecl * 2];
        let ecb2 = tbl.ecb[vi][initial_ecl * 2 + 1];
        if ecws >= 99 || ecb1 == -1 || ecb2 == -1 {
            continue;
        }
        let dcws = ncws - ecws;
        let dmod = dcws * 8 - if lc4b { 4 } else { 0 };
        if bits.len() > dmod {
            continue;
        }
        chosen = Some(Chosen {
            vi,
            eclval: initial_ecl,
            ncws,
            lc4b,
            ecws,
            dcws,
            dmod,
        });
        break;
    }
    let mut c = chosen.ok_or_else(|| {
        EncodeError::capacity(
            "microqrcode",
            msg.len(),
            0,
            "Maximum length exceeded or invalid content",
        )
    })?;
    let bits = bits[c.vi].clone().unwrap_or_default();

    // Opportunistically raise the error correction level when the bitstream still fits.
    let mut eclval = c.eclval;
    for higher in (c.eclval + 1)..4 {
        let ecws = tbl.ecws[c.vi][higher];
        let ecb1 = tbl.ecb[c.vi][higher * 2];
        let ecb2 = tbl.ecb[c.vi][higher * 2 + 1];
        if ecws >= 99 || ecb1 == -1 || ecb2 == -1 {
            continue;
        }
        let dcws = c.ncws - ecws;
        let dmod = dcws * 8 - if c.lc4b { 4 } else { 0 };
        if bits.len() > dmod {
            continue;
        }
        eclval = higher;
        c.eclval = higher;
        c.ecws = ecws;
        c.dcws = dcws;
        c.dmod = dmod;
    }
    let _ = eclval;

    // Append terminator (truncated to available capacity) and pad with alternating patterns.
    let termlen = TERMLENS[c.vi].min(c.dmod.saturating_sub(bits.len()));
    let mut padded_bits = Vec::with_capacity(c.dmod);
    padded_bits.extend_from_slice(&bits);
    padded_bits.resize(bits.len() + termlen, 0);
    let mut pad: Vec<u8> = vec![0u8; c.dmod];
    pad[..padded_bits.len()].copy_from_slice(&padded_bits);
    let padstrs: [[u8; 8]; 2] = [[1, 1, 1, 0, 1, 1, 0, 0], [0, 0, 0, 1, 0, 0, 0, 1]];
    let start = ((padded_bits.len() + 7) / 8) * 8;
    let limit = c.dmod.saturating_sub(if c.lc4b { 5 } else { 1 });
    let mut padnum = 0usize;
    let mut off = start;
    while off <= limit {
        let pat = &padstrs[padnum];
        for k in 0..8 {
            if off + k < pad.len() {
                pad[off + k] = pat[k];
            }
        }
        padnum ^= 1;
        off += 8;
    }

    // Data codewords (with the high-order shift for the short final codeword in M1/M3).
    let mut cws_data: Vec<u8> = Vec::with_capacity(c.dcws);
    for ci in 0..c.dcws {
        let bpcw = if c.lc4b && ci == c.dcws - 1 { 4 } else { 8 };
        let mut v: u8 = 0;
        for k in 0..bpcw {
            v = (v << 1) | pad[ci * 8 + k];
        }
        cws_data.push(v);
    }
    if c.lc4b {
        if let Some(last) = cws_data.last_mut() {
            *last <<= 4;
        }
    }

    // Reed-Solomon ECC.
    let gf = Gf256::new();
    let ecc = qr_rs_codes(&cws_data, c.ecws, &gf);
    let mut cws: Vec<u8> = cws_data;
    cws.extend_from_slice(&ecc);
    if cws.len() != c.ncws {
        return Err(EncodeError::capacity(
            "microqrcode",
            cws.len(),
            c.ncws,
            "Maximum length exceeded or invalid content",
        ));
    }

    // Fixups for the short final data byte in M1 and M3 symbols.
    if c.lc4b {
        if let Some(last) = cws.get_mut(c.dcws - 1) {
            *last >>= 4;
        }
        for i in (c.dcws - 1)..(c.ncws - 1) {
            let hi = (cws[i] & 15) << 4;
            let lo = (cws[i + 1] >> 4) & 15;
            cws[i] = hi | lo;
        }
        if let Some(last) = cws.last_mut() {
            *last = (*last & 15) << 4;
        }
    }

    let mask_only = opts.mask.is_some();
    let user_mask = opts.mask.map(usize::from).unwrap_or(0);
    let placed = build_micro_matrix(c.vi, &cws, c.eclval, user_mask, mask_only);
    let size = placed.rows as u32;
    let dark: Vec<u8> = placed
        .pixs
        .iter()
        .map(|&v| if v != 0 { 1u8 } else { 0u8 })
        .collect();

    let segments = vec![
        Segment {
            id: "finder".into(),
            label: "Finder pattern and separator".into(),
            role: SegmentRole::Finder,
            group: SegmentGroup::Function,
            runs: Vec::new(),
            cells: Vec::new(),
            text: None,
        },
        Segment {
            id: "data".into(),
            label: "Micro QR data, error correction and format modules".into(),
            role: SegmentRole::Data,
            group: SegmentGroup::Data,
            runs: Vec::new(),
            cells: Vec::new(),
            text: None,
        },
    ];

    Ok(Symbol {
        symbology: sym,
        geometry: Geometry::Matrix {
            width: size,
            height: size,
            dark,
        },
        segments,
        codewords: None,
        meta: SymbolMeta {
            symbology: sym,
            version: Some(format!("M{}", c.vi + 1)),
            ec_level: Some(["L", "M", "Q", "H"][c.eclval.min(3)].to_string()),
            mask: None,
            rows: Some(size),
            columns: Some(size),
            eci: None,
            symbology_identifier: sym.symbology_identifier().to_string(),
            hri: text.to_string(),
            quiet_zone: sym.default_quiet_zone(),
        },
    })
}
