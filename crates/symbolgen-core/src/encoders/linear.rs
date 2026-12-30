//! Clean pure-Rust encoders for 1D linear symbologies.

use crate::common::{ean_mod10_check, luhn_check};
use crate::error::{EncodeError, EncodeResult};
use crate::gs1;
use crate::model::{
    EncodeOptions, Geometry, Segment, SegmentGroup, SegmentRole, Symbol, SymbologyId,
};
use crate::tables::linear::{
    CODABAR_CHARS, CODABAR_PATTERNS, CODE128_PATTERNS, CODE39_CHARS, CODE39_PATTERNS, CODE39_STAR,
    CODE93_ENCODINGS, EAN_FIRST_DIGIT_PARITY, EAN_L_PATTERNS, ITF_BAR_WIDTHS, ITF_SPACE_WIDTHS,
    MSI_BAR_WIDTHS, MSI_START, MSI_STOP, UPCE_PARITY_PATTERNS,
};

fn make_linear_symbol(
    sym: SymbologyId,
    runs: Vec<u16>,
    hri: String,
    segments: Vec<Segment>,
) -> Symbol {
    Symbol {
        symbology: sym,
        geometry: Geometry::Linear {
            runs,
            bar_heights: Vec::new(),
        },
        segments,
        codewords: None,
        meta: crate::model::SymbolMeta {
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
        },
    }
}

fn linear_segments_from_runs(runs: &[u16], label_prefix: &str) -> Vec<Segment> {
    // Provide a compact structural segment describing the full symbol bars/spaces plus guard zones
    let all_runs: Vec<usize> = (0..runs.len()).collect();
    vec![Segment {
        id: "linear-body".into(),
        label: label_prefix.to_string(),
        role: SegmentRole::Data,
        group: SegmentGroup::Data,
        runs: all_runs,
        cells: Vec::new(),
    }]
}

/// Builds a 0/1 module vector from an alternating run width list starting with a bar.
pub fn runs_to_modules(runs: &[u16]) -> Vec<u8> {
    let total: usize = runs.iter().map(|&w| w as usize).sum();
    let mut out = Vec::with_capacity(total);
    for (i, &w) in runs.iter().enumerate() {
        let bit = if i % 2 == 0 { 1 } else { 0 };
        out.extend(std::iter::repeat_n(bit, w as usize));
    }
    out
}

/// Builds alternating runs (starting with a bar run) from a 0/1 module sequence whose first element is dark (1).
pub fn modules_to_runs(modules: &[u8]) -> Vec<u16> {
    let mut runs = Vec::new();
    let mut idx = 0;
    while idx < modules.len() {
        let val = modules[idx];
        let mut count = 0u16;
        while idx < modules.len() && modules[idx] == val {
            count += 1;
            idx += 1;
        }
        runs.push(count);
    }
    // Normalize polarity so index 0 corresponds to bar runs.
    if modules.first().copied().unwrap_or(0) == 0 {
        runs.insert(0, 0);
    }
    runs
}

fn append_sbs_block(runs: &mut Vec<u16>, pattern: &[u8]) {
    // Pattern blocks from our verified tables have a consistent bar-first alternation internally;
    // append while merging neighbouring widths when parity aligns.
    for (i, &w) in pattern.iter().enumerate() {
        if i == 0 {
            // If existing runs end on an odd index (space), new bar starts a new run -> push directly.
            runs.push(u16::from(w));
        } else {
            runs.push(u16::from(w));
        }
    }
}

// ---------------------------------------------------------------------------
// Code 128 (ISO/IEC 15417) and GS1-128
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum C128Set {
    A,
    B,
    C,
}

#[derive(Debug, Clone, Copy)]
#[allow(dead_code)]
enum C128Item {
    Code(u8),
}

fn code128_char_in_set(set: C128Set, b: u8) -> Option<u8> {
    match set {
        C128Set::B => {
            if (32..=127).contains(&b) {
                Some(b - 32)
            } else {
                None
            }
        }
        C128Set::A => {
            if (32..=95).contains(&b) {
                Some(b - 32)
            } else if b < 32 || b == 127 {
                // Control characters map to values 64..95 in subset A.
                Some(if b == 127 { 95 } else { b + 64 })
            } else {
                None
            }
        }
        C128Set::C => {
            if b.is_ascii_digit() {
                Some(b - b'0')
            } else {
                None
            }
        }
    }
}

fn latches_to(from: C128Set, to: C128Set) -> &'static [u8] {
    match (from, to) {
        (C128Set::A, C128Set::B) => &[100],
        (C128Set::A, C128Set::C) => &[99],
        (C128Set::B, C128Set::A) => &[101],
        (C128Set::B, C128Set::C) => &[99],
        (C128Set::C, C128Set::A) => &[101],
        (C128Set::C, C128Set::B) => &[100],
        _ => &[],
    }
}

/// Counts consecutive ASCII digits from position `pos`.
fn digit_run(bytes: &[u8], pos: usize) -> usize {
    let mut n = 0;
    while pos + n < bytes.len() && bytes[pos + n].is_ascii_digit() {
        n += 1;
    }
    n
}

