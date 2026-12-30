//! Data Matrix ECC200 encoder (ISO/IEC 16022), including rectangular and DMRE sizes.
//!
//! The implementation follows the reference Data Matrix encoder algorithms: a high-level
//! encodation state machine (ASCII, C40, Text, X12, EDIFACT and Base 256 modes with dynamic
//! mode switching), GF(256) Reed-Solomon error correction (`x^8 + x^5 + x^3 + x^2 + 1`) with
//! block interleaving, and the ECC200 module placement and finder-border layout.
//!
//! GS1 Data Matrix payloads are built in ASCII encodation with FNC1 (codeword 232) at the first
//! position and between variable-length elements so FNC1 semantics are exact and unambiguous.

use crate::error::{EncodeError, EncodeResult};
use crate::gs1;
use crate::model::{
    CodewordInfo, EncodeOptions, Geometry, RsBlockInfo, Segment, SegmentGroup, SegmentRole, Symbol,
    SymbolMeta, SymbologyId,
};

// Special character markers used by input preprocessing and the encodation state machine.
const FNC1: i32 = -1;
const PROG: i32 = -2;
const M05: i32 = -3;
const M06: i32 = -4;
const LC: i32 = -5;
const LB: i32 = -6;
const LX: i32 = -7;
const LT: i32 = -8;
const LE: i32 = -9;
const UNL: i32 = -10;
const SAPP: i32 = -11;
const USFT: i32 = -12;
const SFT1: i32 = -13;
const SFT2: i32 = -14;
const SFT3: i32 = -15;
const ECI: i32 = -16;
const PAD: i32 = -17;

const UNLCW: i32 = 254;

const MODE_A: i32 = 0;
const MODE_C: i32 = 1;
const MODE_T: i32 = 2;
const MODE_X: i32 = 3;
const MODE_E: i32 = 4;
const MODE_B: i32 = 5;

const MAX_CODEWORDS: usize = 1558;

/// Basic metrics for each ECC200 symbol size: rows, cols, horizontal regions, vertical regions,
/// error correction codewords, error correction blocks, and DMRE-only flag.
struct Metric {
    rows: u16,
    cols: u16,
    regh: u16,
    regv: u16,
    rscw: u16,
    rsbl: u16,
    doly: bool,
}

const METRICS: [Metric; 48] = [
    // Standard square symbols
    Metric {
        rows: 10,
        cols: 10,
        regh: 1,
        regv: 1,
        rscw: 5,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 12,
        cols: 12,
        regh: 1,
        regv: 1,
        rscw: 7,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 14,
        cols: 14,
        regh: 1,
        regv: 1,
        rscw: 10,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 16,
        cols: 16,
        regh: 1,
        regv: 1,
        rscw: 12,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 18,
        cols: 18,
        regh: 1,
        regv: 1,
        rscw: 14,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 20,
        cols: 20,
        regh: 1,
        regv: 1,
        rscw: 18,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 22,
        cols: 22,
        regh: 1,
        regv: 1,
        rscw: 20,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 24,
        cols: 24,
        regh: 1,
        regv: 1,
        rscw: 24,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 26,
        cols: 26,
        regh: 1,
        regv: 1,
        rscw: 28,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 32,
        cols: 32,
        regh: 2,
        regv: 2,
        rscw: 36,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 36,
        cols: 36,
        regh: 2,
        regv: 2,
        rscw: 42,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 40,
        cols: 40,
        regh: 2,
        regv: 2,
        rscw: 48,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 44,
        cols: 44,
        regh: 2,
        regv: 2,
        rscw: 56,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 48,
        cols: 48,
        regh: 2,
        regv: 2,
        rscw: 68,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 52,
        cols: 52,
        regh: 2,
        regv: 2,
        rscw: 84,
        rsbl: 2,
        doly: false,
    },
    Metric {
        rows: 64,
        cols: 64,
        regh: 4,
        regv: 4,
        rscw: 112,
        rsbl: 2,
        doly: false,
    },
    Metric {
        rows: 72,
        cols: 72,
        regh: 4,
        regv: 4,
        rscw: 144,
        rsbl: 4,
        doly: false,
    },
    Metric {
        rows: 80,
        cols: 80,
        regh: 4,
        regv: 4,
        rscw: 192,
        rsbl: 4,
        doly: false,
    },
    Metric {
        rows: 88,
        cols: 88,
        regh: 4,
        regv: 4,
        rscw: 224,
        rsbl: 4,
        doly: false,
    },
    Metric {
        rows: 96,
        cols: 96,
        regh: 4,
        regv: 4,
        rscw: 272,
        rsbl: 4,
        doly: false,
    },
    Metric {
        rows: 104,
        cols: 104,
        regh: 4,
        regv: 4,
        rscw: 336,
        rsbl: 6,
        doly: false,
    },
    Metric {
        rows: 120,
        cols: 120,
        regh: 6,
        regv: 6,
        rscw: 408,
        rsbl: 6,
        doly: false,
    },
    Metric {
        rows: 132,
        cols: 132,
        regh: 6,
        regv: 6,
        rscw: 496,
        rsbl: 8,
        doly: false,
    },
    Metric {
        rows: 144,
        cols: 144,
        regh: 6,
        regv: 6,
        rscw: 620,
        rsbl: 10,
        doly: false,
    },
    // Optional rectangular symbols
    Metric {
        rows: 8,
        cols: 18,
        regh: 1,
        regv: 1,
        rscw: 7,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 8,
        cols: 32,
        regh: 1,
        regv: 2,
        rscw: 11,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 8,
        cols: 48,
        regh: 1,
        regv: 2,
        rscw: 15,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 8,
        cols: 64,
        regh: 1,
        regv: 4,
        rscw: 18,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 8,
        cols: 80,
        regh: 1,
        regv: 4,
        rscw: 22,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 8,
        cols: 96,
        regh: 1,
        regv: 4,
        rscw: 28,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 8,
        cols: 120,
        regh: 1,
        regv: 6,
        rscw: 32,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 8,
        cols: 144,
        regh: 1,
        regv: 6,
        rscw: 36,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 12,
        cols: 26,
        regh: 1,
        regv: 1,
        rscw: 14,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 12,
        cols: 36,
        regh: 1,
        regv: 2,
        rscw: 18,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 12,
        cols: 64,
        regh: 1,
        regv: 4,
        rscw: 27,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 12,
        cols: 88,
        regh: 1,
        regv: 4,
        rscw: 36,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 16,
        cols: 36,
        regh: 1,
        regv: 2,
        rscw: 24,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 16,
        cols: 48,
        regh: 1,
        regv: 2,
        rscw: 28,
        rsbl: 1,
        doly: false,
    },
    Metric {
        rows: 16,
        cols: 64,
        regh: 1,
        regv: 4,
        rscw: 36,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 20,
        cols: 36,
        regh: 1,
        regv: 2,
        rscw: 28,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 20,
        cols: 44,
        regh: 1,
        regv: 2,
        rscw: 34,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 20,
        cols: 64,
        regh: 1,
        regv: 4,
        rscw: 42,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 22,
        cols: 48,
        regh: 1,
        regv: 2,
        rscw: 38,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 24,
        cols: 48,
        regh: 1,
        regv: 2,
        rscw: 41,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 24,
        cols: 64,
        regh: 1,
        regv: 4,
        rscw: 46,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 26,
        cols: 40,
        regh: 1,
        regv: 2,
        rscw: 38,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 26,
        cols: 48,
        regh: 1,
        regv: 2,
        rscw: 42,
        rsbl: 1,
        doly: true,
    },
    Metric {
        rows: 26,
        cols: 64,
        regh: 1,
        regv: 4,
        rscw: 50,
        rsbl: 1,
        doly: true,
    },
];

