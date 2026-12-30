//! IATA Resolution 792 Bar Coded Boarding Pass (BCBP) encoder, decoder and validator.

use base64::Engine;
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[allow(dead_code)]
const SIZE_FORMAT: usize = 1;
#[allow(dead_code)]
const SIZE_LEGS: usize = 1;
const SIZE_NAME: usize = 20;
#[allow(dead_code)]
const SIZE_ETI: usize = 1;
#[allow(dead_code)]
const SIZE_VARIABLE: usize = 2;
const MAX_LEGS: usize = 4;

const UNIQUE_SLOTS: &[(&str, usize, bool)] = &[
    ("passengerDescription", 1, false),
    ("checkinSource", 1, false),
    ("issuanceSource", 1, false),
    ("issueDate", 4, false),
    ("documentType", 1, false),
    ("issuerAirline", 3, false),
    ("bagTag1", 13, false),
    ("bagTag2", 13, false),
    ("bagTag3", 13, false),
    ("nonConsecutiveTag1", 13, false),
    ("nonConsecutiveTag2", 13, false),
];

const REPEATED_SLOTS: &[(&str, usize, bool)] = &[
    ("airlineNumericCode", 3, true),
    ("docFormSerial", 10, false),
    ("selectee", 1, false),
    ("intlDocVerification", 1, false),
    ("marketingCarrier", 3, false),
    ("ffAirline", 3, false),
    ("ffNumber", 16, false),
    ("idAdIndicator", 1, false),
    ("freeBaggage", 3, false),
    ("fastTrack", 1, false),
];

fn get_str(fields: &Value, key: &str) -> String {
    fields
        .get(key)
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        })
        .unwrap_or_default()
}

fn upper(s: &str) -> String {
    s.trim().to_uppercase()
}

