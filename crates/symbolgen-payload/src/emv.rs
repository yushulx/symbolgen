//! EMVCo Merchant-Presented Mode (MPM) QR payload TLV builder and parser.

use base64::Engine as _;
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

/// Validates EMV fields (MPM merchant fields, or CPM fields when `mode` is `"cpm"` /
/// `applications` is present) and returns a list of human-readable issues.
pub fn validate_fields(fields: &Value) -> Vec<String> {
    if is_cpm_fields(fields) {
        return cpm_validate_fields(fields);
    }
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

/// Builds an EMV payload from fields: a Merchant-Presented Mode (MPM) merchant QR by
/// default, or a Consumer-Presented Mode (CPM) Base64 BER-TLV payload when `mode` is
/// `"cpm"` / `applications` is present.
pub fn build_payload(fields: &Value) -> Result<String, String> {
    if is_cpm_fields(fields) {
        return cpm_build_payload(fields);
    }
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

/// Parses and validates an EMV payload: a Consumer-Presented Mode Base64 BER-TLV payload
/// when the text starts with the Base64 encoding of `85 05 "CPV"`, otherwise a
/// Merchant-Presented Mode TLV payload.
pub fn parse_payload(payload: &str) -> Value {
    if looks_like_cpm(payload) {
        return cpm_parse_payload(payload);
    }
    let mut errors: Vec<String> = Vec::new();
    if payload.is_empty() {
        return json!({"mode": "mpm", "payload": payload, "entries": [], "crcValid": false, "errors": ["Empty payload."]});
    }
    let (entries, parse_errors) = match parse_tlv(payload, 0) {
        Ok(v) => v,
        Err(e) => {
            return json!({"mode": "mpm", "payload": payload, "entries": [], "crcValid": false, "errors": [e]})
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
            "mode": "mpm", "payload": payload, "entries": entries, "formatIndicator": format_indicator,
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
        "mode": "mpm",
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
    if looks_like_cpm(payload) {
        return true;
    }
    payload.contains("6304")
        && payload.len() >= 4
        && payload.as_bytes()[..4].iter().all(|b| b.is_ascii_digit())
}

// ===========================================================================
// EMVCo Consumer-Presented Mode (EMV QRCPS-CPM v1.0)
//
// A CPM payload is BER-TLV encoded (tag '85' Payload Format Indicator "CPV01",
// Application Templates '61' each optionally carrying an Application Specific
// Transparent Template '63', a Common Data Template '62' optionally carrying a
// Common Data Transparent Template '64') and then Base64 encoded (RFC 4648).
// ===========================================================================

/// True when a fields object describes a CPM payload rather than an MPM merchant QR.
pub fn is_cpm_fields(fields: &Value) -> bool {
    if fields.get("applications").is_some() {
        return true;
    }
    let mode = field_str(fields, &["mode", "qrMode", "template"]);
    mode.eq_ignore_ascii_case("cpm")
}

/// True when raw QR text looks like a Consumer-Presented Mode payload.
/// The spec requires the Base64 data to start with the encoding of `85 05 "CPV"`.
pub fn looks_like_cpm(payload: &str) -> bool {
    payload.trim_start().starts_with("hQVDUFY")
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn hex_decode(s: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = s.bytes().filter(|b| !b.is_ascii_whitespace()).collect();
    if clean.len() % 2 != 0 {
        return Err(format!("hex string \"{s}\" has an odd number of digits"));
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    for pair in clean.chunks(2) {
        let hi = hex_nibble(pair[0])
            .ok_or_else(|| format!("invalid hex digit '{}' in \"{s}\"", pair[0] as char))?;
        let lo = hex_nibble(pair[1])
            .ok_or_else(|| format!("invalid hex digit '{}' in \"{s}\"", pair[1] as char))?;
        out.push((hi << 4) | lo);
    }
    Ok(out)
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

fn cpm_value_string(v: &Value) -> Result<String, String> {
    match v {
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        Value::Bool(b) => Ok(b.to_string()),
        _ => Err("a CPM data object `value` must be a string or a number".into()),
    }
}

/// Compressed numeric (BCD, two digits per byte, left justified, padded with trailing F).
fn cpm_bcd_digits(digits: &str) -> Result<Vec<u8>, String> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!(
            "compressed numeric value \"{digits}\" must contain digits only"
        ));
    }
    let mut nibbles: Vec<u8> = digits.bytes().map(|b| b - b'0').collect();
    if nibbles.len() % 2 == 1 {
        nibbles.push(0x0F);
    }
    Ok(nibbles.chunks(2).map(|c| (c[0] << 4) | c[1]).collect())
}

fn cpm_tag_bytes(tag: &str) -> Result<Vec<u8>, String> {
    let bytes = hex_decode(tag)?;
    if bytes.is_empty() || bytes.len() > 4 {
        return Err(format!("BER tag \"{tag}\" must be 1 to 4 bytes of hex"));
    }
    if bytes[0] == 0x00 || bytes[0] == 0xFF {
        return Err(format!("BER tag \"{tag}\" is reserved"));
    }
    Ok(bytes)
}

fn cpm_push_tlv(out: &mut Vec<u8>, tag: &str, value: &[u8]) -> Result<(), String> {
    let tag_bytes = cpm_tag_bytes(tag)?;
    out.extend_from_slice(&tag_bytes);
    let n = value.len();
    if n < 0x80 {
        out.push(n as u8);
    } else if n <= 0xFF {
        out.push(0x81);
        out.push(n as u8);
    } else if n <= 0xFFFF {
        out.push(0x82);
        out.push((n >> 8) as u8);
        out.push((n & 0xFF) as u8);
    } else {
        return Err(format!(
            "data object {tag} is {n} bytes; BER length supports at most 65535"
        ));
    }
    out.extend_from_slice(value);
    Ok(())
}

/// Tags whose `auto` encoding is binary hex rather than text.
fn cpm_is_hex_tag(tag: &str) -> bool {
    matches!(
        tag.to_ascii_uppercase().as_str(),
        "57" | "82"
            | "5F24"
            | "9F02"
            | "9F03"
            | "9F08"
            | "9F10"
            | "9F19"
            | "9F26"
            | "9F27"
            | "9F36"
            | "9F37"
    )
}

fn cpm_object_bytes(obj: &Value) -> Result<(String, Vec<u8>), String> {
    let tag = obj
        .get("tag")
        .and_then(|v| v.as_str())
        .ok_or_else(|| {
            "each CPM data object needs a `tag` (hex, for example \"9F26\")".to_string()
        })?
        .trim()
        .to_ascii_uppercase();
    cpm_tag_bytes(&tag)?;
    let raw = obj.get("value").cloned().unwrap_or(Value::Null);
    let encoding = obj
        .get("encoding")
        .and_then(|v| v.as_str())
        .unwrap_or("auto")
        .to_ascii_lowercase();
    let bytes = match encoding.as_str() {
        "hex" => hex_decode(&cpm_value_string(&raw)?)?,
        "ascii" | "utf8" | "text" => cpm_value_string(&raw)?.into_bytes(),
        "bcd" | "compressed_numeric" => cpm_bcd_digits(&cpm_value_string(&raw)?)?,
        "auto" => {
            let s = cpm_value_string(&raw)?;
            if tag == "5A" {
                cpm_bcd_digits(&s)?
            } else if cpm_is_hex_tag(&tag) {
                hex_decode(&s)?
            } else {
                s.into_bytes()
            }
        }
        other => {
            return Err(format!(
                "unknown encoding \"{other}\" for data object {tag} (use hex, ascii, utf8, bcd or auto)"
            ))
        }
    };
    Ok((tag, bytes))
}

fn cpm_push_object(
    body: &mut Vec<u8>,
    seen: &mut std::collections::HashSet<String>,
    obj: &Value,
) -> Result<(), String> {
    let (tag, bytes) = cpm_object_bytes(obj)?;
    if !seen.insert(tag.clone()) {
        return Err(format!(
            "data object {tag} appears more than once in the same template"
        ));
    }
    cpm_push_tlv(body, &tag, &bytes)
}

fn cpm_object_list(
    objects: &[Value],
    seen: &mut std::collections::HashSet<String>,
) -> Result<Vec<u8>, String> {
    let mut body: Vec<u8> = Vec::new();
    for obj in objects {
        cpm_push_object(&mut body, seen, obj)?;
    }
    Ok(body)
}

/// Builds an EMVCo Consumer-Presented Mode (CPM) payload: BER-TLV objects, Base64 encoded.
///
/// Fields: `applications` (one or two objects with `aid` hex, optional `label`, `pan`, `track2`,
/// `objects` and `transparent`), optional `common` (tag 62 objects), `commonTransparent` (tag 64
/// objects nested inside the common template) and `otherTemplates`. Every data object is
/// `{ "tag": "9F26", "value": "…", "encoding": "hex" | "ascii" | "utf8" | "bcd" | "auto" }`.
pub fn cpm_build_payload(fields: &Value) -> Result<String, String> {
    let pfi_raw = field_str(
        fields,
        &["payloadFormatIndicator", "formatIndicator", "cpmVersion"],
    );
    let pfi = if pfi_raw.is_empty() {
        "CPV01".to_string()
    } else {
        pfi_raw
    };
    if pfi != "CPV01" {
        return Err(format!(
            "Payload format indicator (tag 85) must be \"CPV01\", got \"{pfi}\"."
        ));
    }
    let apps = fields
        .get("applications")
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            "EMV CPM fields need an `applications` array with one or two Application Templates (tag 61)."
                .to_string()
        })?;
    if apps.is_empty() || apps.len() > 2 {
        return Err(format!(
            "EMV CPM carries one or two Application Templates (tag 61), got {}.",
            apps.len()
        ));
    }

    let mut payload: Vec<u8> = Vec::new();
    cpm_push_tlv(&mut payload, "85", pfi.as_bytes())?;
    let mut app_tags: Vec<std::collections::HashSet<String>> = Vec::new();

    for (idx, app) in apps.iter().enumerate() {
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut body: Vec<u8> = Vec::new();
        let aid = field_str(app, &["aid", "adfName", "adf_name"]);
        if aid.is_empty() {
            return Err(format!(
                "application {idx}: `aid` (ADF Name / Application Identifier, hex) is required."
            ));
        }
        let aid_bytes = hex_decode(&aid).map_err(|e| format!("application {idx}: aid: {e}"))?;
        if !(5..=16).contains(&aid_bytes.len()) {
            return Err(format!(
                "application {idx}: ADF Name (aid) must be 5 to 16 bytes, got {}.",
                aid_bytes.len()
            ));
        }
        seen.insert("4F".to_string());
        cpm_push_tlv(&mut body, "4F", &aid_bytes)?;

        let label = field_str(app, &["label", "applicationLabel", "application_label"]);
        if !label.is_empty() {
            let n = label.chars().count();
            if n > 16 {
                return Err(format!(
                    "application {idx}: application label (tag 50) is {n} characters; the limit is 16."
                ));
            }
            seen.insert("50".to_string());
            cpm_push_tlv(&mut body, "50", label.as_bytes())?;
        }

        let pan = field_str(app, &["pan", "applicationPan", "application_pan"]);
        if !pan.is_empty() {
            if pan.len() > 19 || !pan.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!(
                    "application {idx}: application PAN (tag 5A) must be up to 19 digits."
                ));
            }
            let bytes = cpm_bcd_digits(&pan)?;
            seen.insert("5A".to_string());
            cpm_push_tlv(&mut body, "5A", &bytes)?;
        }

        let track2 = field_str(
            app,
            &["track2", "track2EquivalentData", "track2_equivalent_data"],
        );
        if !track2.is_empty() {
            let bytes =
                hex_decode(&track2).map_err(|e| format!("application {idx}: track2: {e}"))?;
            if bytes.len() > 19 {
                return Err(format!(
                    "application {idx}: track 2 equivalent data (tag 57) is {} bytes; the limit is 19.",
                    bytes.len()
                ));
            }
            seen.insert("57".to_string());
            cpm_push_tlv(&mut body, "57", &bytes)?;
        }

        if let Some(objects) = app.get("objects").and_then(|v| v.as_array()) {
            for obj in objects {
                cpm_push_object(&mut body, &mut seen, obj)
                    .map_err(|e| format!("application {idx}: {e}"))?;
            }
        }

        // Application Specific Transparent Template (tag 63) is nested inside tag 61.
        if let Some(transparent) = app.get("transparent").and_then(|v| v.as_array()) {
            if !transparent.is_empty() {
                let mut tseen: std::collections::HashSet<String> = std::collections::HashSet::new();
                let tbody = cpm_object_list(transparent, &mut tseen)
                    .map_err(|e| format!("application {idx} transparent template (63): {e}"))?;
                cpm_push_tlv(&mut body, "63", &tbody)?;
            }
        }
        cpm_push_tlv(&mut payload, "61", &body)?;
        app_tags.push(seen);
    }

    let common_objects = fields.get("common").and_then(|v| v.as_array());
    let common_transparent = fields
        .get("commonTransparent")
        .or_else(|| fields.get("common_transparent"))
        .and_then(|v| v.as_array());
    let has_common = common_objects.map(|a| !a.is_empty()).unwrap_or(false);
    let has_common_transparent = common_transparent.map(|a| !a.is_empty()).unwrap_or(false);
    if has_common || has_common_transparent {
        let mut body: Vec<u8> = Vec::new();
        let mut common_seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        if let Some(common) = common_objects {
            for obj in common {
                let (tag, bytes) = cpm_object_bytes(obj)?;
                for set in &app_tags {
                    if set.contains(&tag) {
                        return Err(format!(
                            "data object {tag} must not appear in both an Application Template (61) and the Common Data Template (62)."
                        ));
                    }
                }
                if !common_seen.insert(tag.clone()) {
                    return Err(format!(
                        "data object {tag} appears more than once in the Common Data Template (62)."
                    ));
                }
                cpm_push_tlv(&mut body, &tag, &bytes)?;
            }
        }
        // Common Data Transparent Template (tag 64) is nested inside tag 62.
        if let Some(transparent) = common_transparent {
            if !transparent.is_empty() {
                let mut tseen: std::collections::HashSet<String> = std::collections::HashSet::new();
                let tbody = cpm_object_list(transparent, &mut tseen)
                    .map_err(|e| format!("common transparent template (64): {e}"))?;
                cpm_push_tlv(&mut body, "64", &tbody)?;
            }
        }
        cpm_push_tlv(&mut payload, "62", &body)?;
    }

    if let Some(other) = fields.get("otherTemplates").and_then(|v| v.as_array()) {
        for template in other {
            let tag = template
                .get("tag")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "each `otherTemplates` entry needs a `tag`".to_string())?;
            let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
            let objects = template
                .get("objects")
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let body = cpm_object_list(&objects, &mut seen)?;
            cpm_push_tlv(&mut payload, tag, &body)?;
        }
    }

    Ok(base64::engine::general_purpose::STANDARD.encode(&payload))
}

