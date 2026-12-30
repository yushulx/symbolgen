//! MaxiCode encoder (ISO/IEC 16023), supporting symbol modes 2, 3, 4, 5 and 6.
//!
//! Uses dynamic-programming high-level compaction across code sets A..E with numeric compaction
//! (`NS`) and extended channel interpretation (ECI), Reed-Solomon parity over GF(64) with primitive
//! polynomial `x^6 + x + 1` (`0x43`), and hexagonal module placement via the AIM/BWIPP module map.
//! Algorithm follows BWIPP `maxicode` (MIT license, see `NOTICE`).

use crate::error::{EncodeError, EncodeResult};
use crate::model::{EncodeOptions, Geometry, Symbol, SymbolMeta, SymbologyId};
use crate::tables::maxicode::{
    MAXI_FIXED_DARK, MAXI_LATCHLEN, MAXI_LATCHSEQ, MAXI_MODMAP, MAXI_PAD_CODE, MAXI_SETA,
    MAXI_SETB, MAXI_SETC, MAXI_SETD, MAXI_SETE,
};

use super::dotcode::parse_caret_input;

fn lookup(table: &[(i32, u8)], key: i32) -> Option<i32> {
    match table.binary_search_by_key(&key, |&(k, _)| k) {
        Ok(idx) => Some(i32::from(table[idx].1)),
        Err(_) => None,
    }
}

fn set_table(set: usize) -> &'static [(i32, u8)] {
    match set {
        0 => &MAXI_SETA,
        1 => &MAXI_SETB,
        2 => &MAXI_SETC,
        3 => &MAXI_SETD,
        4 => &MAXI_SETE,
        _ => unreachable!(),
    }
}

/// Multiplication in GF(64) with primitive polynomial `x^6 + x + 1` (`0x43`).
pub(crate) fn gf64_mul(a: u8, b: u8) -> u8 {
    if a == 0 || b == 0 {
        return 0;
    }
    // Carry-less (polynomial) multiplication followed by reduction modulo x^6 + x + 1.
    let mut aa = u32::from(a);
    let mut bb = u32::from(b);
    let mut v = 0u32;
    while bb != 0 {
        if bb & 1 != 0 {
            v ^= aa;
        }
        aa <<= 1;
        bb >>= 1;
    }
    for bit in (6..=12).rev() {
        if v & (1 << bit) != 0 {
            v ^= 0x43u32 << (bit - 6);
        }
    }
    (v & 0x3f) as u8
}

fn gf64_pow2(exp: usize) -> u8 {
    let mut acc = 1u8;
    for _ in 0..(exp % 63) {
        acc = gf64_mul(acc, 2);
    }
    acc
}

/// Generator polynomial coefficients in ascending powers (`x^0` first) without leading `x^k` term.
fn maxi_gencoeffs(k: usize) -> Vec<u8> {
    let mut p: Vec<u8> = vec![1];
    for i in 1..=k {
        let ai = gf64_pow2(i);
        let mut next = vec![0u8; p.len() + 1];
        for (j, &c) in p.iter().enumerate() {
            next[j] ^= gf64_mul(c, ai);
            next[j + 1] ^= c;
        }
        p = next;
    }
    p.truncate(k);
    p
}