impl Metric {
    fn mrows(&self) -> usize {
        self.rows as usize - 2 * self.regh as usize
    }
    fn mcols(&self) -> usize {
        self.cols as usize - 2 * self.regv as usize
    }
    fn ncws(&self) -> usize {
        (self.mrows() * self.mcols()) / 8 - self.rscw as usize
    }
}

/// A small vector of codeword values produced for a single input character.
#[derive(Clone, Copy)]
struct Values {
    v: [i32; 4],
    len: usize,
}

fn one(x: i32) -> Values {
    Values {
        v: [x, 0, 0, 0],
        len: 1,
    }
}

fn two(a: i32, b: i32) -> Values {
    Values {
        v: [a, b, 0, 0],
        len: 2,
    }
}

/// ASCII encodation value table for a single character or special marker.
fn avals(ch: i32) -> Option<Values> {
    if (0..=127).contains(&ch) {
        return Some(one(ch + 1));
    }
    if ch == PAD {
        return Some(one(129));
    }
    if (128..=255).contains(&ch) {
        // Extended ASCII: upper shift followed by the shifted code.
        return Some(two(235, ch - 127));
    }
    match ch {
        LC => Some(one(230)),
        LB => Some(one(231)),
        FNC1 => Some(one(232)),
        SAPP => Some(one(233)),
        PROG => Some(one(234)),
        USFT => Some(one(235)),
        M05 => Some(one(236)),
        M06 => Some(one(237)),
        LX => Some(one(238)),
        LT => Some(one(239)),
        LE => Some(one(240)),
        ECI => Some(one(241)),
        _ => None,
    }
}

fn cn_val(ch: i32) -> Option<i32> {
    match ch {
        SFT1 => Some(0),
        SFT2 => Some(1),
        SFT3 => Some(2),
        32 => Some(3),
        48..=57 => Some(ch - 44),
        65..=90 => Some(ch - 51),
        _ => None,
    }
}

fn c1_val(ch: i32) -> Option<i32> {
    if (0..=31).contains(&ch) {
        Some(ch)
    } else {
        None
    }
}

fn c2_val(ch: i32) -> Option<i32> {
    match ch {
        33..=47 => Some(ch - 33),
        58..=64 => Some(ch - 43),
        91..=95 => Some(ch - 69),
        FNC1 => Some(27),
        USFT => Some(30),
        _ => None,
    }
}

fn c3_val(ch: i32) -> Option<i32> {
    if (96..=127).contains(&ch) {
        Some(ch - 96)
    } else {
        None
    }
}

/// C40 encodation value(s) for a C40-mode character.
fn cvals(ch: i32) -> Option<Values> {
    if (128..=255).contains(&ch) {
        let inner = cvals(ch - 128)?;
        let mut v = [1, 30, 0, 0];
        v[2..2 + inner.len].copy_from_slice(&inner.v[..inner.len]);
        return Some(Values {
            v,
            len: 2 + inner.len,
        });
    }
    if let Some(x) = cn_val(ch) {
        return Some(one(x));
    }
    if let Some(x) = c1_val(ch) {
        return Some(two(0, x));
    }
    if let Some(x) = c2_val(ch) {
        return Some(two(1, x));
    }
    if let Some(x) = c3_val(ch) {
        return Some(two(2, x));
    }
    None
}

fn tn_val(ch: i32) -> Option<i32> {
    match ch {
        SFT1 => Some(0),
        SFT2 => Some(1),
        SFT3 => Some(2),
        32 => Some(3),
        48..=57 => Some(ch - 44),
        97..=122 => Some(ch - 83),
        _ => None,
    }
}

fn t3_val(ch: i32) -> Option<i32> {
    match ch {
        96 => Some(0),
        65..=90 => Some(ch - 64),
        123..=127 => Some(ch - 96),
        _ => None,
    }
}

/// Text encodation value(s) for a Text-mode character.
fn tvals(ch: i32) -> Option<Values> {
    if (128..=255).contains(&ch) {
        let inner = tvals(ch - 128)?;
        let mut v = [1, 30, 0, 0];
        v[2..2 + inner.len].copy_from_slice(&inner.v[..inner.len]);
        return Some(Values {
            v,
            len: 2 + inner.len,
        });
    }
    if let Some(x) = tn_val(ch) {
        return Some(one(x));
    }
    if let Some(x) = c1_val(ch) {
        return Some(two(0, x));
    }
    if let Some(x) = c2_val(ch) {
        return Some(two(1, x));
    }
    if let Some(x) = t3_val(ch) {
        return Some(two(2, x));
    }
    None
}

/// X12 encodation value for a character.
fn xvals(ch: i32) -> Option<Values> {
    match ch {
        13 => Some(one(0)),
        42 => Some(one(1)),
        62 => Some(one(2)),
        32 => Some(one(3)),
        48..=57 => Some(one(ch - 44)),
        65..=90 => Some(one(ch - 51)),
        _ => None,
    }
}

/// EDIFACT encodation value for a character.
fn evals(ch: i32) -> Option<Values> {
    match ch {
        64..=94 => Some(one(ch - 64)),
        UNL => Some(one(31)),
        32..=63 => Some(one(ch)),
        _ => None,
    }
}

/// Base 256 encodation value for a character.
fn bvals(ch: i32) -> Option<Values> {
    if (0..=255).contains(&ch) {
        Some(one(ch))
    } else {
        None
    }
}

fn encvals(mode: i32, ch: i32) -> Option<Values> {
    match mode {
        MODE_A => avals(ch),
        MODE_C => cvals(ch),
        MODE_T => tvals(ch),
        MODE_X => xvals(ch),
        MODE_E => evals(ch),
        MODE_B => bvals(ch),
        _ => None,
    }
}

fn is_d(ch: i32) -> bool {
    (48..=57).contains(&ch)
}
fn is_c(ch: i32) -> bool {
    cn_val(ch).is_some()
}
fn is_t(ch: i32) -> bool {
    tn_val(ch).is_some()
}
fn is_x(ch: i32) -> bool {
    xvals(ch).is_some()
}
fn is_e(ch: i32) -> bool {
    evals(ch).is_some()
}
fn is_ea(ch: i32) -> bool {
    ch > 127
}
fn is_fn(ch: i32) -> bool {
    ch < 0
}

/// Emulates single-precision real storage for the encoder numeric model.
fn f32_real(v: f64) -> f64 {
    if v.fract() == 0.0 && (-2_147_483_648.0..=2_147_483_647.0).contains(&v) {
        v
    } else {
        f64::from(v as f32)
    }
}

fn eci_to_cws(msg_value: i32) -> Vec<i32> {
    let e = -msg_value - 1_000_000;
    if e <= 126 {
        vec![e + 1]
    } else if e <= 16_382 {
        let t = e - 127;
        vec![t / 254 + 128, t % 254 + 1]
    } else {
        let t = e - 16_383;
        vec![t / 64_516 + 192, (t / 254) % 254 + 1, t % 254 + 1]
    }
}

