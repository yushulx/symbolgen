//! MicroPDF417 encoder (ISO/IEC 24728).
//!
//! High-level compaction (Text with four sub-modes and dynamic latch/shift optimisation,
//! Numeric base-900 groups of up to 44 digits, Byte compaction, ECI and Macro 05/06),
//! GF(929) Reed-Solomon error correction, row address patterns and codeword cluster
//! patterns follow ISO/IEC 24728.

use crate::error::{EncodeError, EncodeResult};
use crate::model::{
    CodewordInfo, EncodeOptions, Geometry, Segment, SegmentGroup, SegmentRole, Symbol, SymbolMeta,
    SymbologyId,
};
use crate::tables::pdf417::CLUSTERS;

use super::datamatrix::parse_symbol_input;

// Compaction states.
const ST_T: i32 = 0;
const ST_N: i32 = 1;
const ST_B: i32 = 2;

// Text sub-modes.
#[allow(dead_code)]
const SM_A: i32 = 0;
#[allow(dead_code)]
const SM_L: i32 = 1;
#[allow(dead_code)]
const SM_M: i32 = 2;
#[allow(dead_code)]
const SM_P: i32 = 3;

// Mode / submode switching markers.
const TL: i32 = -1;
const NL: i32 = -2;
const BL: i32 = -3;
const BL6: i32 = -4;
const BS: i32 = -5;
const AL: i32 = -6;
const LL: i32 = -7;
const ML: i32 = -8;
const PL: i32 = -9;
const AS: i32 = -10;
const PS: i32 = -11;
const M05: i32 = -12;
const M06: i32 = -13;

const E: i32 = 20000;

/// Text mode character maps: rows are values 0..29, columns are sub-modes A, L, M, P.
const CHARMAP: [[i32; 4]; 30] = [
    [65, 97, 48, 59],
    [66, 98, 49, 60],
    [67, 99, 50, 62],
    [68, 100, 51, 64],
    [69, 101, 52, 91],
    [70, 102, 53, 92],
    [71, 103, 54, 93],
    [72, 104, 55, 95],
    [73, 105, 56, 96],
    [74, 106, 57, 126],
    [75, 107, 38, 33],
    [76, 108, 13, 13],
    [77, 109, 9, 9],
    [78, 110, 44, 44],
    [79, 111, 58, 58],
    [80, 112, 35, 10],
    [81, 113, 45, 45],
    [82, 114, 46, 46],
    [83, 115, 36, 36],
    [84, 116, 47, 47],
    [85, 117, 43, 34],
    [86, 118, 37, 124],
    [87, 119, 42, 42],
    [88, 120, 61, 40],
    [89, 121, 94, 41],
    [90, 122, PL, 63],
    [32, 32, 32, 123],
    [LL, AS, LL, 125],
    [ML, ML, AL, 39],
    [PS, PS, PS, AL],
];

/// Bit cost of latching between text sub-modes (from rows A, L, M, P to columns A, L, M, P).
const LATLEN: [[i32; 4]; 4] = [[0, 1, 1, 2], [2, 0, 1, 2], [1, 1, 0, 1], [1, 2, 2, 0]];

/// Bit cost of shifting to a text sub-mode (rows from A, L, M, P; columns to A, L, M, P).
const SHFTLEN: [[i32; 4]; 4] = [[E, E, E, 1], [1, E, E, 1], [E, E, E, 1], [E, E, E, E]];

fn latseq(x: usize, y: usize) -> &'static [i32] {
    match (x, y) {
        (0, 1) => &[LL],
        (0, 2) => &[ML],
        (0, 3) => &[ML, PL],
        (1, 0) => &[ML, AL],
        (1, 2) => &[ML],
        (1, 3) => &[ML, PL],
        (2, 0) => &[AL],
        (2, 1) => &[LL],
        (2, 3) => &[PL],
        (3, 0) => &[AL],
        (3, 1) => &[AL, LL],
        (3, 2) => &[AL, ML],
        _ => &[],
    }
}

/// Row address patterns: index 0 = left/right, index 1 = centre.
const RAPS_0: [u16; 52] = [
    802, 930, 946, 818, 882, 890, 826, 954, 922, 986, 970, 906, 778, 794, 786, 914, 978, 982, 980,
    916, 948, 932, 934, 942, 940, 936, 808, 812, 814, 806, 822, 950, 918, 790, 788, 820, 884, 868,
    870, 878, 876, 872, 840, 856, 860, 862, 846, 844, 836, 838, 834, 866,
];
const RAPS_1: [u16; 52] = [
    718, 590, 622, 558, 550, 566, 534, 530, 538, 570, 562, 546, 610, 626, 634, 762, 754, 758, 630,
    628, 612, 614, 582, 578, 706, 738, 742, 740, 748, 620, 556, 552, 616, 744, 712, 716, 708, 710,
    646, 654, 652, 668, 664, 696, 688, 656, 720, 592, 600, 604, 732, 734,
];

