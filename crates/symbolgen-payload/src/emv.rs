//! EMVCo Merchant-Presented Mode (MPM) QR payload TLV builder and parser.

use serde_json::{json, Map, Value};

/// CRC-16/CCITT-FALSE (poly 0x1021, init 0xFFFF, no reflection, no final XOR).
pub fn crc16_ccitt_false(data: &str) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for b in data.bytes() {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            if crc & 0x8000 != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

pub fn crc_hex(data: &str) -> String {
    format!("{:04X}", crc16_ccitt_false(data))
}

/// Encodes one TLV data object (`tag` must be two digits, value at most 99 chars).
pub fn tlv(tag: &str, value: &str) -> Result<String, String> {
    if tag.len() != 2 || !tag.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("Tag must be two digits, got \"{tag}\"."));
    }
    let n = value.chars().count();
    if n > 99 {
        return Err(format!(
            "Tag {tag} is {n} characters; TLV length is written as two digits and caps at 99."
        ));
    }
    Ok(format!("{tag}{n:02}{value}"))
}

fn nested_tags() -> &'static [&'static str] {
    &[
        "26", "27", "28", "29", "30", "31", "32", "33", "34", "35", "36", "37", "38", "39", "40",
        "41", "42", "43", "44", "45", "46", "47", "48", "49", "50", "51", "62", "64",
    ]
}

/// Parses a TLV stream into a JSON array of `{tag, value, children}` objects.
pub fn parse_tlv(payload: &str, depth: usize) -> Result<(Vec<Value>, Vec<String>), String> {
    let bytes = payload.as_bytes();
    let mut i = 0usize;
    let mut out = Vec::new();
    let mut errors = Vec::new();
    while i < bytes.len() {
        if i + 4 > bytes.len() {
            errors.push(format!("Truncated TLV header at offset {i}"));
            break;
        }
        let tag = &payload[i..i + 2];
        let len_str = &payload[i + 2..i + 4];
        if !len_str.bytes().all(|b| b.is_ascii_digit()) {
            errors.push(format!("Invalid TLV length \"{len_str}\" for tag {tag}"));
            break;
        }
        let len: usize = len_str.parse().unwrap_or(0);
        let start = i + 4;
        let end = start + len;
        let truncated = end > bytes.len();
        let value = if truncated {
            &payload[start..bytes.len()]
        } else {
            &payload[start..end]
        };
        let mut entry = Map::new();
        entry.insert("tag".into(), json!(tag));
        entry.insert("value".into(), json!(value));
        if truncated {
            entry.insert("truncated".into(), json!(true));
            errors.push(format!(
                "Tag {tag} declares {len} characters but the payload ends early"
            ));
        }
        if depth < 3 && nested_tags().contains(&tag) && !value.is_empty() {
            if let Ok((children, child_errors)) = parse_tlv(value, depth + 1) {
                if !children.is_empty() && child_errors.is_empty() {
                    entry.insert("children".into(), json!(children));
                }
            }
        }
        out.push(Value::Object(entry));
        if truncated {
            break;
        }
        i = end;
    }
    Ok((out, errors))
}

fn field_str(fields: &Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(v) = fields.get(*k) {
            if let Some(s) = v.as_str() {
                return s.to_string();
            }
            if let Some(n) = v.as_u64() {
                return n.to_string();
            }
            if let Some(n) = v.as_f64() {
                return n.to_string();
            }
        }
    }
    String::new()
}