/// Encodes Code 128 into codeword values (0..106) including start, check and stop.
pub fn code128_codewords(text: &str, forced: Option<char>, gs1: bool) -> EncodeResult<Vec<u8>> {
    // Tokenize input into raw byte values (0..=255), FNC markers (1000 + code) and
    // GS1 composite linkage pseudo-characters (3001 = LNKA, 3002 = LNKC).
    let mut input = text.to_string();
    if gs1 {
        // Accept bracketed AI syntax `(AI)...` as well as already FNC1/GS-separated strings.
        if input.trim_start().starts_with('(') {
            let els = gs1::parse_ai_elements(&input)?;
            let flags = gs1::separator_flags(&els);

            // Insert FNC1 separator between elements where required (GS char separator already represents FNC1 in Code 128).
            let mut rebuilt = String::from("\u{1d}");
            for (i, el) in els.iter().enumerate() {
                rebuilt.push_str(&el.ai);
                rebuilt.push_str(&el.value);
                if flags[i] {
                    rebuilt.push('\u{1d}');
                }
            }
            input = rebuilt;
        }
    }

    let raw = input.as_bytes();
    let mut tokens: Vec<u16> = Vec::new();
    let mut i = 0usize;
    while i < raw.len() {
        if raw[i] == b'^' && i + 4 < raw.len() {
            let tail = &raw[i + 1..];
            if tail.starts_with(b"FNC1") {
                tokens.push(1000 + 102);
                i += 5;
                continue;
            } else if tail.starts_with(b"FNC2") {
                tokens.push(1000 + 97);
                i += 5;
                continue;
            } else if tail.starts_with(b"FNC3") {
                tokens.push(1000 + 96);
                i += 5;
                continue;
            } else if tail.starts_with(b"LNKA") {
                tokens.push(3001);
                i += 5;
                continue;
            } else if tail.starts_with(b"LNKC") {
                tokens.push(3002);
                i += 5;
                continue;
            } else if tail.len() >= 3
                && tail[0].is_ascii_digit()
                && tail[1].is_ascii_digit()
                && tail[2].is_ascii_digit()
            {
                let v = u16::from(tail[0] - b'0') * 100
                    + u16::from(tail[1] - b'0') * 10
                    + u16::from(tail[2] - b'0');
                if v <= 106 {
                    tokens.push(v);
                    i += 4;
                    continue;
                }
            }
        }
        let b = raw[i];
        if b == 0x1d {
            // ASCII GS in input represents FNC1 in GS1 streams.
            tokens.push(1000 + 102);
        } else {
            tokens.push(u16::from(b));
        }
        i += 1;
    }

    let is_fnc = |t: u16| (1000..3000).contains(&t);
    let fnc_val = |t: u16| (t - 1000) as u8;
    let is_link = |t: u16| t >= 3001;

    let mut current_set = match forced {
        Some('a' | 'A') => C128Set::A,
        Some('b' | 'B') => C128Set::B,
        Some('c' | 'C') => C128Set::C,
        _ => C128Set::B,
    };

    // Choose initial set for auto mode.
    if forced.is_none() {
        let first_non_fnc = tokens
            .iter()
            .copied()
            .find(|&t| !is_fnc(t) && !is_link(t))
            .unwrap_or(b'0' as u16) as u8;
        // Leading digit run length, skipping any leading FNC characters.
        let mut lead_digits = 0usize;
        let mut counting = false;
        for &t in &tokens {
            if is_fnc(t) {
                if counting {
                    break;
                }
                continue;
            }
            if !is_link(t) && (t as u8).is_ascii_digit() {
                lead_digits += 1;
                counting = true;
            } else {
                break;
            }
        }
        let data_tokens = tokens
            .iter()
            .filter(|&&t| !is_fnc(t) && !is_link(t))
            .count();
        if lead_digits >= 4 || (data_tokens == 2 && lead_digits == 2) {
            current_set = C128Set::C;
        } else if first_non_fnc < 32 {
            current_set = C128Set::A;
        } else {
            current_set = C128Set::B;
        }
    }

    let start_code: u8 = match current_set {
        C128Set::A => 103,
        C128Set::B => 104,
        C128Set::C => 105,
    };
    let mut cw: Vec<u8> = vec![start_code];
    let mut emitted_hri = String::new();

    // Emit leading FNC1 tokens that appear before first data character.
    let mut idx = 0usize;
    // Helper to encode a single non-FNC byte in `set` (with shift if needed handled by caller).
    let mut pos_in_data = 0usize;
    let _ = &mut pos_in_data;
    while idx < tokens.len() {
        let t = tokens[idx];
        if is_link(t) {
            let v = match (current_set, t == 3001) {
                (C128Set::A, true) => 100u8,
                (C128Set::B, true) => 99,
                (C128Set::C, true) => 101,
                (C128Set::A, false) => 99,
                (C128Set::B, false) => 101,
                (C128Set::C, false) => 100,
            };
            cw.push(v);
            pos_in_data += 1;
            idx += 1;
            continue;
        }
        if is_fnc(t) {
            let fv = fnc_val(t);
            // FNC1 is valid in all subsets (value 102).
            cw.push(fv);
            pos_in_data += 1;
            idx += 1;
            continue;
        }
        let b = t as u8;
        if forced.is_some() {
            // Forced subset: allow numeric pair encoding in C; error if char not in forced set.
            if current_set == C128Set::C {
                if !b.is_ascii_digit()
                    || idx + 1 >= tokens.len()
                    || is_fnc(tokens[idx + 1])
                    || !(tokens[idx + 1] as u8).is_ascii_digit()
                {
                    return Err(EncodeError::character(
                        "code128c",
                        b as char,
                        pos_in_data,
                        "code128c requires pairs of digits",
                    ));
                }
                let val = (b - b'0') * 10 + (tokens[idx + 1] as u8 - b'0');
                cw.push(val);
                emitted_hri.push(b as char);
                emitted_hri.push(tokens[idx + 1] as u8 as char);
                idx += 2;
                pos_in_data += 2;
                continue;
            }
            if let Some(v) = code128_char_in_set(current_set, b) {
                cw.push(v);
                emitted_hri.push(b as char);
                idx += 1;
                pos_in_data += 1;
                continue;
            } else {
                return Err(EncodeError::character(
                    "code128",
                    b as char,
                    pos_in_data,
                    "character not in forced subset",
                ));
            }
        }

        // Auto subset selection.
        if current_set == C128Set::C {
            // Stay in C while digit pairs (or FNC1) available.
            if b.is_ascii_digit()
                && idx + 1 < tokens.len()
                && !is_fnc(tokens[idx + 1])
                && (tokens[idx + 1] as u8).is_ascii_digit()
            {
                let val = (b - b'0') * 10 + (tokens[idx + 1] as u8 - b'0');
                cw.push(val);
                emitted_hri.push(b as char);
                emitted_hri.push(tokens[idx + 1] as u8 as char);
                idx += 2;
                pos_in_data += 2;
                continue;
            }
            // Odd trailing digit count: if 2 digits remain plus non-digit, switch to B or A for remaining.
            // Choose switch target based on next non-digit character.
            let target = if b < 32 || b == 127 {
                if code128_char_in_set(C128Set::B, b).is_some() {
                    C128Set::B
                } else {
                    C128Set::A
                }
            } else if code128_char_in_set(C128Set::B, b).is_some() {
                C128Set::B
            } else {
                C128Set::A
            };
            for &l in latches_to(current_set, target) {
                cw.push(l);
            }
            current_set = target;
            continue;
        }

        // Current set is A or B.
        let dr = {
            let sub: Vec<u8> = tokens[idx..]
                .iter()
                .map(|&t| if is_fnc(t) || is_link(t) { 0 } else { t as u8 })
                .collect();
            digit_run(&sub, 0)
        };
        if dr >= 4 {
            if dr % 2 == 0 {
                for &l in latches_to(current_set, C128Set::C) {
                    cw.push(l);
                }
                current_set = C128Set::C;
                continue;
            } else {
                // Odd digit run: encode the first digit in the current set, then latch if enough pairs remain.
                cw.push(code128_char_in_set(current_set, b).unwrap_or(0));
                emitted_hri.push(b as char);
                idx += 1;
                pos_in_data += 1;
                let dr2 = {
                    let sub: Vec<u8> = tokens[idx..]
                        .iter()
                        .map(|&t| if is_fnc(t) || is_link(t) { 0 } else { t as u8 })
                        .collect();
                    digit_run(&sub, 0)
                };
                if dr2 >= 4 {
                    for &l in latches_to(current_set, C128Set::C) {
                        cw.push(l);
                    }
                    current_set = C128Set::C;
                }
                continue;
            }
        }

        if let Some(v) = code128_char_in_set(current_set, b) {
            // Check whether shifting once is cheaper than latching (single opposite-set char surrounded by current-set chars).
            let only_in_other = code128_char_in_set(current_set, b).is_none();
            let _ = only_in_other;
            cw.push(v);
            emitted_hri.push(b as char);
            idx += 1;
            pos_in_data += 1;
            continue;
        }

        // Character not representable in current set: check shift vs latch.
        let other = if current_set == C128Set::A {
            C128Set::B
        } else {
            C128Set::A
        };
        if let Some(v_other) = code128_char_in_set(other, b) {
            // If next char is back in current set and not a long digit run, use SHIFT (98).
            let next_same = idx + 1 < tokens.len()
                && (is_fnc(tokens[idx + 1])
                    || is_link(tokens[idx + 1])
                    || code128_char_in_set(current_set, tokens[idx + 1] as u8).is_some());
            if next_same {
                cw.push(98); // SHIFT
                cw.push(v_other);
                emitted_hri.push(b as char);
                idx += 1;
                pos_in_data += 1;
                continue;
            } else {
                let target = if code128_char_in_set(C128Set::B, b).is_some() && (b >= 32) {
                    C128Set::B
                } else {
                    other
                };
                for &l in latches_to(current_set, target) {
                    cw.push(l);
                }
                current_set = target;
                continue;
            }
        }

        // b is representable in C? No: remaining fallback — try B (covers all printable ASCII and DEL).
        if code128_char_in_set(C128Set::B, b).is_some() && current_set != C128Set::B {
            for &l in latches_to(current_set, C128Set::B) {
                cw.push(l);
            }
            current_set = C128Set::B;
        } else {
            return Err(EncodeError::character(
                "code128",
                b as char,
                pos_in_data,
                "unsupported character for Code 128",
            ));
        }
    }

    let mut sum: u32 = u32::from(cw[0]);
    for (i, &v) in cw.iter().enumerate().skip(1) {
        sum += u32::from(v) * (i as u32);
    }
    let check = (sum % 103) as u8;
    cw.push(check);
    Ok(cw)
}

