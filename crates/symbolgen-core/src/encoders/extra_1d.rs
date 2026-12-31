//! Additional 1D and postal symbologies required by SymbolGen test and simulation demos:
//! Code 11, Industrial 2 of 5, Matrix 2 of 5, Italian Code 32, USPS POSTNET, USPS PLANET,
//! USPS Intelligent Mail (OneCode), Royal Mail RM4SCC, KIX, and Australia Post 4-State.
//!
//! Encodings follow the symbology specifications and reproduce reference `sbs`/`bhs`/`bbs`
//! arrays bit-for-bit.

use crate::error::{EncodeError, EncodeResult};
use crate::model::{EncodeOptions, Geometry, Symbol, SymbolMeta, SymbologyId};
use crate::tables::postal::{
    AUSPOST_CHARS, AUSPOST_ENCS, C25_IATA, C25_INDUSTRIAL, C25_MATRIX, CODE11_ENCS, KIX_CHARS,
    KIX_ENCS, PLANET_ENCS, POSTNET_ENCS, ROYALMAIL_CHARS, ROYALMAIL_ENCS,
};

use super::maxicode::gf64_mul;

fn make_linear_symbol(sym: SymbologyId, runs: Vec<u16>, hri: String, quiet_zone: u32) -> Symbol {
    Symbol {
        symbology: sym,
        geometry: Geometry::Linear {
            runs,
            bar_heights: Vec::new(),
        },
        segments: Vec::new(),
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

fn make_postal_symbol(
    sym: SymbologyId,
    widths: Vec<f32>,
    bar_heights_in: Vec<f32>,
    bar_baselines_in: Vec<f32>,
    height_in: f32,
    hri: String,
) -> Symbol {
    Symbol {
        symbology: sym,
        geometry: Geometry::LinearVariable {
            widths,
            bar_heights_in,
            bar_baselines_in,
            height_in,
        },
        segments: Vec::new(),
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
            quiet_zone: 10,
        },
    }
}

fn check_digits_only<'a>(text: &'a str, symbology_name: &str) -> EncodeResult<&'a [u8]> {
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if text.len() > 500 {
        return Err(EncodeError::length(
            symbology_name,
            text.len(),
            "input length exceeds 500 characters",
        ));
    }
    let b = text.as_bytes();
    if !b.iter().all(|c| c.is_ascii_digit()) {
        return Err(EncodeError::payload(
            symbology_name,
            format!("{symbology_name} accepts numeric digits only"),
        ));
    }
    Ok(b)
}

fn standard_mod10_check(data: &[u8]) -> u8 {
    let n = data.len();
    let mut sum = 0u32;
    for (i, &d) in data.iter().enumerate() {
        let w = if (n - i) % 2 != 0 { 3 } else { 1 };
        sum += u32::from(d - b'0') * w;
    }
    ((10 - (sum % 10)) % 10) as u8
}

#[allow(dead_code)]
fn push_pattern_widths(sbs: &mut Vec<u16>, pat: &str) {
    for ch in pat.bytes() {
        sbs.push(u16::from(ch - b'0'));
    }
}