/// Validates EMV MPM merchant fields and returns a list of human-readable issues.
pub fn validate_fields(fields: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    let fi = field_str(fields, &["formatIndicator", "format_indicator", "tag00"]);
    if !fi.is_empty() && fi != "01" {
        errors.push("Payload format indicator (tag 00) must be \"01\".".into());
    }
    let poi = field_str(
        fields,
        &["pointOfInitiation", "point_of_initiation", "tag01"],
    );
    if !poi.is_empty() && poi != "11" && poi != "12" {
        errors.push("Point of initiation method (tag 01) must be \"11\" or \"12\".".into());
    }
    let amount = field_str(fields, &["amount", "tag54"]);
    if poi == "12" && amount.is_empty() {
        errors.push("A dynamic code (tag 01 = \"12\") carries the amount in tag 54.".into());
    }
    if poi == "11" && !amount.is_empty() {
        errors.push("A static code (tag 01 = \"11\") leaves the amount out.".into());
    }
    if !amount.is_empty() && !decimal_two_digits(&amount) {
        errors.push("Transaction amount (tag 54) must be a decimal with two fraction digits, for example 12.50.".into());
    }
    let currency = field_str(fields, &["currency", "tag53", "currencyCode"]);
    if !currency.is_empty()
        && (currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_digit()))
    {
        errors.push(
            "Transaction currency (tag 53) must be the three-digit ISO 4217 numeric code.".into(),
        );
    }
    let mcc = field_str(fields, &["mcc", "tag52", "merchantCategoryCode"]);
    if !mcc.is_empty() && (mcc.len() != 4 || !mcc.bytes().all(|b| b.is_ascii_digit())) {
        errors.push("Merchant category code (tag 52) must be four digits from ISO 18245.".into());
    }
    let country = field_str(fields, &["country", "countryCode", "tag58"]);
    if !country.is_empty()
        && (country.len() != 2 || !country.bytes().all(|b| b.is_ascii_uppercase()))
    {
        errors.push("Country code (tag 58) must be the two-letter ISO 3166-1 alpha-2 code.".into());
    }
    let name = field_str(fields, &["merchantName", "merchant_name", "tag59"]);
    if name.chars().count() > 25 {
        errors.push(format!(
            "Merchant name (tag 59) is {} characters; EMVCo allows at most 25.",
            name.chars().count()
        ));
    }
    let city = field_str(fields, &["merchantCity", "merchant_city", "tag60"]);
    if city.chars().count() > 15 {
        errors.push(format!(
            "Merchant city (tag 60) is {} characters; EMVCo allows at most 15.",
            city.chars().count()
        ));
    }
    errors
}

fn decimal_two_digits(s: &str) -> bool {
    let mut parts = s.split('.');
    let whole = parts.next().unwrap_or("");
    let frac = parts.next().unwrap_or("");
    parts.next().is_none()
        && !whole.is_empty()
        && whole.bytes().all(|b| b.is_ascii_digit())
        && frac.len() == 2
        && frac.bytes().all(|b| b.is_ascii_digit())
}

/// Builds an EMV MPM payload from merchant fields (TLV order and CRC are owned here).
pub fn build_payload(fields: &Value) -> Result<String, String> {
    let mut parts: Vec<String> = Vec::new();
    parts.push(tlv("00", "01")?);
    let poi = field_str(fields, &["pointOfInitiation", "point_of_initiation"]);
    if !poi.is_empty() {
        parts.push(tlv("01", &poi)?);
    }
    let guid = field_str(fields, &["guid", "merchantGuid"]);
    if !guid.is_empty() {
        let mut mai = tlv("00", &guid)?;
        let mid = field_str(fields, &["merchantId", "merchant_id", "merchantAccount"]);
        if !mid.is_empty() {
            mai.push_str(&tlv("04", &mid)?);
        }
        let mai_tag = {
            let t = field_str(fields, &["maiTag", "mai_tag"]);
            if t.is_empty() {
                "26".to_string()
            } else {
                t
            }
        };
        parts.push(tlv(&mai_tag, &mai)?);
    }
    let add = |parts: &mut Vec<String>, tag: &str, keys: &[&str]| -> Result<(), String> {
        let v = field_str(fields, keys);
        if !v.is_empty() {
            parts.push(tlv(tag, &v)?);
        }
        Ok(())
    };
    add(&mut parts, "52", &["mcc"])?;
    add(&mut parts, "53", &["currency", "currencyCode"])?;
    add(&mut parts, "54", &["amount"])?;
    add(&mut parts, "55", &["tipIndicator", "tip_indicator"])?;
    add(&mut parts, "58", &["country", "countryCode"])?;
    add(&mut parts, "59", &["merchantName", "merchant_name"])?;
    add(&mut parts, "60", &["merchantCity", "merchant_city"])?;
    add(&mut parts, "61", &["postalCode", "postal_code"])?;
    let mut additional = String::new();
    let bill = field_str(fields, &["billNumber", "bill_number"]);
    if !bill.is_empty() {
        additional.push_str(&tlv("00", &bill)?);
    }
    let reference = field_str(fields, &["referenceLabel", "reference_label"]);
    if !reference.is_empty() {
        additional.push_str(&tlv("05", &reference)?);
    }
    if !additional.is_empty() {
        parts.push(tlv("62", &additional)?);
    }
    let body: String = parts.concat();
    let with_header = format!("{body}6304");
    let crc = crc_hex(&with_header);
    Ok(format!("{with_header}{crc}"))
}