#[allow(dead_code)]
fn alnum_only(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

fn digits_only(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn pad_right(s: &str, len: usize, ch: char) -> String {
    let mut v: Vec<char> = s.chars().collect();
    v.truncate(len);
    while v.len() < len {
        v.push(ch);
    }
    v.into_iter().collect()
}

fn pad_left(s: &str, len: usize, ch: char) -> String {
    let mut v: Vec<char> = s.chars().collect();
    v.truncate(len);
    while v.len() < len {
        v.insert(0, ch);
    }
    v.into_iter().collect()
}

fn hex2(n: usize) -> String {
    format!("{:02X}", n.min(255))
}

fn encode_flight_number(value: &str) -> Result<String, String> {
    let v: String = upper(value)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let mut digits = String::new();
    let mut suffix = String::new();
    for c in v.chars() {
        if c.is_ascii_digit() && suffix.is_empty() && digits.len() < 4 {
            digits.push(c);
        } else if c.is_ascii_uppercase() && suffix.is_empty() {
            suffix.push(c);
        } else {
            return Err(format!("Flight number \"{value}\" is not valid"));
        }
    }
    if digits.is_empty() {
        return Err(format!("Flight number \"{value}\" is not valid"));
    }
    let padded = format!("{:0>4}{}", digits, suffix);
    Ok(pad_right(&padded, 5, ' '))
}

fn encode_seat(value: &str) -> Result<String, String> {
    let v: String = upper(value)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if v.is_empty() {
        return Ok("    ".into());
    }
    if v == "INF" {
        return Ok("INF ".into());
    }
    let mut digits = String::new();
    let mut letters = String::new();
    for c in v.chars() {
        if c.is_ascii_digit() && letters.is_empty() {
            digits.push(c);
        } else if c.is_ascii_uppercase() {
            letters.push(c);
        } else {
            return Err(format!("Seat \"{value}\" is not valid"));
        }
    }
    if digits.is_empty() || digits.len() > 3 || letters.is_empty() || letters.len() > 2 {
        return Err(format!("Seat \"{value}\" is not valid"));
    }
    Ok(pad_right(
        &format!("{}{}", pad_left(&digits, 3, '0'), letters),
        4,
        ' ',
    ))
}

fn encode_sequence(value: &str) -> String {
    let d = digits_only(value);
    if d.is_empty() {
        return "     ".into();
    }
    if d.len() >= 5 {
        return d[..5].to_string();
    }
    pad_right(&format!("{:0>4}", d), 5, ' ')
}

fn pack_slots(slots: &[(&str, usize, bool)], lookup: &dyn Fn(&str) -> String) -> String {
    let mut last = -1i32;
    for (i, (code, _, _)) in slots.iter().enumerate() {
        if !lookup(code).trim().is_empty() {
            last = i as i32;
        }
    }
    if last < 0 {
        return String::new();
    }
    let mut out = String::new();
    for (code, len, numeric) in slots.iter().take(last as usize + 1) {
        let v = lookup(code);
        out.push_str(&if *numeric {
            pad_left(&v, *len, '0')
        } else {
            pad_right(&v, *len, ' ')
        });
    }
    out
}

fn leg_lookup(leg: &Value) -> impl Fn(&str) -> String + '_ {
    move |code: &str| get_str(leg, code)
}

fn repeated_for_leg(leg: &Value) -> String {
    let lookup = leg_lookup(leg);
    pack_slots(REPEATED_SLOTS, &|c| lookup(c))
}

fn unique_block(record: &Value) -> String {
    let bag = record
        .get("bagTags")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let noncon = record
        .get("nonConsecutiveTags")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let bag_str = |i: usize| -> String {
        bag.get(i)
            .map(|v| {
                v.as_str()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| v.to_string())
            })
            .unwrap_or_default()
    };
    let noncon_str = |i: usize| -> String {
        noncon
            .get(i)
            .map(|v| {
                v.as_str()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| v.to_string())
            })
            .unwrap_or_default()
    };
    let lookup = |code: &str| -> String {
        match code {
            "bagTag1" => bag_str(0),
            "bagTag2" => bag_str(1),
            "bagTag3" => bag_str(2),
            "nonConsecutiveTag1" => noncon_str(0),
            "nonConsecutiveTag2" => noncon_str(1),
            other => get_str(record, other),
        }
    };
    pack_slots(UNIQUE_SLOTS, &|c| lookup(c))
}