/// Encodes Code 11 (digits and dash, optional Mod-11 check digits).
pub fn encode_code11(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    const CHARS: &[u8] = b"0123456789-";
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if text.len() > 500 {
        return Err(EncodeError::length(
            "code11",
            text.len(),
            "input exceeds 500 characters",
        ));
    }
    let char_index = |c: u8| -> EncodeResult<usize> {
        CHARS.iter().position(|&x| x == c).ok_or_else(|| {
            EncodeError::character(
                "code11",
                c as char,
                0,
                "Code 11 accepts only digits 0-9 and hyphen '-'",
            )
        })
    };
    for &c in text.as_bytes() {
        char_index(c)?;
    }

    let include_check_opt = opts.include_check.unwrap_or(false);
    let validate_check = opts.validate_check.unwrap_or(false);
    let mut barlen = text.len();
    if validate_check {
        if barlen == 11 {
            return Err(EncodeError::length(
                "code11",
                barlen,
                "Code 11 cannot be 11 characters using check digits",
            ));
        }
        barlen -= if barlen <= 10 { 1 } else { 2 };
    }
    let numchecks = if include_check_opt || validate_check {
        if barlen >= 10 {
            2
        } else {
            1
        }
    } else {
        0
    };

    let mut checksum1 = 0u32;
    let mut checksum2 = 0u32;
    for i in 0..barlen {
        let idx = char_index(text.as_bytes()[i])? as u32;
        checksum1 += ((barlen - i - 1) % 10 + 1) as u32 * idx;
        checksum2 += ((barlen - i) % 9 + 1) as u32 * idx;
    }
    checksum1 %= 11;
    checksum2 = (checksum2 + checksum1) % 11;

    let data_bytes = &text.as_bytes()[..barlen];
    if validate_check {
        let orig = text.as_bytes();
        let ok = if numchecks == 1 {
            orig[barlen] == CHARS[checksum1 as usize]
        } else {
            orig[barlen] == CHARS[checksum1 as usize]
                && orig[barlen + 1] == CHARS[checksum2 as usize]
        };
        if !ok {
            return Err(EncodeError::payload(
                "code11",
                "incorrect Code 11 check digit(s) provided",
            ));
        }
    }
    let include_check = include_check_opt || validate_check;

    let mut pat = String::new();
    pat.push_str(CODE11_ENCS[11]); // start
    for &b in data_bytes {
        let idx = char_index(b)?;
        pat.push_str(CODE11_ENCS[idx]);
    }
    if include_check {
        if barlen >= 10 {
            pat.push_str(CODE11_ENCS[checksum1 as usize]);
            pat.push_str(CODE11_ENCS[checksum2 as usize]);
        } else {
            pat.push_str(CODE11_ENCS[checksum1 as usize]);
        }
    }
    pat.push_str(CODE11_ENCS[11]); // stop

    let runs: Vec<u16> = pat.bytes().map(|c| u16::from(c - b'0')).collect();
    let _ = numchecks;
    Ok(make_linear_symbol(
        SymbologyId::Code11,
        runs,
        text.to_string(),
        10,
    ))
}