/// Parses and validates an EMV MPM payload.
pub fn parse_payload(payload: &str) -> Value {
    let mut errors: Vec<String> = Vec::new();
    if payload.is_empty() {
        return json!({"payload": payload, "entries": [], "crcValid": false, "errors": ["Empty payload."]});
    }
    let (entries, parse_errors) = match parse_tlv(payload, 0) {
        Ok(v) => v,
        Err(e) => {
            return json!({"payload": payload, "entries": [], "crcValid": false, "errors": [e]})
        }
    };
    errors.extend(parse_errors);
    let mut crc_declared: Option<String> = None;
    let mut format_indicator: Option<String> = None;
    let mut point_of_initiation: Option<String> = None;
    for e in &entries {
        match e.get("tag").and_then(|v| v.as_str()) {
            Some("63") => {
                crc_declared = e
                    .get("value")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            }
            Some("00") => {
                format_indicator = e
                    .get("value")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            }
            Some("01") => {
                point_of_initiation = e
                    .get("value")
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
            }
            _ => {}
        }
    }
    let crc_declared_up = crc_declared.as_ref().map(|s| s.to_uppercase());
    let mut crc_computed: Option<String> = None;
    let mut crc_valid = false;
    let Some(decl) = crc_declared_up.as_ref() else {
        errors.push("No CRC (tag 63) in the payload - an EMV QR must end with a checksum.".into());
        return json!({
            "payload": payload, "entries": entries, "formatIndicator": format_indicator,
            "pointOfInitiation": point_of_initiation, "crcValid": false, "errors": errors
        });
    };
    if decl.len() != 4 {
        errors.push("The CRC field is not four characters; the payload looks truncated.".into());
    } else if payload.len() >= 4 {
        let covered = &payload[..payload.len() - 4];
        let computed = crc_hex(covered);
        crc_computed = Some(computed.clone());
        crc_valid = &computed == decl;
        if !crc_valid {
            errors.push(format!(
                "CRC mismatch: the code says {decl} but the content computes to {computed}."
            ));
        }
    }
    if format_indicator.as_deref() != Some("01") {
        errors.push(format!(
            "Payload format indicator is \"{}\", not \"01\" - not an EMVCo version 1 payment QR.",
            format_indicator.as_deref().unwrap_or("missing")
        ));
    }
    json!({
        "payload": payload,
        "entries": entries,
        "formatIndicator": format_indicator,
        "pointOfInitiation": point_of_initiation,
        "isDynamic": point_of_initiation.as_deref() == Some("12"),
        "crcDeclared": crc_declared_up,
        "crcComputed": crc_computed,
        "crcValid": crc_valid,
        "errors": errors
    })
}

/// Returns true when a string looks like an EMV payment payload.
pub fn looks_like_emv(payload: &str) -> bool {
    payload.contains("6304")
        && payload.len() >= 4
        && payload.as_bytes()[..4].iter().all(|b| b.is_ascii_digit())
}
