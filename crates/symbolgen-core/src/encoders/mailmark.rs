//! Royal Mail Mailmark 2D (CMDM) encoder.
//!
//! Validates and normalises the Mailmark data string (JGB prefix, space
//! padding to 45 characters, Information Type / Version / Class, supply chain
//! and item IDs, destination and return-to-sender postcodes, service type and
//! reserved field), then encodes it as a Data Matrix symbol of the required
//! Mailmark size: type 7 = 24x24, type 9 = 32x32, type 29 = 16x48.
//!
//! Validation logic follows libzint `backend/mailmark.c` (BSD-3-Clause).

use crate::encoders::datamatrix;
use crate::error::{EncodeError, EncodeResult};
use crate::model::{EncodeOptions, Symbol, SymbologyId};

const SET_A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ";
const SET_L: &[u8] = b"ABDEFGHJLNPQRSTUWXYZ"; // 4-state only (2D uses SET_A)
const SET_N: &[u8] = b"0123456789";

const POSTCODE_FORMATS: [&[u8]; 6] = [
    b"ANANLLNLS",
    b"AANNLLNLS",
    b"AANNNLLNL",
    b"AANANLLNL",
    b"ANNLLNLSS",
    b"ANNNLLNLS",
];

fn verify_char(input: u8, kind: u8, is_2d: bool) -> bool {
    match kind {
        b'A' => SET_A.contains(&input),
        b'L' => {
            if is_2d {
                SET_A.contains(&input)
            } else {
                SET_L.contains(&input)
            }
        }
        b'N' => SET_N.contains(&input),
        b'S' => input == b' ',
        _ => false,
    }
}

fn verify_postcode(postcode: &[u8], length: usize, is_2d: bool) -> bool {
    if length != 9 && !(2..=4).contains(&length) || postcode.len() < length {
        return false;
    }
    let p = |i: usize| postcode.get(i).copied().unwrap_or(b' ');
    let postcode_type: usize = if length >= 4 && (0..length.min(9)).all(|i| p(i) == b"XY11     "[i])
    {
        7
    } else if length == 2 || (length == 9 && p(7) == b' ') {
        5
    } else if length == 3 || (length == 9 && p(8) == b' ') {
        if p(1).is_ascii_digit() {
            if p(2).is_ascii_digit() {
                6
            } else {
                1
            }
        } else {
            2
        }
    } else if p(3).is_ascii_digit() {
        3
    } else {
        4
    };
    if postcode_type == 7 {
        return true;
    }
    let pattern = POSTCODE_FORMATS[postcode_type - 1];
    for i in 0..length {
        if !verify_char(p(i), pattern[i], is_2d) {
            return false;
        }
    }
    true
}

fn normalize(source: &str) -> EncodeResult<String> {
    let mut data = source.as_bytes().to_vec();
    let mut length = data.len();
    if length > 90 {
        return Err(EncodeError::length(
            "mailmark",
            length,
            "Mailmark data is limited to 90 characters",
        ));
    }
    if length < 28 {
        return Err(EncodeError::length(
            "mailmark",
            length,
            "Mailmark data must contain at least 28 characters excluding the JGB prefix",
        ));
    }
    // zint uppercases the first three characters before comparing with "JGB ".
    let mut head = data[..4].to_vec();
    for b in head.iter_mut().take(3) {
        *b = b.to_ascii_uppercase();
    }
    if &head[..] != b"JGB " {
        if length > 86 {
            return Err(EncodeError::length(
                "mailmark",
                length,
                "Mailmark data with the JGB prefix is limited to 90 characters",
            ));
        }
        let mut prefixed = b"JGB ".to_vec();
        prefixed.extend_from_slice(&data);
        data = prefixed;
        length += 4;
    }
    if length < 32 {
        return Err(EncodeError::length(
            "mailmark",
            length,
            "Mailmark data must contain at least 32 characters including the JGB prefix",
        ));
    }
    if length < 39 {
        data.resize(39, b' ');
        length = 39;
    }
    for b in data.iter_mut().take(39) {
        *b = b.to_ascii_uppercase();
    }
    if length < 45 {
        data.resize(45, b' ');
    }
    String::from_utf8(data)
        .map_err(|_| EncodeError::payload("mailmark", "Mailmark data must be valid UTF-8"))
}