type Metric = (usize, usize, usize, usize, usize, usize); // columns, rows, ecw, rapl, rapc, rapr

const CCAMETRICS: [Metric; 17] = [
    (2, 5, 4, 39, 0, 19),
    (2, 6, 4, 1, 0, 33),
    (2, 7, 5, 32, 0, 12),
    (2, 8, 5, 8, 0, 40),
    (2, 9, 6, 14, 0, 46),
    (2, 10, 6, 43, 0, 23),
    (2, 12, 7, 20, 0, 52),
    (3, 4, 4, 11, 43, 23),
    (3, 5, 5, 1, 33, 13),
    (3, 6, 6, 5, 37, 17),
    (3, 7, 7, 15, 47, 27),
    (3, 8, 7, 21, 1, 33),
    (4, 3, 4, 40, 20, 52),
    (4, 4, 5, 43, 23, 3),
    (4, 5, 6, 46, 26, 6),
    (4, 6, 7, 34, 14, 46),
    (4, 7, 8, 29, 9, 41),
];

const NONCCAMETRICS: [Metric; 34] = [
    (1, 11, 7, 1, 0, 9),
    (1, 14, 7, 8, 0, 8),
    (1, 17, 7, 36, 0, 36),
    (1, 20, 8, 19, 0, 19),
    (1, 24, 8, 9, 0, 17),
    (1, 28, 8, 25, 0, 33),
    (2, 8, 8, 1, 0, 1),
    (2, 11, 9, 1, 0, 9),
    (2, 14, 9, 8, 0, 8),
    (2, 17, 10, 36, 0, 36),
    (2, 20, 11, 19, 0, 19),
    (2, 23, 13, 9, 0, 17),
    (2, 26, 15, 27, 0, 35),
    (3, 6, 12, 1, 1, 1),
    (3, 8, 14, 7, 7, 7),
    (3, 10, 16, 15, 15, 15),
    (3, 12, 18, 25, 25, 25),
    (3, 15, 21, 37, 37, 37),
    (3, 20, 26, 1, 17, 33),
    (3, 26, 32, 1, 9, 17),
    (3, 32, 38, 21, 29, 37),
    (3, 38, 44, 15, 31, 47),
    (3, 44, 50, 1, 25, 49),
    (4, 4, 8, 47, 19, 43),
    (4, 6, 12, 1, 1, 1),
    (4, 8, 14, 7, 7, 7),
    (4, 10, 16, 15, 15, 15),
    (4, 12, 18, 25, 25, 25),
    (4, 15, 21, 37, 37, 37),
    (4, 20, 26, 1, 17, 33),
    (4, 26, 32, 1, 9, 17),
    (4, 32, 38, 21, 29, 37),
    (4, 38, 44, 15, 31, 47),
    (4, 44, 50, 1, 25, 49),
];

struct TextMaps {
    vals: [[i16; 256]; 4],
    special: [[i16; 16]; 4],
    alltext: [bool; 256],
}

impl TextMaps {
    fn new() -> Self {
        let mut vals = [[-1i16; 256]; 4];
        let mut special = [[-1i16; 16]; 4];
        let mut alltext = [false; 256];
        for (row, entries) in CHARMAP.iter().enumerate() {
            for sm in 0..4 {
                let e = entries[sm];
                if (0..=255).contains(&e) {
                    vals[sm][e as usize] = row as i16;
                    alltext[e as usize] = true;
                } else if (-15..0).contains(&e) {
                    special[sm][(-e) as usize] = row as i16;
                }
            }
        }
        TextMaps {
            vals,
            special,
            alltext,
        }
    }
    fn get(&self, sm: usize, ch: i32) -> Option<i32> {
        if (0..=255).contains(&ch) {
            let v = self.vals[sm][ch as usize];
            if v >= 0 {
                return Some(i32::from(v));
            }
        } else if (-15..0).contains(&ch) {
            let v = self.special[sm][(-ch) as usize];
            if v >= 0 {
                return Some(i32::from(v));
            }
        }
        None
    }
    fn has(&self, sm: usize, ch: i32) -> bool {
        self.get(sm, ch).is_some()
    }
    fn is_text_char(&self, ch: i32) -> bool {
        (0..=127).contains(&ch) && self.alltext[ch as usize]
    }
}

