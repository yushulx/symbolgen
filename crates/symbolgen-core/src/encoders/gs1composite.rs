//! GS1-128 Composite encoder (linear GS1-128 plus GS1 composite component CC-A, CC-B or CC-C).
//!
//! The composite component follows the GS1 General Specifications section 5.11 bit-stream method,
//! including method 10 (date/time + AI 10), method 11 (AI 90), freeform method 0, character-set
//! state machine, padding, CC-A base-928 codeword conversion, and capacity upgrades.

use crate::encoders::databar_omni;
use crate::encoders::linear;
use crate::encoders::micropdf417;
use crate::encoders::pdf417;
use crate::error::{EncodeError, EncodeResult};
use crate::gs1::{is_fixed_length_prefix, parse_ai_elements};
use crate::model::{
    EncodeOptions, Geometry, Segment, SegmentGroup, SegmentRole, Symbol, SymbolMeta, SymbologyId,
};

const FNC1: i32 = -1;
const LNUMERIC: i32 = -2;
const LALPHANUMERIC: i32 = -3;
const LISO646: i32 = -4;

const CC_A_BITCAPS: [[i32; 7]; 3] = [
    [167, 138, 118, 108, 88, 78, 59],
    [167, 138, 118, 98, 78, 0, 0],
    [197, 167, 138, 108, 78, 0, 0],
];
const CC_A_LENS: [usize; 3] = [7, 5, 5];

const CC_B_BITCAPS: [[i32; 11]; 3] = [
    [336, 296, 256, 208, 160, 104, 56, 0, 0, 0, 0],
    [768, 648, 536, 416, 304, 208, 152, 112, 72, 32, 0],
    [1184, 1016, 840, 672, 496, 352, 264, 208, 152, 96, 56],
];
const CC_B_LENS: [usize; 3] = [7, 10, 11];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Numeric,
    Alpha,
    Alphanumeric,
    Iso646,
}

struct ParsedComp {
    ais: Vec<Vec<i32>>,
    vals: Vec<Vec<i32>>,
    fncs: Vec<bool>,
}

fn parse_comp(comp: &str) -> EncodeResult<ParsedComp> {
    let els = parse_ai_elements(comp)?;
    let mut ais = Vec::with_capacity(els.len());
    let mut vals = Vec::with_capacity(els.len());
    let mut fncs = Vec::with_capacity(els.len());
    for el in els {
        if el.ai.is_empty() || el.value.is_empty() {
            return Err(EncodeError::payload(
                "gs1-cc",
                format!("malformed composite element ({}){}", el.ai, el.value),
            ));
        }
        let ai: Vec<i32> = el.ai.bytes().map(i32::from).collect();
        let val: Vec<i32> = el
            .value
            .chars()
            .map(|c| if c == '\u{1d}' { FNC1 } else { c as i32 })
            .collect();
        fncs.push(!is_fixed_length_prefix(&el.ai));
        ais.push(ai);
        vals.push(val);
    }
    if ais.is_empty() {
        return Err(EncodeError::payload(
            "gs1-cc",
            "no AI elements in composite component",
        ));
    }
    Ok(ParsedComp { ais, vals, fncs })
}

fn tobin(val: i32, width: usize) -> Vec<i32> {
    (0..width).rev().map(|k| (val >> k) & 1).collect()
}

fn bits_of_str(s: &str) -> Vec<i32> {
    s.bytes().map(|b| i32::from(b - b'0')).collect()
}

fn alpha_bits(ch: i32) -> Option<Vec<i32>> {
    if ch == FNC1 {
        Some(bits_of_str("11111"))
    } else if (65..=90).contains(&ch) {
        Some(tobin(ch - 65, 5))
    } else if (48..=57).contains(&ch) {
        Some(tobin(ch + 4, 6))
    } else {
        None
    }
}

fn numeric_digit(c: i32) -> Option<i32> {
    if (48..=57).contains(&c) {
        Some(c - 48)
    } else if c == 94 {
        Some(10)
    } else {
        None
    }
}

fn numeric_pair_bits(c0: i32, c1: i32) -> Option<Vec<i32>> {
    let a = numeric_digit(c0)?;
    let b = numeric_digit(c1)?;
    let n = a * 11 + b;
    if n <= 119 {
        Some(tobin(n + 8, 7))
    } else {
        None
    }
}

fn in_alphanumeric(ch: i32) -> bool {
    matches!(ch, FNC1 | LNUMERIC | LISO646 | 48..=57 | 42 | 44..=47 | 65..=90)
}

fn alphanumeric_bits(ch: i32) -> Option<Vec<i32>> {
    match ch {
        FNC1 => Some(bits_of_str("01111")),
        LNUMERIC => Some(bits_of_str("000")),
        LISO646 => Some(bits_of_str("00100")),
        48..=57 => Some(tobin(ch - 43, 5)),
        42 => Some(bits_of_str("111010")),
        44..=47 => Some(tobin(ch + 15, 6)),
        65..=90 => Some(tobin(ch - 33, 6)),
        _ => None,
    }
}

fn in_iso646(ch: i32) -> bool {
    matches!(
        ch,
        FNC1 | LNUMERIC | LALPHANUMERIC | 48..=57 | 65..=90 | 97..=122 | 33 | 34 | 37..=47 | 58..=63 | 95 | 32
    )
}

fn iso646_bits(ch: i32) -> Option<Vec<i32>> {
    match ch {
        FNC1 => Some(bits_of_str("01111")),
        LNUMERIC => Some(bits_of_str("000")),
        LALPHANUMERIC => Some(bits_of_str("00100")),
        48..=57 => Some(tobin(ch - 43, 5)),
        65..=90 => Some(tobin(ch - 1, 7)),
        97..=122 => Some(tobin(ch - 7, 7)),
        33 => Some(bits_of_str("11101000")),
        34 => Some(bits_of_str("11101001")),
        37..=47 => Some(tobin(ch + 197, 8)),
        58..=63 => Some(tobin(ch + 187, 8)),
        95 => Some(bits_of_str("11111011")),
        32 => Some(bits_of_str("11111100")),
        _ => None,
    }
}