fn ctx_vals_to_cws(input: &[i32]) -> Vec<i32> {
    let mut out = Vec::with_capacity((input.len() / 3) * 2);
    let mut idx = 0;
    while idx < input.len() {
        let mut acc: i64 = 0;
        for k in 0..3 {
            let v = input.get(idx + k).copied().unwrap_or(0);
            acc = (acc + i64::from(v)) * 40;
        }
        let ep = acc / 40 + 1;
        out.push((ep / 256) as i32);
        out.push((ep % 256) as i32);
        idx += 3;
    }
    out
}

fn eval_vals_to_cws(input: &[i32]) -> Vec<i32> {
    let inlen = input.len();
    let outlen = (((inlen as f64) / 4.0) * 3.0).ceil() as usize;
    let mut padded = input.to_vec();
    padded.extend_from_slice(&[0, 0, 0]);
    let mut out = Vec::with_capacity(outlen);
    let mut g = 0usize;
    while g < inlen {
        let mut acc: u32 = 0;
        for k in 0..4 {
            let v = (padded[g + k] as u32) & 0x3f;
            acc = (acc | v) * 64;
        }
        let packed = acc / 64;
        out.push(((packed >> 16) & 0xff) as i32);
        out.push(((packed >> 8) & 0xff) as i32);
        out.push((packed & 0xff) as i32);
        g += 4;
    }
    out.truncate(outlen);
    out
}

fn too_much_data(required: usize) -> EncodeError {
    EncodeError::capacity(
        "datamatrix",
        required,
        MAX_CODEWORDS,
        "input data exceeds the symbol capacity",
    )
}

struct DmEncoder {
    msg: Vec<i32>,
    msglen: usize,
    num_d: Vec<i32>,
    next_x_term: Vec<i32>,
    next_non_x: Vec<i32>,
    is_eci: Vec<bool>,
    c40headerlength: i32,
    mode: i32,
    i: usize,
    j: usize,
    cws: Vec<i32>,
    num_rem_cws: Vec<i32>,
}

impl DmEncoder {
    fn new(msg: Vec<i32>, num_rem_cws: Vec<i32>, c40headerlength: i32) -> Self {
        let msglen = msg.len();
        let mut num_d = vec![0i32; msglen + 1];
        let mut next_x_term = vec![9999i32; msglen + 1];
        let mut next_non_x = vec![9999i32; msglen + 1];
        let mut is_eci = vec![false; msglen + 1];
        for i in (0..msglen).rev() {
            let ch = msg[i];
            if is_d(ch) {
                num_d[i] = num_d[i + 1] + 1;
            }
            if ch == 13 || ch == 42 || ch == 62 {
                next_x_term[i] = 0;
            } else {
                next_x_term[i] = next_x_term[i + 1] + 1;
            }
            if xvals(ch).is_none() {
                next_non_x[i] = 0;
            } else {
                next_non_x[i] = next_non_x[i + 1] + 1;
            }
            is_eci[i] = ch <= -1_000_000;
        }
        for v in next_x_term.iter_mut() {
            if *v > 10_000 {
                *v = 10_000;
            }
        }
        for v in next_non_x.iter_mut() {
            if *v > 10_000 {
                *v = 10_000;
            }
        }
        DmEncoder {
            msg,
            msglen,
            num_d,
            next_x_term,
            next_non_x,
            is_eci,
            c40headerlength,
            mode: MODE_A,
            i: 0,
            j: 0,
            cws: vec![0; MAX_CODEWORDS],
            num_rem_cws,
        }
    }

    fn xterm_first(&self, idx: usize) -> bool {
        self.next_x_term[idx] < self.next_non_x[idx]
    }

    fn get_num_rem_cws(&self, idx: usize) -> EncodeResult<i32> {
        if idx >= self.num_rem_cws.len() {
            return Err(too_much_data(idx + 1));
        }
        Ok(self.num_rem_cws[idx])
    }

    fn addtocws(&mut self, vals: &[i32]) -> EncodeResult<()> {
        if self.j + vals.len() > self.cws.len() {
            return Err(too_much_data(self.j + vals.len()));
        }
        self.cws[self.j..self.j + vals.len()].copy_from_slice(vals);
        self.j += vals.len();
        Ok(())
    }

    fn add_values(&mut self, v: Values) -> EncodeResult<()> {
        self.addtocws(&v.v[..v.len])
    }

    /// Chooses the best next encodation mode from the current position.
    fn lookup(&self) -> i32 {
        let mut ac = 1.0f64;
        let mut cc = 2.0f64;
        let mut tc = 2.0f64;
        let mut xc = 2.0f64;
        let mut ec = 2.0f64;
        let mut bc = 2.25f64;
        if self.mode == MODE_A {
            ac = 0.0;
            cc = 1.0;
            tc = 1.0;
            xc = 1.0;
            ec = 1.0;
            bc = 1.25;
        }
        if self.mode == MODE_C {
            cc = 0.0;
        }
        if self.mode == MODE_T {
            tc = 0.0;
        }
        if self.mode == MODE_X {
            xc = 0.0;
        }
        if self.mode == MODE_E {
            ec = 0.0;
        }
        if self.mode == MODE_B {
            bc = 0.0;
        }
        if self.is_eci[self.i] {
            return MODE_A;
        }
        if (self.i as i32) < self.c40headerlength {
            return MODE_C;
        }
        let isfnc1 = self.msg[self.i] == FNC1;
        let mut k = 0usize;
        loop {
            if self.i + k == self.msglen {
                ac = ac.ceil();
                cc = cc.ceil();
                tc = tc.ceil();
                xc = xc.ceil();
                ec = ec.ceil();
                bc = bc.ceil();
                if ac <= cc && ac <= tc && ac <= xc && ac <= ec && ac <= bc {
                    return MODE_A;
                }
                if bc < ac && bc < cc && bc < tc && bc < xc && bc < ec {
                    return if isfnc1 { MODE_A } else { MODE_B };
                }
                if ec < ac && ec < cc && ec < tc && ec < xc && ec < bc {
                    return MODE_E;
                }
                if tc < ac && tc < cc && tc < xc && tc < ec && tc < bc {
                    return MODE_T;
                }
                if xc < ac && xc < cc && xc < tc && xc < ec && xc < bc {
                    return MODE_X;
                }
                return MODE_C;
            }
            let ch = self.msg[self.i + k];
            ac = if is_d(ch) {
                f32_real(ac + 0.5)
            } else if is_ea(ch) {
                ac.ceil() + 2.0
            } else {
                ac.ceil() + 1.0
            };
            cc = if is_c(ch) {
                f32_real(cc + 0.6666667)
            } else if is_ea(ch) {
                f32_real(cc + 2.6666667)
            } else {
                f32_real(cc + 1.3333334)
            };
            tc = if is_t(ch) {
                f32_real(tc + 0.6666667)
            } else if is_ea(ch) {
                f32_real(tc + 2.6666667)
            } else {
                f32_real(tc + 1.3333334)
            };
            xc = if is_x(ch) {
                f32_real(xc + 0.6666667)
            } else if is_ea(ch) {
                f32_real(xc + 4.3333334)
            } else {
                f32_real(xc + 3.3333334)
            };
            ec = if is_e(ch) {
                f32_real(ec + 0.75)
            } else if is_ea(ch) {
                f32_real(ec + 4.25)
            } else {
                f32_real(ec + 3.25)
            };
            bc = f32_real(bc + if is_fn(ch) { 4.0 } else { 1.0 });
            if k >= 4 {
                if ac + 1.0 <= cc
                    && ac + 1.0 <= tc
                    && ac + 1.0 <= xc
                    && ac + 1.0 <= ec
                    && ac + 1.0 <= bc
                {
                    return MODE_A;
                }
                if bc + 1.0 <= ac {
                    return if isfnc1 { MODE_A } else { MODE_B };
                }
                if bc + 1.0 < cc && bc + 1.0 < tc && bc + 1.0 < xc && bc + 1.0 < ec {
                    return if isfnc1 { MODE_A } else { MODE_B };
                }
                if ec + 1.0 < ac && ec + 1.0 < cc && ec + 1.0 < tc && ec + 1.0 < xc && ec + 1.0 < bc
                {
                    return MODE_E;
                }
                if tc + 1.0 < ac && tc + 1.0 < cc && tc + 1.0 < xc && tc + 1.0 < ec && tc + 1.0 < bc
                {
                    return MODE_T;
                }
                if xc + 1.0 < ac && xc + 1.0 < cc && xc + 1.0 < tc && xc + 1.0 < ec && xc + 1.0 < bc
                {
                    return MODE_X;
                }
                if cc + 1.0 < ac && cc + 1.0 < tc && cc + 1.0 < ec && cc + 1.0 < bc {
                    if cc < xc {
                        return MODE_C;
                    }
                    if cc == xc {
                        return if self.xterm_first(self.i + k + 1) {
                            MODE_X
                        } else {
                            MODE_C
                        };
                    }
                }
            }
            k += 1;
        }
    }