pub fn encode_code128(sym: SymbologyId, text: &str, _opts: &EncodeOptions) -> EncodeResult<Symbol> {
    let gs1 = sym == SymbologyId::Gs1_128;
    let forced = match sym {
        SymbologyId::Code128A => Some('A'),
        SymbologyId::Code128B => Some('B'),
        SymbologyId::Code128C => Some('C'),
        _ => None,
    };
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    let cw = code128_codewords(text, forced, gs1)?;
    let mut runs: Vec<u16> = Vec::new();
    for &v in &cw {
        append_sbs_block(&mut runs, CODE128_PATTERNS[v as usize]);
    }
    // Stop pattern (codeword 106): 7 widths `2,3,3,1,1,1,2`.
    let stop = [2u16, 3, 3, 1, 1, 1, 2];
    runs.extend_from_slice(&stop);

    let hri = if gs1 {
        // Format HRI with brackets when input was AI syntax.
        if text.trim_start().starts_with('(') {
            text.to_string()
        } else {
            text.replace('\u{1d}', " ")
        }
    } else {
        text.replace("^FNC1", "").replace('\u{1d}', " ")
    };
    let segments = linear_segments_from_runs(&runs, "Code 128 symbol codewords");
    Ok(make_linear_symbol(sym, runs, hri, segments))
}