struct CcState {
    ccversion: char,
    cccolumns: i32,
    lintype: &'static str,
    linwidth: i32,
    eccws: i32,
}

impl CcState {
    fn rembits(&mut self, used: i32) -> i32 {
        let val = self.rembits_raw(used);
        if val == -1 {
            if self.ccversion == 'a' {
                self.ccversion = 'b';
                self.rembits(used)
            } else if self.ccversion == 'b' && self.lintype == "gs1-128" {
                self.ccversion = 'c';
                self.cccolumns = (self.linwidth - 52) / 17;
                self.rembits(used)
            } else {
                -1
            }
        } else {
            val
        }
    }

    fn rembits_raw(&mut self, used: i32) -> i32 {
        if self.ccversion != 'c' {
            let idx = if self.cccolumns >= 2 {
                (self.cccolumns - 2) as usize
            } else {
                0
            };
            let caps: &[i32] = if self.ccversion == 'a' {
                &CC_A_BITCAPS[idx][..CC_A_LENS[idx]]
            } else {
                &CC_B_BITCAPS[idx][..CC_B_LENS[idx]]
            };
            let mut chosen = -1i32;
            for &cap in caps {
                if used <= cap {
                    chosen = cap;
                }
            }
            if chosen != -1 {
                chosen - used
            } else {
                -1
            }
        } else {
            let m0 = (used + 7) / 8;
            let mut m = (m0 / 6) * 5 + m0 % 6;
            let eccws = if m <= 40 {
                8
            } else if m <= 160 {
                16
            } else if m <= 320 {
                32
            } else if m <= 833 {
                64
            } else {
                32
            };
            self.eccws = eccws;
            m += eccws + 3;
            if self.cccolumns > 30 {
                self.cccolumns = 30;
            }
            while self.cccolumns < 30 {
                let rows_est = if self.cccolumns <= 0 {
                    i32::MAX
                } else {
                    (m + self.cccolumns - 1) / self.cccolumns
                };
                if rows_est <= 30 {
                    break;
                }
                self.cccolumns += 1;
            }
            let cc = self.cccolumns.max(1);
            let r = ((m + cc - 1) / cc).max(3);
            let v = cc * r - eccws - 3;
            let tgt = ((v / 5) * 6 + v % 5) * 8;
            if used <= 8304 {
                tgt - used
            } else {
                -1
            }
        }
    }
}

struct CcComponent {
    rows: Vec<Vec<u8>>,
    width: usize,
    rowmult: usize,
    version: char,
    columns: usize,
}

fn ai_equals(ai: &[i32], s: &str) -> bool {
    ai.len() == s.len() && ai.iter().zip(s.bytes()).all(|(&a, b)| a == i32::from(b))
}

fn build_pwr928() -> [[i32; 7]; 69] {
    let mut pwr = [[0i32; 7]; 69];
    pwr[0][6] = 1;
    for j in 1..69 {
        let mut v = 0i32;
        for i in (1..=6).rev() {
            v = pwr[j - 1][i] * 2 + v / 928;
            pwr[j][i] = v % 928;
        }
        pwr[j][0] = pwr[j - 1][0] * 2 + v / 928;
    }
    pwr
}

fn bits_to_bytes(bits: &[i32]) -> EncodeResult<Vec<u8>> {
    if bits.len() % 8 != 0 {
        return Err(EncodeError::payload(
            "gs1-cc",
            "composite bit stream is not byte aligned",
        ));
    }
    let mut out = Vec::with_capacity(bits.len() / 8);
    for chunk in bits.chunks(8) {
        let mut v = 0u8;
        for &b in chunk {
            v = (v << 1) | (b as u8 & 1);
        }
        out.push(v);
    }
    Ok(out)
}

/// Default number of composite-component columns per linear symbology
/// (GS1 General Specifications §5.11 / ISO/IEC 24723 Table 1).
fn lintype_cc_columns(lintype: &str) -> Option<i32> {
    match lintype {
        "ean13"
        | "upca"
        | "gs1-128"
        | "databaromni"
        | "databartruncated"
        | "databarexpanded"
        | "databarexpandedstacked" => Some(4),
        "ean8" | "databarlimited" => Some(3),
        "upce" | "databarstacked" | "databarstackedomni" => Some(2),
        _ => None,
    }
}