#[derive(Clone)]
enum SeqItem {
    Marker(i32),
    Data(Vec<i32>),
}

fn push_bits_msb(out: &mut Vec<u8>, value: u32, count: usize) {
    for k in (0..count).rev() {
        out.push(((value >> k) & 1) as u8);
    }
}

/// MicroPDF417 byte compaction: groups of 6 bytes become 5 base-900 codewords; the
/// remaining bytes are stored verbatim.
fn enc_b(bytes: &[i32]) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::with_capacity(bytes.len() / 6 * 5 + bytes.len() % 6);
    let full = bytes.len() / 6;
    for k in 0..full {
        let b = &bytes[k * 6..k * 6 + 6];
        let mut n: u64 = 0;
        for &v in b {
            n = (n << 8) | (v as u64 & 0xff);
        }
        let mut group = [0u16; 5];
        for d in (0..5).rev() {
            group[d] = (n % 900) as u16;
            n /= 900;
        }
        out.extend_from_slice(&group);
    }
    for &v in &bytes[full * 6..] {
        out.push(v as u16);
    }
    out
}

/// MicroPDF417 numeric compaction: chunks of up to 44 digits, prefixed with sentinel `1`, are
/// converted to a minimal-length big-endian base-900 representation.
fn enc_n(digits: &[i32]) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::new();
    let mut k = 0usize;
    while k < digits.len() {
        let take = (digits.len() - k).min(44);
        let mut gmod: Vec<u8> = Vec::with_capacity(take + 1);
        gmod.push(1);
        for &d in &digits[k..k + take] {
            gmod.push((d - 48) as u8);
        }
        let mut rev: Vec<u16> = Vec::new();
        loop {
            let mut val: u32 = 0;
            let mut q: Vec<u8> = Vec::new();
            let mut started = false;
            for &dig in &gmod {
                val = val * 10 + u32::from(dig);
                if val >= 900 {
                    q.push((val / 900) as u8);
                    started = true;
                    val %= 900;
                } else if started {
                    q.push(0);
                }
            }
            rev.push(val as u16);
            if q.is_empty() {
                break;
            }
            gmod = q;
        }
        rev.reverse();
        out.extend_from_slice(&rev);
        k += take;
    }
    out
}

fn enc_e(msg_value: i32) -> Vec<u16> {
    let eci = -msg_value - 1_000_000;
    if eci <= 899 {
        vec![927, eci as u16]
    } else if eci <= 810_899 {
        vec![926, (eci / 900 - 1) as u16, (eci % 900) as u16]
    } else if eci <= 811_799 {
        vec![925, (eci - 810_900) as u16]
    } else {
        vec![]
    }
}

struct Gf929 {
    alog: Vec<u32>,
    log: Vec<u32>,
}

impl Gf929 {
    fn new() -> Self {
        let mut alog = vec![0u32; 929];
        let mut v: u32 = 1;
        for slot in alog.iter_mut() {
            *slot = v;
            v = (v * 3) % 929;
        }
        let mut log = vec![0u32; 929];
        for i in 1..929 {
            log[alog[i] as usize] = i as u32;
        }
        Gf929 { alog, log }
    }
    fn mul(&self, a: u32, b: u32) -> u32 {
        if a == 0 || b == 0 {
            return 0;
        }
        let s = (self.log[a as usize] + self.log[b as usize]) as usize % 928;
        self.alog[s]
    }
    fn gencoeffs(&self, k: usize) -> Vec<u32> {
        let mut coeffs = vec![0u32; k + 1];
        coeffs[0] = 1;
        for i in 1..=k {
            coeffs[i] = coeffs[i - 1];
            let ai = self.alog[i % 928];
            for j in (1..i).rev() {
                let p = self.mul(coeffs[j], ai);
                coeffs[j] = (p + coeffs[j - 1]) % 929;
            }
            coeffs[0] = self.mul(coeffs[0], ai);
        }
        coeffs.truncate(k);
        let mut q = k as isize - 1;
        while q >= 0 {
            coeffs[q as usize] = (929 - coeffs[q as usize]) % 929;
            q -= 2;
        }
        coeffs
    }
    fn parity(&self, data: &[u16], k: usize) -> Vec<u16> {
        if k == 0 {
            return Vec::new();
        }
        let coeffs = self.gencoeffs(k);
        let mut lfsr = vec![0u16; k];
        for &d in data {
            let fb = (u32::from(d) + 929 - u32::from(lfsr[0])) % 929;
            for j in 0..k - 1 {
                let prod = (coeffs[k - 1 - j] * fb) % 929;
                lfsr[j] = ((u32::from(lfsr[j + 1]) + prod) % 929) as u16;
            }
            lfsr[k - 1] = ((coeffs[0] * fb) % 929) as u16;
        }
        lfsr
    }
}

