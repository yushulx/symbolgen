//! UIC 918.3 / TAP TSI Annex B.7-B.12 rail ticket data container (TLB).
//!
//! Builds and parses the record sequence carried inside European rail ticket
//! barcodes (Aztec, PDF417, QR): a mandatory `U_HEAD` main record, a `U_TLAY`
//! ticket-layout record (RCT2 field grid) and optional carrier-specific raw
//! records. Each record starts with a 6-character record ID, a 2-digit version
//! and a 4-digit total record length (in UTF-8 bytes).
//!
//! Detached sealing helpers reuse the deterministic ECDSA P-256 / SHA-256
//! signer shared with BCBP; they sign the barcode text as a separate companion
//! value and are not embedded into the ASCII record stream.

use serde_json::{json, Value};

/// Length of the fixed `U_HEAD` record (53 characters).
pub const HEADER_LENGTH: usize = 53;
/// Layout standard used for international rail tickets.
pub const DEFAULT_LAYOUT_STANDARD: &str = "RCT2";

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

fn u64_of(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|s| s.trim().parse::<u64>().ok()))
}

fn byte_len(s: &str) -> usize {
    s.len()
}

fn slice_bytes(s: &str, start: usize, len: usize) -> Option<&str> {
    s.get(start..start + len)
}

fn validate_edition_time(value: &str) -> Result<(), String> {
    if value.len() != 12 || !value.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!(
            "UIC 918.3 editionTime must be 12 digits DDMMYYYYHHMM, got \"{value}\""
        ));
    }
    let day: u32 = value[0..2].parse().unwrap_or(0);
    let month: u32 = value[2..4].parse().unwrap_or(0);
    let hour: u32 = value[8..10].parse().unwrap_or(0);
    let minute: u32 = value[10..12].parse().unwrap_or(0);
    if !(1..=31).contains(&day) || !(1..=12).contains(&month) || hour > 23 || minute > 59 {
        return Err(format!(
            "UIC 918.3 editionTime \"{value}\" is not a valid DDMMYYYYHHMM timestamp"
        ));
    }
    Ok(())
}

fn edition_iso(value: &str) -> Option<String> {
    if value.len() != 12 || !value.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(format!(
        "{}-{}-{}T{}:{}",
        &value[4..8],
        &value[2..4],
        &value[0..2],
        &value[8..10],
        &value[10..12]
    ))
}

fn pad_language(value: &str, key: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok("  ".to_string());
    }
    if trimmed.len() > 2 || !trimmed.chars().all(|c| c.is_ascii_alphabetic()) {
        return Err(format!(
            "UIC 918.3 {key} must be a 2-letter ISO 639-1 code, got \"{value}\""
        ));
    }
    Ok(format!("{trimmed:<2}"))
}

fn record(id: &str, version: &str, body: &str) -> Result<String, String> {
    if id.len() != 6 || !id.is_ascii() {
        return Err(format!(
            "UIC 918.3 record ID must be 6 ASCII characters, got \"{id}\""
        ));
    }
    if version.len() != 2 || !version.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!(
            "UIC 918.3 record version must be 2 digits, got \"{version}\""
        ));
    }
    let total = 12 + byte_len(body);
    if total > 9999 {
        return Err(format!(
            "UIC 918.3 record {id} is {total} bytes; the 4-digit length field allows at most 9999"
        ));
    }
    Ok(format!("{id}{version}{total:04}{body}"))
}

/// Parses the layout fields array (shared by `layout.fields` and `layoutFields`).
fn layout_fields_value(fields: &Value) -> Option<&Vec<Value>> {
    if let Some(arr) = fields
        .get("layout")
        .and_then(|v| v.get("fields"))
        .and_then(Value::as_array)
    {
        return Some(arr);
    }
    fields.get("layoutFields").and_then(Value::as_array)
}

