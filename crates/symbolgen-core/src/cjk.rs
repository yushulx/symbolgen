//! Unicode → Shift JIS / GB 2312 / GBK / GB 18030 mapping helpers.
//!
//! Ported from libzint `backend/eci.c` (BSD-3-Clause) using the tables in
//! `tables/cjk.rs` (Unicode data under Unicode-3.0).

use crate::tables::cjk::{
    GB18030_2_MB, GB18030_2_U, GB18030_4_MB_O, GB18030_4_U_E, GB2312_MB, GB2312_U,
    GB2312_URO_MB_IND, GB2312_URO_U, GB2312_U_IND, GBK_MB, GBK_U, GBK_URO_MB_IND, GBK_URO_U,
    SJIS_MB, SJIS_U, SJIS_URO_MB_IND, SJIS_URO_U,
};

fn lookup_uro_int(u: u32, tab_u: &[u16], tab_ind: &[u16], tab_mb: &[u16]) -> Option<u32> {
    if u < 0x4E00 {
        return None;
    }
    let u2 = ((u - 0x4E00) >> 4) as usize;
    let v = 1u32 << (u & 0xF);
    if u2 >= tab_u.len() || (u32::from(tab_u[u2]) & v) == 0 {
        return None;
    }
    let masked = u32::from(tab_u[u2]) & (v - 1);
    let bits = masked.count_ones() as usize;
    let idx = *tab_ind.get(u2)? as usize + bits;
    tab_mb.get(idx).map(|&d| u32::from(d))
}

fn binary_search_sorted(tab: &[u16], u: u32) -> Option<usize> {
    if tab.is_empty() {
        return None;
    }
    if u < u32::from(tab[0]) || u > u32::from(tab[tab.len() - 1]) {
        return None;
    }
    let mut s = 0usize;
    let mut e = tab.len() - 1;
    while s <= e {
        let m = (s + e) >> 1;
        let v = u32::from(tab[m]);
        if v < u {
            s = m + 1;
        } else if v > u {
            if m == 0 {
                break;
            }
            e = m - 1;
        } else {
            return Some(m);
        }
    }
    None
}

/// Maps a Unicode scalar to Shift JIS. Returns `(value, byte_len)` where
/// `value` holds the single byte or the 16-bit double-byte code.
pub fn unicode_to_sjis(u: u32) -> Option<(u32, u8)> {
    if u < 0x80 && u != 0x5C && u != 0x7E {
        return Some((u, 1));
    }
    if (0x4E00..=0xDFFF).contains(&u) {
        if u >= 0x9FB0 {
            return None;
        }
        return lookup_uro_int(u, &SJIS_URO_U, &SJIS_URO_MB_IND, &SJIS_MB).map(|d| (d, 2));
    }
    if (0xE000..=0xE757).contains(&u) {
        let u2 = u - 0xE000;
        let dv = u2 / 188;
        let md = u2 - dv * 188;
        let d = ((dv + 0xF0) << 8) | (md + 0x40 + u32::from(md >= 0x3F));
        return Some((d, 2));
    }
    let idx = binary_search_sorted(&SJIS_U, u)?;
    let mb_idx = if u >= 0x4E00 { idx + 6356 } else { idx };
    let d = *SJIS_MB.get(mb_idx)?;
    let d = u32::from(d);
    Some((d, if d > 0xFF { 2 } else { 1 }))
}

/// Maps a Unicode scalar to GB 2312 (EUC-CN). Returns `(value, byte_len)`.
pub fn unicode_to_gb2312(u: u32) -> Option<(u32, u8)> {
    if u < 0x80 {
        return Some((u, 1));
    }
    if (0x4E00..=0x9E1E).contains(&u) {
        if u >= 0x9CF0 {
            return None;
        }
        return lookup_uro_int(u, &GB2312_URO_U, &GB2312_URO_MB_IND, &GB2312_MB).map(|d| (d, 2));
    }
    if u >= u32::from(GB2312_U[0]) && u <= u32::from(GB2312_U[GB2312_U.len() - 1]) {
        let start_idx = *GB2312_U_IND
            .get(((u - u32::from(GB2312_U[0])) >> 8) as usize)
            .unwrap_or(&0) as usize;
        let mut s = start_idx;
        let mut e = if s + 0x100 > GB2312_U.len() {
            GB2312_U.len() - 1
        } else {
            s + 0x100 - 1
        };
        while s <= e {
            let m = (s + e) >> 1;
            let v = u32::from(GB2312_U[m]);
            if v < u {
                s = m + 1;
            } else if v > u {
                if m == 0 {
                    break;
                }
                e = m - 1;
            } else {
                let mb_idx = if u > 0x4E00 { m + 6627 } else { m };
                let d = *GB2312_MB.get(mb_idx)?;
                return Some((u32::from(d), 2));
            }
        }
    }
    None
}