    fn char_err(&self, pos: usize, ch: i32) -> EncodeError {
        EncodeError::character(
            "datamatrix",
            char::from_u32(ch as u32).unwrap_or('?'),
            pos,
            "character cannot be encoded in the current Data Matrix mode",
        )
    }

    fn enc_a(&mut self) -> EncodeResult<()> {
        if self.is_eci[self.i] {
            let e = avals(ECI).expect("ECI marker");
            self.add_values(e)?;
            let cws = eci_to_cws(self.msg[self.i]);
            self.addtocws(&cws)?;
            self.i += 1;
            return Ok(());
        }
        if (self.i as i32) >= self.c40headerlength && self.num_d[self.i] >= 2 {
            let d0 = self.msg[self.i] - 48;
            let d1 = self.msg[self.i + 1] - 48;
            self.addtocws(&[130 + d0 * 10 + d1])?;
            self.i += 2;
            return Ok(());
        }
        let newmode = self.lookup();
        if newmode != self.mode {
            let latch_ch = [-1, LC, LT, LX, LE, LB][newmode as usize];
            let v = avals(latch_ch).ok_or_else(|| self.char_err(self.i, latch_ch))?;
            self.add_values(v)?;
            self.mode = newmode;
            return Ok(());
        }
        let ch = self.msg[self.i];
        let v = avals(ch).ok_or_else(|| self.char_err(self.i, ch))?;
        self.add_values(v)?;
        self.i += 1;
        Ok(())
    }

    fn enc_ctx(&mut self) -> EncodeResult<()> {
        let mut p: usize = 0;
        let mut ctxvals = vec![0i32; 2500];
        let mut done = false;
        loop {
            if self.i == self.msglen {
                break;
            }
            let ch = self.msg[self.i];
            if encvals(self.mode, ch).is_none() {
                break;
            }
            if p % 3 == 0 {
                if p > 0 {
                    let newmode = self.lookup();
                    if newmode != self.mode {
                        let prefix: Vec<i32> = ctxvals[..p].to_vec();
                        let cws = ctx_vals_to_cws(&prefix);
                        self.addtocws(&cws)?;
                        self.addtocws(&[UNLCW])?;
                        if newmode != MODE_A {
                            let latch_ch = [-1, LC, LT, LX, LE, LB][newmode as usize];
                            let v =
                                avals(latch_ch).ok_or_else(|| self.char_err(self.i, latch_ch))?;
                            self.add_values(v)?;
                        }
                        self.mode = newmode;
                        done = true;
                        break;
                    }
                }
                if self.msglen - self.i <= 3 {
                    let idx = self.j + (p / 3) * 2;
                    let remcws = self.get_num_rem_cws(idx)?;
                    let mut remvals: Vec<i32> = Vec::new();
                    for &c in &self.msg[self.i..self.msglen] {
                        match encvals(self.mode, c) {
                            Some(v) => remvals.extend_from_slice(&v.v[..v.len]),
                            None => remvals.extend_from_slice(&[-1, -1, -1, -1]),
                        }
                    }
                    if remcws == 2 && remvals.len() == 3 {
                        let mut all = Vec::with_capacity(p + 3);
                        all.extend_from_slice(&ctxvals[..p]);
                        all.extend_from_slice(&remvals);
                        let cws = ctx_vals_to_cws(&all);
                        self.addtocws(&cws)?;
                        self.mode = MODE_A;
                        self.i = self.msglen;
                        done = true;
                        break;
                    }
                    if remcws == 2 && remvals.len() == 2 && self.mode != MODE_X {
                        let mut all = Vec::with_capacity(p + 3);
                        all.extend_from_slice(&ctxvals[..p]);
                        all.extend_from_slice(&remvals);
                        let sft1 = encvals(self.mode, SFT1).expect("sft1 in C/T mode");
                        all.extend_from_slice(&sft1.v[..sft1.len]);
                        let cws = ctx_vals_to_cws(&all);
                        self.addtocws(&cws)?;
                        self.mode = MODE_A;
                        self.i = self.msglen;
                        done = true;
                        break;
                    }
                    if remcws == 2 && remvals.len() == 1 {
                        let prefix: Vec<i32> = ctxvals[..p].to_vec();
                        let cws = ctx_vals_to_cws(&prefix);
                        self.addtocws(&cws)?;
                        self.addtocws(&[UNLCW])?;
                        let a = avals(ch).ok_or_else(|| self.char_err(self.i, ch))?;
                        self.add_values(a)?;
                        self.mode = MODE_A;
                        self.i = self.msglen;
                        done = true;
                        break;
                    }
                    if remcws == 1 && remvals.len() == 1 {
                        let prefix: Vec<i32> = ctxvals[..p].to_vec();
                        let cws = ctx_vals_to_cws(&prefix);
                        self.addtocws(&cws)?;
                        let a = avals(ch).ok_or_else(|| self.char_err(self.i, ch))?;
                        self.add_values(a)?;
                        self.mode = MODE_A;
                        self.i = self.msglen;
                        done = true;
                        break;
                    }
                }
            }
            let v = encvals(self.mode, ch).expect("character checked above");
            if v.len + p > ctxvals.len() {
                return Err(too_much_data(self.j + p + v.len));
            }
            ctxvals[p..p + v.len].copy_from_slice(&v.v[..v.len]);
            p += v.len;
            self.i += 1;
        }
        if !done {
            while p % 3 != 0 {
                self.i -= 1;
                let v = encvals(self.mode, self.msg[self.i]).expect("character was encoded");
                p -= v.len;
            }
            let prefix: Vec<i32> = ctxvals[..p].to_vec();
            let cws = ctx_vals_to_cws(&prefix);
            self.addtocws(&cws)?;
            self.addtocws(&[UNLCW])?;
            self.mode = MODE_A;
            self.c40headerlength = -1;
            if self.i != self.msglen && !self.is_eci[self.i] {
                if self.num_d[self.i] >= 2 {
                    let d0 = self.msg[self.i] - 48;
                    let d1 = self.msg[self.i + 1] - 48;
                    self.addtocws(&[130 + d0 * 10 + d1])?;
                    self.i += 2;
                } else {
                    let ch = self.msg[self.i];
                    let a = avals(ch).ok_or_else(|| self.char_err(self.i, ch))?;
                    self.add_values(a)?;
                    self.i += 1;
                }
            }
        }
        Ok(())
    }