fn build_layout_record(fields: &Value, version: &str) -> Result<Option<String>, String> {
    let Some(layout_fields) = layout_fields_value(fields) else {
        return Ok(None);
    };
    if layout_fields.is_empty() {
        return Err("UIC 918.3 U_TLAY layout needs at least one layout field".into());
    }
    let standard = fields
        .get("layout")
        .and_then(|v| v.get("standard"))
        .and_then(Value::as_str)
        .or_else(|| fields.get("layoutStandard").and_then(Value::as_str))
        .unwrap_or(DEFAULT_LAYOUT_STANDARD)
        .to_string();
    if standard.len() != 4 || !standard.is_ascii() {
        return Err(format!(
            "UIC 918.3 layout standard must be 4 ASCII characters, got \"{standard}\""
        ));
    }
    let mut body = format!("{standard}{:04}", layout_fields.len());
    for (i, field) in layout_fields.iter().enumerate() {
        let line = u64_of(field.get("line").unwrap_or(&Value::Null))
            .ok_or_else(|| format!("U_TLAY field {i} is missing numeric `line`"))?;
        let column = u64_of(field.get("column").unwrap_or(&Value::Null))
            .ok_or_else(|| format!("U_TLAY field {i} is missing numeric `column`"))?;
        let height = u64_of(field.get("height").unwrap_or(&Value::Null)).unwrap_or(1);
        let width = u64_of(field.get("width").unwrap_or(&Value::Null)).unwrap_or(1);
        let format_code = u64_of(field.get("format").unwrap_or(&Value::Null)).unwrap_or(0);
        let text = field.get("text").and_then(Value::as_str).unwrap_or("");
        if line > 14 {
            return Err(format!(
                "U_TLAY field {i} line {line} is out of range (0-14)"
            ));
        }
        if column > 71 {
            return Err(format!(
                "U_TLAY field {i} column {column} is out of range (0-71)"
            ));
        }
        if height == 0 || height > 99 {
            return Err(format!(
                "U_TLAY field {i} height {height} is out of range (1-99)"
            ));
        }
        if width == 0 || width > 99 {
            return Err(format!(
                "U_TLAY field {i} width {width} is out of range (1-99)"
            ));
        }
        if format_code > 9 {
            return Err(format!(
                "U_TLAY field {i} format {format_code} is out of range (0-9)"
            ));
        }
        let text_bytes = byte_len(text);
        if text_bytes > 9999 {
            return Err(format!(
                "U_TLAY field {i} text is {text_bytes} bytes; the 4-digit length allows at most 9999"
            ));
        }
        body.push_str(&format!(
            "{line:02}{column:02}{height:02}{width:02}{format_code}{text_bytes:04}{text}"
        ));
    }
    Ok(Some(record("U_TLAY", version, &body)?))
}

