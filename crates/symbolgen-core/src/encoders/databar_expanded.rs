// Portions of this file are adapted from Barcode Writer in Pure PostScript (BWIPP / bwip-js, MIT License).
// Copyright (c) 2004-2026 Terry Burton, Copyright (c) 2011-2026 Mark Warren.
// Licensed under the MIT License; see LICENSES/BWIPP-MIT.txt and NOTICE in the repository root.

//! GS1 DataBar Expanded and DataBar Expanded Stacked encoder.

use crate::error::{EncodeError, EncodeResult};
use crate::gs1;
use crate::model::{EncodeOptions, Geometry, Symbol, SymbolMeta, SymbologyId};
use crate::tables::databar_exp::{
    alpha_bits, iso646_bits, numeric_bits, CHECKWEIGHTS, FINDERSEQ, FINDERWIDTHS, TAB174,
};

const FILLPAT: [u8; 5] = [0, 0, 1, 0, 0];

use super::databar_omni::get_rss_widths_pub as get_rss_widths;

const FNC1: i32 = -1;
const LNUMERIC: i32 = -2;
const LALPHANUMERIC: i32 = -3;
const LISO646: i32 = -4;

const SEP_PAD: [u8; 4] = [0, 0, 0, 0];

#[derive(Debug, Clone)]
pub struct ExpDebug {
    pub method: String,
    pub segments: usize,
    pub barxmult: usize,
    pub cdf: Vec<u8>,
    pub vlf: Vec<u8>,
    pub pad: Vec<u8>,
    pub gpf_bits: Vec<u8>,
    pub binval: Vec<u8>,
    pub dx_flat: Vec<i64>,
    pub checksum: i64,
    pub cw: Vec<i64>,
    pub sbs: Vec<i64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Numeric,
    Alpha,
    Iso646,
}

fn bits_str_to_vec(s: &[u8]) -> Vec<u8> {
    s.iter().map(|&b| if b == b'1' { 1 } else { 0 }).collect()
}

fn push_bits(out: &mut Vec<u8>, value: u32, width: usize) {
    for b in (0..width).rev() {
        out.push(((value >> b) & 1) as u8);
    }
}

fn to_bin(value: u32, width: usize) -> Vec<u8> {
    let mut v = Vec::with_capacity(width);
    push_bits(&mut v, value, width);
    v
}

fn parse_num(s: &str) -> u32 {
    s.parse::<u32>().unwrap_or(0)
}

fn is_ndigits(s: &str, n: usize) -> bool {
    s.chars().count() == n && s.bytes().all(|b| b.is_ascii_digit())
}

/// Converts 12 decimal digits into four 3-digit chunks of 10 bits (40 bits total).
fn conv12to40(digits: &str) -> Vec<u8> {
    let chars: Vec<char> = digits.chars().collect();
    let mut out = Vec::with_capacity(40);
    for g in 0..4 {
        let mut v = 0u32;
        for k in 0..3 {
            v = v * 10 + (chars[g * 3 + k] as u32 - '0' as u32);
        }
        push_bits(&mut out, v, 10);
    }
    out
}

/// Converts 13 digits into 4-bit first digit plus conv12to40 remainder (44 bits).
fn conv13to44(digits: &str) -> Vec<u8> {
    let chars: Vec<char> = digits.chars().collect();
    let mut out = Vec::with_capacity(44);
    push_bits(&mut out, chars[0] as u32 - '0' as u32, 4);
    let rest: String = chars[1..13].iter().collect();
    out.extend(conv12to40(&rest));
    out
}

fn rembits(b: i64, segments: usize) -> i64 {
    let rounded = ((b as f64 / 12.0).ceil() as i64) * 12;
    let target_base = rounded.max(48);
    let mut target = target_base;
    let syms = target_base / 12;
    if syms % (segments as i64) == 1 {
        target = (syms + 1) * 12;
    }
    target - b
}

#[allow(dead_code)]
struct Group174 {
    te: i64,
    to: i64,
    mwe: i64,
    mwo: i64,
    ele: i64,
    elo: i64,
    gs: i64,
}