fn maxi_rs(data: &[u8], nc: usize) -> Vec<u8> {
    let coeffs = maxi_gencoeffs(nc);
    let mut lfsr = vec![0u8; nc];
    for &d in data {
        let fb = d ^ lfsr[0];
        for j in 0..nc.saturating_sub(1) {
            lfsr[j] = lfsr[j + 1] ^ gf64_mul(coeffs[nc - 1 - j], fb);
        }
        lfsr[nc - 1] = gf64_mul(coeffs[0], fb);
    }
    lfsr
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpKind {
    Eci,
    Ns,
    Direct(usize),
    Sha1,
    Sha2,
    Sha3,
    Shb,
    Shc,
    Shd,
    She,
}

#[derive(Clone, Debug)]
struct Op {
    kind: OpKind,
    intake: usize,
    output: usize,
    sets: u32,
}

impl Op {
    fn output_len(&self, c: i32) -> usize {
        match self.kind {
            OpKind::Eci => {
                let eci = -c - 1_000_000;
                if eci < 32 {
                    2
                } else if eci < 1024 {
                    3
                } else if eci < 32768 {
                    4
                } else {
                    5
                }
            }
            _ => self.output,
        }
    }

    fn encode(&self, msg: &[i32], n: usize) -> Vec<i32> {
        let get_in = |s: usize, key: i32| lookup(set_table(s), key).unwrap_or(0);
        match self.kind {
            OpKind::Eci => {
                let eci = -msg[n] - 1_000_000;
                let mut v = vec![27];
                if eci < 32 {
                    v.push(eci);
                } else if eci < 1024 {
                    v.push((eci >> 6) | 32);
                    v.push(eci & 63);
                } else if eci < 32768 {
                    v.push((eci >> 12) | 48);
                    v.push((eci >> 6) & 63);
                    v.push(eci & 63);
                } else {
                    v.push((eci >> 18) | 56);
                    v.push((eci >> 12) & 63);
                    v.push((eci >> 6) & 63);
                    v.push(eci & 63);
                }
                v
            }
            OpKind::Ns => {
                let mut num: u32 = 0;
                for k in 0..9 {
                    num = num * 10 + (msg[n + k] - 48) as u32;
                }
                vec![
                    31,
                    (num >> 24) as i32,
                    ((num >> 18) & 63) as i32,
                    ((num >> 12) & 63) as i32,
                    ((num >> 6) & 63) as i32,
                    (num & 63) as i32,
                ]
            }
            OpKind::Direct(s) => vec![get_in(s, msg[n])],
            OpKind::Sha1 => vec![59, get_in(0, msg[n])],
            OpKind::Sha2 => vec![56, get_in(0, msg[n]), get_in(0, msg[n + 1])],
            OpKind::Sha3 => vec![
                57,
                get_in(0, msg[n]),
                get_in(0, msg[n + 1]),
                get_in(0, msg[n + 2]),
            ],
            OpKind::Shb => vec![59, get_in(1, msg[n])],
            OpKind::Shc => vec![60, get_in(2, msg[n])],
            OpKind::Shd => vec![61, get_in(3, msg[n])],
            OpKind::She => vec![62, get_in(4, msg[n])],
        }
    }
}

/// Intermediate artefacts exposed for differential testing against reference encoders.
#[doc(hidden)]
pub struct MaxiDebug {
    pub encmsg: Vec<i32>,
    pub mode: i32,
    pub pri: Vec<u8>,
    pub sec: Vec<u8>,
    pub codewords: Vec<u8>,
    pub pix_indices: Vec<u16>,
}

struct Primary23Fields {
    ccode: String,
    scode: String,
    pcode: Vec<u8>,
}

fn preprocess_mode23(msg: &[i32], mode: i32) -> EncodeResult<(Vec<i32>, Primary23Fields)> {
    let msglen = msg.len();
    let mut bar: Vec<u8> = Vec::with_capacity(msglen);
    let mut barlen = msglen;
    for (i, &v) in msg.iter().enumerate() {
        if v < 0 {
            barlen = i;
            break;
        }
        bar.push(v as u8);
    }
    let tail_start = barlen;
    let difflen = msglen - barlen;
    bar.truncate(barlen);

    let mut fid: Vec<u8> = Vec::new();
    if barlen >= 9
        && &bar[0..7] == b"[)>\x1e01\x1d"
        && bar[7].is_ascii_digit()
        && bar[8].is_ascii_digit()
    {
        fid = bar[0..9].to_vec();
        bar = bar[9..barlen].to_vec();
    }

    let mut parts: Vec<&[u8]> = Vec::new();
    let mut rest: &[u8] = &bar;
    for _ in 0..3 {
        if let Some(pos) = rest.iter().position(|&b| b == 0x1d) {
            parts.push(&rest[..pos]);
            rest = &rest[pos + 1..];
        } else {
            return Err(EncodeError::payload(
                "maxicode",
                "Expected postcode, country code and service class separated by group separators (0x1D)",
            ));
        }
    }
    let pcode = parts[0];
    let ccode = parts[1];
    let scode = parts[2];

    if mode == 2 {
        if pcode.is_empty() || pcode.len() > 9 || !pcode.iter().all(|b| b.is_ascii_digit()) {
            return Err(EncodeError::payload(
                "maxicode",
                "A mode 2 postcode must not be empty or exceed 9 digits",
            ));
        }
    } else {
        if pcode.is_empty()
            || pcode.len() > 6
            || !pcode
                .iter()
                .all(|&b| b == 32 || (34..=58).contains(&b) || (65..=90).contains(&b))
        {
            return Err(EncodeError::payload(
                "maxicode",
                "A mode 3 postcode must not be empty or exceed 6 alphanumeric characters",
            ));
        }
    }
    if ccode.len() != 3 || !ccode.iter().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::payload(
            "maxicode",
            "Country code must be three digits",
        ));
    }
    if scode.len() != 3 || !scode.iter().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::payload(
            "maxicode",
            "Service class must be three digits",
        ));
    }

    let mut barcode: Vec<u8> = Vec::new();
    barcode.extend_from_slice(&fid);
    barcode.extend_from_slice(rest);
    let mut out: Vec<i32> = barcode.iter().map(|&b| i32::from(b)).collect();
    out.extend_from_slice(&msg[tail_start..tail_start + difflen]);

    Ok((
        out,
        Primary23Fields {
            ccode: String::from_utf8_lossy(ccode).into_owned(),
            scode: String::from_utf8_lossy(scode).into_owned(),
            pcode: pcode.to_vec(),
        },
    ))
}