/// Validates CPM fields; returns human-readable issues.
pub fn cpm_validate_fields(fields: &Value) -> Vec<String> {
    match cpm_build_payload(fields) {
        Ok(b64) => {
            let mut issues = Vec::new();
            if b64.len() > 684 {
                issues.push(format!(
                    "The Base64 payload is {} characters; EMVCo readers are only required to recover 512 bytes (684 Base64 characters).",
                    b64.len()
                ));
            }
            issues
        }
        Err(e) => vec![e],
    }
}

struct BerObject {
    tag: String,
    value: Vec<u8>,
    children: Option<Vec<BerObject>>,
}

fn ber_parse_children(data: &[u8], depth: usize, errors: &mut Vec<String>) -> Vec<BerObject> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < data.len() {
        let start = i;
        let first = data[i];
        let tag_len = if first & 0x1F == 0x1F {
            let mut n = 1usize;
            while i + n < data.len() && data[i + n] & 0x80 != 0 {
                n += 1;
            }
            n + 1
        } else {
            1
        };
        if i + tag_len > data.len() {
            errors.push(format!("Truncated BER tag at byte offset {start}"));
            break;
        }
        let tag = hex_encode(&data[i..i + tag_len]);
        i += tag_len;
        if i >= data.len() {
            errors.push(format!("Truncated BER length for tag {tag}"));
            break;
        }
        let l0 = data[i];
        i += 1;
        let len = if l0 & 0x80 == 0 {
            l0 as usize
        } else {
            let n = (l0 & 0x7F) as usize;
            if n == 0 || n > 3 {
                errors.push(format!(
                    "Unsupported BER length form 0x{l0:02X} for tag {tag}"
                ));
                break;
            }
            if i + n > data.len() {
                errors.push(format!("Truncated BER length for tag {tag}"));
                break;
            }
            let mut v = 0usize;
            for k in 0..n {
                v = (v << 8) | data[i + k] as usize;
            }
            i += n;
            v
        };
        if i + len > data.len() {
            errors.push(format!(
                "Tag {tag} declares {len} bytes but only {} remain",
                data.len() - i
            ));
            break;
        }
        let value = data[i..i + len].to_vec();
        i += len;
        let constructed = first & 0x20 != 0;
        let children = if constructed && depth < 6 {
            Some(ber_parse_children(&value, depth + 1, errors))
        } else {
            None
        };
        out.push(BerObject {
            tag,
            value,
            children,
        });
    }
    out
}

