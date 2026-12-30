// Portions of this file are adapted from Barcode Writer in Pure PostScript (BWIPP / bwip-js, MIT License).
// Copyright (c) 2004-2026 Terry Burton, Copyright (c) 2011-2026 Mark Warren.
// Licensed under the MIT License; see LICENSES/BWIPP-MIT.txt and NOTICE in the repository root.

//! GS1 DataBar Limited encoder (RSS Limited).

use crate::error::{EncodeError, EncodeResult};
use crate::model::{Geometry, Symbol, SymbolMeta, SymbologyId};

use super::databar_omni::get_rss_widths_pub as get_rss_widths;

const TAB267: [[i64; 8]; 7] = [
    [183063, 0, 17, 9, 6, 3, 6538, 28],
    [820063, 183064, 13, 13, 5, 4, 875, 728],
    [1000775, 820064, 9, 17, 3, 6, 28, 6454],
    [1491020, 1000776, 15, 11, 5, 4, 2415, 203],
    [1979844, 1491021, 11, 15, 4, 5, 203, 2408],
    [1996938, 1979845, 19, 7, 8, 1, 17094, 1],
    [2013570, 1996939, 7, 19, 1, 8, 1, 16632],
];

const CHECK_WEIGHTS: [i64; 28] = [
    1, 3, 9, 27, 81, 65, 17, 51, 64, 14, 42, 37, 22, 66, 20, 60, 2, 6, 18, 54, 73, 41, 34, 13, 39,
    28, 84, 74,
];

fn checkseq_table() -> Vec<i64> {
    let mut v = Vec::new();
    v.extend(0..=43);
    v.extend_from_slice(&[45, 52, 57]);
    v.extend(63..=66);
    v.extend(73..=79);
    v.push(82);
    v.extend(126..=130);
    v.push(132);
    v.extend(141..=146);
    v.extend(210..=217);
    v.push(220);
    v.extend(316..=320);
    v.extend_from_slice(&[322, 323, 326, 337]);
    debug_assert_eq!(v.len(), 89, "checkseq table must have 89 entries");
    v
}

#[allow(dead_code)]
struct GroupParams {
    te: i64,
    to: i64,
    mwe: i64,
    mwo: i64,
    ele: i64,
    elo: i64,
    gs: i64,
}

fn lookup_group(val: i64) -> GroupParams {
    for row in TAB267 {
        if val <= row[0] {
            let s = &row[1..8];
            return GroupParams {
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
    let last = TAB267[TAB267.len() - 1];
    GroupParams {
        te: last[7],
        to: last[6],
        mwe: last[5],
        mwo: last[4],
        ele: last[3],
        elo: last[2],
        gs: last[1],
    }
}

pub fn encode_databar_limited(
    text: &str,
    _opts: &crate::model::EncodeOptions,
) -> EncodeResult<Symbol> {
    let sym = SymbologyId::DataBarLimited;
    let trimmed = text.trim();
    let digits_str = if trimmed.starts_with("(01)") {
        trimmed[4..].to_string()
    } else {
        trimmed.to_string()
    };
    if !(digits_str.len() == 13 || digits_str.len() == 14)
        || !digits_str.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(EncodeError::length(
            sym.name(),
            digits_str.len(),
            "GS1 DataBar Limited must be 13 or 14 GTIN digits",
        ));
    }
    if !digits_str.starts_with('0') && !digits_str.starts_with('1') {
        return Err(EncodeError::payload(
            "databarlimited",
            "GS1 DataBar Limited GTIN must start with 0 or 1",
        ));
    }
    let digits: Vec<i64> = digits_str.bytes().map(|b| i64::from(b - b'0')).collect();
    let mut sum = 0i64;
    for i in 0..13 {
        let w = if i % 2 == 0 { 3 } else { 1 };
        sum += digits[i] * w;
    }
    let check = (10 - (sum % 10)) % 10;
    if digits.len() == 14 && digits[13] != check {
        return Err(EncodeError::BadCheckDigit {
            symbology: sym.name().into(),
            expected: check.to_string(),
            found: digits[13].to_string(),
        });
    }
    let mut full14 = digits.clone();
    if full14.len() == 13 {
        full14.push(check);
    }

    // Strip AI and check digit: first 13 GTIN digits.
    let mut binval: Vec<i64> = full14[..13].to_vec();
    for i in 0..12usize {
        binval[i + 1] += (binval[i] % 2_013_571) * 10;
        binval[i] /= 2_013_571;
    }
    let d2 = binval[12] % 2_013_571;
    binval[12] /= 2_013_571;

    let mut d1: i64 = 0;
    let mut leading_zero = true;
    for j in 0..=12usize {
        let q = binval[j];
        if q == 0 && leading_zero {
            continue;
        }
        leading_zero = false;
        d1 += q * 10i64.pow((12 - j) as u32);
    }

    let g1 = lookup_group(d1);
    let g2 = lookup_group(d2);

    let d1wo = get_rss_widths((d1 - g1.gs) / g1.te, g1.elo, g1.mwo, 7, false);
    let d1we = get_rss_widths((d1 - g1.gs) % g1.te, g1.ele, g1.mwe, 7, true);
    let d2wo = get_rss_widths((d2 - g2.gs) / g2.te, g2.elo, g2.mwo, 7, false);
    let d2we = get_rss_widths((d2 - g2.gs) % g2.te, g2.ele, g2.mwe, 7, true);

    let mut d1w = [0i64; 14];
    let mut d2w = [0i64; 14];
    for i in 0..7usize {
        d1w[i * 2] = d1wo[i];
        d1w[i * 2 + 1] = d1we[i];
        d2w[i * 2] = d2wo[i];
        d2w[i * 2 + 1] = d2we[i];
    }

    let mut widths = Vec::with_capacity(28);
    widths.extend_from_slice(&d1w);
    widths.extend_from_slice(&d2w);
    let mut checksum: i64 = 0;
    for i in 0..28usize {
        checksum += widths[i] * CHECK_WEIGHTS[i];
    }
    checksum %= 89;
    let seq = checkseq_table()[checksum as usize];

    let swidths = get_rss_widths(seq / 21, 8, 3, 6, false);
    let bwidths = get_rss_widths(seq % 21, 8, 3, 6, false);

    let mut checkwidths = vec![0i64; 14];
    checkwidths[12] = 1;
    checkwidths[13] = 1;
    for i in 0..6usize {
        checkwidths[i * 2] = swidths[i];
        checkwidths[i * 2 + 1] = bwidths[i];
    }

    let mut sbs: Vec<i64> = vec![0, 1, 1];
    sbs.extend_from_slice(&d1w);
    sbs.extend_from_slice(&checkwidths);
    sbs.extend_from_slice(&d2w);
    sbs.extend_from_slice(&[1, 1, 5, 0]);
    let runs: Vec<u16> = sbs.into_iter().map(|w| w as u16).collect();

    let hri_digits: String = full14.iter().map(|&d| char::from(b'0' + d as u8)).collect();

    Ok(Symbol {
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
            symbology_identifier: sym.symbology_identifier().into(),
            hri: format!("(01){}", hri_digits),
            quiet_zone: sym.default_quiet_zone(),
        },
    })
}