fn lookup_174(val: i64) -> Group174 {
    for row in TAB174 {
        if val <= row[0] {
            let s = &row[1..8];
            return Group174 {
                te: s[6],
                to: s[5],
                mwe: s[4],
                mwo: s[3],
                ele: s[2],
                elo: s[1],
                gs: s[0],
            };
        }
    }
    let last = TAB174[TAB174.len() - 1];
    Group174 {
        te: last[7],
        to: last[6],
        mwe: last[5],
        mwo: last[4],
        ele: last[3],
        elo: last[2],
        gs: last[1],
    }
}

fn pair_key(c0: i32, c1: i32) -> String {
    let b0 = if c0 == FNC1 { 94u8 } else { c0 as u8 };
    let b1 = if c1 == FNC1 { 94u8 } else { c1 as u8 };
    String::from_utf8(vec![b0, b1]).unwrap()
}

fn numeric_map_lookup(key_str: &str) -> Option<Vec<u8>> {
    numeric_bits(key_str).map(bits_str_to_vec)
}

fn encode_expanded_internal(
    text: &str,
    stacked: bool,
    opts: &EncodeOptions,
) -> EncodeResult<(Symbol, ExpDebug)> {
    let sym = if stacked {
        SymbologyId::DataBarExpandedStacked
    } else {
        SymbologyId::DataBarExpanded
    };

    // Validate segment count: even from 2 to 22; default 4 (stacked) or 22 (linear).
    let segments: usize = opts
        .extra
        .as_ref()
        .and_then(|m| m.get("segments").and_then(|v| v.as_u64()))
        .or_else(|| {
            if stacked {
                opts.columns.map(|c| c as u64)
            } else {
                None
            }
        })
        .map(|v| v as usize)
        .unwrap_or(if stacked { 4 } else { 22 });
    if !(2..=22).contains(&segments) || segments % 2 != 0 {
        return Err(EncodeError::param(
            "segments",
            segments.to_string(),
            "DataBar Expanded segment count must be even from 2 to 22",
        ));
    }
    let barxmult: usize = opts
        .extra
        .as_ref()
        .and_then(|m| m.get("barxmult").and_then(|v| v.as_u64()))
        .map(|v| v as usize)
        .unwrap_or(34);
    if stacked && barxmult < 34 {
        return Err(EncodeError::param(
            "barxmult",
            barxmult.to_string(),
            "GS1 DataBar Expanded Stacked requires barxmult >= 34",
        ));
    }

    let elements = gs1::parse_ai_elements(text)?;
    let mut ais: Vec<String> = elements.iter().map(|e| e.ai.clone()).collect();
    let mut vals: Vec<String> = elements.iter().map(|e| e.value.clone()).collect();
    let mut fncs: Vec<bool> = gs1::separator_flags(&elements);

    // Method selection (GS1 DataBar Expanded encoding methods per GS1 General Specifications).
    let (method, gpfallow): (String, bool) = 'select: {
        if ais.len() == 2 && ais[0] == "01" && is_ndigits(&vals[0], 14) && is_ndigits(&vals[1], 6) {
            let v0_starts9 = vals[0].starts_with('9');
            let v1: u32 = vals[1].parse().unwrap_or(u32::MAX);
            if ais[1] == "3103" && v0_starts9 && v1 <= 32767 {
                break 'select ("0100".into(), false);
            }
            if ais[1] == "3202" && v0_starts9 && v1 <= 9999 {
                break 'select ("0101".into(), false);
            }
            if ais[1] == "3203" && v0_starts9 && v1 <= 22767 {
                break 'select ("0101".into(), false);
            }
        }

        if ais.len() == 2 || ais.len() == 3 {
            let ai310x = ais
                .get(1)
                .is_some_and(|a| a.len() == 4 && (3100..=3109).any(|n| a == &n.to_string()));
            let ai320x = ais
                .get(1)
                .is_some_and(|a| a.len() == 4 && (3200..=3209).any(|n| a == &n.to_string()));
            let aibad = if ais.len() == 3 {
                !matches!(ais[2].as_str(), "11" | "13" | "15" | "17")
            } else {
                false
            };
            if ais[0] == "01" && (ai310x || ai320x) && !aibad {
                let v0_ok =
                    vals[0].len() == 14 && is_ndigits(&vals[0], 14) && vals[0].starts_with('9');
                if ais.len() == 3 && v0_ok && is_ndigits(&vals[1], 6) && is_ndigits(&vals[2], 6) {
                    let v1: u32 = vals[1].parse().unwrap_or(u32::MAX);
                    let date_chars: Vec<char> = vals[2].chars().collect();
                    let month: u32 = date_chars[2..4]
                        .iter()
                        .collect::<String>()
                        .parse()
                        .unwrap_or(0);
                    let day: u32 = date_chars[4..6]
                        .iter()
                        .collect::<String>()
                        .parse()
                        .unwrap_or(0);
                    if v1 <= 99999 && (1..=12).contains(&month) && day <= 31 {
                        let date_codes = ["11", "13", "15", "17"];
                        if let Some(di) = date_codes.iter().position(|&d| ais[2] == d) {
                            let table = [
                                ["0111000", "0111001"],
                                ["0111010", "0111011"],
                                ["0111100", "0111101"],
                                ["0111110", "0111111"],
                            ];
                            let m = if ai310x { table[di][0] } else { table[di][1] };
                            break 'select (m.to_string(), false);
                        }
                    }
                } else if ais.len() == 2 && v0_ok && is_ndigits(&vals[1], 6) {
                    let v1: u32 = vals[1].parse().unwrap_or(u32::MAX);
                    if v1 <= 99999 {
                        if ai310x {
                            break 'select ("0111000".into(), false);
                        } else {
                            break 'select ("0111001".into(), false);
                        }
                    }
                }
            }
        }

        if ais.len() >= 2 {
            let ai392x = (3920..=3923).any(|n| ais[1] == n.to_string());
            if ais[0] == "01" && ai392x && is_ndigits(&vals[0], 14) && vals[0].starts_with('9') {
                break 'select ("01100".into(), true);
            }
        }

        if ais.len() >= 2 {
            let ai393x = (3930..=3933).any(|n| ais[1] == n.to_string());
            if ais[0] == "01" && ai393x && is_ndigits(&vals[0], 14) && vals[0].starts_with('9') {
                let v1_chars: Vec<char> = vals[1].chars().collect();
                if v1_chars.len() >= 3 && v1_chars[..3].iter().all(|c| c.is_ascii_digit()) {
                    break 'select ("01101".into(), true);
                }
            }
        }

        if ais[0] == "01" && is_ndigits(&vals[0], 14) {
            break 'select ("1".into(), true);
        }
        break 'select ("00".into(), true);
    };

    // Compute fixed-length compressed data field (cdf) and remaining ais/vals/fncs and initial gpf prefix.
    let mut cdf: Vec<u8> = Vec::new();
    let mut gpf_prefix: Vec<i32> = Vec::new();

    if method == "00" {
        cdf = Vec::new();
    } else if method == "1" {
        cdf = conv13to44(&vals[0].chars().take(13).collect::<String>());
        ais = ais[1..].to_vec();
        vals = vals[1..].to_vec();
        fncs = fncs[1..].to_vec();
    } else if method == "0100" {
        cdf = conv12to40(&vals[0].chars().skip(1).take(12).collect::<String>());
        cdf.extend(to_bin(parse_num(&vals[1]), 15));
        ais.clear();
        vals.clear();
        fncs.clear();
    } else if method == "0101" {
        cdf = conv12to40(&vals[0].chars().skip(1).take(12).collect::<String>());
        let v1 = parse_num(&vals[1]);
        let encoded_val = if ais[1] == "3202" { v1 } else { v1 + 10000 };
        cdf.extend(to_bin(encoded_val, 15));
        ais.clear();
        vals.clear();
        fncs.clear();
    } else if method.len() == 7 {
        cdf = conv12to40(&vals[0].chars().skip(1).take(12).collect::<String>());
        let ai_char = ais[1].chars().nth(3).unwrap();
        let v_sub: String = vals[1].chars().skip(1).take(5).collect();
        let six_str = format!("{}{}", ai_char, v_sub);
        cdf.extend(to_bin(parse_num(&six_str), 20));
        let date_val: u32 = if ais.len() == 3 {
            let vc: Vec<char> = vals[2].chars().collect();
            let year: u32 = vc[0..2].iter().collect::<String>().parse().unwrap_or(0);
            let month: u32 = vc[2..4].iter().collect::<String>().parse().unwrap_or(1);
            let day: u32 = vc[4..6].iter().collect::<String>().parse().unwrap_or(0);
            year * 384 + (month.wrapping_sub(1)) * 32 + day
        } else {
            38400
        };
        cdf.extend(to_bin(date_val, 16));
        ais.clear();
        vals.clear();
        fncs.clear();
    } else if method == "01100" {
        cdf = conv12to40(&vals[0].chars().skip(1).take(12).collect::<String>());
        let digit3 = ais[1].chars().nth(3).unwrap().to_string();
        cdf.extend(to_bin(parse_num(&digit3), 2));
        for b in vals[1].bytes() {
            gpf_prefix.push(i32::from(b));
        }
        if ais.len() > 2 {
            gpf_prefix.push(FNC1);
        }
        ais = ais[2..].to_vec();
        vals = vals[2..].to_vec();
        fncs = fncs[2..].to_vec();
    } else if method == "01101" {
        cdf = conv12to40(&vals[0].chars().skip(1).take(12).collect::<String>());
        let digit3 = ais[1].chars().nth(3).unwrap().to_string();
        cdf.extend(to_bin(parse_num(&digit3), 2));
        cdf.extend(to_bin(
            parse_num(&vals[1].chars().take(3).collect::<String>()),
            10,
        ));
        let rest: String = vals[1].chars().skip(3).collect();
        for b in rest.bytes() {
            gpf_prefix.push(i32::from(b));
        }
        if ais.len() > 2 {
            gpf_prefix.push(FNC1);
        }
        ais = ais[2..].to_vec();
        vals = vals[2..].to_vec();
        fncs = fncs[2..].to_vec();
    }

    let mut vlf: Vec<u8> = if gpfallow { vec![0, 0] } else { Vec::new() };

    // Build general purpose field character-code sequence (ASCII codes plus FNC1 = -1).
    let mut gpf: Vec<i32> = Vec::new();
    for &c in &gpf_prefix {
        gpf.push(c);
    }
    for i in 0..ais.len() {
        for b in ais[i].bytes() {
            gpf.push(i32::from(b));
        }
        for b in vals[i].bytes() {
            gpf.push(i32::from(b));
        }
        if i + 1 < ais.len() && fncs[i] {
            gpf.push(FNC1);
        }
    }

    // Validate all gpf characters belong to ISO/IEC 646 alphabet map.
    for &c in &gpf {
        if iso646_bits(c).is_none() {
            return Err(EncodeError::payload(
                sym.name(),
                format!("GS1 DataBar Expanded can only encode ISO/IEC 646 characters (invalid code {c})"),
            ));
        }
    }

    // Precompute lookahead run lengths.
    let len = gpf.len();
    let mut numericruns = vec![0i64; len + 2];
    numericruns[len + 1] = -1;
    let mut alphanumericruns = vec![0i64; len + 2];
    let mut nextiso646only = vec![0i64; len + 2];
    if len > 0 {
        nextiso646only[len] = 9999;
    }

    for i in (0..len).rev() {
        let b1 = if i < len.saturating_sub(1) {
            if gpf[i + 1] == FNC1 {
                94u8
            } else {
                gpf[i + 1] as u8
            }
        } else {
            b'0'
        };
        let b0 = if gpf[i] == FNC1 { 94u8 } else { gpf[i] as u8 };
        let key_str = String::from_utf8(vec![b0, b1]).unwrap();
        if numeric_bits(&key_str).is_some() {
            numericruns[i] = numericruns[i + 2] + 2;
        } else {
            numericruns[i] = 0;
        }
        let c = gpf[i];
        if alpha_bits(c).is_some() {
            alphanumericruns[i] = alphanumericruns[i + 1] + 1;
        } else {
            alphanumericruns[i] = 0;
        }
        if iso646_bits(c).is_some() && alpha_bits(c).is_none() {
            nextiso646only[i] = 0;
        } else {
            nextiso646only[i] = nextiso646only[i + 1] + 1;
        }
    }

    // GPF bit encoder state machine.
    let mut out_bits: Vec<u8> = Vec::with_capacity(252);
    let mut i = 0usize;
    let mut mode = Mode::Numeric;
    let mut outer_guard = 0usize;

    let emit_map_bits = |bits: &[u8], out: &mut Vec<u8>| -> EncodeResult<()> {
        if out.len() + bits.len() >= 252 {
            return Err(EncodeError::capacity(
                "databarexpanded",
                out.len() + bits.len(),
                251,
                "DataBar Expanded maximum bit length exceeded",
            ));
        }
        out.extend(bits_str_to_vec(bits));
        Ok(())
    };
    let numeric_str_bits = |key: &str, out: &mut Vec<u8>| -> EncodeResult<()> {
        let b = numeric_bits(key).ok_or_else(|| {
            EncodeError::payload(
                "databarexpanded",
                format!("missing numeric encoding entry for key {key}"),
            )
        })?;
        emit_map_bits(b, out)
    };
    let alpha_str_bits = |key: i32, out: &mut Vec<u8>| -> EncodeResult<()> {
        let b = alpha_bits(key).ok_or_else(|| {
            EncodeError::payload(
                "databarexpanded",
                format!("missing alphanumeric entry {key}"),
            )
        })?;
        emit_map_bits(b, out)
    };
    let iso_str_bits = |key: i32, out: &mut Vec<u8>| -> EncodeResult<()> {
        let b = iso646_bits(key).ok_or_else(|| {
            EncodeError::payload("databarexpanded", format!("missing iso646 entry {key}"))
        })?;
        emit_map_bits(b, out)
    };

    while i != gpf.len() {
        outer_guard += 1;
        if outer_guard > (gpf.len() + 4) * 4 {
            return Err(EncodeError::payload(
                "databarexpanded",
                "GPF encoder state machine failed to converge",
            ));
        }
        match mode {
            Mode::Numeric => {
                if i + 1 < gpf.len() {
                    let key = pair_key(gpf[i], gpf[i + 1]);
                    if let Some(bits) = numeric_map_lookup(&key) {
                        if out_bits.len() + bits.len() >= 252 {
                            return Err(EncodeError::capacity(
                                "databarexpanded",
                                out_bits.len() + bits.len(),
                                251,
                                "maximum bit length exceeded",
                            ));
                        }
                        out_bits.extend(bits);
                        i += 2;
                        continue;
                    }
                    // Latch to alphanumeric via numeric table key "-3" (LALPHANUMERIC).
                    numeric_str_bits(&LALPHANUMERIC.to_string(), &mut out_bits)?;
                    mode = Mode::Alpha;
                    continue;
                } else {
                    let c = gpf[i];
                    if !(48..=57).contains(&c) {
                        numeric_str_bits(&LALPHANUMERIC.to_string(), &mut out_bits)?;
                        mode = Mode::Alpha;
                        continue;
                    }
                    let used_before = 13
                        + method.len() as i64
                        + vlf.len() as i64
                        + cdf.len() as i64
                        + out_bits.len() as i64;
                    let rem = rembits(used_before, segments);
                    if (4..=6).contains(&rem) {
                        let mut arr = vec![0u8; rem as usize];
                        let four = to_bin((c - 47) as u32, 4);
                        arr[0..4].copy_from_slice(&four);
                        if out_bits.len() + arr.len() >= 252 {
                            return Err(EncodeError::capacity(
                                "databarexpanded",
                                out_bits.len() + arr.len(),
                                251,
                                "maximum bit length exceeded",
                            ));
                        }
                        out_bits.extend(arr);
                        i += 1;
                        continue;
                    } else {
                        // C1 + FNC1 pair key `[c, 94]`.
                        let key = pair_key(c, 94);
                        let bits = numeric_bits(&key).ok_or_else(|| {
                            EncodeError::payload("databarexpanded", "missing C1.FNC1 numeric pair")
                        })?;
                        emit_map_bits(bits, &mut out_bits)?;
                        i += 1;
                        continue;
                    }
                }
            }
            Mode::Alpha => {
                if gpf[i] == FNC1 {
                    alpha_str_bits(FNC1, &mut out_bits)?;
                    mode = Mode::Numeric;
                    i += 1;
                    continue;
                }
                let c = gpf[i];
                if iso646_bits(c).is_some() && alpha_bits(c).is_none() {
                    alpha_str_bits(LISO646, &mut out_bits)?;
                    mode = Mode::Iso646;
                    continue;
                }
                if numericruns[i] >= 6 {
                    alpha_str_bits(LNUMERIC, &mut out_bits)?;
                    mode = Mode::Numeric;
                    continue;
                }
                if numericruns[i] >= 4 && numericruns[i] + i as i64 == gpf.len() as i64 {
                    alpha_str_bits(LNUMERIC, &mut out_bits)?;
                    mode = Mode::Numeric;
                    continue;
                }
                alpha_str_bits(c, &mut out_bits)?;
                i += 1;
                continue;
            }
            Mode::Iso646 => {
                if gpf[i] == FNC1 {
                    iso_str_bits(FNC1, &mut out_bits)?;
                    mode = Mode::Numeric;
                    i += 1;
                    continue;
                }
                if numericruns[i] >= 4 && nextiso646only[i] >= 10 {
                    iso_str_bits(LNUMERIC, &mut out_bits)?;
                    mode = Mode::Numeric;
                    continue;
                }
                if alphanumericruns[i] >= 5 && nextiso646only[i] >= 10 {
                    iso_str_bits(LALPHANUMERIC, &mut out_bits)?;
                    mode = Mode::Alpha;
                    continue;
                }
                iso_str_bits(gpf[i], &mut out_bits)?;
                i += 1;
                continue;
            }
        }
    }

    let gpf_bits = out_bits;
    let before_pad =
        13 + method.len() as i64 + vlf.len() as i64 + cdf.len() as i64 + gpf_bits.len() as i64;
    let pad_len = rembits(before_pad, segments);
    if pad_len < 0 {
        return Err(EncodeError::payload(
            "databarexpanded",
            "negative pad length computed",
        ));
    }
    let mut pad = vec![0u8; pad_len as usize];
    if !vlf.is_empty() {
        let syms_count = (before_pad + pad_len) / 12;
        vlf[0] = (syms_count % 2) as u8;
        vlf[1] = if syms_count <= 14 { 0 } else { 1 };
    }

    if !pad.is_empty() {
        let plen = pad.len();
        let mut idx = 0usize;
        while idx < plen {
            let copy_len = (plen - idx).min(5);
            pad[idx..idx + copy_len].copy_from_slice(&FILLPAT[..copy_len]);
            idx += 5;
        }
        if mode == Mode::Numeric {
            let mut prefixed = vec![0u8, 0, 0, 0];
            prefixed.extend_from_slice(&pad);
            prefixed.truncate(plen);
            pad = prefixed;
        }
    }

    // Concatenate binary fields into 0/1 vector.
    let mut binval: Vec<u8> = Vec::with_capacity((before_pad + pad_len) as usize);
    binval.push(0); // linkage = false
    for ch in method.bytes() {
        binval.push(ch - b'0');
    }
    binval.extend_from_slice(&vlf);
    binval.extend_from_slice(&cdf);
    binval.extend_from_slice(&gpf_bits);
    binval.extend_from_slice(&pad);

    let datalen_data = binval.len() / 12;
    if datalen_data > 21 {
        return Err(EncodeError::capacity(
            "databarexpanded",
            datalen_data,
            21,
            "DataBar Expanded exceeds 22 symbol characters including check",
        ));
    }

    // Data symbol characters -> 8-width patterns.
    let mut dxw_data: Vec<Vec<i64>> = Vec::with_capacity(datalen_data);
    for x in 0..datalen_data {
        let slice = &binval[x * 12..x * 12 + 12];
        let mut d: i64 = 0;
        for (j, &b) in slice.iter().enumerate() {
            d += i64::from(b) * (1i64 << (11 - j));
        }
        let g = lookup_174(d);
        let dwo = get_rss_widths((d - g.gs) / g.te, g.elo, g.mwo, 4, true);
        let dwe = get_rss_widths((d - g.gs) % g.te, g.ele, g.mwe, 4, false);
        let mut dw = [0i64; 8];
        if x % 2 == 0 {
            for j in 0..4usize {
                dw[7 - j * 2] = dwo[j];
                dw[6 - j * 2] = dwe[j];
            }
        } else {
            for j in 0..4usize {
                dw[j * 2] = dwo[j];
                dw[j * 2 + 1] = dwe[j];
            }
        }
        dxw_data.push(dw.to_vec());
    }

    let seq = FINDERSEQ[(datalen_data - 2) / 2];
    let mut fxw: Vec<Vec<i64>> = Vec::with_capacity(seq.len());
    for &s in seq {
        fxw.push(FINDERWIDTHS[s].to_vec());
    }

    let mut cw_seq_flat: Vec<i64> = Vec::new();
    for &s in seq {
        let start = s * 16;
        cw_seq_flat.extend_from_slice(&CHECKWEIGHTS[start..start + 16]);
    }
    let checkweightseq: Vec<i64> = if cw_seq_flat.len() >= 8 {
        cw_seq_flat[8..].to_vec()
    } else {
        Vec::new()
    };

    let mut widths_flat: Vec<i64> = Vec::new();
    for w in &dxw_data {
        widths_flat.extend_from_slice(w);
    }
    let mut checksum: i64 = 0;
    for (i, &w) in widths_flat.iter().enumerate() {
        checksum += w * checkweightseq[i];
    }
    checksum = (checksum % 211) + ((datalen_data as i64) - 3) * 211;

    let cg = lookup_174(checksum);
    let cwo = get_rss_widths((checksum - cg.gs) / cg.te, cg.elo, cg.mwo, 4, true);
    let cwe = get_rss_widths((checksum - cg.gs) % cg.te, cg.ele, cg.mwe, 4, false);
    let mut cw = Vec::with_capacity(8);
    for j in 0..4usize {
        cw.push(cwo[j]);
        cw.push(cwe[j]);
    }

    // Prepend check character to dxw and update datalen.
    let mut dxw: Vec<Vec<i64>> = Vec::with_capacity(datalen_data + 1);
    dxw.push(cw.clone());
    dxw.extend(dxw_data);
    let datalen = dxw.len();

    let numrows = datalen.div_ceil(segments);
    let mut rows_runs: Vec<Vec<i64>> = Vec::with_capacity(numrows);
    for r in 0..numrows {
        let mut row: Vec<i64> = Vec::new();
        if segments % 4 != 0 && r % 2 == 1 {
            row.push(0);
        }
        row.push(1);
        row.push(1);
        for q in 0..segments {
            let pos = q + r * segments;
            if pos < datalen {
                row.extend_from_slice(&dxw[pos]);
                if pos % 2 == 0 {
                    row.extend_from_slice(&fxw[pos / 2]);
                }
            }
        }
        row.push(1);
        row.push(1);
        rows_runs.push(row);
    }

    let hri = text.to_string();
    let mut meta = SymbolMeta {
        symbology: sym,
        version: None,
        ec_level: None,
        mask: None,
        rows: None,
        columns: None,
        eci: None,
        symbology_identifier: sym.symbology_identifier().to_string(),
        hri,
        quiet_zone: sym.default_quiet_zone(),
    };

    if !stacked {
        let mut sbs: Vec<i64> = vec![0, 1, 1];
        for i in 0..datalen {
            sbs.extend_from_slice(&dxw[i]);
            if i % 2 == 0 {
                sbs.extend_from_slice(&fxw[i / 2]);
            }
        }
        sbs.extend_from_slice(&[1, 1]);
        let runs: Vec<u16> = sbs.iter().map(|&w| w as u16).collect();
        let dx_flat: Vec<i64> = dxw.iter().flat_map(|r| r.iter().copied()).collect();

        let debug = ExpDebug {
            method: method.clone(),
            segments,
            barxmult,
            cdf,
            vlf,
            pad,
            gpf_bits,
            binval,
            dx_flat,
            checksum,
            cw,
            sbs: sbs.clone(),
        };

        return Ok((
            Symbol {
                symbology: sym,
                geometry: Geometry::Linear {
                    runs,
                    bar_heights: Vec::new(),
                },
                segments: Vec::new(),
                codewords: None,
                meta,
            },
            debug,
        ));
    }

    // Expanded Stacked matrix construction.
    let mut rows_bits: Vec<Vec<u8>> = Vec::with_capacity(numrows);
    let mut seps: Vec<Vec<u8>> = Vec::with_capacity(numrows);
    for r in 0..numrows {
        let row = &rows_runs[r];
        let mut rb: Vec<u8> = Vec::new();
        let mut i = 0usize;
        while i < row.len() {
            rb.extend(std::iter::repeat_n(0u8, row[i] as usize));
            if i + 1 < row.len() {
                rb.extend(std::iter::repeat_n(1u8, row[i + 1] as usize));
            }
            i += 2;
        }
        let mut sep: Vec<u8> = rb.iter().map(|&b| 1 - b).collect();
        let mut finderpos: Vec<usize> = Vec::new();
        if rb.len() >= 32 {
            let limit = rb.len() - 13;
            let mut f = 19usize;
            while f <= limit {
                finderpos.push(f);
                f += 98;
            }
            let mut f2 = 68usize;
            while f2 <= limit {
                finderpos.push(f2);
                f2 += 98;
            }
        }
        for &fp in &finderpos {
            for ii in fp..=(fp + 14).min(rb.len().saturating_sub(1)) {
                if ii == 0 {
                    continue;
                }
                sep[ii] = if rb[ii] == 0 {
                    if rb[ii - 1] == 1 {
                        1
                    } else if sep[ii - 1] == 0 {
                        1
                    } else {
                        0
                    }
                } else {
                    0
                };
            }
        }
        if sep.len() >= 4 {
            sep[0..4].copy_from_slice(&SEP_PAD);
            let l = sep.len();
            sep[l - 4..l].copy_from_slice(&SEP_PAD);
        }

        if segments % 4 == 0 && r % 2 == 1 {
            let first_len = if !rows_bits.is_empty() {
                rows_bits[0].len()
            } else {
                rb.len()
            };
            if rows_runs[r].len() != rows_runs[0].len() && (finderpos.len() % 2 == 1) {
                // Check JS condition: compares row run-length lengths (`rows[r]` before bitmap conversion) for width check!
                let _ = first_len;
                rb.insert(0, 0);
                sep.insert(0, 0);
            } else {
                rb.reverse();
                sep.reverse();
            }
        }

        rows_bits.push(rb);
        seps.push(sep);
    }

    let pixx = rows_bits[0].len();
    let last = numrows - 1;
    let mut ext_last_row = vec![0u8; pixx];
    for (i, &b) in rows_bits[last].iter().enumerate().take(pixx) {
        ext_last_row[i] = b;
    }
    rows_bits[last] = ext_last_row;
    let mut ext_last_sep = vec![0u8; pixx];
    for (i, &b) in seps[last].iter().enumerate().take(pixx) {
        ext_last_sep[i] = b;
    }
    seps[last] = ext_last_sep;

    let mut mid_sep: Vec<u8> = Vec::with_capacity(pixx);
    for k in 0..(pixx / 2 + 1) {
        mid_sep.push(0);
        mid_sep.push(1);
        let _ = k;
    }
    mid_sep.truncate(pixx);
    mid_sep[0..4].copy_from_slice(&SEP_PAD);
    mid_sep[pixx - 4..pixx].copy_from_slice(&SEP_PAD);

    let mut logical_rows: Vec<Vec<u8>> = Vec::new();
    let mut row_heights: Vec<usize> = Vec::new();
    for r in 0..numrows {
        if r != 0 {
            logical_rows.push(seps[r].clone());
            row_heights.push(1);
        }
        logical_rows.push(rows_bits[r].clone());
        row_heights.push(barxmult);
        if r != numrows - 1 {
            logical_rows.push(seps[r].clone());
            row_heights.push(1);
            logical_rows.push(mid_sep.clone());
            row_heights.push(1);
        }
    }

    let total_h: usize = row_heights.iter().sum();
    let mut dark = Vec::with_capacity(pixx * total_h);
    for (row, &rh) in logical_rows.iter().zip(row_heights.iter()) {
        for _ in 0..rh {
            dark.extend_from_slice(row);
        }
    }
    meta.rows = Some(total_h as u32);
    meta.columns = Some(pixx as u32);

    let dx_flat: Vec<i64> = dxw.iter().flat_map(|r| r.iter().copied()).collect();
    let debug = ExpDebug {
        method,
        segments,
        barxmult,
        cdf,
        vlf,
        pad,
        gpf_bits,
        binval,
        dx_flat,
        checksum,
        cw,
        sbs: Vec::new(),
    };

    Ok((
        Symbol {
            symbology: sym,
            geometry: Geometry::Matrix {
                width: pixx as u32,
                height: total_h as u32,
                dark,
            },
            segments: Vec::new(),
            codewords: None,
            meta,
        },
        debug,
    ))
}

/// Encodes GS1 DataBar Expanded or Expanded Stacked into the unified `Symbol` model.
pub fn encode_databar_expanded_symbol(
    sym: SymbologyId,
    text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<Symbol> {
    let stacked = sym == SymbologyId::DataBarExpandedStacked;
    let (symbol, _) = encode_expanded_internal(text, stacked, opts)?;
    Ok(symbol)
}

/// Test helper exposing stage intermediates for differential testing against reference snapshots.
pub fn encode_databar_expanded_debug(
    text: &str,
    stacked: bool,
    opts: &EncodeOptions,
) -> EncodeResult<(Symbol, ExpDebug)> {
    encode_expanded_internal(text, stacked, opts)
}