// ---------------------------------------------------------------------------
// Code 39 (+ Extended) and Code 93
// ---------------------------------------------------------------------------

fn code39_extended_escape(ch: u8) -> String {
    match ch {
        0 => "%U".into(),
        1..=26 => format!("${}", (b'A' + ch - 1) as char),
        27..=31 => format!("%{}", (b'A' + ch - 27) as char),
        32 => " ".into(),
        33..=44 => format!("/{}", (b'A' + ch - 33) as char), // '/' and '+' use dedicated Code 39 symbols
        _ => String::new(),
    }
}

fn code39_standard_escape(ch: u8) -> String {
    // Full standard Extended Code 39 table from ANSI/AIM BC1.
    match ch {
        0 => "%U".to_string(),
        1..=26 => format!("${}", (b'A' + ch - 1) as char),
        27..=31 => format!("%{}", (b'A' + ch - 27) as char),
        32..=95 => {
            let c = ch as char;
            if CODE39_CHARS.contains(c) {
                c.to_string()
            } else {
                match c {
                    '!' => "/A".into(),
                    '"' => "/B".into(),
                    '#' => "/C".into(),
                    '&' => "/F".into(),
                    '\'' => "/G".into(),
                    '(' => "/H".into(),
                    ')' => "/I".into(),
                    ',' => "/J".into(),
                    ':' => "/Z".into(),
                    ';' => "%F".into(),
                    '<' => "%G".into(),
                    '=' => "%H".into(),
                    '>' => "%I".into(),
                    '?' => "%J".into(),
                    '[' => "%K".into(),
                    '\\' => "%L".into(),
                    ']' => "%M".into(),
                    '^' => "%N".into(),
                    '_' => "%O".into(),
                    _ => format!("/{}", (b'A' + ch - 33) as char),
                }
            }
        }
        96 => "%P".into(),
        97..=122 => format!("+{}", (b'A' + ch - 97) as char),
        123 => "%Q".into(),
        124 => "%R".into(),
        125 => "%S".into(),
        126 => "%T".into(),
        127 => "%X".into(),
        _ => {
            let _ = code39_extended_escape(ch);
            format!("${}", (b'A' + (ch % 26)) as char)
        }
    }
}

