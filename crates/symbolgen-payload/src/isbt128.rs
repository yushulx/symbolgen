//! ISBT 128-style blood/tissue product data content builder.
//!
//! This profile builds and validates the ISBT 128 data structure content
//! (`=` donation identification number, `>` product code, `}` expiry date/time,
//! `~` collection date/time, `\` ABO/Rh) with a mod-1023 weighted check value
//! appended as `|NNN` for text/2D carriers. It is a documented data-content
//! subset, not a Code 128 symbology encoder (use `code128` / `datamatrix` to
//! carry the produced string).

use serde_json::{json, Value};

const DATA_CHARS: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz=><}~\\&+-";

fn text(fields: &Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(v) = fields.get(*key).and_then(Value::as_str) {
            if !v.is_empty() {
                return v.to_string();
            }
        }
    }
    String::new()
}

fn is_valid_charset(value: &str) -> bool {
    value.chars().all(|c| DATA_CHARS.contains(c))
}

/// Computes the ISBT check value (0..1022): weighted sum of character values
/// (`ASCII - 31`, weighted by position starting at 2) modulo 1023.
pub fn check_value(data: &str) -> u16 {
    let mut sum: u32 = 0;
    for (i, ch) in data.chars().enumerate() {
        let value = (ch as u32).saturating_sub(31);
        sum = (sum + value * ((i as u32 % 19) + 2)) % 1023;
    }
    sum as u16
}

/// Builds the ISBT 128 data content string.
pub fn build(fields: &Value) -> Result<String, String> {
    let din = text(fields, &["din", "donationIdentificationNumber"]).to_ascii_uppercase();
    if din.is_empty() {
        return Err("ISBT 128 requires `din` (donation identification number)".into());
    }
    if din.len() != 13 || !din.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(format!(
            "ISBT 128 din must be 13 alphanumeric characters, got \"{din}\""
        ));
    }
    let product = text(fields, &["productCode", "product"]).to_ascii_uppercase();
    if product.is_empty() {
        return Err("ISBT 128 requires `productCode`".into());
    }
    if product.len() > 8 || !product.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("ISBT 128 productCode must be 1-8 alphanumeric characters".into());
    }
    let expiry = text(fields, &["expiryDateTime", "expiryDate"]).to_ascii_uppercase();
    if expiry.len() != 6 && expiry.len() != 8 {
        return Err("ISBT 128 expiryDate must be YYMMDD (6) or YYMMDDHH (8) digits".into());
    }
    if !expiry.chars().all(|c| c.is_ascii_digit()) {
        return Err("ISBT 128 expiryDate must be numeric".into());
    }
    let collection = text(fields, &["collectionDateTime", "collectionDate"]).to_ascii_uppercase();
    if !collection.is_empty()
        && ((collection.len() != 6 && collection.len() != 8)
            || !collection.chars().all(|c| c.is_ascii_digit()))
    {
        return Err(
            "ISBT 128 collectionDate must be 6 digits (YYMMDD) or 8 digits (YYMMDDHH)".into(),
        );
    }
    let abo = text(fields, &["abo"]).to_ascii_uppercase();
    let rh = text(fields, &["rh"]).to_ascii_uppercase();
    let mut data = format!("={din}>{product}}}{expiry}");
    if !collection.is_empty() {
        data.push('~');
        data.push_str(&collection);
    }
    if !abo.is_empty() || !rh.is_empty() {
        data.push('\\');
        data.push_str(&abo);
        data.push_str(&rh);
    }
    if !is_valid_charset(&data) {
        return Err("ISBT 128 data contains characters outside the allowed set".into());
    }
    let check = check_value(&data);
    let provided = fields.get("checkValue").and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_str().and_then(|s| s.parse::<u64>().ok()))
    });
    if let Some(given) = provided {
        if given != check as u64 {
            return Err(format!("ISBT 128 checkValue is {given}, expected {check}"));
        }
    }
    Ok(format!("{data}|{check:03}"))
}

/// Parses ISBT 128 data content into fields with check verdict.
pub fn parse(raw: &str) -> Value {
    let data = raw.trim();
    let mut errors = Vec::new();
    let (body, check_text) = match data.rsplit_once('|') {
        Some((b, c)) => (b, Some(c)),
        None => (data, None),
    };
    let mut fields = serde_json::Map::new();
    let mut rest = body;
    while let Some(first) = rest.chars().next() {
        let marker = first;
        let remainder = &rest[first.len_utf8()..];
        let next_pos = remainder.find(['=', '>', '}', '~', '\\', '&', '^', '|']);
        let (value, tail) = match next_pos {
            Some(pos) => (&remainder[..pos], &remainder[pos..]),
            None => (remainder, ""),
        };
        match marker {
            '=' => {
                fields.insert("din".into(), json!(value));
            }
            '>' => {
                fields.insert("productCode".into(), json!(value));
            }
            '}' => {
                fields.insert("expiryDate".into(), json!(value));
            }
            '~' => {
                fields.insert("collectionDate".into(), json!(value));
            }
            '\\' => {
                let chars: Vec<char> = value.chars().collect();
                let split = if chars.len() >= 2 && chars[0] == 'A' && chars[1] == 'B' {
                    2
                } else if !chars.is_empty() {
                    1
                } else {
                    0
                };
                let abo: String = chars.iter().take(split).collect();
                let rh: String = chars.iter().skip(split).collect();
                fields.insert("abo".into(), json!(abo));
                fields.insert("rh".into(), json!(rh));
            }
            other => {
                errors.push(format!("Unexpected ISBT 128 data identifier '{other}'"));
                fields.insert(format!("unknown_{other}"), json!(value));
            }
        }
        if tail.is_empty() {
            break;
        }
        if tail.len() == remainder.len() {
            break;
        }
        rest = tail;
    }
    let expected = check_value(body);
    let given = check_text.and_then(|c| c.parse::<u16>().ok());
    let check_valid = given == Some(expected);
    if check_text.is_none() {
        errors.push("ISBT 128 data has no check value suffix |NNN".into());
    } else if !check_valid {
        errors.push(format!(
            "ISBT 128 check value is {}, expected {expected}",
            given
                .map(|v| v.to_string())
                .unwrap_or_else(|| "non-numeric".into())
        ));
    }
    if fields.get("din").and_then(|v| v.as_str()).map(|s| s.len()) != Some(13) {
        errors.push("ISBT 128 din must be 13 characters".into());
    }
    json!({
        "profile": "isbt128",
        "ok": errors.is_empty(),
        "raw": data,
        "fields": Value::Object(fields),
        "checkValue": given,
        "expectedCheckValue": expected,
        "checkValid": check_valid,
        "errors": errors,
    })
}

/// Validates ISBT 128 fields.
pub fn validate_fields(fields: &Value) -> Vec<String> {
    match build(fields) {
        Ok(_) => Vec::new(),
        Err(e) => vec![e],
    }
}

/// Independent expected fields for ISBT 128 input.
pub fn expected_fields(fields: &Value) -> Value {
    match build(fields) {
        Ok(payload) => {
            let parsed = parse(&payload);
            json!({
                "profile": "isbt128",
                "payload": payload,
                "din": parsed["fields"]["din"],
                "productCode": parsed["fields"]["productCode"],
                "expiryDate": parsed["fields"]["expiryDate"],
                "collectionDate": parsed["fields"]["collectionDate"],
                "abo": parsed["fields"]["abo"],
                "rh": parsed["fields"]["rh"],
                "checkValue": parsed["checkValue"],
            })
        }
        Err(e) => json!({"profile": "isbt128", "errors": [e]}),
    }
}