/// Validates a BCBP fields object and returns human-readable problems.
pub fn validate_fields(record: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let legs = record
        .get("legs")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if legs.is_empty() {
        problems.push("A boarding pass needs at least one flight leg.".into());
    }
    if legs.len() > MAX_LEGS {
        problems.push(format!("BCBP allows at most {MAX_LEGS} legs."));
    }
    let name = upper(&get_str(record, "passengerName"));
    if name.is_empty() {
        problems.push("Enter a passenger name.".into());
    } else {
        if name.chars().count() > SIZE_NAME {
            problems.push(format!(
                "The passenger name is limited to {SIZE_NAME} characters."
            ));
        }
        if !name.contains('/') {
            problems.push("Format the passenger name as SURNAME/GIVEN NAME.".into());
        }
    }
    let pnr = upper(&get_str(record, "pnr"));
    if pnr.is_empty() {
        problems.push("Enter a passenger name record (PNR) locator.".into());
    } else if pnr.len() > 7 {
        problems.push("A PNR is at most 7 characters.".into());
    }
    let version = get_str(record, "version");
    let version = if version.is_empty() {
        "6".to_string()
    } else {
        version
    };
    if version.len() != 1 || !version.as_bytes()[0].is_ascii_digit() {
        problems.push(
            "The BCBP version is a single digit, or 0 for a pass with no version field.".into(),
        );
    }
    for (i, leg) in legs.iter().enumerate() {
        let where_ = if legs.len() > 1 {
            format!(" (leg {})", i + 1)
        } else {
            String::new()
        };
        let leg_pnr = {
            let v = get_str(leg, "pnr");
            if v.is_empty() {
                pnr.clone()
            } else {
                upper(&v)
            }
        };
        if leg_pnr.is_empty() {
            problems.push(format!("Enter a PNR locator{where_}."));
        } else if leg_pnr.len() > 7 {
            problems.push(format!("A PNR is at most 7 characters{where_}."));
        }
        let from = upper(&get_str(leg, "from"));
        let to = upper(&get_str(leg, "to"));
        if from.len() != 3 || !from.bytes().all(|b| b.is_ascii_uppercase()) {
            problems.push(format!(
                "Origin airport{where_} must be a 3-letter IATA code."
            ));
        }
        if to.len() != 3 || !to.bytes().all(|b| b.is_ascii_uppercase()) {
            problems.push(format!(
                "Destination airport{where_} must be a 3-letter IATA code."
            ));
        }
        if from == to && !from.is_empty() {
            problems.push(format!(
                "Origin and destination{where_} are the same airport."
            ));
        }
        let carrier = upper(&get_str(leg, "carrier"));
        if carrier.len() != 2
            || !carrier
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            problems.push(format!(
                "Operating carrier{where_} must be a 2-character IATA designator."
            ));
        }
        let flight = upper(&get_str(leg, "flightNumber"));
        if encode_flight_number(&flight).is_err() {
            problems.push(format!(
                "Flight number{where_} must be 1 to 4 digits with an optional trailing letter."
            ));
        }
        let day: u32 = digits_only(&get_str(leg, "julianDate"))
            .parse()
            .unwrap_or(0);
        if !(1..=366).contains(&day) {
            problems.push(format!(
                "Julian date{where_} must be a day of year from 001 to 366."
            ));
        }
        let seat = upper(&get_str(leg, "seat"));
        if !seat.is_empty() && seat != "INF" && encode_seat(&seat).is_err() {
            problems.push(format!(
                "Seat{where_} must be a row and a letter (18A), INF, or left blank."
            ));
        }
    }
    problems
}

/// Encodes a BCBP record into its linear payload string.
pub fn encode(record: &Value) -> Result<String, String> {
    let problems = validate_fields(record);
    if let Some(first) = problems.first() {
        return Err(first.clone());
    }
    let version = {
        let v = get_str(record, "version");
        if v.is_empty() {
            "6".to_string()
        } else {
            v
        }
    };
    let name = pad_right(&upper(&get_str(record, "passengerName")), SIZE_NAME, ' ');
    let eti = if record.get("electronicTicket").and_then(|v| v.as_bool()) == Some(false) {
        ' '
    } else {
        'E'
    };
    let legs = record
        .get("legs")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let leg_count = legs.len();
    let record_pnr = upper(&get_str(record, "pnr"));
    let record_status = upper(&get_str(record, "passengerStatus"));
    let record_use = upper(&get_str(record, "airlineUse"));
    let mut out = String::new();
    for (idx, leg) in legs.iter().enumerate() {
        let pnr = {
            let v = get_str(leg, "pnr");
            if v.is_empty() {
                record_pnr.clone()
            } else {
                upper(&v)
            }
        };
        let status = {
            let v = get_str(leg, "passengerStatus");
            if v.is_empty() {
                record_status.clone()
            } else {
                upper(&v)
            }
        };
        let airline_use = {
            let v = get_str(leg, "airlineUse");
            if v.is_empty() {
                record_use.clone()
            } else {
                upper(&v)
            }
        };
        let repeated = repeated_for_leg(leg);
        let body = if idx == 0 {
            if version == "0" {
                String::new()
            } else {
                let unique = unique_block(record);
                format!(
                    ">{}{}{}{}{}",
                    version,
                    hex2(unique.chars().count()),
                    unique,
                    hex2(repeated.chars().count()),
                    repeated
                ) + &airline_use
            }
        } else {
            format!(
                "{}{}{}",
                hex2(repeated.chars().count()),
                repeated,
                airline_use
            )
        };
        if idx == 0 {
            out.push('M');
            out.push_str(&leg_count.to_string());
            out.push_str(&name);
            out.push(eti);
        }
        out.push_str(&pad_right(&pnr, 7, ' '));
        out.push_str(&pad_right(&upper(&get_str(leg, "from")), 3, ' '));
        out.push_str(&pad_right(&upper(&get_str(leg, "to")), 3, ' '));
        out.push_str(&pad_right(&upper(&get_str(leg, "carrier")), 3, ' '));
        out.push_str(&encode_flight_number(&upper(&get_str(
            leg,
            "flightNumber",
        )))?);
        out.push_str(&pad_left(&digits_only(&get_str(leg, "julianDate")), 3, '0'));
        let compartment = {
            let c = upper(&get_str(leg, "compartment"));
            if c.is_empty() {
                "Y".to_string()
            } else {
                c
            }
        };
        out.push_str(&pad_right(&compartment, 1, ' '));
        out.push_str(&encode_seat(&upper(&get_str(leg, "seat")))?);
        out.push_str(&encode_sequence(&get_str(leg, "sequence")));
        out.push_str(&pad_right(&status, 1, ' '));
        out.push_str(&hex2(body.len()));
        out.push_str(&body);
    }
    if let Some(sec) = record.get("security") {
        if let Some(data) = sec.get("data").and_then(|v| v.as_str()) {
            if !data.is_empty() {
                let ty = sec.get("type").and_then(|v| v.as_str()).unwrap_or("1");
                out.push('^');
                out.push_str(&pad_right(&upper(ty), 1, ' '));
                out.push_str(&hex2(data.len()));
                out.push_str(data);
            }
        }
    }
    Ok(out)
}