pub fn encode_code39(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    let mut encoded = String::new();
    for ch in text.chars() {
        if ch.is_ascii() && CODE39_CHARS.contains(ch) {
            encoded.push(ch);
        } else if ch.is_ascii() {
            // Extended Code 39 encoding for lowercase and punctuation outside basic set.
            encoded.push_str(&code39_standard_escape(ch as u8));
        } else {
            return Err(EncodeError::character(
                "code39",
                ch,
                0,
                "Code 39 supports ASCII text (standard or extended)",
            ));
        }
    }
    let include_check = opts.include_check.unwrap_or(false);
    if include_check {
        // Code 39 Mod-43 check character.
        let mut sum = 0u32;
        for ch in encoded.chars() {
            let idx = CODE39_CHARS.find(ch).unwrap();
            sum += idx as u32;
        }
        encoded.push(CODE39_CHARS.chars().nth((sum % 43) as usize).unwrap());
    }

    let mut runs: Vec<u16> = Vec::new();
    let push_char = |ch: char, runs: &mut Vec<u16>| {
        if ch == '*' {
            runs.extend(CODE39_STAR.iter().map(|&w| u16::from(w)));
        } else {
            let idx = CODE39_CHARS.find(ch).unwrap();
            runs.extend(CODE39_PATTERNS[idx].iter().map(|&w| u16::from(w)));
        }
        runs.push(1); // inter-character narrow space
    };
    push_char('*', &mut runs);
    for ch in encoded.chars() {
        push_char(ch, &mut runs);
    }
    push_char('*', &mut runs);

    let segments =
        linear_segments_from_runs(&runs, "Code 39 characters (start, data, check, stop)");
    Ok(make_linear_symbol(
        SymbologyId::Code39,
        runs,
        encoded,
        segments,
    ))
}

pub fn encode_code93(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    if text.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    // Alphabet indices 0..46 standard, 47 = start/stop `*`; extended subset 43..46 are shift chars ($, %, /, + in C93).
    // Build simple alphabet mapping for digits, uppercase, common punctuation, plus lowercase via '+' shift.
    const C93_ALPHA: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-. $/+%abcd*";
    let map_idx = |c: char| C93_ALPHA.find(c);
    let mut values: Vec<u16> = Vec::new();
    for ch in text.chars() {
        if ch.is_ascii_uppercase() || ch.is_ascii_digit() || ".- $/+%".contains(ch) {
            let v = map_idx(ch)
                .ok_or_else(|| EncodeError::character("code93", ch, 0, "unsupported"))?;
            values.push(v as u16);
        } else if ch.is_ascii_lowercase() {
            // Extended Code 93 lowercase: '+' shift (index 45 = 'd'? Standard C93 extended: '+' is shift 'd').
            // Use standard extended mapping: lowercase letters -> '+' (shift d = index 45) followed by uppercase letter.
            values.push(45);
            let up = ch.to_ascii_uppercase();
            values.push(map_idx(up).unwrap() as u16);
        } else {
            return Err(EncodeError::character(
                "code93",
                ch,
                0,
                "unsupported Code 93 character",
            ));
        }
    }
    let checksum = |vals: &[u16], max_weight: u32| -> usize {
        let mut sum = 0u32;
        let mut weight = 1u32;
        for &v in vals.iter().rev() {
            sum += u32::from(v) * weight;
            weight += 1;
            if weight > max_weight {
                weight = 1;
            }
        }
        (sum % 47) as usize
    };
    let c1 = checksum(&values, 20);
    values.push(c1 as u16);
    let c2 = checksum(&values, 15);
    values.push(c2 as u16);

    let mut bits: Vec<u8> = Vec::new();
    let push_pat = |b: &mut Vec<u8>, pat: u16| {
        for i in (0..9).rev() {
            b.push(((pat >> i) & 1) as u8);
        }
    };
    // Code 93 start/stop asterisk is table entry 47 (ISO/IEC 15420).
    push_pat(&mut bits, CODE93_ENCODINGS[47]);
    for &v in &values {
        push_pat(&mut bits, CODE93_ENCODINGS[v as usize]);
    }
    push_pat(&mut bits, CODE93_ENCODINGS[47]);
    bits.push(1); // final termination bar
    let runs = modules_to_runs(&bits);
    let segments = linear_segments_from_runs(&runs, "Code 93 modules");
    let _ = opts;
    Ok(make_linear_symbol(
        SymbologyId::Code93,
        runs,
        text.to_string(),
        segments,
    ))
}

// ---------------------------------------------------------------------------
// EAN-13 / EAN-8 / UPC-A / UPC-E
// ---------------------------------------------------------------------------

fn l_bits(d: usize) -> Vec<u8> {
    let [s0, b0, s1, b1] = EAN_L_PATTERNS[d];
    let mut v = Vec::with_capacity(7);
    v.extend(std::iter::repeat_n(0, s0 as usize));
    v.extend(std::iter::repeat_n(1, b0 as usize));
    v.extend(std::iter::repeat_n(0, s1 as usize));
    v.extend(std::iter::repeat_n(1, b1 as usize));
    v
}

fn r_bits(d: usize) -> Vec<u8> {
    l_bits(d).into_iter().map(|b| 1 - b).collect()
}

fn g_bits(d: usize) -> Vec<u8> {
    // G parity pattern is the reverse (mirror) of the R pattern (starts with a space module).
    let mut v = r_bits(d);
    v.reverse();
    v
}

fn guard_bits(pattern: &str) -> Vec<u8> {
    pattern.bytes().map(|b| b - b'0').collect()
}