fn encode_cc(
    comp: &ParsedComp,
    opts: &EncodeOptions,
    linwidth: i32,
    lintype: &'static str,
) -> EncodeResult<CcComponent> {
    let mut ccversion = opts.cc_version.clone().unwrap_or_else(|| "a".to_string());
    if ccversion != "a" && ccversion != "b" && ccversion != "c" {
        return Err(EncodeError::param(
            "ccversion",
            ccversion,
            "ccversion must be a, b or c",
        ));
    }
    let Some(default_columns) = lintype_cc_columns(lintype) else {
        return Err(EncodeError::param(
            "lintype",
            lintype,
            "The lintype is not recognised",
        ));
    };
    if lintype != "gs1-128" && ccversion == "c" {
        return Err(EncodeError::param(
            "ccversion",
            "c",
            "CC-C may only be used with a GS1-128 linear component",
        ));
    }
    let mut cccolumns: i32 = opts.cc_columns.unwrap_or(-1);
    if cccolumns > 30 {
        return Err(EncodeError::param(
            "cccolumns",
            cccolumns.to_string(),
            "The maximum number of composite component columns is 30",
        ));
    }
    // Select columns based on linear type when cccolumns is unset.
    if cccolumns == -1 {
        if ccversion == "c" {
            if linwidth < 68 {
                return Err(EncodeError::param(
                    "linwidth",
                    linwidth.to_string(),
                    "Minimum linwidth for a GS1-128 with a CC-C composite component is 68",
                ));
            }
            cccolumns = if linwidth == 68 {
                1
            } else {
                (linwidth - 52) / 17
            };
        } else {
            cccolumns = default_columns;
        }
    }
    if ccversion != "c" && !(2..=4).contains(&cccolumns) {
        return Err(EncodeError::param(
            "cccolumns",
            cccolumns.to_string(),
            "CC-A and CC-B require 2 to 4 columns",
        ));
    }
    if ccversion != "c" && cccolumns < default_columns {
        return Err(EncodeError::param(
            "cccolumns",
            cccolumns.to_string(),
            "The cccolumns value is too small for the linear symbology",
        ));
    }

    let mut state = CcState {
        ccversion: ccversion.remove(0),
        cccolumns,
        lintype,
        linwidth,
        eccws: 0,
    };

    let mut ais = comp.ais.clone();
    let mut vals = comp.vals.clone();
    let mut fncs = comp.fncs.clone();

    // Method selection.
    let mut method = "0";
    let mut npre: i32 = -1;
    if !ais.is_empty() {
        if ai_equals(&ais[0], "10") || ai_equals(&ais[0], "11") || ai_equals(&ais[0], "17") {
            method = "10";
            npre = -1;
        } else if ai_equals(&ais[0], "90") {
            let v = &vals[0];
            let upper = |c: i32| (65..=90).contains(&c);
            let num1 = |c: i32| (49..=57).contains(&c);
            let num0 = |c: i32| (48..=57).contains(&c);
            let mut chosen: Option<i32> = None;
            if !v.is_empty() && upper(v[0]) {
                chosen = Some(0);
            } else if v.len() >= 2 && num1(v[0]) && upper(v[1]) {
                chosen = Some(1);
            } else if v.len() >= 3 && num1(v[0]) && num0(v[1]) && upper(v[2]) {
                chosen = Some(2);
            } else if v.len() >= 4 && num1(v[0]) && num0(v[1]) && num0(v[2]) && upper(v[3]) {
                chosen = Some(3);
            }
            if let Some(np) = chosen {
                method = "11";
                npre = np;
            }
        }
    }

    let mut cdf: Vec<i32> = Vec::new();
    let mut gpf: Vec<i32> = Vec::new();
    let mut mode: Mode;

    if method == "10" {
        let first_is_11_or_17 = ai_equals(&ais[0], "11") || ai_equals(&ais[0], "17");
        let v0 = &vals[0];
        let six_digits = v0.len() >= 6 && v0[0..6].iter().all(|&c| (48..=57).contains(&c));
        if first_is_11_or_17 && six_digits {
            let n0 = (v0[0] - 48) * 10 + (v0[1] - 48);
            let n2 = (v0[2] - 48) * 10 + (v0[3] - 48);
            let n4 = (v0[4] - 48) * 10 + (v0[5] - 48);
            let val = n0 * 384 + (n2 - 1) * 32 + n4;
            cdf.clear();
            cdf.extend_from_slice(&[1, 0]);
            cdf.extend(tobin(val, 16));
            cdf.push(if ai_equals(&ais[0], "11") { 0 } else { 1 });
            ais.remove(0);
            vals.remove(0);
            fncs.remove(0);
        } else {
            cdf = vec![1, 0, 1, 1];
        }
        if !ais.is_empty() {
            if ai_equals(&ais[0], "10") {
                gpf = vals[0].clone();
                if ais.len() > 1 {
                    gpf.push(FNC1);
                }
                ais.remove(0);
                vals.remove(0);
                fncs.remove(0);
            } else {
                gpf = vec![FNC1];
            }
        } else {
            cdf.extend_from_slice(&[0, 0, 0, 0, 0, 1, 1, 1, 1]);
            gpf.clear();
        }
        mode = Mode::Numeric;
    } else if method == "11" {
        cdf = vec![1, 1];
        let ai90 = vals[0].clone();
        let split_at = (npre as usize) + 1;
        let ai90rem: Vec<i32> = if split_at != ai90.len() {
            ai90[split_at..].to_vec()
        } else {
            Vec::new()
        };
        let nalpha = ai90rem.iter().filter(|&&c| (65..=90).contains(&c)).count();
        let nnums = ai90rem.iter().filter(|&&c| (48..=57).contains(&c)).count();
        let mut local_mode = if nalpha > nnums {
            Mode::Alpha
        } else if nalpha == 0 {
            Mode::Numeric
        } else {
            Mode::Alphanumeric
        };
        if nalpha + nnums != ai90rem.len() {
            local_mode = Mode::Alphanumeric;
        }
        match local_mode {
            Mode::Alphanumeric => cdf.push(0),
            Mode::Numeric => cdf.extend_from_slice(&[1, 0]),
            Mode::Alpha => cdf.extend_from_slice(&[1, 1]),
            _ => cdf.push(0),
        }
        let ais1: Option<Vec<i32>> = if ais.len() > 1 {
            Some(ais[1].clone())
        } else {
            None
        };
        let vals1: Option<Vec<i32>> = if vals.len() > 1 {
            Some(vals[1].clone())
        } else {
            None
        };
        let is21 = ais1.as_ref().is_some_and(|a| ai_equals(a, "21"));
        let is8004 = ais1.as_ref().is_some_and(|a| ai_equals(a, "8004"));
        if is21 {
            cdf.extend_from_slice(&[1, 0]);
        } else if is8004 {
            cdf.extend_from_slice(&[1, 1]);
        } else {
            cdf.push(0);
        }
        let nval: i32 = if npre != 0 {
            let mut v = 0i32;
            for &d in &ai90[..npre as usize] {
                v = v * 10 + (d - 48);
            }
            v
        } else {
            0
        };
        let aval = if (npre as usize) < ai90.len() {
            let ch = char::from_u32(ai90[npre as usize] as u32).unwrap_or('\0');
            "BDHIJKLNPQRSTVXZ".find(ch).map(|i| i as i32).unwrap_or(-1)
        } else {
            -1
        };
        if nval < 31 && aval != -1 {
            cdf.extend(tobin(nval, 5));
            cdf.extend(tobin(aval, 4));
        } else {
            cdf.extend_from_slice(&[1, 1, 1, 1, 1]);
            cdf.extend(tobin(nval, 10));
            let chv = if (npre as usize) < ai90.len() {
                ai90[npre as usize] - 65
            } else {
                0
            };
            cdf.extend(tobin(chv, 5));
        }
        if local_mode != Mode::Alpha {
            let mut g = ai90rem.clone();
            if ais.len() > 1 {
                g.push(FNC1);
            }
            gpf = g;
        } else {
            let mut input_chars = ai90rem.clone();
            if ais.len() > 1 {
                input_chars.push(FNC1);
            }
            for ch in input_chars {
                let bits = alpha_bits(ch).ok_or_else(|| {
                    EncodeError::character(
                        "gs1-cc",
                        char::from_u32(ch as u32).unwrap_or('?'),
                        0,
                        "character cannot be encoded in alpha mode",
                    )
                })?;
                cdf.extend(bits);
            }
            gpf = Vec::new();
            if ais.len() > 1 {
                local_mode = Mode::Numeric;
            }
        }
        mode = local_mode;
        ais.remove(0);
        vals.remove(0);
        fncs.remove(0);
        if !ais.is_empty() && (is21 || is8004) {
            if let Some(v1) = vals1 {
                gpf.extend(v1);
            }
            ais.remove(0);
            vals.remove(0);
            fncs.remove(0);
            if !ais.is_empty() {
                gpf.push(FNC1);
            }
        }
    } else {
        cdf = vec![0];
        gpf = Vec::new();
        mode = Mode::Numeric;
    }

    // Append the remaining AI data.
    let mut combined = gpf;
    for i in 0..ais.len() {
        combined.extend_from_slice(&ais[i]);
        combined.extend_from_slice(&vals[i]);
        if i != ais.len() - 1 && fncs.get(i).copied().unwrap_or(false) {
            combined.push(FNC1);
        }
    }
    gpf = combined;

    // Pre-compute numeric/alphanumeric lookahead runs and next ISO646-only positions.
    let n = gpf.len();
    let mut numericruns = vec![0i32; n + 2];
    numericruns[n + 1] = -1;
    let mut alphanumericruns = vec![0i32; n + 1];
    let mut nextiso646only = vec![9999i32; n + 1];
    for i in (0..n).rev() {
        let c0 = if gpf[i] == FNC1 { 94 } else { gpf[i] };
        let c1 = if i + 1 < n {
            if gpf[i + 1] == FNC1 {
                94
            } else {
                gpf[i + 1]
            }
        } else {
            48
        };
        if numeric_pair_bits(c0, c1).is_some() {
            numericruns[i] = numericruns[i + 2] + 2;
        } else {
            numericruns[i] = 0;
        }
        let single = gpf[i];
        if in_alphanumeric(single) {
            alphanumericruns[i] = alphanumericruns[i + 1] + 1;
        } else {
            alphanumericruns[i] = 0;
        }
        if in_iso646(single) && !in_alphanumeric(single) {
            nextiso646only[i] = 0;
        } else {
            nextiso646only[i] = nextiso646only[i + 1] + 1;
        }
    }

    let mut gpfenc: Vec<i32> = Vec::new();
    let emit = |gpfenc: &mut Vec<i32>, bits: &[i32]| -> EncodeResult<()> {
        if gpfenc.len() + bits.len() > 8304 {
            return Err(EncodeError::capacity(
                "gs1-cc",
                gpfenc.len() + bits.len(),
                8304,
                "Data too large for the composite component",
            ));
        }
        gpfenc.extend_from_slice(bits);
        Ok(())
    };

    let mut i = 0usize;
    while i < n {
        match mode {
            Mode::Numeric => {
                if i + 2 <= n {
                    let c0 = if gpf[i] == FNC1 { 94 } else { gpf[i] };
                    let c1 = if gpf[i + 1] == FNC1 { 94 } else { gpf[i + 1] };
                    if let Some(bits) = numeric_pair_bits(c0, c1) {
                        emit(&mut gpfenc, &bits)?;
                        i += 2;
                    } else {
                        emit(&mut gpfenc, &bits_of_str("0000"))?;
                        mode = Mode::Alphanumeric;
                    }
                } else {
                    let ch = gpf[i];
                    if !(48..=57).contains(&ch) {
                        emit(&mut gpfenc, &bits_of_str("0000"))?;
                        mode = Mode::Alphanumeric;
                    } else {
                        let rem = state.rembits((cdf.len() + gpfenc.len()) as i32);
                        if (4..=6).contains(&rem) {
                            let mut bits = vec![0i32; rem as usize];
                            let val = ch - 47;
                            let repr = tobin(val, 4);
                            // Trim leading zeros to mirror PostScript cvrs result length.
                            let first_one = repr.iter().position(|&b| b == 1).unwrap_or(repr.len());
                            let trimmed = &repr[first_one..];
                            let off = 4usize.saturating_sub(trimmed.len());
                            if off + trimmed.len() <= bits.len() {
                                for (k, &b) in trimmed.iter().enumerate() {
                                    bits[off + k] = b;
                                }
                            }
                            emit(&mut gpfenc, &bits)?;
                            i += 1;
                        } else {
                            let bits = numeric_pair_bits(ch, 94).ok_or_else(|| {
                                EncodeError::payload(
                                    "gs1-cc",
                                    "failed to encode trailing numeric character",
                                )
                            })?;
                            emit(&mut gpfenc, &bits)?;
                            i += 1;
                        }
                    }
                }
            }
            Mode::Alphanumeric => {
                let ch = gpf[i];
                if ch == FNC1 {
                    emit(&mut gpfenc, &alphanumeric_bits(FNC1).unwrap())?;
                    mode = Mode::Numeric;
                    i += 1;
                } else if in_iso646(ch) && !in_alphanumeric(ch) {
                    emit(&mut gpfenc, &alphanumeric_bits(LISO646).unwrap())?;
                    mode = Mode::Iso646;
                } else if numericruns[i] >= 6 {
                    emit(&mut gpfenc, &alphanumeric_bits(LNUMERIC).unwrap())?;
                    mode = Mode::Numeric;
                } else if numericruns[i] >= 4 && i as i32 + numericruns[i] == n as i32 {
                    emit(&mut gpfenc, &alphanumeric_bits(LNUMERIC).unwrap())?;
                    mode = Mode::Numeric;
                } else {
                    let bits = alphanumeric_bits(ch).ok_or_else(|| {
                        EncodeError::character(
                            "gs1-cc",
                            char::from_u32(ch as u32).unwrap_or('?'),
                            i,
                            "character cannot be encoded in alphanumeric mode",
                        )
                    })?;
                    emit(&mut gpfenc, &bits)?;
                    i += 1;
                }
            }
            Mode::Iso646 => {
                let ch = gpf[i];
                if ch == FNC1 {
                    emit(&mut gpfenc, &iso646_bits(FNC1).unwrap())?;
                    mode = Mode::Numeric;
                    i += 1;
                } else if numericruns[i] >= 4 && nextiso646only[i] >= 10 {
                    emit(&mut gpfenc, &iso646_bits(LNUMERIC).unwrap())?;
                    mode = Mode::Numeric;
                } else if alphanumericruns[i] >= 5 && nextiso646only[i] >= 10 {
                    emit(&mut gpfenc, &iso646_bits(LALPHANUMERIC).unwrap())?;
                    mode = Mode::Alphanumeric;
                } else {
                    let bits = iso646_bits(ch).ok_or_else(|| {
                        EncodeError::character(
                            "gs1-cc",
                            char::from_u32(ch as u32).unwrap_or('?'),
                            i,
                            "character cannot be encoded in ISO646 mode",
                        )
                    })?;
                    emit(&mut gpfenc, &bits)?;
                    i += 1;
                }
            }
            Mode::Alpha => {
                return Err(EncodeError::payload(
                    "gs1-cc",
                    "internal alpha mode state with general-purpose field",
                ));
            }
        }
    }
    let gpf = gpfenc;

    // Padding.
    let rem = state.rembits((cdf.len() + gpf.len()) as i32);
    if rem == -1 {
        return Err(EncodeError::capacity(
            "gs1-cc",
            cdf.len() + gpf.len(),
            0,
            "Data too large for the composite component",
        ));
    }
    let mut pad = vec![0i32; rem as usize];
    if !pad.is_empty() {
        let fillpat = [0i32, 0, 1, 0, 0];
        let mut idx = 0usize;
        while idx < pad.len() {
            let take = (pad.len() - idx).min(5);
            pad[idx..idx + take].copy_from_slice(&fillpat[..take]);
            idx += 5;
        }
        let orig_len = pad.len();
        if mode == Mode::Numeric {
            let mut p = vec![0i32, 0, 0, 0];
            p.extend_from_slice(&pad);
            p.truncate(orig_len);
            pad = p;
        }
        if mode == Mode::Alpha {
            let mut p = vec![1i32, 1, 1, 1, 1, 0, 0, 0, 0];
            p.extend_from_slice(&pad);
            p.truncate(orig_len);
            pad = p;
        }
    }

    let mut bits: Vec<i32> = Vec::with_capacity(cdf.len() + gpf.len() + pad.len());
    bits.extend_from_slice(&cdf);
    bits.extend_from_slice(&gpf);
    bits.extend_from_slice(&pad);

    let rowmult_default = if state.ccversion == 'c' { 3 } else { 2 };
    let rowmult = opts.row_mult.unwrap_or(rowmult_default);

    match state.ccversion {
        'a' => {
            let pwr928 = build_pwr928();
            let mut cws = [0i32; 28];
            let mut b = 0usize;
            let mut c = 0usize;
            while b < bits.len() {
                let bsl = (bits.len() - b).min(69);
                let bs = &bits[b..b + bsl];
                let csl = bsl / 10 + 1;
                for ii in 0..bsl {
                    let bsv = bs[bsl - ii - 1];
                    if bsv == 0 {
                        continue;
                    }
                    for jj in 0..csl {
                        let pidx = jj + 7 - csl;
                        cws[c + jj] += pwr928[ii][pidx] * bsv;
                    }
                }
                for ii in (1..csl).rev() {
                    let carry = cws[c + ii] / 928;
                    cws[c + ii - 1] += carry;
                    cws[c + ii] %= 928;
                }
                b += bsl;
                c += csl;
            }
            let cws_u16: Vec<u16> = cws[..c].iter().map(|&v| v as u16).collect();
            let core =
                micropdf417::encode_micropdf417_cca(&cws_u16, state.cccolumns as u32, rowmult)?;
            Ok(CcComponent {
                rows: core.rows,
                width: core.width,
                rowmult: core.rowmult,
                version: 'a',
                columns: state.cccolumns as usize,
            })
        }
        'b' => {
            let bytes = bits_to_bytes(&bits)?;
            let core =
                micropdf417::encode_micropdf417_ccb(&bytes, state.cccolumns as u32, rowmult)?;
            Ok(CcComponent {
                rows: core.rows,
                width: core.width,
                rowmult: core.rowmult,
                version: 'b',
                columns: state.cccolumns as usize,
            })
        }
        _ => {
            let bytes = bits_to_bytes(&bits)?;
            let eclevel = state.eccws.trailing_zeros() as i32 - 1;
            if !(0..=8).contains(&eclevel) {
                return Err(EncodeError::param(
                    "eclevel",
                    eclevel.to_string(),
                    "Valid error correction levels are 0 to 8",
                ));
            }
            let core = pdf417::encode_pdf417_ccc_bytes(
                &bytes,
                state.cccolumns as u32,
                eclevel as u8,
                rowmult,
            )?;
            let mut rows = Vec::with_capacity(core.rows);
            for r in 0..core.rows {
                rows.push(core.matrix[r * core.width..(r + 1) * core.width].to_vec());
            }
            Ok(CcComponent {
                rows,
                width: core.width,
                rowmult: core.rowmult,
                version: 'c',
                columns: core.columns,
            })
        }
    }
}