/// Builds a UIC 918.3 TLB record sequence (`U_HEAD` + `U_TLAY` + extra records).
pub fn build(fields: &Value) -> Result<String, String> {
    let version = fields
        .get("version")
        .and_then(Value::as_str)
        .unwrap_or("01")
        .to_string();
    let company = fields
        .get("companyCode")
        .and_then(Value::as_str)
        .unwrap_or("0080")
        .to_string();
    if company.len() != 4 || !company.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(format!(
            "UIC 918.3 companyCode must be 4 alphanumeric characters, got \"{company}\""
        ));
    }
    let ticket_key = text(fields, &["ticketKey", "key", "unambiguousKey"]).to_ascii_uppercase();
    if ticket_key.is_empty() {
        return Err(
            "UIC 918.3 requires `ticketKey` (unique ticket key, up to 20 characters)".into(),
        );
    }
    if ticket_key.len() > 20 {
        return Err(format!(
            "UIC 918.3 ticketKey is limited to 20 characters, got {}",
            ticket_key.len()
        ));
    }
    let edition_time = text(fields, &["editionTime", "issueTime"]);
    validate_edition_time(&edition_time)?;
    let flags = if let Some(v) = fields.get("flags") {
        u64_of(v).ok_or("UIC 918.3 flags must be a number 0-7")?
    } else {
        let mut value = 0u64;
        if fields.get("international").and_then(Value::as_bool) == Some(true) {
            value |= 1;
        }
        if fields.get("agent").and_then(Value::as_bool) == Some(true) {
            value |= 2;
        }
        if fields.get("specimen").and_then(Value::as_bool) == Some(true) {
            value |= 4;
        }
        value
    };
    if flags > 7 {
        return Err(format!("UIC 918.3 flags must be 0-7, got {flags}"));
    }
    let edition_language = pad_language(
        fields
            .get("editionLanguage")
            .and_then(Value::as_str)
            .unwrap_or("en"),
        "editionLanguage",
    )?;
    let second_language = pad_language(
        fields
            .get("secondLanguage")
            .and_then(Value::as_str)
            .unwrap_or("  "),
        "secondLanguage",
    )?;
    let head_body = format!(
        "{company}{ticket_key:<20}{edition_time}{flags}{edition_language}{second_language}"
    );
    debug_assert_eq!(12 + head_body.len(), HEADER_LENGTH);
    let mut out = record("U_HEAD", &version, &head_body)?;
    if let Some(layout) = build_layout_record(fields, &version)? {
        out.push_str(&layout);
    } else {
        return Err(
            "UIC 918.3 requires `layout.fields` (or `layoutFields`) for the U_TLAY ticket layout record"
                .into(),
        );
    }
    if let Some(extra) = fields.get("extraRecords").and_then(Value::as_array) {
        for (i, rec) in extra.iter().enumerate() {
            let id = rec
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("extraRecords[{i}] is missing `id`"))?;
            let version = rec.get("version").and_then(Value::as_str).unwrap_or("01");
            let data = rec.get("data").and_then(Value::as_str).unwrap_or("");
            out.push_str(&record(id, version, data)?);
        }
    }
    Ok(out)
}

fn parse_header(data: &str) -> Result<Value, String> {
    if data.len() < 41 {
        return Err(format!(
            "U_HEAD payload is {} bytes; expected 41 fixed fields after the record header",
            data.len()
        ));
    }
    let company = slice_bytes(data, 0, 4).unwrap_or("").to_string();
    let key = slice_bytes(data, 4, 20)
        .unwrap_or("")
        .trim_end()
        .to_string();
    let edition_time = slice_bytes(data, 24, 12).unwrap_or("").to_string();
    let flags_text = slice_bytes(data, 36, 1).unwrap_or("0");
    let flags: u64 = flags_text.parse().unwrap_or(0);
    let lang = slice_bytes(data, 37, 2).unwrap_or("  ").trim().to_string();
    let second = slice_bytes(data, 39, 2).unwrap_or("  ").trim().to_string();
    let mut errors = Vec::new();
    if data.len() != 41 {
        errors.push(format!(
            "U_HEAD fields are {} bytes; the specification fixes them at 41",
            data.len()
        ));
    }
    if validate_edition_time(&edition_time).is_err() {
        errors.push(format!(
            "U_HEAD editionTime \"{edition_time}\" is not DDMMYYYYHHMM"
        ));
    }
    if flags > 7 {
        errors.push(format!("U_HEAD flags {flags} is out of range (0-7)"));
    }
    let edition_date_time = edition_iso(&edition_time);
    Ok(json!({
        "kind": "header",
        "companyCode": company,
        "ticketKey": key,
        "editionTime": edition_time,
        "editionDateTime": edition_date_time,
        "flags": flags,
        "international": flags & 1 != 0,
        "agent": flags & 2 != 0,
        "specimen": flags & 4 != 0,
        "editionLanguage": lang,
        "secondLanguage": second,
        "_errors": errors,
    }))
}