/// Encodes a Royal Mail Mailmark 2D (CMDM) symbol.
pub fn encode_mailmark(text: &str, opts: &EncodeOptions) -> EncodeResult<Symbol> {
    let data = normalize(text)?;
    let bytes = data.as_bytes();
    if let Some(bad) = bytes
        .iter()
        .take(45)
        .find(|b| !(b.is_ascii_uppercase() || b.is_ascii_digit() || **b == b' '))
    {
        return Err(EncodeError::character(
            "mailmark",
            *bad as char,
            bytes.iter().position(|b| b == bad).unwrap_or(0),
            "Mailmark first 45 characters allow uppercase letters, digits and spaces only",
        ));
    }
    if bytes[4] == b' ' {
        return Err(EncodeError::payload(
            "mailmark",
            "Invalid Information Type ID (cannot be space)",
        ));
    }
    if bytes[5] != b'1' {
        return Err(EncodeError::payload(
            "mailmark",
            "Invalid Version ID (\"1\" only)",
        ));
    }
    if bytes[6] == b' ' {
        return Err(EncodeError::payload(
            "mailmark",
            "Invalid Class (cannot be space)",
        ));
    }
    if !bytes[7..14].iter().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::payload(
            "mailmark",
            "Invalid Supply Chain ID (7 digits only)",
        ));
    }
    if !bytes[14..22].iter().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::payload(
            "mailmark",
            "Invalid Item ID (8 digits only)",
        ));
    }
    let dest = &bytes[22..31];
    if dest.iter().any(|&b| b != b' ') {
        let mut end = 9usize;
        while end > 0 && dest[end - 1] == b' ' {
            end -= 1;
        }
        let check_len = if (2..=4).contains(&end) { end } else { 9 };
        if !verify_postcode(dest, check_len, true) {
            return Err(EncodeError::payload(
                "mailmark",
                "Invalid Destination Post Code plus DPS",
            ));
        }
    }
    if bytes[31] < b'0' || bytes[31] > b'6' {
        return Err(EncodeError::payload(
            "mailmark",
            "Invalid Service Type (\"0\" to \"6\" only)",
        ));
    }
    let rts = &bytes[32..39];
    if rts.iter().any(|&b| b != b' ') {
        let mut end = 7usize;
        while end > 0 && rts[end - 1] == b' ' {
            end -= 1;
        }
        let mut postcode = [b' '; 9];
        postcode[..end].copy_from_slice(&rts[..end]);
        postcode[end] = b'1';
        postcode[end + 1] = b'A';
        if !verify_postcode(&postcode, 9, true) {
            return Err(EncodeError::payload(
                "mailmark",
                "Invalid Return to Sender Post Code",
            ));
        }
    }
    if bytes[39..45].iter().any(|&b| b != b' ') {
        return Err(EncodeError::payload(
            "mailmark",
            "Invalid Reserved field (must be spaces only)",
        ));
    }

    let type_text = opts.version.as_deref().map(str::trim);
    let (dm_version, dm_format, max_len): (&str, &str, usize) = match type_text {
        Some("7") | Some("24x24") => ("24x24", "square", 51),
        Some("9") | Some("32x32") => ("32x32", "square", 90),
        Some("29") | Some("16x48") => ("16x48", "rectangle", 70),
        Some(other) => {
            return Err(EncodeError::param(
                "version",
                other,
                "Mailmark type must be 7 (24x24), 9 (32x32) or 29 (16x48)",
            ))
        }
        None => {
            if data.len() <= 51 {
                ("24x24", "square", 51)
            } else if data.len() <= 70 {
                ("16x48", "rectangle", 70)
            } else {
                ("32x32", "square", 90)
            }
        }
    };
    if data.len() > max_len {
        return Err(EncodeError::length(
            "mailmark",
            data.len(),
            format!(
                "Mailmark data is limited to {max_len} characters for this symbol type/version"
            ),
        ));
    }

    // Mailmark 2D requires the first 45 characters to be encoded in C40
    // encodation (the "C40 header"), matching BWIPP's mailmark encoder which
    // passes `c40headerlength = 45` to its Data Matrix encoder.
    let mut extra = serde_json::Map::new();
    extra.insert("c40headerlength".to_string(), serde_json::json!(45));
    let dm_opts = EncodeOptions {
        version: Some(dm_version.to_string()),
        format: Some(dm_format.to_string()),
        extra: Some(extra),
        ..Default::default()
    };
    let mut sym = datamatrix::encode_datamatrix_symbol(SymbologyId::DataMatrix, &data, &dm_opts)?;
    sym.symbology = SymbologyId::Mailmark;
    sym.meta.symbology = SymbologyId::Mailmark;
    sym.meta.version = Some(dm_version.to_string());
    sym.meta.symbology_identifier = SymbologyId::Mailmark.symbology_identifier().to_string();
    sym.meta.hri = data.clone();
    sym.meta.quiet_zone = SymbologyId::Mailmark.default_quiet_zone();
    Ok(sym)
}