fn cpm_object_name(tag: &str) -> &'static str {
    match tag {
        "85" => "Payload Format Indicator",
        "61" => "Application Template",
        "62" => "Common Data Template",
        "63" => "Application Specific Transparent Template",
        "64" => "Common Data Transparent Template",
        "4F" => "Application Dedicated File (ADF) Name",
        "50" => "Application Label",
        "57" => "Track 2 Equivalent Data",
        "5A" => "Application PAN",
        "5F20" => "Cardholder Name",
        "5F24" => "Application Expiration Date",
        "5F2D" => "Language Preference",
        "5F50" => "Issuer URL",
        "82" => "Application Interchange Profile",
        "9F02" => "Amount, Authorised",
        "9F03" => "Amount, Other",
        "9F08" => "Application Version Number",
        "9F10" => "Issuer Application Data",
        "9F19" => "Token Requestor ID",
        "9F24" => "Payment Account Reference",
        "9F25" => "Last 4 Digits of PAN",
        "9F26" => "Application Cryptogram",
        "9F27" => "Cryptogram Information Data",
        "9F36" => "Application Transaction Counter",
        "9F37" => "Unpredictable Number",
        _ => "",
    }
}

fn printable_text(bytes: &[u8]) -> Option<String> {
    if !bytes.is_empty() && bytes.iter().all(|&b| (0x20..=0x7E).contains(&b)) {
        Some(String::from_utf8_lossy(bytes).into_owned())
    } else {
        None
    }
}