/// Encodes Industrial (Standard) 2 of 5, IATA 2 of 5 or Matrix 2 of 5.
pub fn encode_code25_variant(
    sym: SymbologyId,
    text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<Symbol> {
    let symbology_name = sym.name();
    let data = check_digits_only(text, symbology_name)?;
    let encs: &[&str] = match sym {
        SymbologyId::Industrial2Of5 => &C25_INDUSTRIAL,
        SymbologyId::Iata2Of5 => &C25_IATA,
        SymbologyId::Matrix2Of5 => &C25_MATRIX,
        _ => unreachable!(),
    };
    let include_check_opt = opts.include_check.unwrap_or(false);
    let validate_check = opts.validate_check.unwrap_or(false);
    let barlen = data.len() - usize::from(validate_check);
    let checksum = standard_mod10_check(&data[..barlen]);
    if validate_check && data[barlen] - b'0' != checksum {
        return Err(EncodeError::payload(
            symbology_name,
            "incorrect Code 2 of 5 check digit provided",
        ));
    }
    let include_check = include_check_opt || validate_check;

    let mut pat = String::new();
    pat.push_str(encs[10]); // start
    for &d in &data[..barlen] {
        pat.push_str(encs[usize::from(d - b'0')]);
    }
    if include_check {
        pat.push_str(encs[usize::from(checksum)]);
    }
    pat.push_str(encs[11]); // stop

    let runs: Vec<u16> = pat.bytes().map(|c| u16::from(c - b'0')).collect();
    Ok(make_linear_symbol(sym, runs, text.to_string(), 10))
}

/// Encodes Italian Code 32 pharmaceutical barcode.
pub fn encode_code32(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    let bytes = check_digits_only(text, "code32")?;
    if bytes.len() != 8 && bytes.len() != 9 {
        return Err(EncodeError::length(
            "code32",
            bytes.len(),
            "Italian Code 32 must be 8 or 9 digits",
        ));
    }
    let mut sum_c32 = 0u32;
    for (i, &d) in bytes[..8].iter().enumerate() {
        let mut v = u32::from(d - b'0');
        if i % 2 != 0 {
            v *= 2;
            if v > 9 {
                v -= 9;
            }
        }
        sum_c32 += v;
    }
    let checksum = (sum_c32 % 10) as u8;
    if bytes.len() == 9 && bytes[8] - b'0' != checksum {
        return Err(EncodeError::payload(
            "code32",
            "incorrect Code 32 check digit provided",
        ));
    }

    let mut text10 = [0u8; 10];
    text10[..8].copy_from_slice(&bytes[..8]);
    text10[8] = b'0' + checksum;
    let num_val: u64 = std::str::from_utf8(&text10[..9])
        .unwrap()
        .parse::<u64>()
        .unwrap_or(0);

    // Convert decimal number to base-32 (`0-9A-V`) left-padded to 6 characters.
    let digits32 = b"0123456789ABCDEFGHIJKLMNOPQRSTUV";
    let mut base32 = [b'0'; 6];
    let mut rem = num_val;
    for slot in base32.iter_mut().rev() {
        *slot = digits32[(rem % 32) as usize];
        rem /= 32;
    }
    let mut code39_text = String::with_capacity(6);
    for &mut_c in &base32 {
        let mut ch = mut_c;
        for &th in b"AEIO" {
            if ch >= th {
                ch += 1;
            }
        }
        code39_text.push(ch as char);
    }

    let mut sym = super::linear::encode_code39(&code39_text, opts)?;
    sym.symbology = SymbologyId::Code32;
    sym.meta.symbology = SymbologyId::Code32;
    // Code 32 HRI is 'A' followed by the first 9 characters of text10 (8 digits + check digit).
    let mut hri = String::from("A");
    hri.push_str(std::str::from_utf8(&text10[..9]).unwrap());
    sym.meta.hri = hri;
    sym.meta.symbology_identifier = SymbologyId::Code32.symbology_identifier().to_string();
    Ok(sym)
}

fn bar_heights_from_digits(enc: &str, height: f32, den: f32) -> Vec<f32> {
    enc.bytes()
        .map(|b| f32::from(b - b'0') * height / den)
        .collect()
}

fn postal_sbs(n_bars: usize) -> Vec<f32> {
    let mut sbs = Vec::with_capacity(n_bars * 2);
    for _ in 1..n_bars {
        sbs.push(1.44);
        sbs.push(1.872);
    }
    sbs.push(1.44);
    sbs
}

fn four_state_metrics_royal(encoded: &[u8], height: f32) -> (Vec<f32>, Vec<f32>) {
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

/// Encodes USPS POSTNET or USPS PLANET barcodes.
pub fn encode_postnet_planet(
    sym: SymbologyId,
    text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<Symbol> {
    let symbology_name = sym.name();
    let is_postnet = sym == SymbologyId::Postnet;
    let data = check_digits_only(text, symbology_name)?;
    let validate_check = opts.validate_check.unwrap_or(false);
    let barlen = data.len() - usize::from(validate_check);
    let valid_len = if is_postnet {
        barlen == 5 || barlen == 9 || barlen == 11
    } else {
        barlen == 11 || barlen == 13
    };
    if !valid_len {
        return Err(EncodeError::length(
            symbology_name,
            barlen,
            if is_postnet {
                "POSTNET must be 5, 9 or 11 digits excluding check digit"
            } else {
                "PLANET must be 11 or 13 digits excluding check digit"
            },
        ));
    }
    let sum: u32 = data[..barlen].iter().map(|&b| u32::from(b - b'0')).sum();
    let checksum = ((10 - (sum % 10)) % 10) as usize;
    if validate_check && data[barlen] - b'0' != checksum as u8 {
        return Err(EncodeError::payload(
            symbology_name,
            "incorrect postal check digit provided",
        ));
    }

    let encs: &[&str] = if is_postnet {
        &POSTNET_ENCS
    } else {
        &PLANET_ENCS
    };
    let height = 0.125f32;
    let mut bhs: Vec<f32> = Vec::with_capacity(barlen * 5 + 7);
    bhs.extend(bar_heights_from_digits(encs[10], height, 5.0));
    for &d in &data[..barlen] {
        bhs.extend(bar_heights_from_digits(
            encs[usize::from(d - b'0')],
            height,
            5.0,
        ));
    }
    bhs.extend(bar_heights_from_digits(encs[checksum], height, 5.0));
    bhs.extend(bar_heights_from_digits(encs[11], height, 5.0));
    let n = bhs.len();
    let bbs = vec![0.0f32; n];
    Ok(make_postal_symbol(
        sym,
        postal_sbs(n),
        bhs,
        bbs,
        height,
        text.to_string(),
    ))
}

/// Encodes Royal Mail RM4SCC or KIX 4-state barcode.
pub fn encode_royalmail_kix(
    sym: SymbologyId,
    text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<Symbol> {
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if text.len() > 500 {
        return Err(EncodeError::length(
            sym.name(),
            text.len(),
            "input exceeds 500 characters",
        ));
    }
    let is_rm = sym == SymbologyId::RoyalMail;
    let chars: &str = if is_rm { ROYALMAIL_CHARS } else { KIX_CHARS };
    let encs: &[&str] = if is_rm { &ROYALMAIL_ENCS } else { &KIX_ENCS };
    let byte_chars: Vec<u8> = chars.bytes().collect();

    let lookup_idx = |c: u8| -> EncodeResult<usize> {
        byte_chars.iter().position(|&x| x == c).ok_or_else(|| {
            EncodeError::character(
                sym.name(),
                c as char,
                0,
                "only uppercase letters and digits are allowed",
            )
        })
    };
    for &b in text.as_bytes() {
        lookup_idx(b)?;
    }

    let validate_check = is_rm && opts.validate_check.unwrap_or(false);
    let barlen = text.len() - usize::from(validate_check);
    let mut encoded: Vec<u8> = Vec::new();
    let mut hri = text.to_string();
    if is_rm {
        let mut row_sum = 0usize;
        let mut col_sum = 0usize;
        for &b in &text.as_bytes()[..barlen] {
            let idx = lookup_idx(b)?;
            row_sum += idx / 6;
            col_sum += idx % 6;
        }
        let checksum = (row_sum % 6) * 6 + (col_sum % 6);
        if validate_check
            && byte_chars[lookup_idx(text.as_bytes()[barlen])?] != byte_chars[checksum]
        {
            return Err(EncodeError::payload(
                "royalmail",
                "incorrect RM4SCC check digit provided",
            ));
        }
        encoded.extend_from_slice(encs[36].as_bytes()); // start `2`
        for &b in &text.as_bytes()[..barlen] {
            let idx = lookup_idx(b)?;
            encoded.extend_from_slice(encs[idx].as_bytes());
        }
        encoded.extend_from_slice(encs[checksum].as_bytes());
        encoded.extend_from_slice(encs[37].as_bytes()); // stop `3`
    } else {
        for &b in text.as_bytes() {
            let idx = lookup_idx(b)?;
            encoded.extend_from_slice(encs[idx].as_bytes());
        }
    }

    let height = 0.175f32;
    let (bhs, bbs) = four_state_metrics_royal(&encoded, height);
    let n = bhs.len();
    let _ = &mut hri;
    Ok(make_postal_symbol(
        sym,
        postal_sbs(n),
        bhs,
        bbs,
        height,
        text.to_string(),
    ))
}

// --- USPS Intelligent Mail (OneCode) ---

fn normalize_dec(mut num: Vec<u64>, base: u64) -> Vec<u64> {
    for i in (1..num.len()).rev() {
        num[i - 1] += num[i] / base;
        num[i] %= base;
    }
    if num[0] >= base {
        // Convert num[0] into base `base` digits and prepend in most-significant-first order.
        let mut tmp = Vec::new();
        let mut v = num[0];
        while v > 0 {
            tmp.push(v % base);
            v /= base;
        }
        tmp.reverse();
        let mut new_num = tmp;
        new_num.extend_from_slice(&num[1..]);
        num = new_num;
    }
    let mut start = 0usize;
    while start < num.len() && num[start] == 0 {
        start += 1;
    }
    if start >= num.len() {
        vec![0]
    } else {
        num[start..].to_vec()
    }
}

fn bigadd(a0: Vec<u64>, b0: Vec<u64>) -> Vec<u64> {
    let offset = a0.len().abs_diff(b0.len());
    let (mut a, b) = if a0.len() >= b0.len() {
        (a0, b0)
    } else {
        (b0, a0)
    };
    for (i, &v) in b.iter().enumerate() {
        a[i + offset] += v;
    }
    a
}

fn vec_to_u128(v: &[u64]) -> u128 {
    let mut acc: u128 = 0;
    for &d in v {
        acc = acc * 10 + u128::from(d);
    }
    acc
}

use crate::tables::postal::{ONECODE_BARMAP, ONECODE_TAB213, ONECODE_TAB513};

/// Encodes USPS Intelligent Mail barcode (OneCode).
pub fn encode_onecode(text: &str) -> EncodeResult<Symbol> {
    let data = check_digits_only(text, "onecode")?;
    let barlen = data.len();
    if barlen != 20 && barlen != 25 && barlen != 29 && barlen != 31 {
        return Err(EncodeError::length(
            "onecode",
            barlen,
            "OneCode must be 20, 25, 29 or 31 digits",
        ));
    }
    let start_vals: Vec<u64> = match barlen {
        20 => vec![0],
        25 => vec![1],
        29 => vec![1, 0, 0, 0, 0, 1],
        31 => vec![1, 0, 0, 0, 1, 0, 0, 0, 0, 1],
        _ => unreachable!(),
    };
    let tail20: Vec<u64> = data[20..barlen]
        .iter()
        .map(|&b| u64::from(b - b'0'))
        .collect();
    let mut binval = bigadd(start_vals, tail20);
    binval.push(u64::from(data[0] - b'0'));
    let scaled5: Vec<u64> = binval.iter().map(|&d| d * 5).collect();
    binval = normalize_dec(bigadd(scaled5, vec![u64::from(data[1] - b'0')]), 10);
    for &b in &data[2..20] {
        binval.push(u64::from(b - b'0'));
    }

    let value: u128 = vec_to_u128(&binval);
    let mut vbytes = value;
    let mut bytes = [0u8; 13];
    for i in (0..13).rev() {
        bytes[i] = (vbytes % 256) as u8;
        vbytes /= 256;
    }

    // 11-bit FCS CRC.
    let mut fcs: u32 = 2047;
    let mut dat: u32 = u32::from(bytes[0]) << 5;
    for _ in 0..6 {
        let mut nf = fcs << 1;
        if (fcs ^ dat) & 1024 != 0 {
            nf ^= 3893;
        }
        fcs = nf & 2047;
        dat <<= 1;
    }
    for &b in bytes.iter().skip(1) {
        dat = u32::from(b) << 3;
        for _ in 0..8 {
            let mut nf = fcs << 1;
            if (fcs ^ dat) & 1024 != 0 {
                nf ^= 3893;
            }
            fcs = nf & 2047;
            dat <<= 1;
        }
    }

    let mut codewords = [0u64; 10];
    let mut vrem = value;
    for i in (0..10).rev() {
        let b: u64 = if i == 9 { 636 } else { 1365 };
        codewords[i] = (vrem % u128::from(b)) as u64;
        vrem /= u128::from(b);
    }
    codewords[9] *= 2;
    if fcs & 1024 != 0 {
        codewords[0] += 659;
    }

    let mut chars = [0u32; 10];
    for i in 0..10 {
        let cw = codewords[i] as usize;
        chars[i] = if cw <= 1286 {
            u32::from(ONECODE_TAB513[cw])
        } else {
            u32::from(ONECODE_TAB213[cw - 1287])
        };
    }
    for i in 0..10 {
        if (1u32 << i) & fcs != 0 {
            chars[i] ^= 8191;
        }
    }

    let height = 0.15f32;
    let mut bhs = Vec::with_capacity(65);
    let mut bbs = Vec::with_capacity(65);
    for i in 0..65 {
        let a_char = ONECODE_BARMAP[i * 4] as usize;
        let a_bit = ONECODE_BARMAP[i * 4 + 1];
        let b_char = ONECODE_BARMAP[i * 4 + 2] as usize;
        let b_bit = ONECODE_BARMAP[i * 4 + 3];
        let dec = (chars[a_char] & (1u32 << a_bit)) != 0;
        let asc = (chars[b_char] & (1u32 << b_bit)) != 0;
        let (bb, bh) = match (dec, asc) {
            (false, false) => (3.0 * height / 8.0, 2.0 * height / 8.0),
            (false, true) => (3.0 * height / 8.0, 5.0 * height / 8.0),
            (true, false) => (0.0, 5.0 * height / 8.0),
            (true, true) => (0.0, height),
        };
        bbs.push(bb);
        bhs.push(bh);
    }
    Ok(make_postal_symbol(
        SymbologyId::OneCode,
        postal_sbs(65),
        bhs,
        bbs,
        height,
        text.to_string(),
    ))
}

// --- Australia Post 4-State ---

fn auspost_gencoeffs() -> [u8; 5] {
    let mut poly = [1u8, 0, 0, 0, 0];
    for i in 1..=4u32 {
        let t = 1u8 << i;
        for j in (1..=i as usize).rev() {
            poly[j] = poly[j - 1] ^ gf64_mul(poly[j], t);
        }
        poly[0] = gf64_mul(poly[0], t);
    }
    poly
}

fn base4_chars(mut v: u32) -> Vec<u8> {
    let mut tmp = Vec::new();
    while v > 0 {
        tmp.push(b'0' + (v % 4) as u8);
        v /= 4;
    }
    if tmp.is_empty() {
        tmp.push(b'0');
    }
    tmp.reverse();
    tmp
}

fn append_pattern(target: &mut [u8], pos: usize, pat: &str) {
    for (k, b) in pat.bytes().enumerate() {
        if pos + k < target.len() {
            target[pos + k] = b;
        }
    }
}

/// Encodes Australia Post 4-State barcode.
pub fn encode_auspost(text: &str, _opts: &EncodeOptions) -> EncodeResult<Symbol> {
    let barlen = text.len();
    if barlen < 10 {
        return Err(EncodeError::length(
            "auspost",
            barlen,
            "Australia Post barcode must be at least 10 characters",
        ));
    }
    let bytes = text.as_bytes();
    let fcc = &text[..2];
    let enc_len = match fcc {
        "11" | "45" | "87" | "92" => 37usize,
        "59" => 52,
        "62" => 67,
        _ => {
            return Err(EncodeError::payload(
                "auspost",
                "FCC must be one of 11, 45, 59, 62, 87 or 92",
            ))
        }
    };
    if !bytes[2..10].iter().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::payload(
            "auspost",
            "DPID (positions 3-10) must be 8 numeric digits",
        ));
    }

    // Default customer info encoding is `character` (3 bars per character).
    let custinfo_len = barlen - 10;
    let ciflen = custinfo_len * 3;
    if 22 + ciflen > enc_len - 14 {
        return Err(EncodeError::capacity(
            "auspost",
            ciflen,
            enc_len - 36,
            "customer information message is too long",
        ));
    }

    let mut encstr = vec![b'0'; enc_len];
    append_pattern(&mut encstr, 0, AUSPOST_ENCS[74]); // start `13`
    for i in 0..2usize {
        let d = usize::from(bytes[i] - b'0');
        append_pattern(&mut encstr, i * 2 + 2, AUSPOST_ENCS[d + 64]);
    }
    for i in 2..10usize {
        let d = usize::from(bytes[i] - b'0');
        append_pattern(&mut encstr, i * 2 + 2, AUSPOST_ENCS[d + 64]);
    }
    let chars_list: Vec<u8> = AUSPOST_CHARS.bytes().collect();
    for i in 0..custinfo_len {
        let ch = bytes[i + 10];
        let indx = chars_list.iter().position(|&x| x == ch).ok_or_else(|| {
            EncodeError::character(
                "auspost",
                ch as char,
                i + 10,
                "invalid Australia Post customer information character",
            )
        })?;
        append_pattern(&mut encstr, i * 3 + 22, AUSPOST_ENCS[indx]);
    }

    let start_fill = 22 + ciflen;
    if enc_len >= 14 {
        let end_fill = enc_len - 14;
        for pos in start_fill..=end_fill {
            append_pattern(&mut encstr, pos, AUSPOST_ENCS[75]); // filler `3`
        }
    }

    let rs_len = (enc_len - 16) / 3 + 4;
    let mut rscodes = vec![0u32; rs_len];
    let mut i = 2usize;
    while i <= enc_len - 16 {
        let c0 = u32::from(encstr[i] - b'0');
        let c1 = u32::from(encstr[i + 1] - b'0');
        let c2 = u32::from(encstr[i + 2] - b'0');
        let idx = rs_len - (i - 2) / 3 - 1;
        rscodes[idx] = c0 * 16 + c1 * 4 + c2;
        i += 3;
    }

    let rspoly = auspost_gencoeffs();
    for idx_i in (0..=rs_len - 5).rev() {
        let feedback = rscodes[idx_i + 4] as u8;
        for j in 0..=4usize {
            let p = gf64_mul(rspoly[j], feedback);
            rscodes[idx_i + j] ^= u32::from(p);
        }
    }

    let mut checkcode = [b'0'; 12];
    for i_i in 0..4usize {
        let enc = base4_chars(rscodes[3 - i_i]);
        let off = i_i * 3 + (3 - enc.len());
        checkcode[off..off + enc.len()].copy_from_slice(&enc);
    }
    let cc_start = enc_len - 14;
    encstr[cc_start..cc_start + 12].copy_from_slice(&checkcode);
    append_pattern(&mut encstr, enc_len - 2, AUSPOST_ENCS[74]);

    let height = 0.175f32;
    let mut bhs = Vec::with_capacity(enc_len);
    let mut bbs = Vec::with_capacity(enc_len);
    for &e in &encstr {
        let (bb, bh) = match e {
            b'0' => (0.0, height),
            b'1' => (3.0 * height / 8.0, 5.0 * height / 8.0),
            b'2' => (0.0, 5.0 * height / 8.0),
            b'3' => (3.0 * height / 8.0, 2.0 * height / 8.0),
            _ => (0.0, height),
        };
        bbs.push(bb);
        bhs.push(bh);
    }
    let hri = text.to_string();
    Ok(make_postal_symbol(
        SymbologyId::AusPost,
        postal_sbs(enc_len),
        bhs,
        bbs,
        height,
        hri,
    ))
}