struct MpEncoder {
    maps: TextMaps,
    state: i32,
    submode: usize,
}

impl MpEncoder {
    fn new() -> Self {
        MpEncoder {
            maps: TextMaps::new(),
            state: ST_B,
            submode: 0,
        }
    }

    fn enc_t(&mut self, chars: &[i32], seq: &[SeqItem], seq_idx: usize) -> Vec<u16> {
        let mut curseq: [Vec<i32>; 4] = Default::default();
        let mut nxtseq: [Vec<i32>; 4] = Default::default();
        let mut curseqlen = [0usize; 4];
        let mut nxtseqlen: [usize; 4];
        let mut curlen = [E, E, E, E];
        curlen[self.submode] = 0;
        for &ch in chars {
            loop {
                let mut imp = false;
                for x in 0..4 {
                    for y in 0..4 {
                        let cost = curlen[x] + LATLEN[x][y];
                        if cost < curlen[y] {
                            curlen[y] = cost;
                            let mut v = curseq[x][..curseqlen[x]].to_vec();
                            v.extend_from_slice(latseq(x, y));
                            curseqlen[y] = v.len();
                            curseq[y] = v;
                            imp = true;
                        }
                    }
                }
                if !imp {
                    break;
                }
            }
            let mut nxtlen = [E, E, E, E];
            nxtseqlen = [0; 4];
            for x in 0..4 {
                if !self.maps.has(x, ch) {
                    continue;
                }
                let cost = curlen[x] + 1;
                if cost < nxtlen[x] {
                    nxtlen[x] = cost;
                    let mut v = curseq[x][..curseqlen[x]].to_vec();
                    v.push(ch);
                    nxtseqlen[x] = v.len();
                    nxtseq[x] = v;
                }
                for y in 0..4 {
                    if x != y {
                        let cost = curlen[y] + SHFTLEN[y][x] + 1;
                        if cost < nxtlen[y] {
                            nxtlen[y] = cost;
                            let mut v = curseq[y][..curseqlen[y]].to_vec();
                            v.push(if x == 0 { AS } else { PS });
                            v.push(ch);
                            nxtseqlen[y] = v.len();
                            nxtseq[y] = v;
                        }
                    }
                }
            }
            curlen = nxtlen;
            curseqlen = nxtseqlen;
            std::mem::swap(&mut curseq, &mut nxtseq);
        }
        let mut minseq = E;
        let mut txtseq: Vec<i32> = Vec::new();
        for k in 0..4 {
            if curlen[k] < minseq {
                minseq = curlen[k];
                txtseq = curseq[k][..curseqlen[k]].to_vec();
            }
        }
        let mut text: Vec<i32> = Vec::new();
        let mut k = 0usize;
        let mut submode = self.submode;
        while k < txtseq.len() {
            let ch = txtseq[k];
            let v = self.maps.get(submode, ch).unwrap_or(0);
            text.push(v);
            k += 1;
            if (ch == AS || ch == PS) && k < txtseq.len() {
                let next = txtseq[k];
                let sm = if ch == AS { 0 } else { 3 };
                let v2 = self.maps.get(sm, next).unwrap_or(0);
                text.push(v2);
                k += 1;
            }
            match ch {
                AL => submode = 0,
                LL => submode = 1,
                ML => submode = 2,
                PL => submode = 3,
                _ => {}
            }
        }
        if text.len() % 2 == 1 {
            let pad;
            if submode == 3 {
                pad = self.maps.get(3, AL).unwrap_or(0);
                submode = 0;
            } else {
                let mut nextecitext = false;
                let mut ti: usize = 0;
                let mut t = seq_idx + 1;
                while t < seq.len() {
                    ti = t;
                    match &seq[t] {
                        SeqItem::Marker(_) => {
                            nextecitext = false;
                            break;
                        }
                        SeqItem::Data(arr) => {
                            if arr.is_empty() || arr[0] > -1_000_000 {
                                break;
                            }
                            nextecitext = true;
                            t += 1;
                        }
                    }
                }
                if nextecitext {
                    let next_char = match &seq[ti] {
                        SeqItem::Data(a) if !a.is_empty() => a[0],
                        _ => 0,
                    };
                    let has_l = self.maps.has(1, next_char);
                    let has_p = self.maps.has(3, next_char);
                    if submode == 0 {
                        if has_l {
                            pad = self.maps.get(0, LL).unwrap_or(0);
                            submode = 1;
                        } else {
                            pad = self.maps.get(0, ML).unwrap_or(0);
                            submode = 2;
                        }
                    } else if submode == 2 {
                        if has_l {
                            pad = self.maps.get(2, LL).unwrap_or(0);
                            submode = 1;
                        } else if has_p {
                            pad = self.maps.get(2, PL).unwrap_or(0);
                            submode = 3;
                        } else {
                            pad = self.maps.get(2, AL).unwrap_or(0);
                            submode = 0;
                        }
                    } else {
                        pad = self.maps.get(1, ML).unwrap_or(0);
                        submode = 2;
                    }
                } else {
                    pad = self.maps.get(submode, PS).unwrap_or(0);
                }
            }
            text.push(pad);
        }
        self.submode = submode;
        let mut out = Vec::with_capacity(text.len() / 2);
        for p in 0..text.len() / 2 {
            out.push((text[2 * p] * 30 + text[2 * p + 1]) as u16);
        }
        out
    }