fn is_cset82(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c,
            '!' | '"'
                | '%'
                | '&'
                | '\''
                | '('
                | ')'
                | '*'
                | '+'
                | ','
                | '-'
                | '.'
                | '/'
                | ':'
                | ';'
                | '<'
                | '='
                | '>'
                | '?'
                | '_'
        )
}

fn lint_gs1_components(linear_text: &str, comp_text: &str) -> EncodeResult<()> {
    let mut elements: Vec<(String, String)> = Vec::new();
    if linear_text.trim_start().starts_with('(') {
        for el in parse_ai_elements(linear_text)? {
            elements.push((el.ai, el.value));
        }
    }
    for el in parse_ai_elements(comp_text)? {
        elements.push((el.ai, el.value));
    }
    let mut seen: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for (ai, val) in &elements {
        if let Some(prev) = seen.get(ai) {
            if prev != val {
                return Err(EncodeError::payload(
                    "gs1",
                    format!("Repeated AIs ({ai}) must have the same value"),
                ));
            }
        } else {
            seen.insert(ai.clone(), val.clone());
        }
        if ai == "10" || ai == "21" {
            if val.chars().count() > 20 {
                return Err(EncodeError::payload("gs1", format!("AI {ai}: Too long")));
            }
            if !val.chars().all(is_cset82) {
                return Err(EncodeError::payload(
                    "gs1",
                    format!("AI {ai}: Invalid CSET 82 character"),
                ));
            }
        }
    }
    Ok(())
}

