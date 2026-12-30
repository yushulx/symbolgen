//! Aztec Code encoder (ISO/IEC 24778) for full-range, compact and Aztec Rune symbols.
//!
//! The high-level encoder is a dynamic-programming state machine over the Upper, Lower, Mixed,
//! Punctuation, Digit and Binary shift states following the reference Aztec Code encoder, including
//! punctuation pair compression, binary shift length extension and bit stuffing to avoid
//! all-zero/all-one codewords. Error correction uses Reed-Solomon over GF(16), GF(64), GF(256),
//! GF(1024) or GF(4096) depending on the codeword size, and modules are placed on concentric
//! layers with the bullseye finder, orientation marks, reference grid and mode message ring.

use crate::error::{EncodeError, EncodeResult};
use crate::model::{
    EcLevelInput, EncodeOptions, Geometry, Segment, SegmentGroup, SegmentRole, Symbol, SymbolMeta,
    SymbologyId,
};

use super::datamatrix::parse_symbol_input;

// State identifiers.
const U: usize = 0;
const L: usize = 1;
const M: usize = 2;
const P: usize = 3;
const D: usize = 4;
const B: usize = 5;

// Special codes used in character maps and latch sequences.
const FNC1: i32 = -1;
const LU: i32 = -2;
const LL: i32 = -3;
const LM: i32 = -4;
const LP: i32 = -5;
const LD: i32 = -6;
const SU: i32 = -7;
const SP: i32 = -8;
const SB: i32 = -9;
const FL: i32 = -10;
const P2: i32 = -11;
const P3: i32 = -12;
const P4: i32 = -13;
const P5: i32 = -14;
const INVALID: i32 = -99;

/// "Empty" (unreachable) cost sentinel.
const E: i32 = 1_000_000;

const CHARSIZES: [i32; 6] = [5, 5, 5, 5, 4, 8];

/// Character map for each state: row = 5-bit (or 4-bit in Digit state) value, columns are
/// U, L, M, P, D. Positive entries are character codes; negative entries are special markers.
const CHARMAP: [[i32; 5]; 32] = [
    [SP, SP, SP, FL, SP],
    [32, 32, 32, 13, 32],
    [65, 97, 1, P2, 48],
    [66, 98, 2, P3, 49],
    [67, 99, 3, P4, 50],
    [68, 100, 4, P5, 51],
    [69, 101, 5, 33, 52],
    [70, 102, 6, 34, 53],
    [71, 103, 7, 35, 54],
    [72, 104, 8, 36, 55],
    [73, 105, 9, 37, 56],
    [74, 106, 10, 38, 57],
    [75, 107, 11, 39, 44],
    [76, 108, 12, 40, 46],
    [77, 109, 13, 41, LU],
    [78, 110, 27, 42, SU],
    [79, 111, 28, 43, INVALID],
    [80, 112, 29, 44, INVALID],
    [81, 113, 30, 45, INVALID],
    [82, 114, 31, 46, INVALID],
    [83, 115, 64, 47, INVALID],
    [84, 116, 92, 58, INVALID],
    [85, 117, 94, 59, INVALID],
    [86, 118, 95, 60, INVALID],
    [87, 119, 96, 61, INVALID],
    [88, 120, 124, 62, INVALID],
    [89, 121, 126, 63, INVALID],
    [90, 122, 127, 91, INVALID],
    [LL, SU, LL, 93, INVALID],
    [LM, LM, LU, 123, INVALID],
    [LD, LD, LP, 125, INVALID],
    [SB, SB, SB, LU, INVALID],
];

/// Bit cost of latching between states (rows = from, columns = to, order U L M P D B).
const LATLEN: [[i32; 6]; 6] = [
    [0, 5, 5, 10, 5, 10],
    [9, 0, 5, 10, 5, 10],
    [5, 5, 0, 5, 10, 10],
    [5, 10, 10, 0, 10, 15],
    [4, 9, 9, 14, 0, 14],
    [0, 0, 0, 0, 0, 0],
];

/// Bit cost of shifting to a state (rows = from U L M P D, columns = to U L M P D).
const SHFTLEN: [[i32; 5]; 5] = [
    [E, E, E, 5, E],
    [5, E, E, 5, E],
    [E, E, E, 5, E],
    [E, E, E, E, E],
    [4, E, E, 4, E],
];

fn latseq(x: usize, y: usize) -> &'static [i32] {
    match (x, y) {
        (0, 1) => &[LL],
        (0, 2) => &[LM],
        (0, 3) => &[LM, LP],
        (0, 4) => &[LD],
        (0, 5) => &[SB],
        (1, 0) => &[LD, LU],
        (1, 2) => &[LM],
        (1, 3) => &[LM, LP],
        (1, 4) => &[LD],
        (1, 5) => &[SB],
        (2, 0) => &[LU],
        (2, 1) => &[LL],
        (2, 3) => &[LP],
        (2, 4) => &[LU, LD],
        (2, 5) => &[SB],
        (3, 0) => &[LU],
        (3, 1) => &[LU, LL],
        (3, 2) => &[LU, LM],
        (3, 4) => &[LU, LD],
        (3, 5) => &[LU, SB],
        (4, 0) => &[LU],
        (4, 1) => &[LU, LL],
        (4, 2) => &[LU, LM],
        (4, 3) => &[LU, LM, LP],
        (4, 5) => &[LU, SB],
        (5, 0) => &[LU],
        (5, 1) => &[LL],
        (5, 2) => &[LM],
        _ => &[],
    }
}