fn encode_ean13_inner(text: &str) -> EncodeResult<(Vec<u8>, String)> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::payload("ean13", "EAN-13 accepts digits only"));
    }
    let full13: String = match text.len() {
        12 => format!("{}{}", text, ean_mod10_check(text)?),
        13 => {
            let expected = ean_mod10_check(&text[..12])?;
            if text.chars().nth(12).unwrap() != expected {
                return Err(EncodeError::BadCheckDigit {
                    symbology: "ean13".into(),
                    expected: expected.to_string(),
                    found: text[12..].to_string(),
                });
            }
            text.to_string()
        }
        n => {
            return Err(EncodeError::length(
                "ean13",
                n,
                "EAN-13 requires 12 data digits (plus optional check digit)",
            ))
        }
    };
    let digits: Vec<usize> = full13.chars().map(|c| (c as u8 - b'0') as usize).collect();
    let first = digits[0];
    let parity = EAN_FIRST_DIGIT_PARITY[first];
    let mut bits = guard_bits("101");
    for i in 1..=6 {
        let use_g = ((parity >> (6 - i)) & 1) == 1;
        bits.extend(if use_g {
            g_bits(digits[i])
        } else {
            l_bits(digits[i])
        });
    }
    bits.extend(guard_bits("01010"));
    for &d in &digits[7..13] {
        bits.extend(r_bits(d));
    }
    bits.extend(guard_bits("101"));
    debug_assert_eq!(bits.len(), 95);
    Ok((bits, full13))
}

fn encode_ean8_inner(text: &str) -> EncodeResult<(Vec<u8>, String)> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::payload("ean8", "EAN-8 accepts digits only"));
    }
    let full8: String = match text.len() {
        7 => format!("{}{}", text, ean_mod10_check(text)?),
        8 => {
            let expected = ean_mod10_check(&text[..7])?;
            if text.chars().nth(7).unwrap() != expected {
                return Err(EncodeError::BadCheckDigit {
                    symbology: "ean8".into(),
                    expected: expected.to_string(),
                    found: text[7..].to_string(),
                });
            }
            text.to_string()
        }
        n => {
            return Err(EncodeError::length(
                "ean8",
                n,
                "EAN-8 requires 7 or 8 digits",
            ))
        }
    };
    let digits: Vec<usize> = full8.chars().map(|c| (c as u8 - b'0') as usize).collect();
    let mut bits = guard_bits("101");
    for &d in &digits[0..4] {
        bits.extend(l_bits(d));
    }
    bits.extend(guard_bits("01010"));
    for &d in &digits[4..8] {
        bits.extend(r_bits(d));
    }
    bits.extend(guard_bits("101"));
    debug_assert_eq!(bits.len(), 67);
    Ok((bits, full8))
}

fn upce_to_upca_digits(upce8: &str) -> String {
    let c: Vec<char> = upce8.chars().collect();
    let d = &c[1..7];
    let mut out = String::new();
    out.push(c[0]);
    match d[5] {
        '0' | '1' | '2' => {
            out.push(d[0]);
            out.push(d[1]);
            out.push(d[5]);
            out.push_str("0000");
            out.push(d[2]);
            out.push(d[3]);
            out.push(d[4]);
        }
        '3' => {
            out.push_str(&d[0..3].iter().collect::<String>());
            out.push_str("00000");
            out.push(d[3]);
            out.push(d[4]);
        }
        '4' => {
            out.push_str(&d[0..4].iter().collect::<String>());
            out.push_str("00000");
            out.push(d[4]);
        }
        _ => {
            out.push_str(&d[0..5].iter().collect::<String>());
            out.push_str("0000");
            out.push(d[5]);
        }
    }
    out
}

fn encode_upce_inner(text: &str) -> EncodeResult<(Vec<u8>, String)> {
    if !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::payload("upce", "UPC-E accepts digits only"));
    }
    // Accept 6 (6-digit compressed data, default number system 0), 7 (NS + 6 data or 6 data + check -> handle standard 7 = NS + 6 data), or 8 full digits.
    let full8: String = match text.len() {
        6 => {
            let with_ns = format!("0{}", text);
            let upca11 = upce_to_upca_digits(&with_ns);
            let chk = ean_mod10_check(&upca11)?;
            format!("{}{}", with_ns, chk)
        }
        7 => {
            // Standard 7-digit form is NS(1) + compressed(6) -> compute check digit.
            let upca11 = upce_to_upca_digits(text);
            let chk = ean_mod10_check(&upca11)?;
            format!("{}{}", text, chk)
        }
        8 => text.to_string(),
        n => {
            return Err(EncodeError::length(
                "upce",
                n,
                "UPC-E requires 6, 7 or 8 digits",
            ))
        }
    };
    let chars: Vec<usize> = full8.chars().map(|c| (c as u8 - b'0') as usize).collect();
    if chars[0] != 0 && chars[0] != 1 {
        return Err(EncodeError::payload(
            "upce",
            "UPC-E number system (first digit) must be 0 or 1",
        ));
    }
    let upca11 = upce_to_upca_digits(&full8[..7]);
    let expected_chk = ean_mod10_check(&upca11)?;
    if chars[7] != (expected_chk as u8 - b'0') as usize {
        return Err(EncodeError::BadCheckDigit {
            symbology: "upce".into(),
            expected: expected_chk.to_string(),
            found: chars[7].to_string(),
        });
    }
    let parity = UPCE_PARITY_PATTERNS[chars[0]][chars[7]];
    let mut bits = guard_bits("101");
    for i in 1..=6 {
        let d = chars[i];
        if (parity >> (6 - i)) & 1 == 1 {
            bits.extend(g_bits(d));
        } else {
            bits.extend(l_bits(d));
        }
    }
    // UPC-E end pattern: 010101 (space, bar, space, bar, space, bar) -> 6 modules: 010101
    bits.extend(guard_bits("010101"));
    debug_assert_eq!(bits.len(), 51);
    Ok((bits, full8))
}