fn ber_object_json(obj: &BerObject) -> Value {
    let mut map = Map::new();
    map.insert("tag".into(), json!(obj.tag));
    let name = cpm_object_name(&obj.tag);
    if !name.is_empty() {
        map.insert("name".into(), json!(name));
    }
    map.insert("length".into(), json!(obj.value.len()));
    map.insert("hex".into(), json!(hex_encode(&obj.value)));
    if let Some(children) = &obj.children {
        map.insert(
            "children".into(),
            json!(children.iter().map(ber_object_json).collect::<Vec<_>>()),
        );
    } else if let Some(text) = printable_text(&obj.value) {
        map.insert("text".into(), json!(text));
    }
    Value::Object(map)
}

/// Parses and validates an EMVCo Consumer-Presented Mode payload (Base64 BER-TLV).
pub fn cpm_parse_payload(payload: &str) -> Value {
    let trimmed = payload.trim();
    let bytes = match base64::engine::general_purpose::STANDARD.decode(trimmed.as_bytes()) {
        Ok(b) => b,
        Err(e) => {
            return json!({
                "mode": "cpm",
                "payload": payload,
                "base64Valid": false,
                "formatIndicator": Value::Null,
                "valid": false,
                "errors": [format!("The QR data is not valid Base64: {e}")],
                "applications": [],
                "common": Value::Null
            })
        }
    };
    let mut errors: Vec<String> = Vec::new();
    let objects = ber_parse_children(&bytes, 0, &mut errors);

    let mut format_indicator: Option<String> = None;
    let mut applications: Vec<Value> = Vec::new();
    let mut common: Value = Value::Null;
    let mut other_templates: Vec<Value> = Vec::new();

    for (idx, obj) in objects.iter().enumerate() {
        if idx == 0 && obj.tag != "85" {
            errors.push(format!(
                "The first BER-TLV data object is {} but must be the Payload Format Indicator (tag 85).",
                obj.tag
            ));
        }
        match obj.tag.as_str() {
            "85" => {
                let value = String::from_utf8_lossy(&obj.value).to_string();
                format_indicator = Some(value.clone());
                if value != "CPV01" {
                    errors.push(format!(
                        "Payload Format Indicator (tag 85) is \"{value}\", not \"CPV01\"."
                    ));
                }
            }
            "61" => {
                let empty: Vec<BerObject> = Vec::new();
                let children = obj.children.as_ref().unwrap_or(&empty);
                let mut aid_hex: Option<String> = None;
                let mut label: Option<String> = None;
                let mut transparent: Value = Value::Null;
                let mut objects_json: Vec<Value> = Vec::new();
                let mut tags: Vec<String> = Vec::new();
                for child in children {
                    if child.tag == "63" {
                        if !transparent.is_null() {
                            errors.push("More than one Application Specific Transparent Template (tag 63) inside the same Application Template.".into());
                        } else {
                            transparent = ber_object_json(child);
                        }
                        continue;
                    }
                    if child.tag == "4F" {
                        let len = child.value.len();
                        if !(5..=16).contains(&len) {
                            errors.push(format!(
                                "Application Template {}: ADF Name (tag 4F) is {len} bytes; it must be 5 to 16.",
                                applications.len() + 1
                            ));
                        }
                        aid_hex = Some(hex_encode(&child.value));
                    }
                    if child.tag == "50" {
                        label = printable_text(&child.value);
                    }
                    tags.push(child.tag.clone());
                    objects_json.push(ber_object_json(child));
                }
                if aid_hex.is_none() {
                    errors.push(format!(
                        "Application Template {} has no ADF Name (tag 4F).",
                        applications.len() + 1
                    ));
                }
                applications.push(json!({
                    "index": applications.len(),
                    "aid": aid_hex,
                    "label": label,
                    "objects": objects_json,
                    "tags": tags,
                    "transparent": transparent
                }));
            }
            "63" => {
                // Tolerate a transparent template placed at top level right after its application.
                let template = ber_object_json(obj);
                if let Some(last) = applications.last_mut() {
                    if last.get("transparent").map(|v| v.is_null()).unwrap_or(true) {
                        if let Some(map) = last.as_object_mut() {
                            map.insert("transparent".into(), template);
                        }
                    } else {
                        errors.push("More than one Application Specific Transparent Template (tag 63) follows the same Application Template.".into());
                    }
                } else {
                    errors.push("An Application Specific Transparent Template (tag 63) appears before any Application Template (tag 61).".into());
                }
            }
            "62" => {
                if obj.children.is_none() {
                    errors.push(
                        "Common Data Template (tag 62) is not a BER-TLV constructed object.".into(),
                    );
                }
                let empty: Vec<BerObject> = Vec::new();
                let children = obj.children.as_ref().unwrap_or(&empty);
                let mut transparent: Value = Value::Null;
                let mut child_json: Vec<Value> = Vec::new();
                for child in children {
                    if child.tag == "64" {
                        if !transparent.is_null() {
                            errors.push("More than one Common Data Transparent Template (tag 64) inside the Common Data Template.".into());
                        } else {
                            transparent = ber_object_json(child);
                        }
                        continue;
                    }
                    for app in &applications {
                        if let Some(tags) = app.get("tags").and_then(|v| v.as_array()) {
                            if tags.iter().any(|t| t.as_str() == Some(child.tag.as_str())) {
                                errors.push(format!(
                                    "Data object {} appears in both an Application Template (61) and the Common Data Template (62).",
                                    child.tag
                                ));
                            }
                        }
                    }
                    child_json.push(ber_object_json(child));
                }
                let mut map = Map::new();
                map.insert("tag".into(), json!("62"));
                map.insert("name".into(), json!(cpm_object_name("62")));
                map.insert("length".into(), json!(obj.value.len()));
                map.insert("hex".into(), json!(hex_encode(&obj.value)));
                map.insert("children".into(), Value::Array(child_json));
                map.insert("transparent".into(), transparent);
                if common.is_null() {
                    common = Value::Object(map);
                } else {
                    errors.push("More than one Common Data Template (tag 62) is present.".into());
                }
            }
            "64" => {
                // Tolerate a transparent template at top level: attach it to the common template.
                let template = ber_object_json(obj);
                if common.is_object() {
                    if let Some(map) = common.as_object_mut() {
                        if map.get("transparent").map(|v| v.is_null()).unwrap_or(true) {
                            map.insert("transparent".into(), template);
                        } else {
                            errors.push("More than one Common Data Transparent Template (tag 64) is present.".into());
                        }
                    }
                } else if common.is_null() {
                    common = json!({
                        "tag": "62",
                        "name": cpm_object_name("62"),
                        "length": 0,
                        "hex": "",
                        "children": [],
                        "transparent": template
                    });
                } else {
                    errors.push(
                        "More than one Common Data Transparent Template (tag 64) is present."
                            .into(),
                    );
                }
            }
            _ => {
                other_templates.push(ber_object_json(obj));
            }
        }
    }

    if format_indicator.is_none() {
        errors.push("No Payload Format Indicator (tag 85) in the payload.".into());
    }
    if applications.is_empty() {
        errors.push("The payload does not contain an Application Template (tag 61).".into());
    }

    let valid = errors.is_empty();
    json!({
        "mode": "cpm",
        "payload": payload,
        "base64Valid": true,
        "formatIndicator": format_indicator,
        "valid": valid,
        "errors": errors,
        "payloadBytes": bytes.len(),
        "applications": applications,
        "common": common,
        "otherTemplates": other_templates,
        "entries": objects.iter().map(ber_object_json).collect::<Vec<_>>()
    })
}