pub fn encode_maxicode_symbol(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    let (sym, _) = encode_maxicode_debug(text, opts)?;
    Ok(sym)
}

/// Encodes MaxiCode and returns debug intermediates for golden-vector testing.
#[doc(hidden)]
pub fn encode_maxicode_debug(
    text: &str,
    opts: &EncodeOptions,
) -> EncodeResult<(Symbol, MaxiDebug)> {
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if text.len() > 1000 {
        return Err(EncodeError::capacity(
            "maxicode",
            text.len(),
            1000,
            "The input data is too long",
        ));
    }

    let mode: i32 = if let Some(m) = opts.mode_maxi {
        i32::from(m)
    } else if let Some(m_str) = &opts.mode {
        m_str.parse::<i32>().unwrap_or(-1)
    } else {
        -1
    };
    if mode != -1 && !(2..=6).contains(&mode) {
        return Err(EncodeError::param(
            "mode",
            mode.to_string(),
            "MaxiCode mode must be 2 to 6",
        ));
    }
    let sam: i32 = opts.sam.unwrap_or(-1);
    if sam != -1 {
        let ok =
            (12..=88).contains(&sam) && (2..=8).contains(&(sam % 10)) && (sam / 10) <= (sam % 10);
        if !ok {
            return Err(EncodeError::param(
                "sam",
                sam.to_string(),
                "SAM must be formatted as NM for Nth of M symbols, from 2 to 8 symbols",
            ));
        }
    }

    let parse = opts.parse.unwrap_or(false);
    let parsefnc = opts.parsefnc.unwrap_or(false);
    let raw_msg = parse_caret_input(text.as_bytes(), parse, parsefnc, true, None, None)?;

    let (msg, p23_fields): (Vec<i32>, Option<Primary23Fields>) = if mode == 2 || mode == 3 {
        let (m, f) = preprocess_mode23(&raw_msg, mode)?;
        (m, Some(f))
    } else {
        (raw_msg, None)
    };
    let msglen = msg.len();
    if msglen > 138 {
        return Err(EncodeError::capacity(
            "maxicode",
            msglen,
            138,
            "The input data is too long",
        ));
    }

    let mut have = [false; 5];
    let mut havei = false;
    for &c in &msg {
        if c <= -1_000_000 {
            havei = true;
        } else if !((28..=30).contains(&c)) && c != 32 {
            for s in 1..5 {
                if lookup(set_table(s), c).is_some() {
                    have[s] = true;
                }
            }
        }
    }

    let mut priority: Vec<usize> = vec![0];
    if have[1] {
        priority.push(1);
    }
    if have[4] {
        priority.push(4);
    }
    if have[2] {
        priority.push(2);
    }
    if have[3] {
        priority.push(3);
    }
    let priority_rest: Vec<usize> = priority[1..].to_vec();

    let mut op_tab: Vec<Op> = Vec::new();
    if havei {
        op_tab.push(Op {
            kind: OpKind::Eci,
            intake: 1,
            output: 0,
            sets: 31,
        });
    }
    op_tab.push(Op {
        kind: OpKind::Ns,
        intake: 9,
        output: 6,
        sets: 31,
    });
    op_tab.push(Op {
        kind: OpKind::Direct(0),
        intake: 1,
        output: 1,
        sets: 1,
    });
    if have[1] {
        op_tab.push(Op {
            kind: OpKind::Direct(1),
            intake: 1,
            output: 1,
            sets: 2,
        });
    }
    if have[2] {
        op_tab.push(Op {
            kind: OpKind::Direct(2),
            intake: 1,
            output: 1,
            sets: 4,
        });
    }
    if have[3] {
        op_tab.push(Op {
            kind: OpKind::Direct(3),
            intake: 1,
            output: 1,
            sets: 8,
        });
    }
    if have[4] {
        op_tab.push(Op {
            kind: OpKind::Direct(4),
            intake: 1,
            output: 1,
            sets: 16,
        });
    }
    op_tab.push(Op {
        kind: OpKind::Sha1,
        intake: 1,
        output: 2,
        sets: 2,
    });
    op_tab.push(Op {
        kind: OpKind::Sha2,
        intake: 2,
        output: 3,
        sets: 2,
    });
    op_tab.push(Op {
        kind: OpKind::Sha3,
        intake: 3,
        output: 4,
        sets: 2,
    });
    if have[1] {
        op_tab.push(Op {
            kind: OpKind::Shb,
            intake: 1,
            output: 2,
            sets: 1,
        });
    }
    if have[2] {
        op_tab.push(Op {
            kind: OpKind::Shc,
            intake: 1,
            output: 2,
            sets: 27,
        });
    }
    if have[3] {
        op_tab.push(Op {
            kind: OpKind::Shd,
            intake: 1,
            output: 2,
            sets: 23,
        });
    }
    if have[4] {
        op_tab.push(Op {
            kind: OpKind::She,
            intake: 1,
            output: 2,
            sets: 15,
        });
    }

    let max_int: i64 = 0x7fff_ffff;
    let mut best_length = vec![[0i64; 5]; 16];
    let mut best_origin = vec![[0usize; 5]; 16];
    let mut prior_code_set = vec![[0usize; 5]; msglen.max(1)];
    let mut path_op = vec![[0usize; 5]; msglen.max(1)];

    let mut digits = 0usize;
    let mut num_a = 0usize;

    for n in 0..msglen {
        let c = msg[n];
        digits = if (48..58).contains(&c) { digits + 1 } else { 0 };
        num_a = if lookup(&MAXI_SETA, c).is_some() {
            num_a + 1
        } else {
            0
        };

        let row_idx = n & 15;
        for &state in &priority {
            let mut best = max_int;
            for (op_idx, op) in op_tab.iter().enumerate() {
                if (op.sets & (1 << state)) == 0 {
                    continue;
                }
                let ok = match op.kind {
                    OpKind::Eci => c <= -1_000_000,
                    OpKind::Ns => digits >= 9,
                    OpKind::Direct(s) => lookup(set_table(s), c).is_some(),
                    OpKind::Sha1 => num_a >= 1,
                    OpKind::Sha2 => num_a >= 2,
                    OpKind::Sha3 => num_a >= 3,
                    OpKind::Shb => lookup(&MAXI_SETB, c).is_some(),
                    OpKind::Shc => lookup(&MAXI_SETC, c).is_some(),
                    OpKind::Shd => lookup(&MAXI_SETD, c).is_some(),
                    OpKind::She => lookup(&MAXI_SETE, c).is_some(),
                };
                if !ok {
                    continue;
                }
                let m = ((n as isize - op.intake as isize) & 15) as usize;
                let org = best_origin[m][state];
                let cand = best_length[m][org]
                    + i64::from(MAXI_LATCHLEN[state][org])
                    + op.output_len(c) as i64;
                if best > cand {
                    best = cand;
                    path_op[n][state] = op_idx;
                    prior_code_set[n][state] = org;
                }
            }
            best_length[row_idx][state] = best;
        }

        for &state in &priority {
            let mut org = 0usize;
            let mut orglen = best_length[row_idx][0] + i64::from(MAXI_LATCHLEN[state][0]);
            for &p in &priority_rest {
                let v = best_length[row_idx][p] + i64::from(MAXI_LATCHLEN[state][p]);
                if v < orglen {
                    orglen = v;
                    org = p;
                }
            }
            best_origin[row_idx][state] = org;
        }
    }

    let maxlen: i32 = if mode == 5 {
        77
    } else if mode <= 3 {
        84
    } else {
        93
    };

    let last_row = if msglen == 0 { 0 } else { (msglen - 1) & 15 };
    let mut state = 0usize;
    let mut best_len = max_int;
    for &p in &priority {
        let v = best_length[last_row][p];
        if v < best_len {
            best_len = v;
            state = p;
        }
    }
    let j = best_len as i32;

    let final_code_set = if MAXI_PAD_CODE[state] == 0 { 0 } else { state };
    let need_latch_a = MAXI_PAD_CODE[state] == 0 && j < maxlen;
    let arr_len = if need_latch_a { j + 1 } else { j.max(0) } as usize;
    let mut out_arr: Vec<i32> = vec![0; arr_len];
    if need_latch_a && (j as usize) < out_arr.len() {
        out_arr[j as usize] = 58;
    }
    let padval = i32::from(MAXI_PAD_CODE[final_code_set]);
    let mut len_left = j;

    let mut n = msglen as i32;
    while n > 0 {
        let pcs = prior_code_set[(n - 1) as usize][state];
        let op_idx = path_op[(n - 1) as usize][state];
        let op = &op_tab[op_idx];
        n -= op.intake as i32;
        let output = op.encode(&msg, n.max(0) as usize);
        let latch = MAXI_LATCHSEQ[state][pcs];
        len_left -= latch.len() as i32 + output.len() as i32;
        let mut pos = len_left.max(0) as usize;
        for &l in latch {
            if pos < out_arr.len() {
                out_arr[pos] = i32::from(l);
            }
            pos += 1;
        }
        for &o in &output {
            if pos < out_arr.len() {
                out_arr[pos] = o;
            }
            pos += 1;
        }
        state = pcs;
    }

    let mut encmsg: Vec<i32> = Vec::new();
    if sam != -1 {
        let pad_code_a = lookup(&MAXI_SETA, -2).unwrap_or(33);
        encmsg.push(pad_code_a);
        encmsg.push(((sam / 10) - 1) * 8 + ((sam % 10) - 1));
    }
    encmsg.extend_from_slice(&out_arr);

    let (pri, sec, final_mode): (Vec<u8>, Vec<u8>, i32);
    if mode == 2 || mode == 3 {
        if encmsg.len() > 84 {
            return Err(EncodeError::capacity(
                "maxicode",
                encmsg.len(),
                84,
                "The secondary message is too long",
            ));
        }
        let f = p23_fields.as_ref().expect("mode 2/3 fields computed");
        let mut mdb = [b'0'; 4];
        write_radix_right(&mut mdb, mode as u32, 2);
        let mut ccb = [b'0'; 10];
        write_radix_right(&mut ccb, f.ccode.parse::<u32>().unwrap_or(0), 2);
        let mut scb = [b'0'; 10];
        write_radix_right(&mut scb, f.scode.parse::<u32>().unwrap_or(0), 2);

        let mut pcb = [b'0'; 36];
        if mode == 2 {
            let mut pc = f.pcode.clone();
            if f.ccode == "840" && pc.len() == 5 {
                let mut buf = b"     0000".to_vec();
                buf[..5].copy_from_slice(&pc);
                pc = buf;
            }
            write_radix_right(&mut pcb[0..6], pc.len() as u32, 2);
            let pv = pc
                .iter()
                .fold(0u32, |acc, &b| acc * 10 + u32::from(b.saturating_sub(b'0')));
            write_radix_right(&mut pcb[6..36], pv, 2);
        } else {
            let mut pbuf = b"      ".to_vec();
            let take = f.pcode.len().min(6);
            pbuf[..take].copy_from_slice(&f.pcode[..take]);
            for i in 0..6 {
                let cw = lookup(&MAXI_SETA, i32::from(pbuf[i])).unwrap_or(0) as u32;
                write_radix_right(&mut pcb[i * 6..i * 6 + 6], cw, 2);
            }
        }

        let mut scm = [b'0'; 60];
        scm[2..6].copy_from_slice(&mdb);
        scm[38..42].copy_from_slice(&pcb[0..4]);
        scm[30..36].copy_from_slice(&pcb[4..10]);
        scm[24..30].copy_from_slice(&pcb[10..16]);
        scm[18..24].copy_from_slice(&pcb[16..22]);
        scm[12..18].copy_from_slice(&pcb[22..28]);
        scm[6..12].copy_from_slice(&pcb[28..34]);
        scm[0..2].copy_from_slice(&pcb[34..36]);
        scm[52..54].copy_from_slice(&ccb[0..2]);
        scm[42..48].copy_from_slice(&ccb[2..8]);
        scm[36..38].copy_from_slice(&ccb[8..10]);
        scm[54..60].copy_from_slice(&scb[0..6]);
        scm[48..52].copy_from_slice(&scb[6..10]);

        let mut p = [0u32; 10];
        for i in 0..60 {
            let ps = i / 6;
            let ep = (1u32 << (5 - (i % 6))) * u32::from(scm[i] - b'0');
            p[ps] += ep;
        }
        pri = p.iter().map(|&v| v as u8).collect();
        let mut s = vec![padval as u8; 84];
        let enc_u8: Vec<u8> = encmsg.iter().map(|&v| v as u8).collect();
        s[..enc_u8.len()].copy_from_slice(&enc_u8);
        sec = s;
        final_mode = mode;
    } else {
        final_mode = if mode == -1 {
            if encmsg.len() <= 77 {
                5
            } else {
                4
            }
        } else {
            mode
        };
        let cw_len = if final_mode == 5 { 78 } else { 94 };
        if encmsg.len() > cw_len - 1 {
            return Err(EncodeError::capacity(
                "maxicode",
                encmsg.len(),
                cw_len - 1,
                "The message is too long",
            ));
        }
        let mut cws = vec![padval as u8; cw_len];
        cws[0] = final_mode as u8;
        for (k, &v) in encmsg.iter().enumerate() {
            cws[1 + k] = v as u8;
        }
        pri = cws[0..10].to_vec();
        sec = cws[10..].to_vec();
    }

    let seco: Vec<u8> = sec.iter().step_by(2).copied().collect();
    let sece: Vec<u8> = sec.iter().skip(1).step_by(2).copied().collect();
    let scodes = if sec.len() == 84 { 20 } else { 28 };
    let secochk = maxi_rs(&seco, scodes);
    let secechk = maxi_rs(&sece, scodes);
    let mut secchk = Vec::with_capacity(scodes * 2);
    for k in 0..scodes {
        secchk.push(secochk[k]);
        secchk.push(secechk[k]);
    }
    let prichk = maxi_rs(&pri, 10);

    let mut codewords = Vec::with_capacity(144);
    codewords.extend_from_slice(&pri);
    codewords.extend_from_slice(&prichk);
    codewords.extend_from_slice(&sec);
    codewords.extend_from_slice(&secchk);
    debug_assert_eq!(codewords.len(), 144);

    let mut mods = vec![0u8; 864];
    for (i, &cw) in codewords.iter().enumerate() {
        for b in 0..6 {
            mods[i * 6 + b] = (cw >> (5 - b)) & 1;
        }
    }
    let mut pixs: Vec<u16> = Vec::new();
    for (i, &m) in mods.iter().enumerate() {
        if m == 1 {
            pixs.push(MAXI_MODMAP[i]);
        }
    }
    pixs.extend_from_slice(&MAXI_FIXED_DARK);

    // Cell row index `yb` runs from top of the rendered image (yb = 0) to bottom (yb = 32),
    // matching ISO/IEC 16023 orientation marker positions (verified via decoder round-trip).
    let cells: Vec<[u16; 2]> = pixs
        .iter()
        .map(|&p| {
            let x = p % 30;
            let yb = p / 30;
            [x, yb]
        })
        .collect();

    let symbol = Symbol {
        symbology: SymbologyId::MaxiCode,
        geometry: Geometry::HexGrid {
            cells,
            rings: Vec::new(),
            cols: 30,
            rows: 33,
        },
        segments: Vec::new(),
        codewords: None,
        meta: SymbolMeta {
            symbology: SymbologyId::MaxiCode,
            version: None,
            ec_level: Some(format!("Mode {final_mode}")),
            mask: None,
            rows: Some(33),
            columns: Some(30),
            eci: None,
            symbology_identifier: "]U0".to_string(),
            hri: text.to_string(),
            quiet_zone: SymbologyId::MaxiCode.default_quiet_zone(),
        },
    };

    Ok((
        symbol,
        MaxiDebug {
            encmsg,
            mode: final_mode,
            pri,
            sec,
            codewords,
            pix_indices: pixs,
        },
    ))
}

fn write_radix_right(buf: &mut [u8], mut value: u32, radix: u32) {
    for b in buf.iter_mut().rev() {
        *b = b'0' + (value % radix) as u8;
        value /= radix;
    }
}