    fn enc_e(&mut self) -> EncodeResult<()> {
        let mut p: usize = 0;
        let mut edifactvals = vec![0i32; 2100];
        loop {
            if self.i == self.msglen {
                break;
            }
            let ch = self.msg[self.i];
            if evals(ch).is_none() {
                break;
            }
            if p >= edifactvals.len() {
                return Err(too_much_data(self.j + p));
            }
            if p % 4 == 0 {
                if self.msglen - self.i <= 2 {
                    let idx = self.j + (p / 4) * 3;
                    let remcws = self.get_num_rem_cws(idx)?;
                    let mut remvals: Vec<i32> = Vec::new();
                    for &c in &self.msg[self.i..self.msglen] {
                        let a = avals(c).ok_or_else(|| self.char_err(self.i, c))?;
                        remvals.extend_from_slice(&a.v[..a.len]);
                    }
                    if (remcws == 1 || remcws == 2) && (remvals.len() as i32) <= remcws {
                        let cws = eval_vals_to_cws(&edifactvals[..p]);
                        self.addtocws(&cws)?;
                        self.addtocws(&remvals)?;
                        self.mode = MODE_A;
                        self.i = self.msglen;
                        break;
                    }
                }
                if self.lookup() != self.mode {
                    break;
                }
            }
            let v = evals(ch).expect("character checked above");
            edifactvals[p..p + v.len].copy_from_slice(&v.v[..v.len]);
            p += v.len;
            self.i += 1;
        }
        if self.mode != MODE_A {
            let idx = (self.j + (p / 4) * 3) as i64 - 1;
            if idx < 0 {
                return Err(too_much_data(0));
            }
            let remcws = self.get_num_rem_cws(idx as usize)? - 1;
            if p % 4 != 0 || self.i != self.msglen || remcws >= 3 {
                let unl = evals(UNL).expect("unlatch value");
                edifactvals[p..p + unl.len].copy_from_slice(&unl.v[..unl.len]);
                p += unl.len;
            }
            let cws = eval_vals_to_cws(&edifactvals[..p]);
            self.addtocws(&cws)?;
            self.mode = MODE_A;
            self.c40headerlength = -1;
            if self.i != self.msglen && !self.is_eci[self.i] {
                if self.num_d[self.i] >= 2 {
                    let d0 = self.msg[self.i] - 48;
                    let d1 = self.msg[self.i + 1] - 48;
                    self.addtocws(&[130 + d0 * 10 + d1])?;
                    self.i += 2;
                } else {
                    let ch = self.msg[self.i];
                    let a = avals(ch).ok_or_else(|| self.char_err(self.i, ch))?;
                    self.add_values(a)?;
                    self.i += 1;
                }
            }
        }
        Ok(())
    }

    fn enc_b(&mut self) -> EncodeResult<()> {
        let mut p: usize = 0;
        let mut bvals = vec![0i32; MAX_CODEWORDS];
        loop {
            if self.i == self.msglen {
                break;
            }
            if self.lookup() != self.mode {
                break;
            }
            if p >= bvals.len() {
                return Err(too_much_data(self.j + p));
            }
            bvals[p] = self.msg[self.i];
            p += 1;
            self.i += 1;
        }
        let remcws = self.get_num_rem_cws(self.j + p)? - 1;
        let mut all: Vec<i32> = Vec::new();
        if remcws == 0 && self.i == self.msglen {
            all.push(0);
        } else if p < 250 {
            all.push(p as i32);
        } else {
            all.push((p / 250) as i32 + 249);
            all.push((p % 250) as i32);
        }
        all.extend_from_slice(&bvals[..p]);
        for (idx, slot) in all.iter_mut().enumerate() {
            let r = (((self.j + idx + 1) * 149) % 255) as i32 + 1 + *slot;
            *slot = if r >= 256 { r - 256 } else { r };
        }
        self.addtocws(&all)?;
        self.mode = MODE_A;
        Ok(())
    }

    fn run(&mut self) -> EncodeResult<()> {
        self.cws = vec![0; MAX_CODEWORDS];
        self.mode = MODE_A;
        self.i = 0;
        self.j = 0;
        if self.msg.first() == Some(&FNC1) {
            self.addtocws(&[232])?;
            self.i = 1;
            if self.c40headerlength > 0 {
                self.c40headerlength += 1;
            }
        }
        while self.i < self.msglen {
            match self.mode {
                MODE_A => self.enc_a()?,
                MODE_C | MODE_T | MODE_X => self.enc_ctx()?,
                MODE_E => self.enc_e()?,
                MODE_B => self.enc_b()?,
                _ => return Err(too_much_data(0)),
            }
        }
        self.cws.truncate(self.j);
        Ok(())
    }
}

fn build_num_rem_cws(filtered: &[usize]) -> Vec<i32> {
    let mut num = vec![10000i32; MAX_CODEWORDS];
    for &nc in filtered {
        if nc >= 1 && nc - 1 < MAX_CODEWORDS {
            num[nc - 1] = 1;
        }
    }
    for i in (0..=MAX_CODEWORDS - 2).rev() {
        if num[i] != 1 {
            num[i] = num[i + 1] + 1;
        }
    }
    num
}

/// GF(256) tables for primitive polynomial 0x12D, alpha = 2.
fn gf_tables() -> ([u8; 256], [u8; 256]) {
    let mut alog = [0u8; 256];
    let mut log = [0u8; 256];
    let mut v: u32 = 1;
    for slot in alog.iter_mut().take(255) {
        *slot = v as u8;
        v <<= 1;
        if v >= 256 {
            v ^= 0x12D;
        }
    }
    alog[255] = alog[0];
    for i in 0..255usize {
        log[alog[i] as usize] = i as u8;
    }
    (alog, log)
}

fn gf_mul(a: u8, b: u8, alog: &[u8; 256], log: &[u8; 256]) -> u8 {
    if a == 0 || b == 0 {
        return 0;
    }
    let s = log[a as usize] as usize + log[b as usize] as usize;
    alog[s % 255]
}

/// Generator polynomial coefficients for `prod_{i=1..k} (x - alpha^i)` (low order first, leading
/// term omitted), matching the reference coefficient generator.
fn dm_gencoeffs(k: usize, alog: &[u8; 256], log: &[u8; 256]) -> Vec<u8> {
    let mut coeffs = vec![0u8; k + 1];
    coeffs[0] = 1;
    for i in 1..=k {
        coeffs[i] = coeffs[i - 1];
        let ai = alog[i % 255];
        for j in (1..i).rev() {
            let p = gf_mul(coeffs[j], ai, alog, log);
            coeffs[j] = p ^ coeffs[j - 1];
        }
        coeffs[0] = gf_mul(coeffs[0], ai, alog, log);
    }
    coeffs.truncate(k);
    coeffs
}