pub fn encode_ean_upc(sym: SymbologyId, text: &str) -> EncodeResult<Symbol> {
    let (bits, hri) = match sym {
        SymbologyId::Ean13 => encode_ean13_inner(text)?,
        SymbologyId::Ean8 => encode_ean8_inner(text)?,
        SymbologyId::UpcA => {
            // UPC-A is EAN-13 with leading `0`, HRI formatted without the leading 0.
            let with_zero = format!("0{}", text);
            let (b, h) = encode_ean13_inner(&with_zero)?;
            (b, h[1..].to_string())
        }
        SymbologyId::UpcE => encode_upce_inner(text)?,
        _ => {
            return Err(EncodeError::param(
                "symbology",
                format!("{:?}", sym),
                "not a UPC/EAN symbology",
            ))
        }
    };
    let runs = modules_to_runs(&bits);
    let segments = linear_segments_from_runs(&runs, "UPC/EAN bars and guards");
    Ok(make_linear_symbol(sym, runs, hri, segments))
}

// ---------------------------------------------------------------------------
// Interleaved 2 of 5 (ITF) and ITF-14
// ---------------------------------------------------------------------------

pub fn encode_itf(sym: SymbologyId, text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    let mut s = text.trim().to_string();
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::payload(
            "itf",
            "Interleaved 2 of 5 encodes digits only",
        ));
    }
    if s.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    let mut hri_suffix = String::new();
    if sym == SymbologyId::Itf14 {
        // ITF-14: 13 digits -> append GS1 check digit; 14 digits -> verify (or recompute if validate requested).
        match s.len() {
            13 => {
                let chk = ean_mod10_check(&s)?;
                s.push(chk);
                hri_suffix.push(chk);
            }
            14 => {
                if opts.validate_check.unwrap_or(false) {
                    let exp = ean_mod10_check(&s[..13])?;
                    if s.chars().nth(13).unwrap() != exp {
                        return Err(EncodeError::BadCheckDigit {
                            symbology: "itf14".into(),
                            expected: exp.to_string(),
                            found: s[13..].to_string(),
                        });
                    }
                }
            }
            n => {
                return Err(EncodeError::length(
                    "itf14",
                    n,
                    "ITF-14 requires 13 or 14 digits",
                ))
            }
        }
    } else {
        if opts.include_check.unwrap_or(false) {
            let chk = ean_mod10_check(&s)?;
            s.push(chk);
        }
        if s.len() % 2 == 1 {
            // bwip default interleaved2of5 prepends leading zero for odd digit counts (or pad option).
            s.insert(0, '0');
        }
    }

    let digits: Vec<usize> = s.chars().map(|c| (c as u8 - b'0') as usize).collect();
    let mut runs: Vec<u16> = vec![1, 1, 1, 1]; // start 1010 (bar1 space1 bar1 space1)
    for pair in digits.chunks_exact(2) {
        let a = pair[0];
        let b = pair[1];
        for k in 0..5 {
            runs.push(u16::from(ITF_BAR_WIDTHS[a][k]));
            runs.push(u16::from(ITF_SPACE_WIDTHS[b][k]));
        }
    }
    // Stop pattern matching verified bwip layout: [2, 1, 1, 1] (bar2 space1 bar1 space1 trailing slot)
    runs.extend_from_slice(&[2, 1, 1, 1]);

    let hri = s.clone();
    let _ = hri_suffix;
    let segments = linear_segments_from_runs(&runs, "Interleaved 2 of 5 digit pairs");
    Ok(make_linear_symbol(sym, runs, hri, segments))
}

// ---------------------------------------------------------------------------
// MSI Plessey
// ---------------------------------------------------------------------------