fn linear_runs(text: &str, opts: &EncodeOptions) -> EncodeResult<Vec<u16>> {
    let sym = linear::encode_code128(SymbologyId::Gs1_128, text, opts)?;
    match sym.geometry {
        Geometry::Linear { runs, .. } => Ok(runs),
        _ => Err(EncodeError::payload(
            "gs1-128composite",
            "linear component did not produce runs",
        )),
    }
}

/// A composed composite symbol: row bitmaps, their pixel heights and metadata.
struct CompositeLayout {
    width: usize,
    rows: Vec<Vec<u8>>,
    rowheights: Vec<usize>,
}

impl CompositeLayout {
    fn total_rows(&self) -> usize {
        self.rowheights.iter().sum()
    }

    fn into_dark(self) -> Vec<u8> {
        let mut dark = Vec::with_capacity(self.width * self.total_rows());
        for (row, &height) in self.rows.iter().zip(self.rowheights.iter()) {
            for _ in 0..height {
                dark.extend_from_slice(row);
            }
        }
        dark
    }
}

struct CompositeParts {
    layout: CompositeLayout,
    version: char,
    hri: String,
    columns: usize,
}

fn linear_modules_from_runs(runs: &[u16]) -> Vec<u8> {
    let total: usize = runs.iter().map(|&w| usize::from(w)).sum();
    let mut out = Vec::with_capacity(total);
    for (idx, &w) in runs.iter().enumerate() {
        let bit = if idx % 2 == 0 { 1u8 } else { 0u8 };
        out.extend(std::iter::repeat_n(bit, usize::from(w)));
    }
    out
}