/// Parses `^` caret escapes matching the reference `parseinput` behavior with FNC1/PROG/ECI support.
pub(crate) fn parse_symbol_input(
    text: &[u8],
    parse: bool,
    parsefnc: bool,
    allow_prog: bool,
) -> EncodeResult<Vec<i32>> {
    use super::dotcode::CTRL_NAMES;
    let mut out: Vec<i32> = Vec::with_capacity(text.len());
    let mut i = 0usize;
    while i < text.len() {
        if text[i] != b'^' {
            out.push(i32::from(text[i]));
            i += 1;
            continue;
        }
        if !parse && !parsefnc {
            out.push(94);
            i += 1;
            continue;
        }
        let mut handled = false;
        if parse {
            if i + 4 <= text.len() {
                if let Ok(name) = std::str::from_utf8(&text[i + 1..i + 4]) {
                    if let Some(pos) = CTRL_NAMES.iter().position(|&n| !n.is_empty() && n == name) {
                        out.push(pos as i32);
                        i += 4;
                        handled = true;
                    }
                }
            }
            if !handled && i + 3 <= text.len() {
                if let Ok(name) = std::str::from_utf8(&text[i + 1..i + 3]) {
                    if let Some(pos) = CTRL_NAMES
                        .iter()
                        .position(|&n| !n.is_empty() && n.len() == 2 && n == name)
                    {
                        out.push(pos as i32);
                        i += 3;
                        handled = true;
                    }
                }
            }
            if !handled
                && i + 4 <= text.len()
                && text[i + 1].is_ascii_digit()
                && text[i + 2].is_ascii_digit()
                && text[i + 3].is_ascii_digit()
            {
                let v = i32::from(text[i + 1] - b'0') * 100
                    + i32::from(text[i + 2] - b'0') * 10
                    + i32::from(text[i + 3] - b'0');
                if v > 255 {
                    return Err(EncodeError::payload(
                        "datamatrix",
                        "Ordinal must be 000 to 255",
                    ));
                }
                out.push(v);
                i += 4;
                handled = true;
            }
        }
        if handled {
            continue;
        }
        if !parsefnc {
            out.push(94);
            i += 1;
            continue;
        }
        if i + 1 >= text.len() {
            return Err(EncodeError::payload(
                "datamatrix",
                "Caret character truncated",
            ));
        }
        if text[i + 1] == b'^' {
            out.push(94);
            i += 2;
            continue;
        }
        if i + 4 <= text.len() && &text[i + 1..i + 4] == b"ECI" {
            if i + 10 > text.len() {
                return Err(EncodeError::payload("datamatrix", "ECI truncated"));
            }
            let digits = &text[i + 4..i + 10];
            if !digits.iter().all(|b| b.is_ascii_digit()) {
                return Err(EncodeError::payload(
                    "datamatrix",
                    "ECI must be 000000 to 999999",
                ));
            }
            let mut n: i32 = 0;
            for &d in digits {
                n = n * 10 + i32::from(d - b'0');
            }
            out.push(-1_000_000 - n);
            i += 10;
            continue;
        }
        if i + 5 <= text.len() {
            let fnc = &text[i + 1..i + 5];
            if fnc == b"FNC1" {
                out.push(FNC1);
                i += 5;
                continue;
            }
        }
        if allow_prog && i + 5 <= text.len() && &text[i + 1..i + 5] == b"PROG" {
            out.push(PROG);
            i += 5;
            continue;
        }
        return Err(EncodeError::payload(
            "input",
            format!("Unknown function character after caret near byte {i}"),
        ));
    }
    Ok(out)
}

/// Builds the GS1 Data Matrix message vector (FNC1 first position, FNC1 between AI elements).
fn gs1_msg_from_text(text: &str) -> EncodeResult<Vec<i32>> {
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
            "gs1datamatrix",
            "GS1 Data Matrix expects (AI)value element syntax",
        ));
    };
    let flags = gs1::separator_flags(&elements);
    let mut msg: Vec<i32> = vec![FNC1];
    for (i, el) in elements.iter().enumerate() {
        let mut payload = el.ai.clone();
        payload.push_str(&el.value);
        msg.extend(payload.bytes().map(i32::from));
        if i + 1 < elements.len() && flags[i] {
            msg.push(FNC1);
        }
    }
    Ok(msg)
}

struct DmBuilt {
    cws: Vec<u8>,
    metric_idx: usize,
    mrows: usize,
    mcols: usize,
    rrows: usize,
    rcols: usize,
    ncws: usize,
    payload_cws: usize,
    rsbl: usize,
    ecpb: usize,
}