    fn encode_sequence(&mut self, msg: &[i32]) -> EncodeResult<Vec<u16>> {
        let msglen = msg.len();
        let maps = TextMaps::new();
        let mut num_digits = vec![0i32; msglen + 1];
        let mut num_text = vec![0i32; msglen + 1];
        let mut num_bytes = vec![0i32; msglen + 1];
        let mut is_eci = vec![false; msglen + 1];
        for i in (0..msglen).rev() {
            let ch = msg[i];
            if (48..=57).contains(&ch) {
                num_digits[i] = num_digits[i + 1] + 1;
            }
            if maps.is_text_char(ch) && num_digits[i] < 13 {
                num_text[i] = num_text[i + 1] + 1;
            }
            if ch >= 0 && num_text[i] < 5 && num_digits[i] < 13 {
                num_bytes[i] = num_bytes[i + 1] + 1;
            }
            is_eci[i] = ch <= -1_000_000;
        }

        let mut seq: Vec<SeqItem> = Vec::new();
        let mut state = ST_B;
        let mut p = 0usize;
        while p < msglen {
            if p == 0 && (msg[0] == M05 || msg[0] == M06) {
                seq.push(SeqItem::Marker(msg[0]));
                p += 1;
                continue;
            }
            if is_eci[p] {
                seq.push(SeqItem::Data(vec![msg[p]]));
                p += 1;
                continue;
            }
            let n = num_digits[p];
            if n >= 13 || (n == msglen as i32 && n >= 8) {
                let n = n as usize;
                seq.push(SeqItem::Marker(NL));
                seq.push(SeqItem::Data(msg[p..p + n].to_vec()));
                state = ST_N;
                p += n;
                continue;
            }
            let t = num_text[p];
            if t >= 5 {
                if state != ST_T {
                    seq.push(SeqItem::Marker(TL));
                }
                let t = t as usize;
                seq.push(SeqItem::Data(msg[p..p + t].to_vec()));
                state = ST_T;
                p += t;
                continue;
            }
            let b = num_bytes[p];
            if b < 1 {
                return Err(EncodeError::payload(
                    "micropdf417",
                    "unable to compact input data",
                ));
            }
            if b == 1 && state == ST_T {
                seq.push(SeqItem::Marker(BS));
                seq.push(SeqItem::Data(vec![msg[p]]));
                p += 1;
            } else {
                let marker = if b % 6 != 0 { BL } else { BL6 };
                seq.push(SeqItem::Marker(marker));
                let b = b as usize;
                seq.push(SeqItem::Data(msg[p..p + b].to_vec()));
                state = ST_B;
                p += b;
            }
        }

        let latch_cw = |m: i32| -> u16 {
            match m {
                TL => 900,
                BL => 901,
                BL6 => 924,
                NL => 902,
                BS => 913,
                M05 => 916,
                M06 => 917,
                _ => 900,
            }
        };

        let mut datcws: Vec<u16> = Vec::new();
        let mut i = 0usize;
        while i < seq.len() {
            let chars_clone = seq[i].clone();
            match chars_clone {
                SeqItem::Data(chars) => {
                    if !chars.is_empty() && chars[0] <= -1_000_000 {
                        if chars[0] < -1_811_799 {
                            return Err(EncodeError::param(
                                "micropdf417",
                                chars[0].to_string(),
                                "PDF417 supports ECIs 000000 to 811799",
                            ));
                        }
                        datcws.extend(enc_e(chars[0]));
                    } else {
                        match self.state {
                            ST_T => {
                                let cws = self.enc_t(&chars, &seq, i);
                                datcws.extend(cws);
                            }
                            ST_N => datcws.extend(enc_n(&chars)),
                            _ => datcws.extend(enc_b(&chars)),
                        }
                    }
                }
                SeqItem::Marker(m) => {
                    datcws.push(latch_cw(m));
                    match m {
                        TL => {
                            self.state = ST_T;
                            self.submode = 0;
                        }
                        NL => self.state = ST_N,
                        BL | BL6 => self.state = ST_B,
                        BS => {
                            i += 1;
                            if let Some(SeqItem::Data(bytes)) = seq.get(i) {
                                datcws.extend(enc_b(bytes));
                            }
                        }
                        M05 => {
                            if let Some(SeqItem::Marker(NL)) = seq.get(i + 1) {
                                i += 1;
                            }
                            self.state = ST_N;
                        }
                        M06 => {
                            if let Some(SeqItem::Marker(TL)) = seq.get(i + 1) {
                                i += 1;
                            }
                            self.state = ST_T;
                            self.submode = 2;
                        }
                        _ => {}
                    }
                }
            }
            i += 1;
        }
        Ok(datcws)
    }
}