/// Height of the linear component in rows (1/72 inch): an explicit `height` option is in
/// millimetres, otherwise the symbology's default height is used.
fn linear_height_rows(opts: &EncodeOptions, default_rows: usize, round_up: bool) -> usize {
    match opts.height {
        Some(mm) => {
            let rows = mm.max(0.0) / 25.4 * 72.0;
            let rows = if round_up { rows.ceil() } else { rows.round() } as i64;
            rows.max(1) as usize
        }
        None => default_rows,
    }
}

/// Builds the GS1-128 linear plus CC component layout (the original `gs1-128composite`).
fn build_gs1_128_composite(
    linear_text: &str,
    comp_text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<CompositeParts> {
    if linear_text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if comp_text.is_empty() {
        return Err(EncodeError::payload(
            "gs1-128composite",
            "A Composite Component must be provided following a pipe character",
        ));
    }

    lint_gs1_components(linear_text, comp_text)?;
    // Measure the linear width using a dummy CC-A linkage suffix.
    let runs_a = linear_runs(&format!("{linear_text}^LNKA"), opts)?;
    let linwidth: i32 = runs_a.iter().map(|&w| i32::from(w)).sum();
    let comp = parse_comp(comp_text)?;
    let cc = encode_cc(&comp, opts, linwidth, "gs1-128")?;
    let linktype = if cc.width == 99 { 'a' } else { 'c' };
    let runs = if linktype == 'a' {
        runs_a
    } else {
        linear_runs(&format!("{linear_text}^LNKC"), opts)?
    };

    // Build the linear module pattern and its complement separator row.
    let linpixs = linear_modules_from_runs(&runs);
    if linpixs.len() != linwidth as usize {
        return Err(EncodeError::payload(
            "gs1-128composite",
            "linear width mismatch",
        ));
    }
    let sep: Vec<u8> = linpixs.iter().map(|&b| 1 - b).collect();

    let x: i32 = if linktype == 'a' {
        let s = (linwidth - 2) / 11;
        let p = (s - 9) / 2;
        (s - p - 1) * 11 + 10 + if p == 0 { 2 } else { 0 } - 99
    } else {
        -7
    };
    let (cclpad_len, linlpad_len) = if x > 0 {
        (x as usize, 0usize)
    } else {
        (0usize, (-x) as usize)
    };
    let diff = linwidth - cc.width as i32 - x;
    let (ccrpad_len, linrpad_len) = if diff > 0 {
        (diff as usize, 0usize)
    } else {
        (0usize, (-diff) as usize)
    };
    let pixx = cclpad_len + cc.width + ccrpad_len;

    // Assemble logical rows: composite component rows, separator row, linear row.
    let mut logical: Vec<Vec<u8>> = Vec::with_capacity(cc.rows.len() + 2);
    for row in &cc.rows {
        let mut r = vec![0u8; pixx];
        if row.len() != cc.width {
            return Err(EncodeError::payload(
                "gs1-128composite",
                "composite row width mismatch",
            ));
        }
        r[cclpad_len..cclpad_len + cc.width].copy_from_slice(row);
        logical.push(r);
    }
    let mut sep_row = vec![0u8; pixx];
    sep_row[linlpad_len..linlpad_len + linwidth as usize].copy_from_slice(&sep);
    logical.push(sep_row);
    let mut lin_row = vec![0u8; pixx];
    lin_row[linlpad_len..linlpad_len + linwidth as usize].copy_from_slice(&linpixs);
    logical.push(lin_row);
    let _ = (ccrpad_len, linrpad_len);

    // The public `height` option is in millimetres; the composite linear row defaults to 12.7 mm (0.5 inch).
    let linheight_in = opts.height.unwrap_or(12.7) / 25.4;
    let linheight = ((linheight_in * 72.0) as i32).max(1) as usize;
    let mut rowheights: Vec<usize> = cc.rows.iter().map(|_| cc.rowmult.max(1)).collect();
    rowheights.push(1);
    rowheights.push(linheight);

    Ok(CompositeParts {
        layout: CompositeLayout {
            width: pixx,
            rows: logical,
            rowheights,
        },
        version: cc.version,
        hri: linear_text.to_string(),
        columns: cc.columns,
    })
}

/// EAN-13 / UPC-A / EAN-8 / UPC-E composite layout: composite rows above three alternating
/// separator rows (2 modules high) and the linear rows, with the linear component centred under
/// the composite component (GS1 General Specifications §5.11.2).
fn layout_ean_like(
    lin_modules: &[u8],
    cc: &CcComponent,
    opts: &EncodeOptions,
) -> EncodeResult<CompositeLayout> {
    let lw = lin_modules.len();
    let ccpixx = cc.width;
    if ccpixx < lw + 2 {
        return Err(EncodeError::payload(
            "gs1composite",
            "composite component is narrower than the linear component",
        ));
    }
    let linpad = ccpixx - (lw + 2);
    let mut rows: Vec<Vec<u8>> = Vec::new();
    let mut rowheights: Vec<usize> = Vec::new();
    for row in &cc.rows {
        rows.push(row.clone());
        rowheights.push(cc.rowmult.max(1));
    }
    let mut sep_a = vec![0u8; ccpixx];
    sep_a[linpad + 1] = 1;
    sep_a[linpad + lw] = 1;
    let mut sep_b = vec![0u8; ccpixx];
    sep_b[linpad] = 1;
    sep_b[linpad + lw + 1] = 1;
    rows.push(sep_a.clone());
    rowheights.push(2);
    rows.push(sep_b);
    rowheights.push(2);
    rows.push(sep_a);
    rowheights.push(2);
    let mut lin_row = vec![0u8; ccpixx];
    lin_row[linpad + 1..linpad + 1 + lw].copy_from_slice(lin_modules);
    rows.push(lin_row);
    rowheights.push(linear_height_rows(opts, 72, true));
    Ok(CompositeLayout {
        width: ccpixx,
        rows,
        rowheights,
    })
}

const DATABAR_FINDER_SEP: [u8; 13] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0];
const DATABAR_F3_PAT: [u8; 13] = [1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 1, 1];