/// Decodes a BCBP string into a structured record.
pub fn decode(raw: &str) -> Value {
    let mut errors: Vec<String> = Vec::new();
    if raw.len() < 60 {
        return json!({"ok": false, "error": "BCBP payload is too short", "errors": ["BCBP payload is too short"]});
    }
    let bytes = raw.as_bytes();
    let format_code = &raw[0..1];
    let leg_count: usize = raw[1..2].parse().unwrap_or(0);
    if format_code != "M" {
        errors.push(format!(
            "Unexpected format code \"{format_code}\" (expected \"M\")"
        ));
    }
    if leg_count == 0 || leg_count > MAX_LEGS {
        errors.push(format!("Invalid leg count {leg_count}"));
    }
    let passenger_name = raw[2..2 + SIZE_NAME].trim_end().to_string();
    let eti = &raw[22..23];
    let mut legs: Vec<Value> = Vec::new();
    let mut offset = 23usize;
    let mut pnr_record = String::new();
    for idx in 0..leg_count {
        if offset + 35 + 2 > bytes.len() {
            errors.push(format!("Leg {} is truncated", idx + 1));
            break;
        }
        let block = &raw[offset..offset + 35];
        offset += 35;
        let pnr = block[0..7].trim_end().to_string();
        if idx == 0 {
            pnr_record = pnr.clone();
        }
        let from = block[7..10].trim_end().to_string();
        let to = block[10..13].trim_end().to_string();
        let carrier = block[13..16].trim_end().to_string();
        let flight_raw = &block[16..21];
        let flight_digits = flight_raw[0..4].trim().trim_start_matches('0');
        let flight_suffix = flight_raw[4..5].trim();
        let flight_number = format!(
            "{}{}",
            if flight_digits.is_empty() {
                "0"
            } else {
                flight_digits
            },
            flight_suffix
        );
        let julian = block[21..24].trim().to_string();
        let compartment = block[24..25].trim().to_string();
        let seat_raw = block[25..29].trim().to_string();
        let seat = if seat_raw.eq_ignore_ascii_case("INF") {
            "INF".to_string()
        } else {
            seat_raw.trim_start_matches('0').to_string()
        };
        let sequence_raw = block[29..34].trim().to_string();
        let sequence = sequence_raw.trim_start_matches('0').to_string();
        let status = block[34..35].trim().to_string();
        let var_size_str = &raw[offset..offset + 2];
        offset += 2;
        let var_size = usize::from_str_radix(var_size_str, 16).unwrap_or(0);
        let body_end = (offset + var_size).min(bytes.len());
        let body = &raw[offset..body_end];
        offset = body_end;
        let mut marketing = String::new();
        if idx == 0 && body.starts_with('>') && body.len() >= 3 {
            let ver = &body[1..2];
            let _ = ver;
            let mut p = 3usize;
            if body.len() >= p + 2 {
                let uniq_len = usize::from_str_radix(&body[p..p + 2], 16).unwrap_or(0);
                p += 2;
                if p + uniq_len <= body.len() {
                    let uniq = &body[p..p + uniq_len];
                    if uniq.len() >= 3 {
                        marketing = String::new();
                    }
                    p += uniq_len;
                }
            }
            if p + 2 <= body.len() {
                let rep_len = usize::from_str_radix(&body[p..p + 2], 16).unwrap_or(0);
                p += 2;
                if p + rep_len <= body.len() {
                    let rep = &body[p..p + rep_len];
                    if rep.len() >= 16 {
                        marketing = rep[13..16].trim_end().to_string();
                    }
                }
            }
        }
        legs.push(json!({
            "index": idx + 1,
            "pnr": if pnr.is_empty() { pnr_record.clone() } else { pnr },
            "from": from,
            "to": to,
            "carrier": carrier,
            "marketingCarrier": marketing,
            "flightNumber": flight_number,
            "julianDate": julian,
            "compartment": compartment,
            "seat": seat,
            "sequence": sequence,
            "passengerStatus": status,
            "blockSize": var_size
        }));
    }
    let checks = json!({
        "formatCode": format_code == "M",
        "legCount": (1..=MAX_LEGS).contains(&leg_count),
        "nameHasSlash": passenger_name.contains('/'),
        "legsParsed": legs.len() == leg_count
    });
    json!({
        "ok": errors.is_empty(),
        "formatCode": format_code,
        "legCount": leg_count,
        "passengerName": passenger_name,
        "electronicTicket": eti == "E",
        "legs": legs,
        "checks": checks,
        "errors": errors
    })
}