fn parse_version(version: &str) -> EncodeResult<(usize, usize)> {
    let Some((rs, cs)) = version.split_once('x') else {
        return Err(EncodeError::param(
            "version",
            version,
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
            version,
            "version must be formatted as RxC",
        ));
    }
    let r = rs
        .parse::<usize>()
        .map_err(|_| EncodeError::param("version", version, "version must be formatted as RxC"))?;
    let c = cs
        .parse::<usize>()
        .map_err(|_| EncodeError::param("version", version, "version must be formatted as RxC"))?;
    Ok((r, c))
}

fn parse_raw_codewords(text: &str) -> EncodeResult<Vec<u16>> {
    let b = text.as_bytes();
    let mut out: Vec<u16> = Vec::new();
    let mut i = 0usize;
    loop {
        if i + 4 > b.len() {
            break;
        }
        if b[i] != b'^' {
            break;
        }
        if !(b[i + 1].is_ascii_digit() && b[i + 2].is_ascii_digit() && b[i + 3].is_ascii_digit()) {
            break;
        }
        let v = u32::from(b[i + 1] - b'0') * 100
            + u32::from(b[i + 2] - b'0') * 10
            + u32::from(b[i + 3] - b'0');
        if v > 928 {
            return Err(EncodeError::param(
                "raw",
                v.to_string(),
                "Raw codewords must be 0 to 928",
            ));
        }
        out.push(v as u16);
        i += 4;
    }
    if i != b.len() {
        return Err(EncodeError::payload(
            "micropdf417",
            "Raw codewords must be formatted as ^NNN",
        ));
    }
    Ok(out)
}

/// Logical rows plus row geometry for composite-component construction.
pub(crate) struct MicroCcCore {
    pub rows: Vec<Vec<u8>>,
    pub width: usize,
    pub rowmult: usize,
}