/// GS1 DataBar Omnidirectional / Truncated composite layout: the 96-module linear symbol sits
/// under the composite rows with a 4-module left pad, a one-module right pad and a separator row
/// built from the complement of the linear pattern with re-plotted finder separators.
fn layout_databar_like(
    lin_modules: &[u8],
    cc: &CcComponent,
    opts: &EncodeOptions,
    default_height: usize,
) -> EncodeResult<CompositeLayout> {
    let lw = lin_modules.len();
    if lw != 96 || cc.width + 1 != 4 + lw {
        return Err(EncodeError::payload(
            "gs1composite",
            "DataBar composite layout requires a 96-module linear component and a 99-module composite component",
        ));
    }
    let width = cc.width + 1;
    let mut rows: Vec<Vec<u8>> = Vec::new();
    let mut rowheights: Vec<usize> = Vec::new();
    for row in &cc.rows {
        let mut r = row.clone();
        r.push(0);
        rows.push(r);
        rowheights.push(cc.rowmult.max(1));
    }
    let mut sep: Vec<u8> = lin_modules.iter().map(|&b| 1 - b).collect();
    for i in 0..4 {
        sep[i] = 0;
        sep[lw - 4 + i] = 0;
    }
    for &fp in &[19usize, 65usize] {
        for i in fp..fp + 13 {
            sep[i] = if lin_modules[i] == 0 {
                if lin_modules[i - 1] == 1 {
                    1
                } else if sep[i - 1] == 0 {
                    1
                } else {
                    0
                }
            } else {
                0
            };
        }
        if (0..13).all(|k| lin_modules[fp + k] == DATABAR_F3_PAT[k]) {
            sep[fp..fp + 13].copy_from_slice(&DATABAR_FINDER_SEP);
        }
    }
    let mut sep_row = vec![0u8; width];
    sep_row[4..4 + lw].copy_from_slice(&sep);
    rows.push(sep_row);
    rowheights.push(1);
    let mut lin_row = vec![0u8; width];
    lin_row[4..4 + lw].copy_from_slice(lin_modules);
    rows.push(lin_row);
    rowheights.push(linear_height_rows(opts, default_height, false));
    Ok(CompositeLayout {
        width,
        rows,
        rowheights,
    })
}