/// Signs data with ECDSA P-256 / SHA-256 (RFC 6979 deterministic) and returns base64 raw r||s.
pub fn sign_ecdsa_p256(data: &[u8], key_bytes: Option<&[u8]>) -> Result<String, String> {
    let default_key: [u8; 32] = [
        0x1f, 0x2e, 0x3d, 0x4c, 0x5b, 0x6a, 0x79, 0x88, 0x97, 0xa6, 0xb5, 0xc4, 0xd3, 0xe2, 0xf1,
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff, 0x01,
    ];
    let key_slice = key_bytes.unwrap_or(&default_key);
    if key_slice.len() != 32 {
        return Err("ECDSA P-256 private key must be 32 bytes".into());
    }
    let signing_key =
        SigningKey::from_slice(key_slice).map_err(|e| format!("Invalid signing key: {e}"))?;
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    let sig: Signature = signing_key.sign(&digest);
    let bytes = sig.to_bytes();
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// Verifies a base64 raw r||s ECDSA P-256 / SHA-256 signature.
pub fn verify_ecdsa_p256(data: &[u8], signature_b64: &str, public_key_sec1: &[u8]) -> bool {
    use p256::ecdsa::{signature::Verifier, VerifyingKey};
    let Ok(key) = VerifyingKey::from_sec1_bytes(public_key_sec1) else {
        return false;
    };
    let Ok(sig_bytes) = base64::engine::general_purpose::STANDARD.decode(signature_b64) else {
        return false;
    };
    let Ok(sig) = Signature::from_slice(&sig_bytes) else {
        return false;
    };
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    key.verify(&digest, &sig).is_ok()
}