/// Mode message ring coordinates in the cartesian plane centred on the bullseye.
const MODEMAP_FULL: [(isize, isize); 40] = [
    (-5, 7),
    (-4, 7),
    (-3, 7),
    (-2, 7),
    (-1, 7),
    (1, 7),
    (2, 7),
    (3, 7),
    (4, 7),
    (5, 7),
    (7, 5),
    (7, 4),
    (7, 3),
    (7, 2),
    (7, 1),
    (7, -1),
    (7, -2),
    (7, -3),
    (7, -4),
    (7, -5),
    (5, -7),
    (4, -7),
    (3, -7),
    (2, -7),
    (1, -7),
    (-1, -7),
    (-2, -7),
    (-3, -7),
    (-4, -7),
    (-5, -7),
    (-7, -5),
    (-7, -4),
    (-7, -3),
    (-7, -2),
    (-7, -1),
    (-7, 1),
    (-7, 2),
    (-7, 3),
    (-7, 4),
    (-7, 5),
];

const MODEMAP_COMPACT: [(isize, isize); 28] = [
    (-3, 5),
    (-2, 5),
    (-1, 5),
    (0, 5),
    (1, 5),
    (2, 5),
    (3, 5),
    (5, 3),
    (5, 2),
    (5, 1),
    (5, 0),
    (5, -1),
    (5, -2),
    (5, -3),
    (3, -5),
    (2, -5),
    (1, -5),
    (0, -5),
    (-1, -5),
    (-2, -5),
    (-3, -5),
    (-5, -3),
    (-5, -2),
    (-5, -1),
    (-5, 0),
    (-5, 1),
    (-5, 2),
    (-5, 3),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fmt {
    Full,
    Compact,
    Rune,
}

struct AzMetric {
    format: Fmt,
    layers: usize,
    icap: bool,
    ncws: usize,
    bpcw: usize,
}

const METRICS: [AzMetric; 37] = [
    AzMetric {
        format: Fmt::Rune,
        layers: 0,
        icap: false,
        ncws: 0,
        bpcw: 6,
    },
    AzMetric {
        format: Fmt::Compact,
        layers: 1,
        icap: true,
        ncws: 17,
        bpcw: 6,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 1,
        icap: true,
        ncws: 21,
        bpcw: 6,
    },
    AzMetric {
        format: Fmt::Compact,
        layers: 2,
        icap: false,
        ncws: 40,
        bpcw: 6,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 2,
        icap: true,
        ncws: 48,
        bpcw: 6,
    },
    AzMetric {
        format: Fmt::Compact,
        layers: 3,
        icap: false,
        ncws: 51,
        bpcw: 8,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 3,
        icap: true,
        ncws: 60,
        bpcw: 8,
    },
    AzMetric {
        format: Fmt::Compact,
        layers: 4,
        icap: false,
        ncws: 76,
        bpcw: 8,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 4,
        icap: true,
        ncws: 88,
        bpcw: 8,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 5,
        icap: true,
        ncws: 120,
        bpcw: 8,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 6,
        icap: true,
        ncws: 156,
        bpcw: 8,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 7,
        icap: true,
        ncws: 196,
        bpcw: 8,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 8,
        icap: true,
        ncws: 240,
        bpcw: 8,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 9,
        icap: true,
        ncws: 230,
        bpcw: 10,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 10,
        icap: true,
        ncws: 272,
        bpcw: 10,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 11,
        icap: true,
        ncws: 316,
        bpcw: 10,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 12,
        icap: true,
        ncws: 364,
        bpcw: 10,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 13,
        icap: true,
        ncws: 416,
        bpcw: 10,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 14,
        icap: true,
        ncws: 470,
        bpcw: 10,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 15,
        icap: true,
        ncws: 528,
        bpcw: 10,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 16,
        icap: true,
        ncws: 588,
        bpcw: 10,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 17,
        icap: true,
        ncws: 652,
        bpcw: 10,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 18,
        icap: true,
        ncws: 720,
        bpcw: 10,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 19,
        icap: true,
        ncws: 790,
        bpcw: 10,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 20,
        icap: true,
        ncws: 864,
        bpcw: 10,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 21,
        icap: true,
        ncws: 940,
        bpcw: 10,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 22,
        icap: true,
        ncws: 1020,
        bpcw: 10,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 23,
        icap: false,
        ncws: 920,
        bpcw: 12,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 24,
        icap: false,
        ncws: 992,
        bpcw: 12,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 25,
        icap: false,
        ncws: 1066,
        bpcw: 12,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 26,
        icap: false,
        ncws: 1144,
        bpcw: 12,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 27,
        icap: false,
        ncws: 1224,
        bpcw: 12,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 28,
        icap: false,
        ncws: 1306,
        bpcw: 12,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 29,
        icap: false,
        ncws: 1392,
        bpcw: 12,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 30,
        icap: false,
        ncws: 1480,
        bpcw: 12,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 31,
        icap: false,
        ncws: 1570,
        bpcw: 12,
    },
    AzMetric {
        format: Fmt::Full,
        layers: 32,
        icap: false,
        ncws: 1664,
        bpcw: 12,
    },
];

fn push_bits(out: &mut Vec<u8>, value: u32, count: usize) {
    for k in (0..count).rev() {
        out.push(((value >> k) & 1) as u8);
    }
}

fn char_size(state: usize, ch: i32) -> i32 {
    if ch >= 0 {
        return CHARSIZES[state];
    }
    if ch == FNC1 {
        return 8;
    }
    let e = -ch - 1_000_000;
    let v = if e == 0 { 1.0f64 } else { e as f64 };
    let n = (v.ln() / 10f64.ln()) as i32; // v >= 1 so truncation equals floor
    (n + 1) * 4 + 8
}

fn pcomp_value(last: i32, ch: i32) -> Option<i32> {
    match (last, ch) {
        (13, 10) => Some(P2),
        (46, 32) => Some(P3),
        (44, 32) => Some(P4),
        (58, 32) => Some(P5),
        _ => None,
    }
}

struct CharMaps {
    maps: [[i16; 256]; 5],
}

impl CharMaps {
    fn new() -> Self {
        let mut maps = [[-1i16; 256]; 5];
        for (v, row) in CHARMAP.iter().enumerate() {
            for s in 0..5 {
                let c = row[s];
                if (0..=255).contains(&c) {
                    maps[s][c as usize] = v as i16;
                }
            }
        }
        CharMaps { maps }
    }
    fn contains(&self, state: usize, ch: i32) -> bool {
        (0..=255).contains(&ch) && self.maps[state][ch as usize] >= 0
    }
    fn value(&self, state: usize, ch: i32) -> EncodeResult<i32> {
        if (0..=255).contains(&ch) && self.maps[state][ch as usize] >= 0 {
            return Ok(i32::from(self.maps[state][ch as usize]));
        }
        // Special codes (latches, shifts, punctuation pairs) are encoded as the value index
        // of their slot in the state's character map.
        for (row, entries) in CHARMAP.iter().enumerate() {
            if entries[state] == ch && ch != INVALID {
                return Ok(row as i32);
            }
        }
        Err(EncodeError::payload(
            "azteccode",
            format!("character {ch} cannot be encoded in state {state}"),
        ))
    }
}

fn enc_p(maps: &CharMaps, ch: i32, bits: &mut Vec<u8>) -> EncodeResult<()> {
    if ch == FNC1 {
        // PS (shift to Punctuation) + Flg(0) = 00000000
        push_bits(bits, 0, 8);
        return Ok(());
    }
    if ch <= -1_000_000 {
        let e = -ch - 1_000_000;
        let v = if e == 0 { 1.0f64 } else { e as f64 };
        let n = (v.ln() / 10f64.ln()) as i32; // floor(log10(v))
        let digits = (n + 1) as usize;
        push_bits(bits, 0, 5);
        push_bits(bits, digits as u32, 3);
        let mut div: i64 = 1;
        for _ in 0..digits.saturating_sub(1) {
            div *= 10;
        }
        let mut rem = i64::from(e);
        for _ in 0..digits {
            let d = if div > 0 { (rem / div) % 10 } else { 0 };
            rem %= div.max(1);
            if div > 0 {
                div /= 10;
            }
            push_bits(bits, (d + 2) as u32, 4);
        }
        return Ok(());
    }
    let v = maps.value(P, ch)?;
    push_bits(bits, v as u32, 5);
    Ok(())
}

/// Encodes the message into the high-level bitstream using the optimal state sequence.
fn encode_high_level(msg: &[i32]) -> EncodeResult<Vec<u8>> {
    let maps = CharMaps::new();
    let mut curseq: [Vec<i32>; 6] = Default::default();
    let mut nxtseq: [Vec<i32>; 6] = Default::default();
    let mut curseqlen: [usize; 6] = [0; 6];
    let mut nxtseqlen: [usize; 6] = [0; 6];
    let mut curlen: [i32; 6] = [0, E, E, E, E, E];
    let mut backto: usize = U;
    let mut lastchar: Option<i32> = None;

    for &ch in msg {
        // Optimise the current sequences by latching from x to y.
        loop {
            let mut imp = false;
            for x in 0..6 {
                for y in 0..6 {
                    if x == B && y != backto {
                        continue;
                    }
                    let cost = curlen[x] + LATLEN[x][y];
                    if cost < curlen[y] {
                        curlen[y] = cost;
                        let srclen = curseqlen[x];
                        let seq = latseq(x, y);
                        let mut newseq: Vec<i32> = Vec::with_capacity(srclen + seq.len());
                        newseq.extend_from_slice(&curseq[x][..srclen]);
                        newseq.extend_from_slice(seq);
                        curseqlen[y] = newseq.len();
                        curseq[y] = newseq;
                        if y == B {
                            backto = if x == P || x == D { U } else { x };
                        }
                        imp = true;
                    }
                }
            }
            if !imp {
                break;
            }
        }

        let mut nxtlen: [i32; 6] = [E; 6];
        for v in nxtseqlen.iter_mut() {
            *v = 0;
        }

        for x in 0..6 {
            let encodable = if ch >= 0 {
                x == B || maps.contains(x, ch)
            } else {
                x == P
            };
            if !encodable {
                continue;
            }
            let csize = char_size(x, ch);

            // Extend directly: copy curseq[x] + char to nxtseq[x].
            let cost = curlen[x] + csize;
            if cost < nxtlen[x] {
                nxtlen[x] = cost;
                let srclen = curseqlen[x];
                let mut seq = Vec::with_capacity(srclen + 1);
                seq.extend_from_slice(&curseq[x][..srclen]);
                seq.push(ch);
                nxtseqlen[x] = srclen + 1;
                nxtseq[x] = seq;
            }

            // Optimise for direct shifts from y to x.
            if x == B {
                continue;
            }
            for y in 0..6 {
                if y == B {
                    break;
                }
                if x != y {
                    let cost = curlen[y] + SHFTLEN[y][x] + csize;
                    if cost < nxtlen[y] {
                        nxtlen[y] = cost;
                        let srclen = curseqlen[y];
                        let mut seq = Vec::with_capacity(srclen + 2);
                        seq.extend_from_slice(&curseq[y][..srclen]);
                        seq.push(if x == U { SU } else { SP });
                        seq.push(ch);
                        nxtseqlen[y] = srclen + 2;
                        nxtseq[y] = seq;
                    }
                }
            }
        }

        // Optimise using Punctuation pair compression (CR LF, ". ", ", ", ": ").
        if let Some(last) = lastchar {
            if ch >= 0 {
                if let Some(pcode) = pcomp_value(last, ch) {
                    for i in 0..6 {
                        if i == B {
                            break;
                        }
                        let mut inp = true;
                        if i == M {
                            if last == 13 {
                                inp = false;
                            }
                        } else if i == D && (last == 44 || last == 46) {
                            inp = false;
                        }
                        let curseqilen = curseqlen[i];
                        if inp && curlen[i] < nxtlen[i] {
                            let mut lastld = false;
                            let mut lastsp = false;
                            let mut lastidx: isize = -1;
                            let mut idx = curseqilen as isize - 1;
                            while idx >= 0 {
                                let c = curseq[i][idx as usize];
                                if lastidx == -1 {
                                    if c == last {
                                        lastidx = idx;
                                        if idx > 0 && curseq[i][(idx - 1) as usize] == SP {
                                            lastsp = true;
                                        }
                                    }
                                } else if c == SB {
                                    lastidx = -1;
                                    break;
                                } else if (LD..0).contains(&c) {
                                    if i == P {
                                        if c == LD {
                                            lastld = true;
                                        }
                                    } else if c != LP {
                                        inp = lastsp;
                                    }
                                    break;
                                }
                                idx -= 1;
                            }
                            if inp && lastidx >= 0 {
                                nxtlen[i] = curlen[i];
                                let lastidx = lastidx as usize;
                                if lastidx < curseqilen - 1 {
                                    if i == P {
                                        if lastld {
                                            nxtlen[i] += 1;
                                        }
                                        let srclen = curseqilen;
                                        let mut seq: Vec<i32> = Vec::with_capacity(srclen);
                                        seq.extend_from_slice(&curseq[i][..lastidx]);
                                        seq.extend_from_slice(&curseq[i][lastidx + 1..srclen]);
                                        seq.push(pcode);
                                        nxtseq[i] = seq;
                                        nxtseqlen[i] = srclen;
                                    } else {
                                        let mut seq = curseq[i][..curseqilen].to_vec();
                                        seq[lastidx] = pcode;
                                        nxtseq[i] = seq;
                                        nxtseqlen[i] = curseqilen;
                                    }
                                } else {
                                    let srclen = curseqilen - 1;
                                    let mut seq: Vec<i32> = Vec::with_capacity(srclen + 1);
                                    seq.extend_from_slice(&curseq[i][..srclen]);
                                    seq.push(pcode);
                                    nxtseq[i] = seq;
                                    nxtseqlen[i] = srclen + 1;
                                }
                            }
                        }
                    }
                }
            }
        }

        // Account for binary extension length field for 32 or more bytes.
        if nxtseqlen[B] > 0 {
            let numbytes = nxtseq[B][..nxtseqlen[B]]
                .iter()
                .filter(|&&v| v != SB)
                .count();
            if numbytes == 32 {
                nxtlen[B] += 11;
            }
        }

        curlen = nxtlen;
        std::mem::swap(&mut curseq, &mut nxtseq);
        std::mem::swap(&mut curseqlen, &mut nxtseqlen);
        lastchar = if ch >= 0 { Some(ch) } else { None };
    }

    // Select the optimal sequence.
    let mut minseq = E;
    let mut seq: Vec<i32> = Vec::new();
    for i in 0..6 {
        if curlen[i] < minseq {
            minseq = curlen[i];
            seq = curseq[i][..curseqlen[i]].to_vec();
        }
    }
    if minseq >= E {
        return Err(EncodeError::capacity(
            "azteccode",
            msg.len(),
            4729,
            "Maximum length exceeded",
        ));
    }

    // Encode the sequence into message bits.
    let mut bits: Vec<u8> = Vec::with_capacity(minseq as usize);
    let mut state = U;
    let mut i = 0usize;
    while i < seq.len() {
        if state != B {
            let c = seq[i];
            if state == P {
                enc_p(&maps, c, &mut bits)?;
            } else {
                let v = maps.value(state, c)?;
                push_bits(&mut bits, v as u32, CHARSIZES[state] as usize);
            }
            i += 1;
            if c == SU || c == SP {
                if i >= seq.len() {
                    return Err(EncodeError::payload(
                        "azteccode",
                        "shift code without following character",
                    ));
                }
                let next = seq[i];
                if c == SU {
                    let v = maps.value(U, next)?;
                    push_bits(&mut bits, v as u32, 5);
                } else {
                    enc_p(&maps, next, &mut bits)?;
                }
                i += 1;
            }
            match c {
                LU => state = U,
                LL => state = L,
                LM => state = M,
                LP => state = P,
                LD => state = D,
                SB => state = B,
                _ => {}
            }
        } else {
            let mut numbytes = 0usize;
            while i + numbytes < seq.len() && seq[i + numbytes] >= 0 && numbytes < 2078 {
                numbytes += 1;
            }
            if numbytes <= 31 {
                push_bits(&mut bits, numbytes as u32, 5);
            } else {
                push_bits(&mut bits, 0, 5);
                push_bits(&mut bits, (numbytes - 31) as u32, 11);
            }
            for _ in 0..numbytes {
                push_bits(&mut bits, seq[i] as u32, 8);
                i += 1;
            }
            if i < seq.len() {
                let c = seq[i];
                i += 1;
                match c {
                    LU => state = U,
                    LL => state = L,
                    LM => state = M,
                    _ => {}
                }
            }
        }
    }
    if bits.len() > minseq as usize {
        return Err(EncodeError::capacity(
            "azteccode",
            bits.len(),
            minseq as usize,
            "Maximum length exceeded",
        ));
    }
    Ok(bits)
}

fn rsparams(rsbt: usize) -> Option<(u32, u32)> {
    match rsbt {
        4 => Some((16, 19)),
        6 => Some((64, 67)),
        8 => Some((256, 301)),
        10 => Some((1024, 1033)),
        12 => Some((4096, 4201)),
        _ => None,
    }
}

struct Gf {
    gf: usize,
    alog: Vec<u32>,
    log: Vec<u32>,
}

impl Gf {
    fn new(gf: u32, pm: u32) -> Self {
        let g = gf as usize;
        let mut alog = vec![0u32; g];
        let mut v: u32 = 1;
        for slot in alog.iter_mut().take(g - 1) {
            *slot = v;
            v <<= 1;
            if v >= gf {
                v ^= pm;
            }
        }
        alog[g - 1] = v;
        let mut log = vec![0u32; g];
        for i in 0..g - 1 {
            log[alog[i] as usize] = i as u32;
        }
        Gf { gf: g, alog, log }
    }
    fn mul(&self, a: u32, b: u32) -> u32 {
        if a == 0 || b == 0 {
            return 0;
        }
        let s = (self.log[a as usize] + self.log[b as usize]) as usize % (self.gf - 1);
        self.alog[s]
    }
    fn gencoeffs(&self, nc: usize) -> EncodeResult<Vec<u32>> {
        if nc == 0 {
            return Ok(Vec::new());
        }
        let mut coeffs = vec![0u32; nc + 1];
        coeffs[0] = 1;
        for i in 1..=nc {
            coeffs[i] = coeffs[i - 1];
            if i >= self.alog.len() {
                return Err(EncodeError::param(
                    "azteccode",
                    i.to_string(),
                    "reed-solomon degree exceeds field size",
                ));
            }
            let ai = self.alog[i];
            for j in (1..i).rev() {
                let p = self.mul(coeffs[j], ai);
                coeffs[j] = p ^ coeffs[j - 1];
            }
            coeffs[0] = self.mul(coeffs[0], ai);
        }
        coeffs.truncate(nc);
        Ok(coeffs)
    }
}

/// Reed-Solomon parity codewords over the field selected by the codeword bit size.
fn rs_codes(data: &[u32], rsnc: usize, rsbt: usize) -> EncodeResult<Vec<u32>> {
    if rsnc == 0 {
        return Ok(Vec::new());
    }
    let (gf, pm) = rsparams(rsbt).ok_or_else(|| {
        EncodeError::param("azteccode", rsbt.to_string(), "invalid codeword size")
    })?;
    let field = Gf::new(gf, pm);
    let coeffs = field.gencoeffs(rsnc)?;
    let mut lfsr = vec![0u32; rsnc];
    for &d in data {
        let fb = d ^ lfsr[0];
        for j in 0..rsnc - 1 {
            lfsr[j] = lfsr[j + 1] ^ field.mul(coeffs[rsnc - 1 - j], fb);
        }
        lfsr[rsnc - 1] = field.mul(coeffs[0], fb);
    }
    Ok(lfsr)
}

fn cmv_index(x: isize, y: isize, size: usize, mid: isize) -> isize {
    mid + x - y * size as isize
}

/// Index in the pixel map for a bit position within a layer (1-based layer number).
fn lmv_index(lbit: usize, llyr: usize, fw: usize, size: usize, mid: isize) -> isize {
    let lwid = fw + 4 * llyr;
    let ldir = (lbit / 2) / lwid;
    let a = (lbit / 2) % lwid;
    let b = lbit % 2;
    let (x, y): (isize, isize) = match ldir {
        0 => (
            -(((lwid - 1) / 2) as isize) + 1 + a as isize,
            ((fw - 1) / 2) as isize + 2 * llyr as isize + b as isize,
        ),
        1 => (
            (fw / 2) as isize + 2 * llyr as isize + b as isize,
            ((lwid - 1) / 2) as isize - 1 - a as isize,
        ),
        2 => (
            (lwid / 2) as isize - 1 - a as isize,
            -((fw / 2) as isize + 2 * llyr as isize + b as isize),
        ),
        _ => (
            -(((fw - 1) / 2) as isize + 2 * llyr as isize + b as isize),
            -((lwid / 2) as isize - 1 - a as isize),
        ),
    };
    cmv_index(x, y, size, mid)
}

fn build_pixs(format: Fmt, layers: usize, databits: &[u8], modebits: &[u8]) -> Vec<u8> {
    let mut fw: usize = if format == Fmt::Full { 12 } else { 9 };
    let size0 = fw + 4 * layers + 2;
    let mid0 = ((size0 - 1) / 2) * size0 + (size0 - 1) / 2;
    let mut pixs: Vec<i16> = vec![-1; size0 * size0];
    let mut i = 0usize;
    for layer in 1..=layers {
        let count = (fw + 4 * layer) * 8;
        for pos in 0..count {
            let idx = lmv_index(pos, layer, fw, size0, mid0 as isize);
            pixs[idx as usize] = i16::from(databits[databits.len() - 1 - i]);
            i += 1;
        }
    }

    let mut size = size0;
    let mut mid = mid0 as isize;
    if format == Fmt::Full {
        fw = 13;
        let extra = (((layers as f64) + 10.5) / 7.5 - 1.0).trunc() as usize;
        size = 13 + 4 * layers + 2 + 2 * extra;
        mid = (size * size / 2) as isize;
        let mut npixs = vec![-2i16; size * size];
        let half = size / 2;
        let mut g = 0usize;
        while g <= half {
            for j in 0..size {
                let val = ((half + j + g + 1) % 2) as i16;
                let xa = j as isize - half as isize;
                let ya = g as isize;
                let idx = cmv_index(xa, ya, size, mid) as usize;
                npixs[idx] = val;
                let idx = cmv_index(xa, -ya, size, mid) as usize;
                npixs[idx] = val;
                let yb = j as isize - half as isize;
                let xb = g as isize;
                let idx = cmv_index(xb, yb, size, mid) as usize;
                npixs[idx] = val;
                let idx = cmv_index(-xb, yb, size, mid) as usize;
                npixs[idx] = val;
            }
            g += 16;
        }
        let mut j = 0usize;
        for p in npixs.iter_mut() {
            if *p == -2 {
                *p = pixs[j];
                j += 1;
            }
        }
        pixs = npixs;
    }

    // Finder pattern (concentric bullseye rings).
    let fwi = (fw / 2) as isize;
    for iy in -fwi..=fwi {
        for ix in -fwi..=fwi {
            let ring = ix.abs().max(iy.abs());
            let val = ((ring + 1) % 2) as i16;
            let idx = cmv_index(ix, iy, size, mid) as usize;
            pixs[idx] = val;
        }
    }

    // Orientation bits.
    let f = fwi;
    let orient: [(isize, isize, i16); 12] = [
        (-(f + 1), f, 1),
        (-(f + 1), f + 1, 1),
        (-f, f + 1, 1),
        (f + 1, f + 1, 1),
        (f + 1, f, 1),
        (f + 1, -f, 1),
        (f, f + 1, 0),
        (f + 1, -(f + 1), 0),
        (f, -(f + 1), 0),
        (-f, -(f + 1), 0),
        (-(f + 1), -(f + 1), 0),
        (-(f + 1), -f, 0),
    ];
    for &(x, y, v) in orient.iter() {
        let idx = cmv_index(x, y, size, mid) as usize;
        pixs[idx] = v;
    }

    // Mode message ring.
    let modemap: &[(isize, isize)] = if format == Fmt::Full {
        &MODEMAP_FULL
    } else {
        &MODEMAP_COMPACT
    };
    for (k, &(x, y)) in modemap.iter().enumerate() {
        let idx = cmv_index(x, y, size, mid) as usize;
        pixs[idx] = i16::from(modebits[k]);
    }

    pixs.into_iter()
        .map(|v| if v == 1 { 1u8 } else { 0u8 })
        .collect()
}

/// Expands message bits into data codewords, avoiding all-zero and all-one codewords.
fn bits_to_codewords(msgbits: &[u8], bpcw: usize, max_cws: usize) -> EncodeResult<Vec<u32>> {
    let bits_len = msgbits.len() as isize;
    let mut cws: Vec<u32> = Vec::new();
    let mut m: isize = 0;
    while m < bits_len {
        let cw: u32 = if bits_len - m >= bpcw as isize {
            let start = m as usize;
            let cwb = &msgbits[start..start + bpcw - 1];
            let mut cwf = msgbits[start + bpcw - 1];
            let all_zero = cwb.iter().all(|&b| b == 0);
            let all_one = cwb.iter().all(|&b| b == 1);
            if all_zero {
                cwf = 1;
                m -= 1;
            }
            if all_one {
                cwf = 0;
                m -= 1;
            }
            let mut v: u32 = 0;
            for &b in cwb {
                v = (v << 1) | u32::from(b);
            }
            v = (v << 1) | u32::from(cwf);
            v
        } else {
            let start = m as usize;
            let mut bits: Vec<u8> = msgbits[start..].to_vec();
            while bits.len() < bpcw {
                bits.push(1);
            }
            if bits.iter().all(|&b| b == 1) {
                if let Some(last) = bits.last_mut() {
                    *last = 0;
                }
            }
            let mut v: u32 = 0;
            for &b in &bits {
                v = (v << 1) | u32::from(b);
            }
            v
        };
        if cws.len() >= max_cws {
            return Err(EncodeError::capacity(
                "azteccode",
                cws.len() + 1,
                max_cws,
                "Maximum length exceeded",
            ));
        }
        cws.push(cw);
        m += bpcw as isize;
    }
    Ok(cws)
}

fn aztec_meta(text: &str) -> SymbolMeta {
    SymbolMeta {
        symbology: SymbologyId::Aztec,
        version: None,
        ec_level: None,
        mask: None,
        rows: None,
        columns: None,
        eci: None,
        symbology_identifier: SymbologyId::Aztec.symbology_identifier().to_string(),
        hri: text.to_string(),
        quiet_zone: SymbologyId::Aztec.default_quiet_zone(),
    }
}

/// Encodes Aztec Code (full-range, compact or rune) into the unified `Symbol` model.
pub fn encode_aztec_symbol(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    // Resolve options.
    let extra = opts.extra.as_ref();
    let extra_str = |key: &str| -> Option<String> {
        extra
            .and_then(|m| m.get(key))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    };
    let extra_i64 = |key: &str| -> Option<i64> {
        extra.and_then(|m| m.get(key)).and_then(|v| {
            if let Some(n) = v.as_i64() {
                Some(n)
            } else if let Some(f) = v.as_f64() {
                Some(f as i64)
            } else {
                v.as_str().and_then(|s| s.trim().parse::<i64>().ok())
            }
        })
    };
    let extra_bool =
        |key: &str| -> Option<bool> { extra.and_then(|m| m.get(key)).and_then(|v| v.as_bool()) };

    let format_name = opts
        .format
        .clone()
        .or_else(|| extra_str("format"))
        .unwrap_or_else(|| "full".to_string());
    let mut layers_opt: i32 = opts
        .layers
        .or_else(|| extra_i64("layers").map(|v| v as i32))
        .or_else(|| opts.rows.map(|v| v as i32))
        .unwrap_or(-1);
    let ec_from_option = match &opts.ec_level {
        Some(EcLevelInput::Number(n)) => Some(i32::from(*n)),
        Some(EcLevelInput::Letter(s)) => s.trim().parse::<i32>().ok(),
        None => None,
    };
    let eclevel: i32 = ec_from_option
        .or_else(|| extra_i64("eclevel").map(|v| v as i32))
        .or_else(|| extra_i64("ecclevel").map(|v| v as i32))
        .or_else(|| extra_i64("eccPercent").map(|v| v as i32))
        .or_else(|| extra_i64("eccpercent").map(|v| v as i32))
        .unwrap_or(23);
    let ecaddchars: i32 = opts
        .ecaddchars
        .or_else(|| extra_i64("ecaddchars").map(|v| v as i32))
        .unwrap_or(3);
    let readerinit = opts
        .readerinit
        .or_else(|| extra_bool("readerinit"))
        .unwrap_or(false);
    let raw = opts.raw.or_else(|| extra_bool("raw")).unwrap_or(false);

    // Input validation.
    if text.len() > 20000 {
        return Err(EncodeError::length(
            "azteccode",
            text.len(),
            "The input data is too long",
        ));
    }
    if !(5..=95).contains(&eclevel) {
        return Err(EncodeError::param(
            "eclevel",
            eclevel.to_string(),
            "The EC percentage must be from 5 to 95",
        ));
    }
    if ecaddchars < 3 {
        return Err(EncodeError::param(
            "ecaddchars",
            ecaddchars.to_string(),
            "The number of additional EC codewords must be 3 or more",
        ));
    }
    let format = match format_name.as_str() {
        "full" => Fmt::Full,
        "compact" => Fmt::Compact,
        "rune" => Fmt::Rune,
        other => {
            return Err(EncodeError::param(
                "format",
                other,
                "The format must be either full, compact or rune",
            ));
        }
    };
    let mut rune_value: Option<u32> = None;
    match format {
        Fmt::Full => {
            if readerinit && !(1..=22).contains(&layers_opt) {
                return Err(EncodeError::param(
                    "layers",
                    layers_opt.to_string(),
                    "Full-range symbols for reader programming must specify from 1 to 22 layers",
                ));
            }
            if layers_opt != -1 && !(1..=32).contains(&layers_opt) {
                return Err(EncodeError::param(
                    "layers",
                    layers_opt.to_string(),
                    "Layers for full-range symbols must be from 1 to 32",
                ));
            }
        }
        Fmt::Compact => {
            if readerinit {
                if layers_opt != -1 && layers_opt != 1 {
                    return Err(EncodeError::param(
                        "layers",
                        layers_opt.to_string(),
                        "Compact symbols for reader programming must have 1 layer",
                    ));
                }
                layers_opt = 1;
            }
            if layers_opt != -1 && !(1..=4).contains(&layers_opt) {
                return Err(EncodeError::param(
                    "layers",
                    layers_opt.to_string(),
                    "Layers for compact symbols must be from 1 to 4",
                ));
            }
        }
        Fmt::Rune => {
            if layers_opt != -1 {
                return Err(EncodeError::param(
                    "layers",
                    layers_opt.to_string(),
                    "It is not valid to specify layers for runes",
                ));
            }
            if readerinit {
                return Err(EncodeError::param(
                    "readerinit",
                    "true",
                    "Reader initialisation is not compatible with Aztec Runes",
                ));
            }
            if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
                return Err(EncodeError::payload(
                    "azteccode",
                    "Aztec runes must be numeric",
                ));
            }
            if text.len() > 3 {
                return Err(EncodeError::payload(
                    "azteccode",
                    "Aztec runes must be 0 to 255",
                ));
            }
            let v: u32 = text
                .parse()
                .map_err(|_| EncodeError::payload("azteccode", "Aztec runes must be 0 to 255"))?;
            if v > 255 {
                return Err(EncodeError::payload(
                    "azteccode",
                    "Aztec runes must be 0 to 255",
                ));
            }
            rune_value = Some(v);
        }
    }

    let parse = opts.parse.unwrap_or(false);
    let parsefnc = opts.parsefnc.unwrap_or(false);
    let msg = if parse || parsefnc {
        parse_symbol_input(text.as_bytes(), parse, parsefnc, false)?
    } else {
        text.bytes().map(i32::from).collect()
    };
    if msg.len() > 4729 {
        return Err(EncodeError::length(
            "azteccode",
            msg.len(),
            "The input data is too long",
        ));
    }

    // Build the message bitstream.
    let msgbits: Vec<u8> = if format == Fmt::Rune {
        Vec::new()
    } else if raw {
        let mut bits = Vec::with_capacity(text.len());
        for &b in text.as_bytes() {
            match b {
                b'0' => bits.push(0),
                b'1' => bits.push(1),
                _ => {
                    return Err(EncodeError::payload(
                        "azteccode",
                        "raw input must contain only 0 and 1",
                    ));
                }
            }
        }
        bits
    } else {
        encode_high_level(&msg)?
    };

    // Select the smallest symbol that fits the message at the requested error correction level.
    let mut chosen: Option<&AzMetric> = None;
    for m in METRICS.iter() {
        if m.format != format {
            continue;
        }
        if readerinit && !m.icap {
            continue;
        }
        if layers_opt != -1 && layers_opt != m.layers as i32 {
            continue;
        }
        let numecw = if msgbits.is_empty() {
            0usize
        } else {
            (((m.ncws * eclevel.max(0) as usize) as f64) / 100.0 + ecaddchars as f64).ceil()
                as usize
        };
        let numdcw = m.ncws as isize - numecw as isize;
        let needed = (msgbits.len() + m.bpcw - 1) / m.bpcw;
        if needed as isize > numdcw {
            continue;
        }
        chosen = Some(m);
        break;
    }
    let metric = chosen.ok_or_else(|| {
        EncodeError::capacity("azteccode", msgbits.len(), 0, "Maximum length exceeded")
    })?;
    let layers = metric.layers;
    let ncws = metric.ncws;
    let bpcw = metric.bpcw;

    // Expand message bits into data codewords.
    let data_cws = bits_to_codewords(&msgbits, bpcw, ncws)?;
    let c = data_cws.len();
    let rsnc = ncws - c;
    let ecc = rs_codes(&data_cws, rsnc, bpcw)?;
    let mut full_cws = data_cws.clone();
    full_cws.extend_from_slice(&ecc);
    if full_cws.len() != ncws {
        return Err(EncodeError::capacity(
            "azteccode",
            full_cws.len(),
            ncws,
            "Maximum length exceeded",
        ));
    }

    // Mode message.
    let modebits: Vec<u8> = match format {
        Fmt::Full => {
            let mut mode: u32 = ((layers as u32 - 1) << 11) + (c as u32 - 1);
            if readerinit {
                mode |= 1 << 10;
            }
            let mut vals = vec![
                (mode >> 12) & 0xF,
                (mode >> 8) & 0xF,
                (mode >> 4) & 0xF,
                mode & 0xF,
            ];
            let ecc = rs_codes(&vals, 6, 4)?;
            vals.extend(ecc);
            let mut bits = Vec::with_capacity(vals.len() * 4);
            for &v in &vals {
                push_bits(&mut bits, v, 4);
            }
            bits
        }
        Fmt::Compact => {
            let mut mode: u32 = ((layers as u32 - 1) << 6) + (c as u32 - 1);
            if readerinit {
                mode |= 1 << 5;
            }
            let mut vals = vec![(mode >> 4) & 0xF, mode & 0xF];
            let ecc = rs_codes(&vals, 5, 4)?;
            vals.extend(ecc);
            let mut bits = Vec::with_capacity(vals.len() * 4);
            for &v in &vals {
                push_bits(&mut bits, v, 4);
            }
            bits
        }
        Fmt::Rune => {
            let v = rune_value.unwrap_or(0);
            let mut vals = vec![(v >> 4) & 0xF, v & 0xF];
            let ecc = rs_codes(&vals, 5, 4)?;
            vals.extend(ecc);
            for x in vals.iter_mut() {
                *x ^= 0xA;
            }
            let mut bits = Vec::with_capacity(vals.len() * 4);
            for &v in &vals {
                push_bits(&mut bits, v, 4);
            }
            bits
        }
    };

    // Assemble the data bit string.
    let databits_len = if format == Fmt::Full {
        layers * layers * 16 + layers * 112
    } else {
        layers * layers * 16 + layers * 88
    };
    let mut databits = vec![0u8; databits_len];
    let base = databits_len.saturating_sub(ncws * bpcw);
    for (i, &cw) in full_cws.iter().enumerate() {
        for k in 0..bpcw {
            let bit = ((cw >> (bpcw - 1 - k)) & 1) as u8;
            let pos = base + i * bpcw + k;
            if pos < databits.len() {
                databits[pos] = bit;
            }
        }
    }

    let dark = build_pixs(format, layers, &databits, &modebits);
    let size = (dark.len() as f64).sqrt() as usize;
    let size_u32 = size as u32;

    let segments = vec![
        Segment {
            id: "bullseye".into(),
            label: "Central bullseye finder pattern".into(),
            role: SegmentRole::Finder,
            group: SegmentGroup::Function,
            runs: Vec::new(),
            cells: Vec::new(),
            text: None,
        },
        Segment {
            id: "data".into(),
            label: "Aztec data and Reed-Solomon layers".into(),
            role: SegmentRole::Data,
            group: SegmentGroup::Data,
            runs: Vec::new(),
            cells: Vec::new(),
            text: None,
        },
    ];

    let mut meta = aztec_meta(text);
    meta.version = Some(match format {
        Fmt::Rune => "rune".to_string(),
        Fmt::Compact => format!("compact-{}", layers),
        Fmt::Full => format!("layers-{}", layers),
    });
    meta.ec_level = Some(format!("{}%", eclevel));
    meta.rows = Some(size_u32);
    meta.columns = Some(size_u32);

    Ok(Symbol {
        symbology: SymbologyId::Aztec,
        geometry: Geometry::Matrix {
            width: size_u32,
            height: size_u32,
            dark,
        },
        segments,
        codewords: None,
        meta,
    })
}