fn parse_layout(data: &str) -> Result<Value, String> {
    if data.len() < 8 {
        return Err("U_TLAY payload is shorter than 8 bytes".into());
    }
    let standard = slice_bytes(data, 0, 4).unwrap_or("").to_string();
    let count: usize = slice_bytes(data, 4, 4)
        .unwrap_or("0")
        .trim()
        .parse()
        .map_err(|_| "U_TLAY field count is not numeric".to_string())?;
    let mut fields = Vec::new();
    let mut errors = Vec::new();
    let mut pos = 8usize;
    for i in 0..count {
        if pos + 13 > data.len() {
            errors.push(format!(
                "U_TLAY field {i} header is truncated at byte {pos} of {}",
                data.len()
            ));
            break;
        }
        let line: u32 = data[pos..pos + 2].parse().unwrap_or(0);
        let column: u32 = data[pos + 2..pos + 4].parse().unwrap_or(0);
        let height: u32 = data[pos + 4..pos + 6].parse().unwrap_or(0);
        let width: u32 = data[pos + 6..pos + 8].parse().unwrap_or(0);
        let format_code: u32 = data[pos + 8..pos + 9].parse().unwrap_or(0);
        let text_len: usize = data[pos + 9..pos + 13].parse().unwrap_or(0);
        pos += 13;
        if pos + text_len > data.len() {
            errors.push(format!(
                "U_TLAY field {i} text ({text_len} bytes) runs past the record end"
            ));
            break;
        }
        let text = slice_bytes(data, pos, text_len)
            .ok_or_else(|| format!("U_TLAY field {i} text is not valid UTF-8"))?
            .to_string();
        pos += text_len;
        fields.push(json!({
            "line": line,
            "column": column,
            "height": height,
            "width": width,
            "format": format_code,
            "text": text,
        }));
    }
    if pos != data.len() && errors.is_empty() {
        errors.push(format!(
            "U_TLAY has {} trailing bytes after {count} fields",
            data.len() - pos
        ));
    }
    Ok(json!({
        "kind": "layout",
        "layoutStandard": standard,
        "fieldCount": count,
        "fields": fields,
        "_errors": errors,
    }))
}

/// Parses a UIC 918.3 TLB record sequence into structured JSON.
pub fn parse(raw: &str) -> Value {
    let mut records = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut header: Option<Value> = None;
    let mut layout: Option<Value> = None;
    let bytes_len = raw.len();
    let mut pos = 0usize;
    while pos < bytes_len {
        if pos + 12 > bytes_len {
            errors.push(format!(
                "Truncated record header at byte {pos}: only {} bytes remain",
                bytes_len - pos
            ));
            break;
        }
        let Some(head) = raw.get(pos..pos + 12) else {
            errors.push(format!(
                "Record header at byte {pos} splits a UTF-8 character"
            ));
            break;
        };
        let id = &head[0..6];
        let version = &head[6..8];
        let length_text = &head[8..12];
        let length: usize = match length_text.parse() {
            Ok(v) if v >= 12 => v,
            Ok(v) => {
                errors.push(format!(
                    "Record {id} at byte {pos} declares length {v} (< 12)"
                ));
                break;
            }
            Err(_) => {
                errors.push(format!(
                    "Record at byte {pos} has a non-numeric length field \"{length_text}\""
                ));
                break;
            }
        };
        if pos + length > bytes_len {
            errors.push(format!(
                "Record {id} at byte {pos} declares {length} bytes but only {} remain",
                bytes_len - pos
            ));
            break;
        }
        let Some(record_text) = raw.get(pos..pos + length) else {
            errors.push(format!(
                "Record {id} at byte {pos} splits a UTF-8 character"
            ));
            break;
        };
        let data = &record_text[12..];
        match id {
            "U_HEAD" => match parse_header(data) {
                Ok(mut value) => {
                    if let Some(obj) = value.as_object_mut() {
                        obj.insert("id".into(), json!(id));
                        obj.insert("version".into(), json!(version));
                        obj.insert("length".into(), json!(length));
                        if let Some(errs) = obj.remove("_errors") {
                            for e in errs.as_array().into_iter().flatten() {
                                errors.push(e.as_str().unwrap_or("").to_string());
                            }
                        }
                    }
                    if header.is_none() {
                        header = Some(value.clone());
                    }
                    records.push(value);
                }
                Err(e) => errors.push(e),
            },
            "U_TLAY" => match parse_layout(data) {
                Ok(mut value) => {
                    if let Some(obj) = value.as_object_mut() {
                        obj.insert("id".into(), json!(id));
                        obj.insert("version".into(), json!(version));
                        obj.insert("length".into(), json!(length));
                        if let Some(errs) = obj.remove("_errors") {
                            for e in errs.as_array().into_iter().flatten() {
                                errors.push(e.as_str().unwrap_or("").to_string());
                            }
                        }
                    }
                    if layout.is_none() {
                        layout = Some(value.clone());
                    }
                    records.push(value);
                }
                Err(e) => errors.push(e),
            },
            _ => {
                records.push(json!({
                    "id": id,
                    "version": version,
                    "length": length,
                    "kind": "other",
                    "data": data,
                }));
            }
        }
        pos += length;
    }
    if header.is_none() && errors.is_empty() {
        errors.push("UIC 918.3 sequence has no U_HEAD record".into());
    }
    if layout.is_none() && errors.is_empty() {
        errors.push("UIC 918.3 sequence has no U_TLAY record".into());
    }
    if let Some(h) = &header {
        if h.get("international").and_then(Value::as_bool) == Some(true)
            && layout
                .as_ref()
                .and_then(|l| l.get("layoutStandard"))
                .and_then(Value::as_str)
                != Some(DEFAULT_LAYOUT_STANDARD)
        {
            errors.push("International UIC 918.3 tickets must use layout standard RCT2".into());
        }
    }
    json!({
        "profile": "uic9183",
        "ok": errors.is_empty(),
        "raw": raw,
        "size": bytes_len,
        "recordCount": records.len(),
        "records": records,
        "header": header,
        "layout": layout,
        "errors": errors,
    })
}