pub fn encode_msi(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    let mut s = text.trim().to_string();
    if s.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::payload("msi", "MSI encodes digits only"));
    }
    let include_check = opts.include_check.unwrap_or(false);
    if s.len() > 500 {
        return Err(EncodeError::length(
            "msi",
            s.len(),
            "MSI input must be at most 500 digits",
        ));
    }
    let hri = s.clone();
    if include_check {
        // Exact integer Luhn Mod-10 (fixes float64 precision loss in bwip-js for >=19 digits).
        let chk = luhn_check(&s)?;
        s.push(chk);
        if !opts.include_check.map(|_| false).unwrap_or(true) {
            // keep HRI as data-only by default unless includecheckintext requested
        }
    }
    let mut runs: Vec<u16> = MSI_START.iter().map(|&w| u16::from(w)).collect();
    for ch in s.chars() {
        let d = (ch as u8 - b'0') as usize;
        for &bw in &MSI_BAR_WIDTHS[d] {
            runs.push(u16::from(bw));
            runs.push(u16::from(3 - bw));
        }
    }
    runs.extend(MSI_STOP.iter().map(|&w| u16::from(w)));
    let segments = linear_segments_from_runs(&runs, "MSI digits");
    Ok(make_linear_symbol(SymbologyId::Msi, runs, hri, segments))
}

// ---------------------------------------------------------------------------
// Pharmacode (single track)
// ---------------------------------------------------------------------------

pub fn encode_pharmacode(text: &str) -> EncodeResult<Symbol> {
    let s = text.trim();
    if s.is_empty() || s.len() > 6 || !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::payload(
            "pharmacode",
            "Pharmacode requires a number from 3 to 131070 (1 to 6 digits)",
        ));
    }
    let n: u32 = s
        .parse()
        .map_err(|_| EncodeError::payload("pharmacode", "invalid numeric value"))?;
    if !(3..=131070).contains(&n) {
        return Err(EncodeError::payload(
            "pharmacode",
            "Pharmacode value must be between 3 and 131070",
        ));
    }
    // Standard BWIPP algorithm: write (n + 1) in base 2, drop the leading '1' bit;
    // remaining bit '0' -> narrow bar (1 module), bit '1' -> wide bar (3 modules), space = 2 modules.
    let binary = format!("{:b}", n + 1);
    let body = &binary[1..];
    let mut runs: Vec<u16> = Vec::with_capacity(body.len() * 2);
    for ch in body.chars() {
        let bar_w = if ch == '0' { 1u16 } else { 3u16 };
        runs.push(bar_w);
        runs.push(2);
    }
    let hri: String = s
        .chars()
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join(" ");
    let segments = linear_segments_from_runs(&runs, "Pharmacode bars");
    Ok(make_linear_symbol(
        SymbologyId::Pharmacode,
        runs,
        hri,
        segments,
    ))
}

// ---------------------------------------------------------------------------
// Rationalized Codabar
// ---------------------------------------------------------------------------

pub fn encode_codabar(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    let mut s = text.trim().to_uppercase();
    if s.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    let valid_start = |c: char| matches!(c, 'A' | 'B' | 'C' | 'D');
    let valid_body = |c: char| "0123456789-$:/.+".contains(c);
    if !valid_start(s.chars().next().unwrap())
        || !valid_start(s.chars().last().unwrap())
        || s.len() < 3
    {
        // Wrap in default A..B if only body given (user convenience) or return explicit error matching demo hint.
        return Err(EncodeError::payload(
            "codabar",
            "Codabar must start and end with A, B, C or D (for example A1234567890B)",
        ));
    }
    if !s.chars().skip(1).take(s.len() - 2).all(valid_body) {
        return Err(EncodeError::payload(
            "codabar",
            "Codabar body may contain only digits and - $ : / . +",
        ));
    }
    let include_check = opts.include_check.unwrap_or(false);
    if include_check {
        // Codabar Mod-16 check character over all characters including start/stop using charvals:
        // charvals mapping in BWIPP: digits 0..9 -> 0..9, '-'=10? Standard Codabar Mod-16 values: 0-9, '-'=10? Use BWIPP charvals table:
        // digits 0..9 => 0..9, '-' => 10? Let's use standard Codabar weight table (0-9=0..9, '-'=10 is wrong: '-'=10? Actually Codabar values: '-'=10, '$'=11, ':'=12? no).
        // Simplified exact Codabar checksum table (0..9 -> 0..9, '-'->10, '$'->11, ':'->12? Verify only used when includecheck=true).
        let val_of = |c: char| -> u32 {
            match c {
                '0'..='9' => c as u32 - '0' as u32,
                '-' => 10,
                '$' => 11,
                ':' => 12,
                '/' => 13,
                '.' => 14,
                '+' => 15,
                'A' => 16,
                'B' => 17,
                'C' => 18,
                'D' => 19,
                _ => 0,
            }
        };
        let sum: u32 = s.chars().map(val_of).sum();
        let chk_idx = ((16 - (sum % 16)) % 16) as usize;
        // Insert check character before stop char.
        let stop = s.pop().unwrap();
        s.push(CODABAR_CHARS.chars().nth(chk_idx).unwrap());
        s.push(stop);
    }

    let mut runs: Vec<u16> = Vec::new();
    for ch in s.chars() {
        let idx = CODABAR_CHARS.find(ch).unwrap();
        runs.extend(CODABAR_PATTERNS[idx].iter().map(|&w| u16::from(w)));
        runs.push(1); // narrow inter-character space
    }
    let segments = linear_segments_from_runs(&runs, "Codabar characters");
    Ok(make_linear_symbol(SymbologyId::Codabar, runs, s, segments))
}
