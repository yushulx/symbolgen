// Portions of this file are adapted from Barcode Writer in Pure PostScript (BWIPP / bwip-js, MIT License).
// Copyright (c) 2004-2026 Terry Burton, Copyright (c) 2011-2026 Mark Warren.
// Licensed under the MIT License; see LICENSES/BWIPP-MIT.txt and NOTICE in the repository root.

//! GS1 DataBar Omnidirectional, Truncated, Stacked and Stacked Omnidirectional encoder
//! (four layouts sharing the RSS-14 / GS1 DataBar Omnidirectional core algorithm).

use crate::error::{EncodeError, EncodeResult};
use crate::model::{Geometry, Segment, SegmentGroup, SegmentRole, Symbol, SymbolMeta, SymbologyId};

const TAB164: [[i64; 8]; 5] = [
    [160, 0, 12, 4, 8, 1, 161, 1],
    [960, 161, 10, 6, 6, 3, 80, 10],
    [2014, 961, 8, 8, 4, 5, 31, 34],
    [2714, 2015, 6, 10, 3, 6, 10, 70],
    [2840, 2715, 4, 12, 1, 8, 1, 126],
];

const TAB154: [[i64; 8]; 4] = [
    [335, 0, 5, 10, 2, 7, 4, 84],
    [1035, 336, 7, 8, 4, 5, 20, 35],
    [1515, 1036, 9, 6, 6, 3, 48, 10],
    [1596, 1516, 11, 4, 8, 1, 81, 1],
];

const CHECK_WEIGHTS: [i64; 33] = [
    1, 3, 9, 27, 2, 6, 18, 54, 58, 72, 24, 8, 29, 36, 12, 4, 74, 51, 17, 32, 37, 65, 48, 16, 64,
    34, 23, 69, 49, 68, 46, 59, 1,
];

const CHECK_WIDTHS: [i64; 45] = [
    3, 8, 2, 1, 1, 3, 5, 5, 1, 1, 3, 3, 7, 1, 1, 3, 1, 9, 1, 1, 2, 7, 4, 1, 1, 2, 5, 6, 1, 1, 2, 3,
    8, 1, 1, 1, 5, 7, 1, 1, 1, 3, 9, 1, 1,
];

const SEP_PAD: [u8; 4] = [0, 0, 0, 0];
const FINDER_SEP: [u8; 13] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0];
const F3_PAT: [u8; 13] = [1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 1, 1, 1];

/// Exact integer binomial coefficient C(n, r) with 0 for out-of-range arguments.
fn ncr(n: i64, r: i64) -> i64 {
    if r < 0 || n < 0 || n < r {
        return 0;
    }
    let k = r.min(n - r);
    let mut result: i128 = 1;
    for i in 1..=k {
        result = result * (n - k + i) as i128 / i as i128;
    }
    result as i64
}

/// Public alias used by sibling DataBar modules (DataBar Limited, DataBar Expanded).
pub fn get_rss_widths_pub(val_in: i64, nm_in: i64, mw: i64, el: usize, oe: bool) -> Vec<i64> {
    get_rss_widths(val_in, nm_in, mw, el, oe)
}

fn get_rss_widths(val_in: i64, nm_in: i64, mw: i64, el: usize, oe: bool) -> Vec<i64> {
    let mut out = vec![0i64; el];
    let mut mask: i64 = 0;
    let mut val = val_in;
    let mut nm = nm_in;
    for bar in 0..(el.saturating_sub(1)) {
        let mut ew: i64 = 1;
        mask |= 1i64 << bar;
        let mut sval: i64;
        let mut steps = 0usize;
        loop {
            steps += 1;
            if steps > 10_000 {
                panic!(
                    "get_rss_widths guard tripped: val={} nm={} mw={} bar={} ew={}",
                    val, nm, mw, bar, ew
                );
            }
            sval = ncr(nm - ew - 1, el as i64 - bar as i64 - 2);
            if oe && mask == 0 && (nm - ew - (el as i64) * 2 + (bar as i64) * 2) >= -2 {
                sval -= ncr(nm - ew - el as i64 + bar as i64, el as i64 - bar as i64 - 2);
            }
            if el as i64 - bar as i64 > 2 {
                let mut lval: i64 = 0;
                let start_u = nm - ew - el as i64 + bar as i64 + 2;
                let limit_u = mw + 1;
                if start_u >= limit_u {
                    for u in (limit_u..=start_u).rev() {
                        lval += ncr(nm - u - ew - 1, el as i64 - bar as i64 - 3);
                    }
                }
                sval -= lval * (el as i64 - bar as i64 - 1);
            } else if nm - ew > mw {
                sval -= 1;
            }
            val -= sval;
            if val < 0 {
                break;
            }
            ew += 1;
            mask &= !(1i64 << bar);
        }
        val += sval;
        nm -= ew;
        out[bar] = ew;
    }
    if el > 0 {
        out[el - 1] = nm;
    }
    out
}