// ===========================================================================
// Presentation helpers: ISO 4217 currency names, merchant category notes and
// the documented demo presets.
// ===========================================================================

const CURRENCIES: &[(&str, &str)] = &[
    ("008", "ALL"),
    ("012", "DZD"),
    ("032", "ARS"),
    ("036", "AUD"),
    ("044", "BSD"),
    ("048", "BHD"),
    ("050", "BDT"),
    ("051", "AMD"),
    ("052", "BBD"),
    ("060", "BMD"),
    ("064", "BTN"),
    ("068", "BOB"),
    ("072", "BWP"),
    ("084", "BZD"),
    ("090", "SBD"),
    ("096", "BND"),
    ("104", "MMK"),
    ("108", "BIF"),
    ("116", "KHR"),
    ("124", "CAD"),
    ("132", "CVE"),
    ("136", "KYD"),
    ("144", "LKR"),
    ("152", "CLP"),
    ("156", "CNY"),
    ("170", "COP"),
    ("174", "KMF"),
    ("188", "CRC"),
    ("192", "CUP"),
    ("203", "CZK"),
    ("208", "DKK"),
    ("214", "DOP"),
    ("222", "SVC"),
    ("230", "ETB"),
    ("232", "ERN"),
    ("238", "FKP"),
    ("242", "FJD"),
    ("262", "DJF"),
    ("270", "GMD"),
    ("292", "GIP"),
    ("320", "GTQ"),
    ("324", "GNF"),
    ("328", "GYD"),
    ("332", "HTG"),
    ("340", "HNL"),
    ("344", "HKD"),
    ("348", "HUF"),
    ("352", "ISK"),
    ("356", "INR"),
    ("360", "IDR"),
    ("364", "IRR"),
    ("368", "IQD"),
    ("376", "ILS"),
    ("388", "JMD"),
    ("392", "JPY"),
    ("396", "XAD"),
    ("398", "KZT"),
    ("400", "JOD"),
    ("404", "KES"),
    ("408", "KPW"),
    ("410", "KRW"),
    ("414", "KWD"),
    ("417", "KGS"),
    ("418", "LAK"),
    ("422", "LBP"),
    ("426", "LSL"),
    ("430", "LRD"),
    ("434", "LYD"),
    ("446", "MOP"),
    ("454", "MWK"),
    ("458", "MYR"),
    ("462", "MVR"),
    ("480", "MUR"),
    ("484", "MXN"),
    ("496", "MNT"),
    ("498", "MDL"),
    ("504", "MAD"),
    ("512", "OMR"),
    ("516", "NAD"),
    ("524", "NPR"),
    ("532", "XCG"),
    ("533", "AWG"),
    ("548", "VUV"),
    ("554", "NZD"),
    ("558", "NIO"),
    ("566", "NGN"),
    ("578", "NOK"),
    ("586", "PKR"),
    ("590", "PAB"),
    ("598", "PGK"),
    ("600", "PYG"),
    ("604", "PEN"),
    ("608", "PHP"),
    ("634", "QAR"),
    ("643", "RUB"),
    ("646", "RWF"),
    ("682", "SAR"),
    ("690", "SCR"),
    ("702", "SGD"),
    ("704", "VND"),
    ("706", "SOS"),
    ("710", "ZAR"),
    ("728", "SSP"),
    ("748", "SZL"),
    ("752", "SEK"),
    ("756", "CHF"),
    ("760", "SYP"),
    ("764", "THB"),
    ("776", "TOP"),
    ("780", "TTD"),
    ("784", "AED"),
    ("788", "TND"),
    ("800", "UGX"),
    ("807", "MKD"),
    ("818", "EGP"),
    ("826", "GBP"),
    ("840", "USD"),
    ("858", "UYU"),
    ("860", "UZS"),
    ("882", "WST"),
    ("886", "YER"),
    ("901", "TWD"),
    ("924", "ZWG"),
    ("925", "SLE"),
    ("926", "VED"),
    ("927", "UYW"),
    ("928", "VES"),
    ("929", "MRU"),
    ("930", "STN"),
    ("933", "BYN"),
    ("934", "TMT"),
    ("936", "GHS"),
    ("938", "SDG"),
    ("940", "UYI"),
    ("941", "RSD"),
    ("943", "MZN"),
    ("944", "AZN"),
    ("946", "RON"),
    ("947", "CHE"),
    ("948", "CHW"),
    ("949", "TRY"),
    ("950", "XAF"),
    ("951", "XCD"),
    ("952", "XOF"),
    ("953", "XPF"),
    ("955", "XBA"),
    ("956", "XBB"),
    ("957", "XBC"),
    ("958", "XBD"),
    ("959", "XAU"),
    ("960", "XDR"),
    ("961", "XAG"),
    ("962", "XPT"),
    ("963", "XTS"),
    ("964", "XPD"),
    ("965", "XUA"),
    ("967", "ZMW"),
    ("968", "SRD"),
    ("969", "MGA"),
    ("970", "COU"),
    ("971", "AFN"),
    ("972", "TJS"),
    ("973", "AOA"),
    ("976", "CDF"),
    ("977", "BAM"),
    ("978", "EUR"),
    ("979", "MXV"),
    ("980", "UAH"),
    ("981", "GEL"),
    ("984", "BOV"),
    ("985", "PLN"),
    ("986", "BRL"),
    ("990", "CLF"),
    ("994", "XSU"),
    ("997", "USN"),
    ("999", "XXX"),
];