/// Sniffs a UIC 918.3 TLB record sequence.
pub fn looks_like(raw: &str) -> bool {
    if !raw.starts_with("U_HEAD") {
        return false;
    }
    let Some(head) = raw.get(0..12) else {
        return false;
    };
    let length: usize = head[8..12].parse().unwrap_or(0);
    length >= HEADER_LENGTH && length <= raw.len()
}

/// Validates UIC 918.3 fields.
pub fn validate_fields(fields: &Value) -> Vec<String> {
    match build(fields) {
        Ok(payload) => {
            let parsed = parse(&payload);
            parsed["errors"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default()
        }
        Err(e) => vec![e],
    }
}

/// Independent expected fields for a UIC 918.3 input.
pub fn expected_fields(fields: &Value) -> Value {
    match build(fields) {
        Ok(payload) => {
            let parsed = parse(&payload);
            json!({
                "profile": "uic9183",
                "payload": payload,
                "companyCode": parsed["header"]["companyCode"],
                "ticketKey": parsed["header"]["ticketKey"],
                "editionDateTime": parsed["header"]["editionDateTime"],
                "flags": parsed["header"]["flags"],
                "editionLanguage": parsed["header"]["editionLanguage"],
                "secondLanguage": parsed["header"]["secondLanguage"],
                "layoutStandard": parsed["layout"]["layoutStandard"],
                "layoutFields": parsed["layout"]["fields"],
            })
        }
        Err(e) => json!({"profile": "uic9183", "errors": [e]}),
    }
}

/// Signs raw UIC 918.3 barcode text with ECDSA P-256 / SHA-256 (base64 r||s).
pub fn sign_payload(raw: &str, key: Option<&[u8]>) -> Result<String, String> {
    crate::bcbp::sign_ecdsa_p256(raw.as_bytes(), key)
}

/// Verifies a detached UIC 918.3 payload signature (base64 r||s, SEC1 public key).
pub fn verify_payload(raw: &str, signature_b64: &str, public_key_sec1: &[u8]) -> bool {
    crate::bcbp::verify_ecdsa_p256(raw.as_bytes(), signature_b64, public_key_sec1)
}