struct GroupParams {
    te: i64,
    to: i64,
    mwe: i64,
    mwo: i64,
    ele: i64,
    elo: i64,
    gs: i64,
}

fn lookup_group(val: i64, table: &[[i64; 8]]) -> GroupParams {
    for row in table {
        if val <= row[0] {
            // Slice row[1..8] loaded onto stack; assignments pop in order te, to, mwe, mwo, ele, elo, gs.
            // Stack order from aload: [gs, elo, ele, mwo, mwe, to, te]? Verified via compiled JS:
            // _3C (last popped -> gs) corresponds to slice[0] (row[1]); _36 (first popped -> te) = slice[6] (row[7]).
            let slice = &row[1..8];
            return GroupParams {
                te: slice[6],
                to: slice[5],
                mwe: slice[4],
                mwo: slice[3],
                ele: slice[2],
                elo: slice[1],
                gs: slice[0],
            };
        }
    }
    let last = table[table.len() - 1];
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

pub enum DataBarRssFormat {
    Omni,
    Truncated,
    Stacked,
    StackedOmni,
}

/// Encodes GTIN in RSS-14 DataBar formats; also exposes `sbs` for differential tests.
pub fn encode_rss14_core(
    text: &str,
    format: DataBarRssFormat,
    sym: SymbologyId,
) -> EncodeResult<Symbol> {
    encode_rss14_linked(text, format, sym, false)
}

/// Encodes a GTIN as a GS1 DataBar symbol with an explicit linkage flag.
///
/// The linkage flag is set to `true` when the symbol is the linear component of a
/// GS1 Composite symbol (GS1 General Specifications §5.11); it changes only the
/// value encoded by the four data characters, not the symbol geometry.
pub fn encode_rss14_linked(
    text: &str,
    format: DataBarRssFormat,
    sym: SymbologyId,
    linkage: bool,
) -> EncodeResult<Symbol> {
    let trimmed = text.trim();
    let digits_str: String = if trimmed.starts_with("(01)") {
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
            "GS1 DataBar Omnidirectional requires 13 or 14 GTIN digits (optionally prefixed with (01))",
        ));
    }
    let digits: Vec<i64> = digits_str.bytes().map(|b| i64::from(b - b'0')).collect();
    // Check digit over first 13 digits with alternating weights 3,1,3,1... (first data digit weight 3).
    let mut sum = 0i64;
    for i in 0..13 {
        let w = if i % 2 == 0 { 3 } else { 1 };
        sum += digits[i] * w;
    }
    let check = (10 - (sum % 10)) % 10;
    let mut full14 = digits.clone();
    if digits.len() == 14 {
        if digits[13] != check {
            return Err(EncodeError::BadCheckDigit {
                symbology: sym.name().into(),
                expected: check.to_string(),
                found: digits[13].to_string(),
            });
        }
        full14.truncate(13);
    }
    // Build binval: [linkage] + 13 GTIN digits (indices 0..13 -> 14 elements).
    let mut binval: Vec<i64> = Vec::with_capacity(14);
    binval.push(if linkage { 1 } else { 0 });
    binval.extend_from_slice(&full14);
    for i in 0..=12usize {
        let next_add = (binval[i] % 4_537_077) * 10;
        binval[i + 1] += next_add;
        binval[i] /= 4_537_077;
    }
    let right = binval[13] % 4_537_077;
    binval[13] /= 4_537_077;

    let mut left: i64 = 0;
    let mut leading_zero = true;
    for j in 0..=13usize {
        let q = binval[j];
        if q == 0 && leading_zero {
            continue;
        }
        leading_zero = false;
        let pow10 = 10i64.pow((13 - j) as u32);
        left += q * pow10;
    }

    let d1 = left / 1597;
    let d2 = left % 1597;
    let d3 = right / 1597;
    let d4 = right % 1597;

    let g1 = lookup_group(d1, &TAB164);
    let g2 = lookup_group(d2, &TAB154);
    let g3 = lookup_group(d3, &TAB164);
    let g4 = lookup_group(d4, &TAB154);

    let d1wo = get_rss_widths((d1 - g1.gs) / g1.te, g1.elo, g1.mwo, 4, false);
    let d1we = get_rss_widths((d1 - g1.gs) % g1.te, g1.ele, g1.mwe, 4, true);
    let d2wo = get_rss_widths((d2 - g2.gs) % g2.to, g2.elo, g2.mwo, 4, true);
    let d2we = get_rss_widths((d2 - g2.gs) / g2.to, g2.ele, g2.mwe, 4, false);
    let d3wo = get_rss_widths((d3 - g3.gs) / g3.te, g3.elo, g3.mwo, 4, false);
    let d3we = get_rss_widths((d3 - g3.gs) % g3.te, g3.ele, g3.mwe, 4, true);
    let d4wo = get_rss_widths((d4 - g4.gs) % g4.to, g4.elo, g4.mwo, 4, true);
    let d4we = get_rss_widths((d4 - g4.gs) / g4.to, g4.ele, g4.mwe, 4, false);

    let mut d1w = [0i64; 8];
    let mut d2w = [0i64; 8];
    let mut d3w = [0i64; 8];
    let mut d4w = [0i64; 8];
    for i in 0..4usize {
        d1w[i * 2] = d1wo[i];
        d1w[i * 2 + 1] = d1we[i];
        d2w[7 - i * 2] = d2wo[i];
        d2w[6 - i * 2] = d2we[i];
        d3w[7 - i * 2] = d3wo[i];
        d3w[6 - i * 2] = d3we[i];
        d4w[i * 2] = d4wo[i];
        d4w[i * 2 + 1] = d4we[i];
    }

    let mut widths = Vec::with_capacity(32);
    widths.extend_from_slice(&d1w);
    widths.extend_from_slice(&d2w);
    widths.extend_from_slice(&d3w);
    widths.extend_from_slice(&d4w);
    let mut checksum: i64 = 0;
    for i in 0..32 {
        checksum += widths[i] * CHECK_WEIGHTS[i];
    }
    checksum %= 79;
    if checksum >= 8 {
        checksum += 1;
    }
    if checksum >= 72 {
        checksum += 1;
    }

    let lt_row = (checksum / 9) as usize * 5;
    let rt_row = (checksum % 9) as usize * 5;
    let checklt: Vec<i64> = CHECK_WIDTHS[lt_row..lt_row + 5].to_vec();
    let mut checkrt: Vec<i64> = CHECK_WIDTHS[rt_row..rt_row + 5].to_vec();
    checkrt.reverse();

    let hri_digits: String = full14.iter().map(|&d| char::from(b'0' + d as u8)).collect();
    let hri = format!("(01){}", hri_digits);

    let make_meta = |_runs_len: usize| SymbolMeta {
        symbology: sym,
        version: None,
        ec_level: None,
        mask: None,
        rows: Some(1),
        columns: None,
        eci: None,
        symbology_identifier: sym.symbology_identifier().into(),
        hri: hri.clone(),
        quiet_zone: sym.default_quiet_zone(),
    };

    match format {
        DataBarRssFormat::Omni | DataBarRssFormat::Truncated => {
            let mut sbs: Vec<i64> = vec![0, 1, 1];
            sbs.extend_from_slice(&d1w);
            sbs.extend_from_slice(&checklt);
            sbs.extend_from_slice(&d2w);
            sbs.extend_from_slice(&d4w);
            sbs.extend_from_slice(&checkrt);
            sbs.extend_from_slice(&d3w);
            sbs.extend_from_slice(&[1, 1]);
            let runs: Vec<u16> = sbs.into_iter().map(|w| w as u16).collect();
            let runs_len = runs.len();
            let _ = runs_len;
            Ok(Symbol {
                symbology: sym,
                geometry: Geometry::Linear {
                    runs,
                    bar_heights: Vec::new(),
                },
                segments: vec![Segment {
                    id: "databar-body".into(),
                    label: "DataBar RSS-14 characters".into(),
                    role: SegmentRole::Data,
                    group: SegmentGroup::Data,
                    runs: Vec::new(),
                    cells: Vec::new(),
                    text: None,
                }],
                codewords: None,
                meta: make_meta(47),
            })
        }
        DataBarRssFormat::Stacked | DataBarRssFormat::StackedOmni => {
            // Build top and bottom logical 50-module rows.
            // top widths: [1,1] + d1w + checklt + d2w + [1,1,0] -> expand with 0 on even index, 1 on odd index.
            let mut top_w: Vec<i64> = vec![1, 1];
            top_w.extend_from_slice(&d1w);
            top_w.extend_from_slice(&checklt);
            top_w.extend_from_slice(&d2w);
            top_w.extend_from_slice(&[1, 1, 0]);
            let mut bot_w: Vec<i64> = vec![1, 1];
            bot_w.extend_from_slice(&d4w);
            bot_w.extend_from_slice(&checkrt);
            bot_w.extend_from_slice(&d3w);
            bot_w.extend_from_slice(&[1, 1, 0]);

            let mut top = Vec::with_capacity(50);
            for i in (0..top_w.len()).step_by(2) {
                top.extend(std::iter::repeat_n(0u8, top_w[i] as usize));
                if i + 1 < top_w.len() {
                    top.extend(std::iter::repeat_n(1u8, top_w[i + 1] as usize));
                }
            }
            let mut bot = Vec::with_capacity(50);
            for i in (0..bot_w.len()).step_by(2) {
                bot.extend(std::iter::repeat_n(1u8, bot_w[i] as usize));
                if i + 1 < bot_w.len() {
                    bot.extend(std::iter::repeat_n(0u8, bot_w[i + 1] as usize));
                }
            }
            top.truncate(50);
            bot.truncate(50);
            top.resize(50, 0);
            bot.resize(50, 0);

            if matches!(format, DataBarRssFormat::Stacked) {
                let mut sep = vec![0u8; 50];
                for i in 1..50 {
                    if top[i] == bot[i] {
                        sep[i] = 1 - top[i];
                    } else {
                        sep[i] = 1 - sep[i - 1];
                    }
                }
                sep[0..4].copy_from_slice(&SEP_PAD);
                sep[46..50].copy_from_slice(&SEP_PAD);
                // Expand rows: top x5, sep x1, bot x7 -> 13 rows of 50 modules.
                let mut dark = Vec::with_capacity(50 * 13);
                for _ in 0..5 {
                    dark.extend_from_slice(&top);
                }
                dark.extend_from_slice(&sep);
                for _ in 0..7 {
                    dark.extend_from_slice(&bot);
                }
                let mut meta = make_meta(0);
                meta.rows = Some(13);
                meta.columns = Some(50);
                return Ok(Symbol {
                    symbology: sym,
                    geometry: Geometry::Matrix {
                        width: 50,
                        height: 13,
                        dark,
                    },
                    segments: Vec::new(),
                    codewords: None,
                    meta,
                });
            }

            // Stackedomni: rowheights [barxmult, 1, 1, 1, barxmult] with barxmult = 33 default.
            let barxmult = 33usize;
            let mut sep1: Vec<u8> = top.iter().map(|&b| 1 - b).collect();
            sep1[0..4].copy_from_slice(&SEP_PAD);
            sep1[46..50].copy_from_slice(&SEP_PAD);
            for i in 18..=30usize {
                sep1[i] = if top[i] == 0 {
                    if top[i - 1] == 1 {
                        1
                    } else if sep1[i - 1] == 0 {
                        1
                    } else {
                        0
                    }
                } else {
                    0
                };
            }
            let mut sep2: Vec<u8> = vec![0, 0, 0, 0];
            for _ in 0..21 {
                sep2.push(0);
                sep2.push(1);
            }
            sep2.extend_from_slice(&[0, 0, 0, 0]); // 4 + 42 + 4 = 50 elements
            sep2.resize(50, 0);

            let mut sep3: Vec<u8> = bot.iter().map(|&b| 1 - b).collect();
            sep3[0..4].copy_from_slice(&SEP_PAD);
            sep3[46..50].copy_from_slice(&SEP_PAD);
            for i in 19..=31usize {
                sep3[i] = if bot[i] == 0 {
                    if bot[i - 1] == 1 {
                        1
                    } else if sep3[i - 1] == 0 {
                        1
                    } else {
                        0
                    }
                } else {
                    0
                };
            }
            let all_match_f3 = (0..13).all(|k| bot[19 + k] == F3_PAT[k]);
            if all_match_f3 {
                sep3[19..19 + 13].copy_from_slice(&FINDER_SEP);
            }

            let mut dark = Vec::with_capacity(50 * (barxmult * 2 + 3));
            for _ in 0..barxmult {
                dark.extend_from_slice(&top);
            }
            dark.extend_from_slice(&sep1);
            dark.extend_from_slice(&sep2);
            dark.extend_from_slice(&sep3);
            for _ in 0..barxmult {
                dark.extend_from_slice(&bot);
            }
            let total_rows = (barxmult * 2 + 3) as u32;
            let mut meta = make_meta(0);
            meta.rows = Some(total_rows);
            meta.columns = Some(50);
            Ok(Symbol {
                symbology: sym,
                geometry: Geometry::Matrix {
                    width: 50,
                    height: total_rows,
                    dark,
                },
                segments: Vec::new(),
                codewords: None,
                meta,
            })
        }
    }
}