/// Returns the ISO 4217 alphabetic code for a three-digit numeric currency code.
pub fn currency_name(code: &str) -> Option<&'static str> {
    CURRENCIES
        .iter()
        .find(|(numeric, _)| *numeric == code)
        .map(|(_, alpha)| *alpha)
}

const MCC_NOTES: &[(&str, &str)] = &[
    ("5411", "Grocery stores / supermarkets"),
    ("5812", "Eating places and restaurants"),
    ("5814", "Fast food restaurants"),
    ("4111", "Local commuter transport"),
    ("4121", "Taxicabs and rideshare"),
    ("4511", "Air travel"),
    ("7011", "Lodging"),
    ("5912", "Drug stores and pharmacies"),
    ("8931", "Accounting and bookkeeping services"),
    ("8299", "Educational services"),
];

/// Returns a short description for a merchant category code (ISO 18245).
pub fn mcc_note(code: &str) -> Option<&'static str> {
    MCC_NOTES
        .iter()
        .find(|(mcc, _)| *mcc == code)
        .map(|(_, note)| *note)
}

/// The documented demo presets (static USD, dynamic USD, dynamic restaurant).
pub fn presets() -> Value {
    json!([
        {
            "id": "static-usd",
            "label": "Static · US dollar · no amount",
            "hint": "A printed sticker. The customer types the amount in their app.",
            "fields": {
                "pointOfInitiation": "11", "maiTag": "26", "guid": "com.dynamsoft.demo",
                "merchantId": "MERCHANT-0001", "mcc": "5411", "currency": "840",
                "country": "US", "merchantName": "DYNAMSOFT DEMO STORE",
                "merchantCity": "NEW YORK", "postalCode": "10001"
            }
        },
        {
            "id": "dynamic-usd",
            "label": "Dynamic · US dollar · 12.50",
            "hint": "Minted per transaction on a POS screen. Carries the amount.",
            "fields": {
                "pointOfInitiation": "12", "maiTag": "26", "guid": "com.dynamsoft.demo",
                "merchantId": "MERCHANT-0001", "mcc": "5411", "currency": "840",
                "amount": "12.50", "country": "US", "merchantName": "DYNAMSOFT DEMO STORE",
                "merchantCity": "NEW YORK", "postalCode": "10001",
                "billNumber": "INV-2026-0042", "referenceLabel": "REF-8841-A1"
            }
        },
        {
            "id": "dynamic-restaurant",
            "label": "Dynamic · restaurant · tip indicator",
            "hint": "A restaurant counter screen: bill number plus a tip prompt.",
            "fields": {
                "pointOfInitiation": "12", "maiTag": "26", "guid": "com.dynamsoft.demo",
                "merchantId": "MERCHANT-0001", "mcc": "5812", "currency": "978",
                "amount": "48.00", "tipIndicator": "01", "country": "DE",
                "merchantName": "DYNAMSOFT DEMO CAFE", "merchantCity": "BERLIN",
                "postalCode": "10115", "billNumber": "TABLE-12", "referenceLabel": "REF-1120-B7"
            }
        }
    ])
}
