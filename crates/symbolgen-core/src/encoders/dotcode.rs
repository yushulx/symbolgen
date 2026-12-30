//! DotCode and GS1 DotCode encoders.
//!
//! Algorithm and high-level mode-selection rules follow the AIM DotCode specification as
//! implemented by BWIPP `dotcode` / `gs1dotcode` (MIT license, see repository `NOTICE`).
//! Codewords, Reed-Solomon parity over GF(113) (generator polynomial roots `3^1..3^NC`),
//! four mask patterns, dot placement and edge/void scoring are deterministic so results
//! can be compared bit-for-bit with reference encoders and read by DotCode scanners.

use crate::error::{EncodeError, EncodeResult};
use crate::gs1;
use crate::model::{EncodeOptions, Geometry, Symbol, SymbolMeta, SymbologyId};
use crate::tables::dotcode::{
    code, DOT_AVALS, DOT_BVALS, DOT_CVALS, DOT_ENCS, DOT_MASKBITS, DOT_MASKVALS,
};

const MODE_A: i32 = 0;
const MODE_B: i32 = 1;
const MODE_C: i32 = 2;
const MODE_BIN: i32 = 3;

fn lookup_val(table: &[(i32, u8)], key: i32) -> Option<i32> {
    match table.binary_search_by_key(&key, |&(k, _)| k) {
        Ok(idx) => Some(i32::from(table[idx].1)),
        Err(_) => None,
    }
}

fn aval(key: i32) -> i32 {
    lookup_val(&DOT_AVALS, key)
        .unwrap_or_else(|| panic!("DotCode A-mode value missing for key {key}"))
}

fn bval(key: i32) -> i32 {
    lookup_val(&DOT_BVALS, key)
        .unwrap_or_else(|| panic!("DotCode B-mode value missing for key {key}"))
}

fn cval(key: i32) -> i32 {
    lookup_val(&DOT_CVALS, key)
        .unwrap_or_else(|| panic!("DotCode C-mode value missing for key {key}"))
}

/// Maps BWIPP BIN-mode special constants to DotCode codewords (`BINvals` dictionary).
fn binval(key: i32) -> i32 {
    match key {
        code::SC2 => 103,
        code::SC3 => 104,
        code::SC4 => 105,
        code::SC5 => 106,
        code::SC6 => 107,
        code::SC7 => 108,
        code::TMA => 109,
        code::TMB => 110,
        code::TMC => 111,
        code::TMS => 112,
        _ => panic!("Unknown BINval key {key}"),
    }
}

pub(crate) const CTRL_NAMES: [&str; 32] = [
    "NUL", "SOH", "STX", "ETX", "EOT", "ENQ", "ACK", "BEL", "BS", "TAB", "LF", "VT", "FF", "CR",
    "", "", "DLE", "DC1", "DC2", "DC3", "DC4", "NAK", "SYN", "ETB", "CAN", "EM", "SUB", "ESC",
    "FS", "GS", "RS", "US",
];

/// Applies `^` caret escape rules for `parse` and `parsefnc` options, producing byte/FNC codes.
pub fn parse_dot_input(
    text: &[u8],
    parse: bool,
    parsefnc: bool,
    eci: bool,
) -> EncodeResult<Vec<i32>> {
    parse_caret_input(text, parse, parsefnc, eci, Some(code::FN1), Some(code::FN3))
}