fn encode_high_level(
    mut msg: Vec<i32>,
    c40headerlength: i32,
    dmre: bool,
    format: &str,
    urows: usize,
    ucols: usize,
) -> EncodeResult<DmBuilt> {
    if msg.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    // Let code = None;
    // Macro 05/06 compression of structured [)>RS 05/06 GS ... RS EOT data.
    if msg.len() >= 9
        && msg[0] == 91
        && msg[1] == 41
        && msg[2] == 62
        && msg[3] == 30
        && msg[4] == 48
        && msg[6] == 29
        && msg[msg.len() - 2] == 30
        && msg[msg.len() - 1] == 4
    {
        let macro_marker = if msg[5] == 53 {
            Some(M05)
        } else if msg[5] == 54 {
            Some(M06)
        } else {
            None
        };
        if let Some(marker) = macro_marker {
            let mut compressed = Vec::with_capacity(msg.len() - 6);
            compressed.push(marker);
            compressed.extend_from_slice(&msg[7..msg.len() - 2]);
            msg = compressed;
        }
    }
    if msg.len() > 3116 {
        return Err(EncodeError::length(
            "datamatrix",
            msg.len(),
            "absolute capacity is 144x144 numeric",
        ));
    }

    // Metrics matching the requested shape restrictions define the candidate capacities.
    let mut filtered_ncws: Vec<usize> = Vec::new();
    for m in METRICS.iter() {
        if urows != 0 && urows != m.rows as usize {
            continue;
        }
        if ucols != 0 && ucols != m.cols as usize {
            continue;
        }
        if format == "square" && m.rows != m.cols {
            continue;
        }
        if format == "rectangle" && m.rows == m.cols {
            continue;
        }
        if !dmre && m.doly {
            continue;
        }
        filtered_ncws.push(m.ncws());
    }
    let num_rem_cws = build_num_rem_cws(&filtered_ncws);

    let mut enc = DmEncoder::new(msg, num_rem_cws, c40headerlength);
    enc.run()?;

    // Pad to the smallest candidate capacity with pseudo-randomised 253-state pad codewords.
    let mut cws: Vec<u8> = enc.cws.iter().map(|&v| v as u8).collect();
    let datlen = cws.len();
    let payload_cws = datlen;
    if datlen == 0 {
        return Err(too_much_data(1));
    }
    let remcws = enc.get_num_rem_cws(datlen - 1)? - 1;
    if remcws > 0 {
        if remcws as usize > MAX_CODEWORDS || datlen + remcws as usize > MAX_CODEWORDS {
            return Err(EncodeError::capacity(
                "datamatrix",
                datlen + remcws as usize,
                MAX_CODEWORDS,
                "no Data Matrix symbol size fits the payload",
            ));
        }
        let target = datlen + remcws as usize;
        for i in datlen..target {
            let v = if i == datlen {
                129
            } else {
                let mut p = (((i + 1) * 149) % 253) + 1 + 129;
                if p > 254 {
                    p -= 254;
                }
                p as u8
            };
            cws.push(v);
        }
    }

    // Pick the first symbol metric matching the final codeword count and constraints.
    let mut chosen: Option<usize> = None;
    for (idx, m) in METRICS.iter().enumerate() {
        if cws.len() != m.ncws() {
            continue;
        }
        if urows != 0 && urows != m.rows as usize {
            continue;
        }
        if ucols != 0 && ucols != m.cols as usize {
            continue;
        }
        if format == "square" && m.rows != m.cols {
            continue;
        }
        if format == "rectangle" && m.rows == m.cols {
            continue;
        }
        if !dmre && m.doly {
            continue;
        }
        chosen = Some(idx);
        break;
    }
    let metric_idx = chosen.ok_or_else(|| {
        EncodeError::capacity(
            "datamatrix",
            cws.len(),
            MAX_CODEWORDS,
            "maximum length exceeded or invalid symbol size",
        )
    })?;
    let m = &METRICS[metric_idx];
    let ncws = m.ncws();
    let rsbl = m.rsbl as usize;
    let rscw = m.rscw as usize;
    let ecpb = rscw / rsbl;

    let (alog, log) = gf_tables();
    let coeffs = dm_gencoeffs(ecpb, &alog, &log);
    let mut ecbs: Vec<Vec<u8>> = Vec::with_capacity(rsbl);
    for blk in 0..rsbl {
        let cwbsize = if cws.len() != 1558 {
            cws.len() / rsbl
        } else if blk <= 7 {
            156
        } else {
            155
        };
        let mut lfsr = vec![0u8; ecpb];
        for mi in 0..cwbsize {
            let d = cws[mi * rsbl + blk];
            let fb = d ^ lfsr[0];
            for j in 0..ecpb.saturating_sub(1) {
                lfsr[j] = lfsr[j + 1] ^ gf_mul(coeffs[ecpb - 1 - j], fb, &alog, &log);
            }
            lfsr[ecpb - 1] = gf_mul(coeffs[0], fb, &alog, &log);
        }
        ecbs.push(lfsr);
    }
    if ncws == 1558 {
        let mut reordered: Vec<Vec<u8>> = Vec::with_capacity(rsbl);
        reordered.extend_from_slice(&ecbs[8..10]);
        reordered.extend_from_slice(&ecbs[0..8]);
        ecbs = reordered;
    }
    let mut full = cws;
    full.resize(ncws + rscw, 0);
    for i in 0..rscw {
        full[ncws + i] = ecbs[i % rsbl][i / rsbl];
    }

    let mrows = m.mrows();
    let mcols = m.mcols();
    let rrows = mrows / m.regh as usize;
    let rcols = mcols / m.regv as usize;
    Ok(DmBuilt {
        cws: full,
        metric_idx,
        mrows,
        mcols,
        rrows,
        rcols,
        ncws,
        payload_cws,
        rsbl,
        ecpb,
    })
}

type Shape = [(isize, isize); 8];

fn shape_dmn(r: isize, c: isize) -> Shape {
    [
        (r - 2, c - 2),
        (r - 2, c - 1),
        (r - 1, c - 2),
        (r - 1, c - 1),
        (r - 1, c),
        (r, c - 2),
        (r, c - 1),
        (r, c),
    ]
}

/// Places all codeword bits into the mapping matrix (ECC200 placement, incl. corner cases).
fn place_codewords(cws: &[u8], mrows: usize, mcols: usize) -> Vec<i8> {
    let rows = mrows as isize;
    let cols = mcols as isize;
    let mut mmat = vec![-1i8; mrows * mcols];
    let mut cwi = 0usize;

    let shape_dmc1: Shape = [
        (rows - 1, 0),
        (rows - 1, 1),
        (rows - 1, 2),
        (0, cols - 2),
        (0, cols - 1),
        (1, cols - 1),
        (2, cols - 1),
        (3, cols - 1),
    ];
    let shape_dmc2: Shape = [
        (rows - 3, 0),
        (rows - 2, 0),
        (rows - 1, 0),
        (0, cols - 4),
        (0, cols - 3),
        (0, cols - 2),
        (0, cols - 1),
        (1, cols - 1),
    ];
    let shape_dmc3: Shape = [
        (rows - 3, 0),
        (rows - 2, 0),
        (rows - 1, 0),
        (0, cols - 2),
        (0, cols - 1),
        (1, cols - 1),
        (2, cols - 1),
        (3, cols - 1),
    ];
    let shape_dmc4: Shape = [
        (rows - 1, 0),
        (rows - 1, cols - 1),
        (0, cols - 3),
        (0, cols - 2),
        (0, cols - 1),
        (1, cols - 3),
        (1, cols - 2),
        (1, cols - 1),
    ];

    let place = |mmat: &mut Vec<i8>, shape: &Shape, cwi: &mut usize| {
        if let Some(&cw) = cws.get(*cwi) {
            for (k, &(pr, pc)) in shape.iter().enumerate() {
                let bit = ((cw >> (7 - k)) & 1) as i8;
                let mut r = pr;
                let mut c = pc;
                if r < 0 {
                    r += rows;
                    c += 4 - ((rows + 4) % 8);
                }
                if c < 0 {
                    c += cols;
                    r += 4 - ((cols + 4) % 8);
                }
                if r >= rows {
                    r -= rows;
                }
                mmat[(r * cols + c) as usize] = bit;
            }
        }
        *cwi += 1;
    };

    let mut row: isize = 4;
    let mut col: isize = 0;
    loop {
        if col == 0 && row == rows {
            place(&mut mmat, &shape_dmc1, &mut cwi);
        }
        if col == 0 && row == rows - 2 && mcols % 4 != 0 {
            place(&mut mmat, &shape_dmc2, &mut cwi);
        }
        if col == 0 && row == rows - 2 && mcols % 8 == 4 {
            place(&mut mmat, &shape_dmc3, &mut cwi);
        }
        if col == 2 && row == rows + 4 && mcols % 8 == 0 {
            place(&mut mmat, &shape_dmc4, &mut cwi);
        }

        // Sweep upwards.
        loop {
            if col >= 0 && row < rows && mmat[(col + row * cols) as usize] == -1 {
                let shape = shape_dmn(row, col);
                place(&mut mmat, &shape, &mut cwi);
            }
            row -= 2;
            col += 2;
            if !(col < cols && row >= 0) {
                break;
            }
        }
        row += 1;
        col += 3;

        // Sweep downwards.
        loop {
            if col < cols && row >= 0 && mmat[(col + row * cols) as usize] == -1 {
                let shape = shape_dmn(row, col);
                place(&mut mmat, &shape, &mut cwi);
            }
            row += 2;
            col -= 2;
            if !(col >= 0 && row < rows) {
                break;
            }
        }
        row += 3;
        col += 1;
        if !(col < cols || row < rows) {
            break;
        }
    }

    if mmat[mrows * mcols - 1] == -1 {
        mmat[mrows * (mcols - 1) - 2] = 1;
        mmat[mrows * (mcols - 1) - 1] = 0;
        mmat[mrows * mcols - 2] = 0;
        mmat[mrows * mcols - 1] = 1;
    }
    mmat
}