/// Maps a Unicode scalar to GBK. Returns `(value, byte_len)`.
pub fn unicode_to_gbk(u: u32) -> Option<(u32, u8)> {
    if u < 0x80 {
        return Some((u, 1));
    }
    if u == 0x30FB {
        return None;
    }
    if u == 0x2015 {
        return Some((0xA844, 2));
    }
    if let Some((d, _)) = unicode_to_gb2312(u) {
        return Some((d, 2));
    }
    if (0x4E00..=0xF92B).contains(&u) {
        if u >= 0x9FB0 {
            return None;
        }
        return lookup_uro_int(u, &GBK_URO_U, &GBK_URO_MB_IND, &GBK_MB).map(|d| (d, 2));
    }
    let idx = binary_search_sorted(&GBK_U, u)?;
    let mb_idx = if u >= 0x4E00 { idx + 14139 } else { idx };
    let d = *GBK_MB.get(mb_idx)?;
    Some((u32::from(d), 2))
}

fn gb18030_four_sequential(u2: u32, mb_lead: u32) -> (u32, u32) {
    let dv = u2 / 10;
    let d2_low = u2 - dv * 10 + 0x30;
    let u3 = dv;
    let dv2 = u3 / 126;
    let d2 = d2_low | ((u3 - dv2 * 126 + 0x81) << 8);
    let u4 = dv2;
    let dv3 = u4 / 10;
    let d1 = ((dv3 + mb_lead) << 8) | (u4 - dv3 * 10 + 0x30);
    (d1, d2)
}

/// Maps a Unicode scalar to GB 18030. Returns `(d1, d2, byte_len)`:
/// `byte_len` 1 → `d1` low byte; 2 → `d1` 16-bit; 4 → `d1`, `d2` 16-bit pairs.
pub fn unicode_to_gb18030(u: u32) -> Option<(u32, u32, u8)> {
    if u < 0x80 {
        return Some((u, 0, 1));
    }
    if let Some((d, _)) = unicode_to_gbk(u) {
        return Some((d, 0, 2));
    }
    if u >= 0x10000 {
        match u {
            0x20087 => return Some((0xFE51, 0, 2)),
            0x20089 => return Some((0xFE52, 0, 2)),
            0x200CC => return Some((0xFE53, 0, 2)),
            0x215D7 => return Some((0xFE6C, 0, 2)),
            0x2298F => return Some((0xFE76, 0, 2)),
            0x241FE => return Some((0xFE91, 0, 2)),
            _ => {}
        }
        let (d1, d2) = gb18030_four_sequential(u - 0x10000, 0x90);
        return Some((d1, d2, 4));
    }
    if (0xE000..=0xE765).contains(&u) {
        let d1 = if u <= 0xE4C5 {
            let u2 = u - 0xE000;
            let dv = u2 / 94;
            ((dv + if dv < 6 { 0xAA } else { 0xF2 }) << 8) | (u2 - dv * 94 + 0xA1)
        } else {
            let u2 = u - 0xE4C6;
            let dv = u2 / 96;
            let md = u2 - dv * 96;
            ((dv + 0xA1) << 8) | (md + 0x40 + u32::from(md >= 0x3F))
        };
        return Some((d1, 0, 2));
    }
    if let Some(idx) = binary_search_sorted(&GB18030_2_U, u) {
        return Some((u32::from(GB18030_2_MB[idx]), 0, 2));
    }
    if u == 0xE7C7 {
        return Some((0x8135, 0xF437, 4));
    }
    // Lower bound search in GB18030_4_U_E.
    let mut s = 0usize;
    let mut e = GB18030_4_U_E.len() - 1;
    while s < e {
        let m = (s + e) >> 1;
        if u32::from(GB18030_4_U_E[m]) < u {
            s = m + 1;
        } else {
            e = m;
        }
    }
    let offset = u32::from(GB18030_4_MB_O[s]) + 0x80;
    if u < offset {
        return None;
    }
    let (d1, d2) = gb18030_four_sequential(u - offset, 0x81);
    Some((d1, d2, 4))
}