/// General caret escape parser matching BWIPP `parseinput` with configurable FNC values.
pub fn parse_caret_input(
    text: &[u8],
    parse: bool,
    parsefnc: bool,
    eci: bool,
    fnc1: Option<i32>,
    fnc3: Option<i32>,
) -> EncodeResult<Vec<i32>> {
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
            // ^XXX control character names (three letters after caret).
            if i + 4 <= text.len() {
                let name = std::str::from_utf8(&text[i + 1..i + 4]).unwrap_or("");
                if let Some(pos) = CTRL_NAMES.iter().position(|&n| !n.is_empty() && n == name) {
                    out.push(pos as i32);
                    i += 4;
                    handled = true;
                }
            }
            // ^XX two-letter control names fallback (BWIPP ctrl keys with 2 letters only).
            if !handled && i + 3 <= text.len() {
                let name = std::str::from_utf8(&text[i + 1..i + 3]).unwrap_or("");
                if let Some(pos) = CTRL_NAMES
                    .iter()
                    .position(|&n| !n.is_empty() && n.len() == 2 && n == name)
                {
                    out.push(pos as i32);
                    i += 3;
                    handled = true;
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
                        "dotcode",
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
            // parse=true, parsefnc=false: literal caret, next byte processed normally.
            out.push(94);
            i += 1;
            continue;
        }

        // parsefnc rules: ^^, ^ECInnnnnn, ^FNC1, ^FNC3.
        if i + 1 >= text.len() {
            return Err(EncodeError::payload("dotcode", "Caret character truncated"));
        }
        if text[i + 1] == b'^' {
            out.push(94);
            i += 2;
            continue;
        }
        if i + 4 <= text.len() && &text[i + 1..i + 4] == b"ECI" && eci {
            if i + 10 > text.len() {
                return Err(EncodeError::payload("dotcode", "ECI truncated"));
            }
            let digits = &text[i + 4..i + 10];
            if !digits.iter().all(|b| b.is_ascii_digit()) {
                return Err(EncodeError::payload(
                    "dotcode",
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
                let Some(v) = fnc1 else {
                    return Err(EncodeError::payload(
                        "input",
                        "Unknown function character: FNC1",
                    ));
                };
                out.push(v);
                i += 5;
                continue;
            }
            if fnc == b"FNC3" {
                let Some(v) = fnc3 else {
                    return Err(EncodeError::payload(
                        "input",
                        "Unknown function character: FNC3",
                    ));
                };
                out.push(v);
                i += 5;
                continue;
            }
        }
        return Err(EncodeError::payload(
            "dotcode",
            format!("Unknown function character after caret near byte {i}"),
        ));
    }
    Ok(out)
}

/// Builds a DotCode message vector (`Vec<i32>` with negative FNC codes) for GS1 DotCode.
fn gs1_dot_input(text: &str) -> EncodeResult<Vec<i32>> {
    if text.len() > 2000 {
        return Err(EncodeError::capacity(
            "gs1dotcode",
            text.len(),
            2000,
            "input data is too long",
        ));
    }
    // Build `^FNC1`-joined ASCII text just like BWIPP gs1dotcode, then let parse_dot_input resolve FNC1.
    let mut composed = String::from("^FNC1");
    if text.trim_start().starts_with('(') {
        let elements = gs1::parse_ai_elements(text)?;
        let flags = gs1::separator_flags(&elements);
        for (i, el) in elements.iter().enumerate() {
            composed.push_str(&el.ai);
            composed.push_str(&el.value);
            if flags[i] {
                composed.push_str("^FNC1");
            }
        }
    } else if text.contains('\u{1d}') {
        let clean = if text.starts_with(']') && text.len() > 3 {
            &text[3..]
        } else {
            text
        };
        let parts: Vec<&str> = clean.split('\u{1d}').collect();
        for (i, part) in parts.iter().enumerate() {
            composed.push_str(part);
            if i + 1 < parts.len() {
                composed.push_str("^FNC1");
            }
        }
    } else {
        return Err(EncodeError::payload(
            "gs1dotcode",
            "GS1 DotCode expects (AI)value element syntax or GS (0x1D) separated element strings",
        ));
    }
    parse_dot_input(composed.as_bytes(), false, true, true)
}

/// Converts up to five binary bytes (base 259, big-endian) into `inlen + 1` base-103 codewords.
fn base259to103(bytes: &[i32]) -> Vec<i32> {
    let inlen = bytes.len().min(5);
    let mut padded = [0u64; 5];
    for (k, &b) in bytes.iter().take(5).enumerate() {
        padded[5 - bytes.len().min(5) + k] = b.clamp(0, 255) as u64;
    }
    let mut v: u64 = 0;
    for &b in &padded {
        v = v * 259 + b;
    }
    let mut digits = [0i32; 6];
    for slot in digits.iter_mut().rev() {
        *slot = (v % 103) as i32;
        v /= 103;
    }
    digits[5 - inlen..6].to_vec()
}

fn dot_rs_coeffs(nc: usize) -> Vec<i32> {
    let pow3 = |mut e: usize| -> i32 {
        let mut base = 3i32;
        let mut acc = 1i32;
        while e > 0 {
            if e & 1 == 1 {
                acc = (acc * base) % 113;
            }
            base = (base * base) % 113;
            e >>= 1;
        }
        acc
    };
    let mut coeffs = vec![0i32; nc + 1];
    coeffs[0] = 1;
    for i in 1..=nc {
        let r = pow3(i);
        for j in (1..=nc).rev() {
            coeffs[j] = (coeffs[j] + 113 - (r * coeffs[j - 1]) % 113).rem_euclid(113);
        }
    }
    (1..=nc).rev().map(|j| coeffs[j]).collect()
}

fn dot_rs_lfsr(data: &[i32], coeffs: &[i32], nc: usize) -> Vec<i32> {
    let mut lfsr = vec![0i32; nc];
    for &d in data {
        let fb = (d - lfsr[0]).rem_euclid(113);
        for j in 0..nc.saturating_sub(1) {
            lfsr[j] = (lfsr[j + 1] + coeffs[nc - 1 - j] * fb).rem_euclid(113);
        }
        if nc > 0 {
            lfsr[nc - 1] = (coeffs[0] * fb).rem_euclid(113);
        }
    }
    lfsr
}

#[allow(dead_code)]
struct Encoder<'a> {
    msg: &'a [i32],
    n_digits: Vec<usize>,
    seventeen_ten: Vec<bool>,
    eci: Vec<bool>,
    datum_a: Vec<bool>,
    datum_b: Vec<bool>,
    datum_c: Vec<bool>,
    binary: Vec<bool>,
    ahead_c: Vec<usize>,
    try_c: Vec<usize>,
    ahead_a: Vec<usize>,
    ahead_b: Vec<usize>,
    until_end_seg: Vec<usize>,
    mode: i32,
    bvals: [i32; 5],
    bpos: usize,
    inmac: i32,
    segstart: usize,
    segend: usize,
    cws: Vec<i32>,
}

impl<'a> Encoder<'a> {
    fn new(msg: &'a [i32]) -> Self {
        let msglen = msg.len();
        let n = msglen + 1;
        let mut n_digits = vec![0usize; n];
        let mut seventeen_ten = vec![false; n];
        let mut eci = vec![false; n];
        let mut datum_a = vec![false; n];
        let mut datum_b = vec![false; n];
        let mut datum_c = vec![false; n];
        let mut binary = vec![false; msglen + 16];
        let mut ahead_c = vec![0usize; n];
        let mut try_c = vec![0usize; n];
        let mut ahead_a = vec![0usize; n];
        let mut ahead_b = vec![0usize; n];
        let mut until_end_seg = vec![0usize; n];

        for i in (0..msglen).rev() {
            let barchar = msg[i];
            if (48..=57).contains(&barchar) {
                n_digits[i] = n_digits[i + 1] + 1;
            }
            datum_a[i] = lookup_val(&DOT_AVALS, barchar).is_some();
            datum_b[i] = lookup_val(&DOT_BVALS, barchar).is_some();
            let crlf = barchar == 13 && i + 1 < msglen && msg[i + 1] == 10;
            if crlf {
                datum_b[i] = true;
            }
            datum_c[i] = n_digits[i] >= 2 || barchar < 0;
            if barchar >= 128 {
                binary[i] = true;
            }
            if n_digits[i] >= 10 && i + 10 <= msglen {
                let s = &msg[i..i + 10];
                if s[0] == 49
                    && s[1] == 55
                    && s[2..8].iter().all(|c| (48..=57).contains(c))
                    && s[8] == 49
                    && s[9] == 48
                {
                    seventeen_ten[i] = true;
                }
            }
            if n_digits[i + 1] >= 6 && barchar == code::FN2 {
                eci[i] = true;
            }
            if barchar < 0 && barchar != code::FN3 {
                ahead_c[i] = ahead_c[i + 1] + 1;
            } else if n_digits[i] <= 1 {
                ahead_c[i] = 0;
            } else {
                ahead_c[i] = ahead_c[i + 2] + 1;
            }
            if n_digits[i] > 0 && ahead_c[i] > ahead_c[i + 1] {
                try_c[i] = ahead_c[i];
            }
            if datum_a[i] && try_c[i] < 2 && barchar != code::FN3 {
                ahead_a[i] = ahead_a[i + 1] + 1;
            }
            if datum_b[i] && try_c[i] < 2 && barchar != code::FN3 {
                let next_idx = i + 1 + usize::from(crlf);
                ahead_b[i] = ahead_b[next_idx] + 1;
            }
            if barchar != code::FN3 {
                until_end_seg[i] = until_end_seg[i + 1] + 1;
            }
        }

        let segend0 = until_end_seg[0].min(msglen);
        Self {
            msg,
            n_digits,
            seventeen_ten,
            eci,
            datum_a,
            datum_b,
            datum_c,
            binary,
            ahead_c,
            try_c,
            ahead_a,
            ahead_b,
            until_end_seg,
            mode: MODE_C,
            bvals: [0; 5],
            bpos: 0,
            inmac: 0,
            segstart: 0,
            segend: segend0,
            cws: Vec::with_capacity(msglen * 2),
        }
    }

    #[inline]
    fn push(&mut self, v: i32) {
        self.cws.push(v);
    }

    #[inline]
    fn push_cval(&mut self, key: i32) {
        let v = cval(key);
        self.push(v);
    }

    #[inline]
    fn push_bval(&mut self, key: i32) {
        let v = bval(key);
        self.push(v);
    }

    #[inline]
    fn push_aval(&mut self, key: i32) {
        let v = aval(key);
        self.push(v);
    }

    fn finalise_bin(&mut self) {
        if self.bpos != 0 {
            let out = base259to103(&self.bvals[..self.bpos]);
            self.cws.extend_from_slice(&out);
            self.bpos = 0;
        }
    }

    fn add_to_bin(&mut self, b: i32) {
        self.bvals[self.bpos] = b;
        self.bpos += 1;
        if self.bpos == 5 {
            self.finalise_bin();
        }
    }

    fn eci_abc(&self, i: usize) -> Vec<i32> {
        let mut n = 0i32;
        for k in 1..=6 {
            n = n * 10 + (self.msg[i + k] - 48);
        }
        if n >= 40 {
            let v = n - 40;
            let rem = v % 12769;
            vec![v / 12769 + 40, rem / 113, rem % 113]
        } else {
            vec![n]
        }
    }

    fn eci_bin(&mut self, i: usize) {
        let mut n = 0i32;
        for k in 1..=6 {
            n = n * 10 + (self.msg[i + k] - 48);
        }
        let bytes: Vec<i32> = if n >= 65536 {
            let r = n % 65536;
            vec![258, n / 65536, r / 256, r % 256]
        } else if n >= 256 {
            vec![257, n / 256, n % 256]
        } else {
            vec![256, n]
        };
        for b in bytes {
            self.add_to_bin(b);
        }
    }

    fn enc_c(&mut self, i: &mut usize, msglen: usize) {
        // Structured data macros segment check (inner loop returns candidate macro code or 0).
        let macro_cand = if *i == self.segstart && *i + 7 <= self.segend {
            let s = self.segstart;
            let m = self.msg;
            let mut cand = 0i32;
            if s + 7 <= m.len()
                && m[s] == 91
                && m[s + 1] == 41
                && m[s + 2] == 62
                && m[s + 3] == 30
                && (48..=57).contains(&m[s + 4])
                && (48..=57).contains(&m[s + 5])
                && self.segend >= 1
                && m[self.segend - 1] == 4
            {
                let dd = (m[s + 4] - 48) * 10 + (m[s + 5] - 48);
                if dd != 5 && dd != 6 && dd != 12 {
                    cand = code::MAC;
                } else if m[s + 6] == 29 && self.segend >= 2 && m[self.segend - 2] == 30 {
                    cand = if dd == 5 {
                        code::M05
                    } else if dd == 6 {
                        code::M06
                    } else {
                        code::M12
                    };
                }
            }
            cand
        } else {
            0
        };

        if macro_cand != 0 {
            self.inmac = macro_cand;
            self.push_cval(code::LAB);
            self.mode = MODE_B;
            self.push_bval(self.inmac);
            if self.inmac == code::MAC {
                let b0 = bval(self.msg[self.segstart + 4]);
                let b1 = bval(self.msg[self.segstart + 5]);
                self.push(b0);
                self.push(b1);
                *i += 6;
            } else {
                *i += 7;
            }
            return;
        }

        if *i == self.segstart {
            if self.n_digits[*i] >= 2 {
                self.push_cval(code::FN1);
            }
            if self.msg[*i] == code::FN1 && self.n_digits[*i + 1] >= 2 {
                *i += 1;
            }
        }

        if self.seventeen_ten[*i] {
            self.push_cval(code::AIM);
            self.push((self.msg[*i + 2] - 48) * 10 + (self.msg[*i + 3] - 48));
            self.push((self.msg[*i + 4] - 48) * 10 + (self.msg[*i + 5] - 48));
            self.push((self.msg[*i + 6] - 48) * 10 + (self.msg[*i + 7] - 48));
            *i += 10;
            return;
        }

        if self.datum_c[*i] {
            let ch = self.msg[*i];
            if ch == code::FN1 || ch == code::FN2 || ch == code::FN3 {
                self.push_cval(ch);
                if self.eci[*i] {
                    for v in self.eci_abc(*i) {
                        self.push(v);
                    }
                    *i += 7;
                    return;
                }
                if ch == code::FN3 && *i != self.segstart {
                    *i += 1;
                    self.inmac = 0;
                    self.segstart = *i;
                    self.segend = *i + self.until_end_seg[*i];
                    return;
                }
                *i += 1;
                return;
            }
            self.push((self.msg[*i] - 48) * 10 + (self.msg[*i + 1] - 48));
            *i += 2;
            return;
        }

        if self.binary[*i] {
            if self.n_digits[*i + 1] > 0 {
                if self.msg[*i] < 160 {
                    let a = aval(self.msg[*i] - 128);
                    self.push_cval(code::BSA);
                    self.push(a);
                } else {
                    let b = bval(self.msg[*i] - 128);
                    self.push_cval(code::BSB);
                    self.push(b);
                }
                *i += 1;
                return;
            }
            self.push_cval(code::BIN);
            self.mode = MODE_BIN;
            return;
        }

        let m = self.ahead_a[*i];
        let n = self.ahead_b[*i];
        if m > n {
            self.push_cval(code::LAA);
            self.mode = MODE_A;
            return;
        }
        if *i == self.segstart {
            let ch = self.msg[*i];
            if ch == 9 || ch == 28 || ch == 29 || ch == 30 {
                self.push_cval(code::LAA);
                self.mode = MODE_A;
                return;
            }
        }
        if n > 4 {
            self.push_cval(code::LAB);
            self.mode = MODE_B;
            return;
        }
        let shift_codes = [code::SFB, code::SB2, code::SB3, code::SB4];
        self.push_cval(shift_codes[n - 1]);
        for _ in 0..n {
            if self.msg[*i] == 13 {
                self.push_bval(code::CRL);
                *i += 2;
            } else {
                let bv = bval(self.msg[*i]);
                self.push(bv);
                *i += 1;
            }
        }
        let _ = msglen;
    }

    fn enc_b(&mut self, i: &mut usize) {
        let n = self.try_c[*i];
        if n >= 2 {
            if n > 4 {
                self.push_bval(code::LAC);
                self.mode = MODE_C;
                return;
            }
            let codes = [code::SFC, code::SC2, code::SC3, code::SC4];
            self.push_bval(codes[n - 1]);
            for _ in 0..n {
                if self.msg[*i] < 0 {
                    self.push_cval(self.msg[*i]);
                    *i += 1;
                } else {
                    self.push((self.msg[*i] - 48) * 10 + (self.msg[*i + 1] - 48));
                    *i += 2;
                }
            }
            return;
        }
        if self.datum_b[*i] {
            let ch = self.msg[*i];
            if ch == code::FN1 || ch == code::FN2 || ch == code::FN3 {
                self.push_bval(ch);
                if self.eci[*i] {
                    for v in self.eci_abc(*i) {
                        self.push(v);
                    }
                    *i += 7;
                    return;
                }
                if ch == code::FN3 && *i != self.segstart {
                    *i += 1;
                    self.mode = MODE_C;
                    self.inmac = 0;
                    self.segstart = *i;
                    self.segend = *i + self.until_end_seg[*i];
                    return;
                }
                *i += 1;
                return;
            }
            if ch == 13 && *i + 1 < self.msg.len() && self.msg[*i + 1] == 10 {
                self.push_bval(code::CRL);
                *i += 2;
                return;
            }
            self.push_bval(ch);
            *i += 1;
            return;
        }
        if self.binary[*i] {
            if self.datum_b[*i + 1] {
                if self.msg[*i] < 160 {
                    let a = aval(self.msg[*i] - 128);
                    self.push_bval(code::BSA);
                    self.push(a);
                } else {
                    let b = bval(self.msg[*i] - 128);
                    self.push_bval(code::BSB);
                    self.push(b);
                }
                *i += 1;
                return;
            }
            self.push_bval(code::BIN);
            self.mode = MODE_BIN;
            return;
        }
        if self.ahead_a[*i] == 1 {
            self.push_bval(code::SFA);
            let av = aval(self.msg[*i]);
            self.push(av);
            *i += 1;
            return;
        }
        self.push_bval(code::LAA);
        self.mode = MODE_A;
    }

    fn enc_a(&mut self, i: &mut usize) {
        let n = self.try_c[*i];
        if n >= 2 {
            if n > 4 {
                self.push_aval(code::LAC);
                self.mode = MODE_C;
                return;
            }
            let codes = [code::SFC, code::SC2, code::SC3, code::SC4];
            self.push_aval(codes[n - 1]);
            for _ in 0..n {
                if self.msg[*i] < 0 {
                    self.push_cval(self.msg[*i]);
                    *i += 1;
                } else {
                    self.push((self.msg[*i] - 48) * 10 + (self.msg[*i + 1] - 48));
                    *i += 2;
                }
            }
            return;
        }
        if self.datum_a[*i] {
            let ch = self.msg[*i];
            if ch == code::FN1 || ch == code::FN2 || ch == code::FN3 {
                self.push_aval(ch);
                if self.eci[*i] {
                    for v in self.eci_abc(*i) {
                        self.push(v);
                    }
                    *i += 7;
                    return;
                }
                if ch == code::FN3 && *i != self.segstart {
                    *i += 1;
                    self.mode = MODE_C;
                    self.inmac = 0;
                    self.segstart = *i;
                    self.segend = *i + self.until_end_seg[*i];
                    return;
                }
                *i += 1;
                return;
            }
            self.push_aval(ch);
            *i += 1;
            return;
        }
        if self.binary[*i] {
            if self.datum_a[*i + 1] {
                if self.msg[*i] < 160 {
                    let a = aval(self.msg[*i] - 128);
                    self.push_aval(code::BSA);
                    self.push(a);
                } else {
                    let b = bval(self.msg[*i] - 128);
                    self.push_aval(code::BSB);
                    self.push(b);
                }
                *i += 1;
                return;
            }
            self.push_aval(code::BIN);
            self.mode = MODE_BIN;
            return;
        }
        let n = self.ahead_b[*i];
        if n > 6 {
            self.push_aval(code::LAB);
            self.mode = MODE_B;
            return;
        }
        let shift_codes = [
            code::SFB,
            code::SB2,
            code::SB3,
            code::SB4,
            code::SB5,
            code::SB6,
        ];
        self.push_aval(shift_codes[n - 1]);
        for _ in 0..n {
            if self.msg[*i] == 13 {
                self.push_bval(code::CRL);
                *i += 2;
            } else {
                let bv = bval(self.msg[*i]);
                self.push(bv);
                *i += 1;
            }
        }
    }

    fn enc_bin(&mut self, i: &mut usize, msglen: usize) {
        let n = self.try_c[*i];
        if n >= 2 {
            self.finalise_bin();
            if n > 7 {
                self.push(binval(code::TMC));
                self.mode = MODE_C;
                return;
            }
            let codes = [
                code::SC2,
                code::SC3,
                code::SC4,
                code::SC5,
                code::SC6,
                code::SC7,
            ];
            self.push(binval(codes[n - 2]));
            for _ in 0..n {
                if self.msg[*i] < 0 {
                    self.push_cval(self.msg[*i]);
                    *i += 1;
                } else {
                    self.push((self.msg[*i] - 48) * 10 + (self.msg[*i + 1] - 48));
                    *i += 2;
                }
            }
            return;
        }
        if self.eci[*i] && self.binary[*i + 7] {
            self.eci_bin(*i);
            *i += 7;
            if *i == msglen {
                self.finalise_bin();
            }
            return;
        }
        if self.msg[*i] >= 0 {
            let cond = self.binary[*i]
                || self.binary[*i + 1]
                || self.binary[*i + 2]
                || self.binary[*i + 3]
                || (self.eci[*i + 1] && self.binary[*i + 8]);
            if cond {
                self.add_to_bin(self.msg[*i]);
                *i += 1;
                if *i == msglen {
                    self.finalise_bin();
                }
                return;
            }
        }
        self.finalise_bin();
        if self.msg[*i] == code::FN3 && *i != self.segstart {
            self.push(binval(code::TMS));
            *i += 1;
            self.mode = MODE_C;
            self.inmac = 0;
            self.segstart = *i;
            self.segend = *i + self.until_end_seg[*i];
            return;
        }
        if self.ahead_a[*i] > self.ahead_b[*i] {
            self.push(binval(code::TMA));
            self.mode = MODE_A;
        } else {
            self.push(binval(code::TMB));
            self.mode = MODE_B;
        }
    }
}

fn clear_col(sym: &[u8], x: usize, rows: usize, columns: usize) -> bool {
    for k in (x & 1..rows).step_by(2) {
        if sym[x + k * columns] == 1 {
            return false;
        }
    }
    true
}

fn clear_row(sym: &[u8], y: usize, _rows: usize, columns: usize) -> bool {
    for k in (y & 1..columns).step_by(2) {
        if sym[y * columns + k] == 1 {
            return false;
        }
    }
    true
}

fn eval_symbol(sym: &[u8], rows: usize, columns: usize) -> i64 {
    let mut worst: i64 = 9_999_999;
    for (is_x, fl) in [(true, 0usize), (true, 1), (false, 0), (false, 1)] {
        let limit = if is_x { columns } else { rows };
        let mut sum: i64 = 0;
        let mut first: i64 = -1;
        let mut last: i64 = -1;
        for i in 0..limit {
            let (me, mj) = if is_x {
                (i, (rows - 1) * fl)
            } else {
                let old_mj = (columns - 1) * fl;
                (old_mj, i)
            };
            let idx = me + mj * columns;
            if sym[idx] == 1 {
                if first == -1 {
                    first = i as i64;
                }
                last = i as i64;
                sum += 1;
            }
        }
        let mult = if is_x { rows } else { columns } as i64;
        let val = (sum + last - first) * mult;
        if val < worst {
            worst = val;
        }
    }

    let mut pen: i64 = 0;
    if rows % 2 == 1 || rows <= 12 {
        let mut sum = 0i32;
        let mut p: i64 = 0;
        for x in 1..columns.saturating_sub(1) {
            if clear_col(sym, x, rows, columns) {
                sum += 1;
                p = if sum == 1 {
                    rows as i64
                } else {
                    p * rows as i64
                };
            } else {
                sum = 0;
                pen += p;
                p = 0;
            }
        }
        pen += p;
    }

    if rows % 2 == 0 || columns <= 12 {
        let mut sum = 0i32;
        let mut p: i64 = 0;
        for y in 1..rows.saturating_sub(1) {
            if clear_row(sym, y, rows, columns) {
                sum += 1;
                p = if sum == 1 {
                    columns as i64
                } else {
                    p * columns as i64
                };
            } else {
                sum = 0;
                pen += p;
                p = 0;
            }
        }
        pen += p;
    }

    // Padded by 2 blank modules on each side.
    let pw = columns + 4;
    let ph = rows + 4;
    let mut symp = vec![0u8; pw * ph];
    for y in 0..rows {
        for x in 0..columns {
            symp[(x + 2) + (y + 2) * pw] = sym[x + y * columns];
        }
    }
    let _ = ph;

    let mut vsum: i64 = 0;
    for y in 2..=(rows + 1) {
        let start_x = (y & 1) + 2;
        let mut x = start_x;
        while x <= columns + 1 {
            let at = |dx: isize, dy: isize| -> u8 {
                let xx = (x as isize + dx) as usize;
                let yy = (y as isize + dy) as usize;
                symp[xx + yy * pw]
            };
            if at(-1, -1) == 1 || at(1, -1) == 1 || at(-1, 1) == 1 || at(1, 1) == 1 {
                x += 2;
                continue;
            }
            if at(0, 0) == 0 {
                vsum += 1;
                x += 2;
                continue;
            }
            if at(-2, 0) == 1 || at(0, -2) == 1 || at(2, 0) == 1 || at(0, 2) == 1 {
                x += 2;
                continue;
            }
            vsum += 1;
            x += 2;
        }
    }

    if worst == 0 {
        -99999
    } else {
        worst - vsum * vsum - pen
    }
}

fn six_edges(rows: usize, columns: usize) -> [(usize, usize); 6] {
    if rows % 2 == 0 {
        [
            (columns - 1, rows - 2),
            (0, rows - 2),
            (columns - 2, rows - 1),
            (1, rows - 1),
            (columns - 1, 0),
            (0, 0),
        ]
    } else {
        [
            (columns - 2, 0),
            (columns - 2, rows - 1),
            (columns - 1, 1),
            (columns - 1, rows - 2),
            (0, 0),
            (0, rows - 1),
        ]
    }
}

fn build_rscws(mask: usize, cws: &[i32], nc: usize, nw: usize) -> Vec<i32> {
    let mv = DOT_MASKVALS[mask];
    let mut rscws: Vec<i32> = vec![mask as i32, mv, 0];
    for &c in cws {
        let ou = rscws.pop().unwrap();
        let ov = rscws.pop().unwrap();
        rscws.push((c + ou).rem_euclid(113));
        rscws.push(ov);
        rscws.push(ou + ov);
    }
    rscws.pop();
    rscws.pop();
    rscws.resize(rscws.len() + nc, 0);

    let step = nw / 112 + 1;
    for start in 0..step {
        let nd = (rscws.len() - nc - 1) as i32;
        let nd_data = (nd + 1 - start as i32 + step as i32 - 1).div_euclid(step as i32) as usize;
        let nw_block =
            (nw as i32 + 1 - start as i32 + step as i32 - 1).div_euclid(step as i32) as usize;
        let nc_block = nw_block - nd_data;
        let mut data = Vec::with_capacity(nd_data);
        for k in 0..nd_data {
            data.push(rscws[k * step + start]);
        }
        let coeffs = dot_rs_coeffs(nc_block);
        let lfsr = dot_rs_lfsr(&data, &coeffs, nc_block);
        for (j, &v) in lfsr.iter().enumerate() {
            let idx = (nd_data + j) * step + start;
            if idx < rscws.len() {
                rscws[idx] = v;
            }
        }
    }
    rscws
}

fn place_bits(
    bits: &[u8],
    outline: &[i8],
    rows: usize,
    columns: usize,
    sixedges: &[(usize, usize); 6],
) -> Vec<u8> {
    let mut pixs: Vec<u8> = outline
        .iter()
        .map(|&v| if v == -1 { 2 } else { v as u8 })
        .collect();
    let mut posx = 0usize;
    let mut posy = if rows % 2 == 0 { 0 } else { rows - 1 };

    for &b in &bits[..bits.len() - 6] {
        loop {
            if pixs[posx + posy * columns] == 2 {
                break;
            }
            if rows % 2 == 0 {
                posy += 1;
                if posy == rows {
                    posy = 0;
                    posx += 1;
                }
            } else {
                posx += 1;
                if posx == columns {
                    posx = 0;
                    posy = posy.wrapping_sub(1);
                    if posy >= rows {
                        posy = rows - 1;
                    }
                }
            }
        }
        pixs[posx + posy * columns] = b;
    }

    for (idx, &(ex, ey)) in sixedges.iter().enumerate() {
        pixs[ex + ey * columns] = bits[bits.len() - 6 + idx];
    }
    pixs
}

/// Intermediate artefacts exposed for differential testing against reference encoders.
#[doc(hidden)]
pub struct DotDebug {
    pub msg: Vec<i32>,
    pub cws: Vec<i32>,
    pub nd: usize,
    pub nc: usize,
    pub nw: usize,
    pub rembits: i32,
    pub rscws_by_mask: std::collections::BTreeMap<u8, Vec<i32>>,
}

/// Encodes a DotCode or GS1 DotCode symbol and returns structural metadata alongside `Symbol`.
pub fn encode_dotcode_symbol(
    sym: SymbologyId,
    text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<Symbol> {
    encode_dotcode_debug_internal(sym, text, opts).map(|(s, _)| s)
}

/// Debug entry returning stage codewords and ECC streams for differential tests.
#[doc(hidden)]
pub fn encode_dotcode_debug(
    sym: SymbologyId,
    text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<(Symbol, DotDebug)> {
    encode_dotcode_debug_internal(sym, text, opts)
}

fn encode_dotcode_debug_internal(
    sym: SymbologyId,
    text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<(Symbol, DotDebug)> {
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if text.len() > 2000 {
        return Err(EncodeError::capacity(
            "dotcode",
            text.len(),
            2000,
            "The input data is too long",
        ));
    }
    let is_gs1 = sym == SymbologyId::Gs1DotCode;

    let rows_req: i32 = opts.rows.map(|r| r as i32).unwrap_or(-1);
    let cols_req: i32 = opts.columns.map(|c| c as i32).unwrap_or(-1);
    if rows_req != -1 && !(5..=200).contains(&rows_req) {
        return Err(EncodeError::param(
            "rows",
            rows_req.to_string(),
            "DotCode rows must be from 5 to 200",
        ));
    }
    if cols_req != -1 && !(5..=200).contains(&cols_req) {
        return Err(EncodeError::param(
            "columns",
            cols_req.to_string(),
            "DotCode columns must be from 5 to 200",
        ));
    }
    if rows_req != -1 && cols_req != -1 && (rows_req + cols_req) % 2 != 1 {
        return Err(EncodeError::param(
            "rows",
            format!("{rows_req}+{cols_req}"),
            "Sum of rows and columns must be odd",
        ));
    }

    let forced_mask: Option<usize> = match opts.mask {
        Some(m) if m <= 3 => Some(usize::from(m)),
        Some(m) => {
            return Err(EncodeError::param(
                "mask",
                m.to_string(),
                "Valid DotCode mask values are 0 to 3",
            ));
        }
        None => None,
    };

    let mut ratio: f64 = opts.ratio.unwrap_or(-1.0);
    if ratio != -1.0 && ratio <= 0.0 {
        return Err(EncodeError::param(
            "ratio",
            ratio.to_string(),
            "The ratio must be greater than 0",
        ));
    }
    if ratio == -1.0 && rows_req == -1 && cols_req == -1 {
        ratio = 1.5;
    }

    let fast = opts.fast.unwrap_or(false);
    let (parse, parsefnc) = if is_gs1 {
        (false, true)
    } else {
        (opts.parse.unwrap_or(false), opts.parsefnc.unwrap_or(false))
    };

    let raw_msg = if is_gs1 {
        gs1_dot_input(text)?
    } else {
        parse_dot_input(text.as_bytes(), parse, parsefnc, true)?
    };
    // Expand internal ECI markers (`<= -1_000_000`) into FNC2 plus six decimal digits.
    let mut msg: Vec<i32> = Vec::with_capacity(raw_msg.len());
    for v in raw_msg {
        if v <= -1_000_000 {
            let n = -1_000_000 - v;
            msg.push(code::FN2);
            for d in format!("{n:06}").bytes() {
                msg.push(i32::from(d));
            }
        } else {
            msg.push(v);
        }
    }
    let msglen = msg.len();

    // Prepend structured append / macro state logic and encode high-level codewords.
    let mut enc = Encoder::new(&msg);
    let mut i = 0usize;
    while i < msglen {
        if enc.inmac != 0 {
            if enc.inmac != code::MAC && i == enc.segend.saturating_sub(2) {
                i += 2;
                if i >= msglen {
                    break;
                }
            }
            if enc.inmac == code::MAC && i == enc.segend.saturating_sub(1) {
                i += 1;
                if i >= msglen {
                    break;
                }
            }
        }
        let mode = enc.mode;
        match mode {
            MODE_A => enc.enc_a(&mut i),
            MODE_B => enc.enc_b(&mut i),
            MODE_C => enc.enc_c(&mut i, msglen),
            MODE_BIN => enc.enc_bin(&mut i, msglen),
            _ => unreachable!(),
        }
    }
    let mut cws = enc.cws.clone();

    let nd_orig = cws.len() as i32;
    let minarea = ((nd_orig + 3 + (nd_orig / 2)) * 9 + 2) * 2;
    let rows: usize;
    let columns: usize;
    if ratio != -1.0 {
        let hgt = (minarea as f64 / ratio).sqrt();
        let wid = (minarea as f64 * ratio).sqrt();
        let mut h = hgt as i32; // PostScript cvi truncates toward zero
        let mut w = wid as i32;
        if (h + w) % 2 == 1 {
            if h * w < minarea {
                h += 1;
                w += 1;
            }
        } else if hgt * (w as f64) < wid * (h as f64) {
            w += 1;
            if h * w < minarea {
                w -= 1;
                h += 1;
                if h * w < minarea {
                    w += 2;
                }
            }
        } else {
            h += 1;
            if h * w < minarea {
                h -= 1;
                w += 1;
                if h * w < minarea {
                    h += 2;
                }
            }
        }
        rows = h as usize;
        columns = w as usize;
    } else if rows_req != -1 && cols_req == -1 {
        // Fixed height given.
        let mut c = (minarea + rows_req - 1) / rows_req;
        if (c + rows_req) % 2 == 0 {
            c += 1;
        }
        if c < 5 {
            c = 5 + rows_req % 2;
        }
        columns = c as usize;
        rows = rows_req as usize;
    } else if cols_req != -1 && rows_req == -1 {
        // Fixed width given.
        let mut r = (minarea + cols_req - 1) / cols_req;
        if (r + cols_req) % 2 == 0 {
            r += 1;
        }
        if r < 5 {
            r = 5 + cols_req % 2;
        }
        rows = r as usize;
        columns = cols_req as usize;
    } else {
        // Both rows and columns explicitly given and parity already validated.
        rows = rows_req as usize;
        columns = cols_req as usize;
    }

    let ndots = (rows * columns) / 2;
    let mut nd = cws.len();
    loop {
        let next_nd = nd + 1;
        let m = (next_nd + next_nd / 2 + 3) * 9 + 2;
        if m > ndots {
            break;
        }
        nd += 1;
    }
    let nc = (nd / 2) + 3;
    let nw = nd + nc;
    let rembits = ndots as i32 - (nw as i32 * 9 + 2);
    if nd > cws.len() {
        let first_pad = if enc.mode == MODE_BIN { 109 } else { 106 };
        let pad_count = nd - cws.len();
        if pad_count >= 1 {
            cws.push(first_pad);
            for _ in 1..pad_count {
                cws.push(106);
            }
        }
    }

    if nw * 9 > ndots.saturating_sub(2) {
        return Err(EncodeError::capacity(
            sym.name(),
            nw * 9,
            ndots.saturating_sub(2),
            "Maximum length exceeded for the requested DotCode dimensions",
        ));
    }

    let sixedges = six_edges(rows, columns);
    let mut outline = vec![0i8; rows * columns];
    for y in 0..rows {
        for x in 0..columns {
            outline[x + y * columns] = ((x + y) % 2) as i8 - 1;
        }
    }
    for &(ex, ey) in &sixedges {
        outline[ex + ey * columns] = 1;
    }

    let step = nw / 112 + 1;
    let _ = step;

    let masks: Vec<usize> = match forced_mask {
        Some(m) => vec![m],
        None if fast => vec![3, 2, 1, 0],
        None => vec![0, 1, 2, 3],
    };
    let mut litmasks: Vec<Vec<u8>> = vec![Vec::new(); 4];
    let mut bestscore: i64 = -99_999_999;
    let mut bestsym: Vec<u8> = Vec::new();
    let mut rscws_by_mask = std::collections::BTreeMap::new();
    let mut chosen_mask: u8 = forced_mask.unwrap_or(0) as u8;
    let area_half = (rows * columns / 2) as i64;

    for &m in &masks {
        let rscws = build_rscws(m, &cws, nc, nw);
        rscws_by_mask.insert(m as u8, rscws.clone());

        let mut bits: Vec<u8> = Vec::with_capacity(ndots);
        let mb = DOT_MASKBITS[m];
        bits.push((mb >> 1) & 1);
        bits.push(mb & 1);
        for &v in rscws.iter().take(nw + 1).skip(1) {
            let enc_bits = DOT_ENCS[v as usize];
            for b in (0..9).rev() {
                bits.push(((enc_bits >> b) & 1) as u8);
            }
        }
        for _ in 0..rembits.max(0) {
            bits.push(1);
        }

        let pixs = place_bits(&bits, &outline, rows, columns, &sixedges);
        let score = eval_symbol(&pixs, rows, columns);
        let mut broke = false;
        if score > bestscore {
            bestsym = pixs.clone();
            bestscore = score;
            chosen_mask = m as u8;
            if fast && bestscore > area_half {
                broke = true;
            }
        }

        let mut litmask = pixs.clone();
        for &(ex, ey) in &sixedges {
            litmask[ex + ey * columns] = 1;
        }
        litmasks[m] = litmask.clone();
        if broke {
            break;
        }

        if fast {
            let lscore = eval_symbol(&litmask, rows, columns);
            if lscore > bestscore {
                bestsym = litmask.clone();
                bestscore = lscore;
                chosen_mask = m as u8;
                if bestscore > area_half {
                    break;
                }
            }
        }
    }

    let pixs = if !fast && bestscore <= area_half {
        let mut bs = -99_999_999i64;
        let mut best = bestsym;
        for &m in &masks {
            let litmask = &litmasks[m];
            let score = eval_symbol(litmask, rows, columns);
            if score > bs {
                bs = score;
                best = litmask.clone();
                chosen_mask = m as u8;
            }
        }
        best
    } else {
        bestsym
    };

    let dark: Vec<u8> = pixs.iter().map(|&v| u8::from(v != 0)).collect();
    let hri = if is_gs1 {
        let clean = text.trim_start_matches("\u{1d}");
        if clean.starts_with('(') {
            gs1::parse_ai_elements(clean)
                .map(|els| gs1::to_hri(&els))
                .unwrap_or_else(|_| text.to_string())
        } else {
            text.to_string()
        }
    } else {
        text.to_string()
    };

    let symbol = Symbol {
        symbology: sym,
        geometry: Geometry::Matrix {
            width: columns as u32,
            height: rows as u32,
            dark,
        },
        segments: Vec::new(),
        codewords: None,
        meta: SymbolMeta {
            symbology: sym,
            version: None,
            ec_level: None,
            mask: Some(chosen_mask),
            rows: Some(rows as u32),
            columns: Some(columns as u32),
            eci: None,
            symbology_identifier: sym.symbology_identifier().to_string(),
            hri,
            quiet_zone: sym.default_quiet_zone(),
        },
    };
    let debug = DotDebug {
        msg,
        cws,
        nd,
        nc,
        nw,
        rembits,
        rscws_by_mask,
    };
    Ok((symbol, debug))
}