fn build_ean_like_composite(
    linear_sym: SymbologyId,
    lintype: &'static str,
    linear_text: &str,
    comp_text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<CompositeParts> {
    if linear_text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if comp_text.is_empty() {
        return Err(EncodeError::payload(
            "gs1composite",
            "A Composite Component must be provided following a pipe character",
        ));
    }
    let linear = linear::encode_ean_upc(linear_sym, linear_text, &EncodeOptions::default())?;
    let runs = match &linear.geometry {
        Geometry::Linear { runs, .. } => runs.clone(),
        _ => {
            return Err(EncodeError::payload(
                "gs1composite",
                "linear component did not produce runs",
            ))
        }
    };
    let modules = linear_modules_from_runs(&runs);
    let linwidth = modules.len() as i32;
    lint_gs1_components("", comp_text)?;
    let comp = parse_comp(comp_text)?;
    let cc = encode_cc(&comp, opts, linwidth, lintype)?;
    let layout = layout_ean_like(&modules, &cc, opts)?;
    Ok(CompositeParts {
        layout,
        version: cc.version,
        hri: linear.meta.hri.clone(),
        columns: cc.columns,
    })
}

fn build_databar_composite(
    format: databar_omni::DataBarRssFormat,
    lintype: &'static str,
    default_height: usize,
    linear_sym: SymbologyId,
    linear_text: &str,
    comp_text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<CompositeParts> {
    if linear_text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if comp_text.is_empty() {
        return Err(EncodeError::payload(
            "gs1composite",
            "A Composite Component must be provided following a pipe character",
        ));
    }
    let linear = databar_omni::encode_rss14_linked(linear_text, format, linear_sym, true)?;
    let runs = match &linear.geometry {
        Geometry::Linear { runs, .. } => runs.clone(),
        _ => {
            return Err(EncodeError::payload(
                "gs1composite",
                "linear component did not produce runs",
            ))
        }
    };
    let modules = linear_modules_from_runs(&runs);
    let linwidth = modules.len() as i32;
    lint_gs1_components("", comp_text)?;
    let comp = parse_comp(comp_text)?;
    let cc = encode_cc(&comp, opts, linwidth, lintype)?;
    let layout = layout_databar_like(&modules, &cc, opts, default_height)?;
    Ok(CompositeParts {
        layout,
        version: cc.version,
        hri: linear.meta.hri.clone(),
        columns: cc.columns,
    })
}

fn into_composite_symbol(sym: SymbologyId, parts: CompositeParts) -> Symbol {
    let CompositeParts {
        layout,
        version,
        hri,
        columns,
    } = parts;
    let width = layout.width;
    let logical_rows = layout.rows.len();
    let dark = layout.into_dark();
    let total_height = dark.len() / width.max(1);
    let segments = vec![
        Segment {
            id: "composite-component".into(),
            label: "GS1 composite 2D component".into(),
            role: SegmentRole::Data,
            group: SegmentGroup::Data,
            runs: Vec::new(),
            cells: Vec::new(),
            text: None,
        },
        Segment {
            id: "linear-component".into(),
            label: "GS1 composite linear component".into(),
            role: SegmentRole::Data,
            group: SegmentGroup::Data,
            runs: Vec::new(),
            cells: Vec::new(),
            text: None,
        },
    ];
    Symbol {
        symbology: sym,
        geometry: Geometry::Matrix {
            width: width as u32,
            height: total_height as u32,
            dark,
        },
        segments,
        codewords: None,
        meta: SymbolMeta {
            symbology: sym,
            version: Some(format!("CC-{}", version.to_ascii_uppercase())),
            ec_level: None,
            mask: None,
            rows: Some(logical_rows as u32),
            columns: Some(columns as u32),
            eci: None,
            symbology_identifier: sym.symbology_identifier().to_string(),
            hri,
            quiet_zone: 0,
        },
    }
}

/// Encodes a GS1-128 Composite symbol (`linear|composite` input) into the unified `Symbol` model.
pub fn encode_gs1_128_composite(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    let Some((linear_text, comp_text)) = text.split_once('|') else {
        return Err(EncodeError::payload(
            "gs1-128composite",
            "A Composite Component must be provided following a pipe character",
        ));
    };
    let parts = build_gs1_128_composite(linear_text, comp_text, opts)?;
    Ok(into_composite_symbol(SymbologyId::Gs1_128Composite, parts))
}

/// Encodes a generic GS1 Composite symbol.
///
/// Input is either `linear|composite` (a GS1-128 linear component, the same form as
/// `gs1-128composite`) or `linear-symbology|linear|composite`, where `linear-symbology` is one of
/// `gs1-128`, `ean13`, `upca`, `ean8`, `upce`, `databaromni` or `databartruncated`.
/// The 2D component is CC-A, CC-B or (GS1-128 only) CC-C, selected with `ccVersion`.
pub fn encode_gs1_composite(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    let fields: Vec<&str> = text.split('|').collect();
    let parts = match fields.as_slice() {
        [linear_text, comp_text] => build_gs1_128_composite(linear_text, comp_text, opts)?,
        [kind, linear_text, comp_text] => {
            let kind = kind.trim().to_ascii_lowercase();
            match kind.as_str() {
                "gs1-128" | "gs1128" => build_gs1_128_composite(linear_text, comp_text, opts)?,
                "ean13" => build_ean_like_composite(
                    SymbologyId::Ean13,
                    "ean13",
                    linear_text,
                    comp_text,
                    opts,
                )?,
                "upca" => build_ean_like_composite(
                    SymbologyId::UpcA,
                    "upca",
                    linear_text,
                    comp_text,
                    opts,
                )?,
                "ean8" => build_ean_like_composite(
                    SymbologyId::Ean8,
                    "ean8",
                    linear_text,
                    comp_text,
                    opts,
                )?,
                "upce" => build_ean_like_composite(
                    SymbologyId::UpcE,
                    "upce",
                    linear_text,
                    comp_text,
                    opts,
                )?,
                "databaromni" => build_databar_composite(
                    databar_omni::DataBarRssFormat::Omni,
                    "databaromni",
                    33,
                    SymbologyId::DataBarOmni,
                    linear_text,
                    comp_text,
                    opts,
                )?,
                "databartruncated" => build_databar_composite(
                    databar_omni::DataBarRssFormat::Truncated,
                    "databartruncated",
                    13,
                    SymbologyId::DataBarTruncated,
                    linear_text,
                    comp_text,
                    opts,
                )?,
                other => {
                    return Err(EncodeError::param(
                        "linear",
                        other.to_string(),
                        "unsupported GS1 Composite linear component (use gs1-128, ean13, upca, ean8, upce, databaromni or databartruncated)",
                    ))
                }
            }
        }
        _ => {
            return Err(EncodeError::payload(
                "gs1composite",
                "expected linear|composite or linear-symbology|linear|composite",
            ))
        }
    };
    Ok(into_composite_symbol(SymbologyId::Gs1Composite, parts))
}