/// Produces the final symbol pixel map (rows x cols, 1 = dark) with finder/timing borders.
fn build_pixs(mmat: &[i8], rows: usize, cols: usize, rrows: usize, rcols: usize) -> Vec<u8> {
    let mut pixs = vec![0u8; rows * cols];
    let mut cwpos = 0usize;
    for i in 0..rows {
        let mi = i % (rrows + 2);
        if mi == 0 {
            for j in 0..cols / 2 {
                pixs[i * cols + 2 * j] = 1;
                pixs[i * cols + 2 * j + 1] = 0;
            }
        }
        if mi == rrows + 1 {
            for j in 0..cols {
                pixs[i * cols + j] = 1;
            }
        }
        if mi != 0 && mi != rrows + 1 {
            for j in 0..cols {
                let mj = j % (rcols + 2);
                if mj == 0 {
                    pixs[i * cols + j] = 1;
                }
                if mj == rcols + 1 {
                    pixs[i * cols + j] = (i % 2) as u8;
                }
                if mj != 0 && mj != rcols + 1 {
                    pixs[i * cols + j] = mmat[cwpos] as u8;
                    cwpos += 1;
                }
            }
        }
    }
    pixs
}

/// Encodes Data Matrix (standard, GS1, Digital Link or rectangular) into the unified `Symbol`.
pub fn encode_datamatrix_symbol(
    sym: SymbologyId,
    text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<Symbol> {
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    let is_gs1 = matches!(sym, SymbologyId::Gs1DataMatrix);
    if text.len() > 15000 {
        return Err(EncodeError::length(
            "datamatrix",
            text.len(),
            "the input data is too long",
        ));
    }

    // Resolve explicit dimensions, version string and format.
    let mut urows: usize = opts.rows.unwrap_or(0) as usize;
    let mut ucols: usize = opts.columns.unwrap_or(0) as usize;
    let dmre = opts.dmre.unwrap_or(false);
    let version_text = opts
        .version_str
        .as_deref()
        .or(opts.version.as_deref())
        .filter(|s| !s.is_empty() && *s != "unset");
    let extra_format = opts
        .extra
        .as_ref()
        .and_then(|m| m.get("format"))
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let requested_format = match sym {
        SymbologyId::DataMatrixRectangular => Some("rectangle".to_string()),
        _ => extra_format.or_else(|| opts.format.clone()),
    };
    let format: &'static str;
    if let Some(ver) = version_text {
        if urows != 0 || ucols != 0 {
            return Err(EncodeError::param(
                "version",
                ver,
                "rows and columns must not be given if version is specified",
            ));
        }
        let Some((rs, cs)) = ver.split_once('x') else {
            return Err(EncodeError::param(
                "version",
                ver,
                "version must be formatted as RxC",
            ));
        };
        if rs.is_empty()
            || cs.is_empty()
            || !rs.bytes().all(|b| b.is_ascii_digit())
            || !cs.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(EncodeError::param(
                "version",
                ver,
                "version must be formatted as RxC",
            ));
        }
        urows = rs
            .parse::<usize>()
            .map_err(|_| EncodeError::param("version", ver, "version must be formatted as RxC"))?;
        ucols = cs
            .parse::<usize>()
            .map_err(|_| EncodeError::param("version", ver, "version must be formatted as RxC"))?;
        format = if urows == ucols {
            "square"
        } else {
            "rectangle"
        };
    } else {
        format = match requested_format.as_deref() {
            Some("square") => "square",
            Some("rectangle") => "rectangle",
            Some(other) => {
                return Err(EncodeError::param(
                    "format",
                    other,
                    "the format must be either square or rectangle",
                ));
            }
            None => {
                if dmre {
                    "rectangle"
                } else {
                    "square"
                }
            }
        };
    }

    let c40headerlength: i32 = opts
        .extra
        .as_ref()
        .and_then(|m| m.get("c40headerlength"))
        .and_then(|v| v.as_i64())
        .map(|v| v as i32)
        .unwrap_or(-1);

    let msg = if is_gs1 {
        gs1_msg_from_text(text)?
    } else {
        let parse = opts.parse.unwrap_or(false);
        let parsefnc = opts.parsefnc.unwrap_or(false);
        if parse || parsefnc {
            parse_symbol_input(text.as_bytes(), parse, parsefnc, true)?
        } else {
            text.bytes().map(i32::from).collect()
        }
    };
    if msg.len() > 3116 {
        return Err(EncodeError::length(
            "datamatrix",
            msg.len(),
            "the input data is too long",
        ));
    }
    let bounded_c40 = if c40headerlength > 0 && c40headerlength as usize > msg.len() {
        msg.len() as i32
    } else {
        c40headerlength
    };

    let built = encode_high_level(msg, bounded_c40, dmre, format, urows, ucols)?;
    let metric = &METRICS[built.metric_idx];
    let rows = metric.rows as usize;
    let cols = metric.cols as usize;
    let mmat = place_codewords(&built.cws, built.mrows, built.mcols);
    let pixs = build_pixs(&mmat, rows, cols, built.rrows, built.rcols);

    let payload_len = built.payload_cws;
    let data_cap = built.ncws;
    let ec_count = metric.rscw as usize;
    let all_cw: Vec<u16> = built.cws.iter().map(|&v| u16::from(v)).collect();
    let mut blocks = Vec::with_capacity(built.rsbl);
    for blk in 0..built.rsbl {
        blocks.push(RsBlockInfo {
            index: blk,
            data_len: data_cap / built.rsbl,
            ec_len: built.ecpb,
            data_start: blk,
            ec_start: data_cap + blk,
        });
    }

    let segments = vec![
        Segment {
            id: "finder-border".into(),
            label: "L-shaped finder border and alternating timing borders".into(),
            role: SegmentRole::Finder,
            group: SegmentGroup::Function,
            runs: Vec::new(),
            cells: Vec::new(),
            text: None,
        },
        Segment {
            id: "data-region".into(),
            label: "ECC200 data and error correction modules".into(),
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
            width: cols as u32,
            height: rows as u32,
            dark: pixs,
        },
        segments,
        codewords: Some(CodewordInfo {
            codewords: all_cw,
            data_codewords: data_cap,
            payload_codewords: payload_len.min(data_cap),
            pad_codewords: data_cap.saturating_sub(payload_len),
            ec_codewords: ec_count,
            parity_start: data_cap,
            num_blocks: built.rsbl,
            blocks,
            placement: Vec::new(),
            repair_budget: ec_count / 2,
        }),
        meta: SymbolMeta {
            symbology: sym,
            version: Some(format!("{}x{}", cols, rows)),
            ec_level: Some("ECC200".into()),
            mask: None,
            rows: Some(rows as u32),
            columns: Some(cols as u32),
            eci: None,
            symbology_identifier: sym.symbology_identifier().to_string(),
            hri: text.to_string(),
            quiet_zone: sym.default_quiet_zone(),
        },
    })
}