fn build_micropdf417_symbol(
    datcws: Vec<u16>,
    rows_opt: usize,
    cols_opt: usize,
    cca: bool,
    rowmult: usize,
) -> EncodeResult<(Symbol, MicroCcCore)> {
    // Select the first metric that fits.
    let metrics: &[Metric] = if cca { &CCAMETRICS } else { &NONCCAMETRICS };
    let mut chosen: Option<Metric> = None;
    for &m in metrics {
        let (c, r, k, _, _, _) = m;
        let ncws = r * c - k;
        if datcws.len() > ncws {
            continue;
        }
        if rows_opt != 0 && rows_opt != r {
            continue;
        }
        if cols_opt != 0 && cols_opt != c {
            continue;
        }
        chosen = Some(m);
        break;
    }
    let metric = chosen.ok_or_else(|| {
        EncodeError::capacity(
            "micropdf417",
            datcws.len(),
            0,
            "Maximum length exceeded or invalid size",
        )
    })?;
    let (c, r, k, rapl, rapc, rapr) = metric;
    let n = r * c - k;
    let mut cws: Vec<u16> = vec![900; r * c];
    cws[..datcws.len()].copy_from_slice(&datcws);
    let gf = Gf929::new();
    let parity = gf.parity(&cws[..n], k);
    for (i, &v) in parity.iter().enumerate() {
        cws[n + i] = v;
    }

    let rwid: usize = if c == 3 && cca {
        72
    } else {
        [38usize, 55, 82, 99][c - 1]
    };
    let mut logical_rows: Vec<Vec<u8>> = Vec::with_capacity(r);
    for i in 0..r {
        let clst = (i + rapl - 1) % 3;
        let mut row: Vec<u8> = Vec::with_capacity(rwid);
        let left_rap = |out: &mut Vec<u8>, idx: usize| {
            let v = u32::from(RAPS_0[idx]);
            push_bits_msb(out, v, 10);
        };
        let center_rap = |out: &mut Vec<u8>, idx: usize| {
            let v = u32::from(RAPS_1[idx]);
            push_bits_msb(out, v, 10);
        };
        let cw_bits = |out: &mut Vec<u8>, cw: u16| {
            let v = CLUSTERS[clst][cw as usize];
            push_bits_msb(out, v, 17);
        };
        match c {
            1 => {
                left_rap(&mut row, (i + rapl - 1) % 52);
                cw_bits(&mut row, cws[i]);
                left_rap(&mut row, (i + rapr - 1) % 52);
            }
            2 => {
                left_rap(&mut row, (i + rapl - 1) % 52);
                cw_bits(&mut row, cws[i * 2]);
                cw_bits(&mut row, cws[i * 2 + 1]);
                left_rap(&mut row, (i + rapr - 1) % 52);
            }
            3 => {
                if !cca {
                    left_rap(&mut row, (i + rapl - 1) % 52);
                }
                cw_bits(&mut row, cws[i * 3]);
                center_rap(&mut row, (i + rapc - 1) % 52);
                cw_bits(&mut row, cws[i * 3 + 1]);
                cw_bits(&mut row, cws[i * 3 + 2]);
                left_rap(&mut row, (i + rapr - 1) % 52);
            }
            _ => {
                left_rap(&mut row, (i + rapl - 1) % 52);
                cw_bits(&mut row, cws[i * 4]);
                cw_bits(&mut row, cws[i * 4 + 1]);
                center_rap(&mut row, (i + rapc - 1) % 52);
                cw_bits(&mut row, cws[i * 4 + 2]);
                cw_bits(&mut row, cws[i * 4 + 3]);
                left_rap(&mut row, (i + rapr - 1) % 52);
            }
        }
        row.push(1);
        debug_assert_eq!(row.len(), rwid);
        logical_rows.push(row);
    }
    let mut dark: Vec<u8> = Vec::with_capacity(rwid * r * rowmult);
    for row in &logical_rows {
        for _ in 0..rowmult {
            dark.extend_from_slice(row);
        }
    }

    let segments = vec![Segment {
        id: "rows".into(),
        label: "MicroPDF417 rows with row address patterns and codeword clusters".into(),
        role: SegmentRole::Data,
        group: SegmentGroup::Data,
        runs: Vec::new(),
        cells: Vec::new(),
        text: None,
    }];

    let core = MicroCcCore {
        rows: logical_rows,
        width: rwid,
        rowmult,
    };
    let symbol = Symbol {
        symbology: SymbologyId::MicroPdf417,
        geometry: Geometry::Matrix {
            width: rwid as u32,
            height: (r * rowmult) as u32,
            dark,
        },
        segments,
        codewords: Some(CodewordInfo {
            codewords: cws.clone(),
            data_codewords: n,
            payload_codewords: datcws.len(),
            pad_codewords: n.saturating_sub(datcws.len()),
            ec_codewords: k,
            parity_start: n,
            num_blocks: 1,
            blocks: Vec::new(),
            placement: Vec::new(),
            repair_budget: k / 2,
        }),
        meta: SymbolMeta {
            symbology: SymbologyId::MicroPdf417,
            version: Some(format!("{}x{}", c, r)),
            ec_level: None,
            mask: None,
            rows: Some(r as u32),
            columns: Some(c as u32),
            eci: None,
            symbology_identifier: SymbologyId::MicroPdf417.symbology_identifier().to_string(),
            hri: String::new(),
            quiet_zone: SymbologyId::MicroPdf417.default_quiet_zone(),
        },
    };
    Ok((symbol, core))
}
/// Encodes a MicroPDF417 symbol into the unified `Symbol` model.
pub fn encode_micropdf417_symbol(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if text.len() > 5000 {
        return Err(EncodeError::length(
            "micropdf417",
            text.len(),
            "The input data is too long",
        ));
    }
    let extra = opts.extra.as_ref();
    let extra_bool =
        |key: &str| -> Option<bool> { extra.and_then(|m| m.get(key)).and_then(|v| v.as_bool()) };
    let rowmult: i64 = opts
        .row_mult
        .map(i64::from)
        .or_else(|| {
            extra
                .and_then(|m| m.get("rowmult"))
                .and_then(|v| v.as_i64())
        })
        .unwrap_or(2);
    if rowmult <= 0 || rowmult > 50 {
        return Err(EncodeError::param(
            "rowmult",
            rowmult.to_string(),
            "The row multiplier must be greater than 0 and at most 50",
        ));
    }
    let cca = opts.cca.or_else(|| extra_bool("cca")).unwrap_or(false);
    let ccb = opts.ccb.or_else(|| extra_bool("ccb")).unwrap_or(false);
    let raw = opts.raw.or_else(|| extra_bool("raw")).unwrap_or(false);
    if (cca && ccb) || (cca && raw) || (ccb && raw) {
        return Err(EncodeError::param(
            "cca",
            "true",
            "Cannot combine cca, ccb and raw",
        ));
    }

    let mut rows_opt = opts.rows.unwrap_or(0) as usize;
    let mut cols_opt = opts.columns.unwrap_or(0) as usize;
    if let Some(v) = opts.version.as_deref().or(opts.version_str.as_deref()) {
        if !v.is_empty() && v != "unset" {
            let (r, c) = parse_version(v)?;
            rows_opt = r;
            cols_opt = c;
        }
    }

    let datcws: Vec<u16> = if raw || cca {
        parse_raw_codewords(text)?
    } else if ccb {
        let mut cws = vec![920u16, if text.len() % 6 == 0 { 924 } else { 901 }];
        let bytes: Vec<i32> = text.bytes().map(i32::from).collect();
        cws.extend(enc_b(&bytes));
        cws
    } else {
        let parse = opts.parse.unwrap_or(false);
        let parsefnc = opts.parsefnc.unwrap_or(false);
        let mut msg = if parse || parsefnc {
            parse_symbol_input(text.as_bytes(), parse, parsefnc, false)?
        } else {
            text.bytes().map(i32::from).collect()
        };
        if msg.contains(&-1) {
            return Err(EncodeError::payload(
                "micropdf417",
                "Unknown function character: FNC1",
            ));
        }
        // Macro 05/06 compression.
        let msglen = msg.len();
        if msglen >= 9
            && msg[0] == 91
            && msg[1] == 41
            && msg[2] == 62
            && msg[3] == 30
            && msg[4] == 48
            && msg[6] == 29
            && msg[msglen - 2] == 30
            && msg[msglen - 1] == 4
        {
            let marker = if msg[5] == 53 {
                Some(M05)
            } else if msg[5] == 54 {
                Some(M06)
            } else {
                None
            };
            if let Some(m) = marker {
                let mut compressed = Vec::with_capacity(msglen - 6);
                compressed.push(m);
                compressed.extend_from_slice(&msg[7..msglen - 2]);
                msg = compressed;
            }
        }
        if msg.len() > 366 {
            return Err(EncodeError::length(
                "micropdf417",
                msg.len(),
                "The input data is too long",
            ));
        }
        let mut enc = MpEncoder::new();
        enc.encode_sequence(&msg)?
    };

    let rowmult = rowmult as usize;
    let (symbol, _core) = build_micropdf417_symbol(datcws, rows_opt, cols_opt, cca, rowmult)?;
    Ok(symbol)
}

/// Builds a CC-A composite component (raw codewords) for GS1 composite symbols.
pub(crate) fn encode_micropdf417_cca(
    cws: &[u16],
    columns: u32,
    rowmult: u32,
) -> EncodeResult<MicroCcCore> {
    let (_, core) =
        build_micropdf417_symbol(cws.to_vec(), 0, columns as usize, true, rowmult as usize)?;
    Ok(core)
}

/// Builds a CC-B composite component (raw bytes) for GS1 composite symbols.
pub(crate) fn encode_micropdf417_ccb(
    bytes: &[u8],
    columns: u32,
    rowmult: u32,
) -> EncodeResult<MicroCcCore> {
    if bytes.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    let mut cws = vec![920u16, if bytes.len() % 6 == 0 { 924 } else { 901 }];
    let chars: Vec<i32> = bytes.iter().map(|&b| i32::from(b)).collect();
    cws.extend(enc_b(&chars));
    let (_, core) = build_micropdf417_symbol(cws, 0, columns as usize, false, rowmult as usize)?;
    Ok(core)
}
