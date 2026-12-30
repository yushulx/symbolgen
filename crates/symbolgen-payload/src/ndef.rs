//! NFC Forum NDEF message builder and parser.
//!
//! Builds NDEF binary messages (Well-Known URI/Text/Smart Poster, MIME,
//! Android Application Record and external records) and parses them back.
//! Profile payloads are carried as Base64 (default) or hex text.

use base64::Engine as _;
use serde_json::{json, Value};

const URI_PREFIXES: &[(u8, &str)] = &[
    (0x01, "http://www."),
    (0x02, "https://www."),
    (0x03, "http://"),
    (0x04, "https://"),
    (0x05, "tel:"),
    (0x06, "mailto:"),
    (0x07, "ftp://anonymous:anonymous@"),
    (0x08, "ftp://ftp."),
    (0x09, "ftps://"),
    (0x0A, "sftp://"),
    (0x0B, "smb://"),
    (0x0C, "nfs://"),
    (0x0D, "ftp://"),
    (0x0E, "dav://"),
    (0x0F, "news:"),
    (0x10, "telnet://"),
    (0x11, "imap:"),
    (0x12, "rtsp://"),
    (0x13, "urn:"),
    (0x14, "pop:"),
    (0x15, "sip:"),
    (0x16, "sips:"),
    (0x17, "tftp:"),
    (0x18, "btspp://"),
    (0x19, "btl2cap://"),
    (0x1A, "btgoep://"),
    (0x1B, "tcpobex://"),
    (0x1C, "irdaobex://"),
    (0x1D, "file://"),
    (0x1E, "urn:epc:id:"),
    (0x1F, "urn:epc:tag:"),
    (0x20, "urn:epc:pat:"),
    (0x21, "urn:epc:raw:"),
    (0x22, "urn:epc:"),
    (0x23, "urn:nfc:"),
];

fn encode_uri_payload(uri: &str) -> Vec<u8> {
    let mut best: Option<(u8, &str)> = None;
    for (code, prefix) in URI_PREFIXES {
        if uri.starts_with(prefix) && best.map(|(_, p)| prefix.len() > p.len()).unwrap_or(true) {
            best = Some((*code, *prefix));
        }
    }
    let mut out = Vec::new();
    match best {
        Some((code, prefix)) => {
            out.push(code);
            out.extend_from_slice(&uri.as_bytes()[prefix.len()..]);
        }
        None => {
            out.push(0x00);
            out.extend_from_slice(uri.as_bytes());
        }
    }
    out
}

fn decode_uri_payload(payload: &[u8]) -> Option<String> {
    let &code = payload.first()?;
    let prefix = URI_PREFIXES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, p)| *p)
        .unwrap_or("");
    Some(format!(
        "{prefix}{}",
        String::from_utf8_lossy(&payload[1..])
    ))
}

fn encode_text_payload(text: &str, language: &str) -> Vec<u8> {
    let lang = if language.is_empty() { "en" } else { language };
    let lang = lang.chars().take(0x3f).collect::<String>();
    let mut out = Vec::new();
    out.push(0x80 | (lang.len() as u8 & 0x3f));
    out.extend_from_slice(lang.as_bytes());
    out.extend_from_slice(text.as_bytes());
    out
}

fn encode_record_bytes(
    tnf: u8,
    record_type: &[u8],
    id: &[u8],
    payload: &[u8],
    message_begin: bool,
    message_end: bool,
) -> Result<Vec<u8>, String> {
    if tnf > 7 {
        return Err(format!("NDEF TNF must be 0..7, got {tnf}"));
    }
    let short = payload.len() < 256;
    let mut flags = tnf & 0x07;
    if message_begin {
        flags |= 0x80;
    }
    if message_end {
        flags |= 0x40;
    }
    if short {
        flags |= 0x10;
    }
    if !id.is_empty() {
        flags |= 0x08;
    }
    if record_type.len() > 255 {
        return Err("NDEF record type is longer than 255 bytes".into());
    }
    let mut out = vec![flags, record_type.len() as u8];
    if short {
        out.push(payload.len() as u8);
    } else {
        if payload.len() > u32::MAX as usize {
            return Err("NDEF payload is too large".into());
        }
        out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    }
    if !id.is_empty() {
        if id.len() > 255 {
            return Err("NDEF record id is longer than 255 bytes".into());
        }
        out.push(id.len() as u8);
    }
    out.extend_from_slice(record_type);
    out.extend_from_slice(id);
    out.extend_from_slice(payload);
    Ok(out)
}

fn record_parts(record: &Value) -> Result<(u8, Vec<u8>, Vec<u8>, Vec<u8>), String> {
    let kind = record
        .get("kind")
        .or_else(|| record.get("type"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_ascii_lowercase();
    let text = |key: &str| {
        record
            .get(key)
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    let id = record
        .get("id")
        .and_then(Value::as_str)
        .map(|s| s.as_bytes().to_vec())
        .unwrap_or_default();
    match kind.as_str() {
        "uri" | "url" => {
            let uri = text("uri");
            if uri.is_empty() {
                return Err("NDEF uri record requires `uri`".into());
            }
            Ok((1, b"U".to_vec(), id, encode_uri_payload(&uri)))
        }
        "text" => {
            let body = text("text");
            let lang = {
                let l = text("language");
                if l.is_empty() { "en".to_string() } else { l }
            };
            Ok((1, b"T".to_vec(), id, encode_text_payload(&body, &lang)))
        }
        "mime" => {
            let mime = text("mimeType");
            if mime.is_empty() {
                return Err("NDEF mime record requires `mimeType`".into());
            }
            let payload = if let Some(b64) = record.get("payloadBase64").and_then(Value::as_str) {
                base64::engine::general_purpose::STANDARD
                    .decode(b64)
                    .map_err(|e| format!("invalid payloadBase64: {e}"))?
            } else {
                text("data").into_bytes()
            };
            Ok((2, mime.into_bytes(), id, payload))
        }
        "smartposter" | "smart_poster" => {
            let uri = text("uri");
            if uri.is_empty() {
                return Err("NDEF smartposter record requires `uri`".into());
            }
            let uri_payload = encode_uri_payload(&uri);
            let title = text("title");
            let payload = if title.is_empty() {
                encode_record_bytes(1, b"U", &[], &uri_payload, true, true)?
            } else {
                let mut p = encode_record_bytes(1, b"U", &[], &uri_payload, true, false)?;
                let lang = {
                    let l = text("language");
                    if l.is_empty() { "en".to_string() } else { l }
                };
                let title_payload = encode_text_payload(&title, &lang);
                p.extend_from_slice(&encode_record_bytes(
                    1,
                    b"T",
                    &[],
                    &title_payload,
                    false,
                    true,
                )?);
                p
            };
            Ok((1, b"Sp".to_vec(), id, payload))
        }
        "aar" | "androidapplication" => {
            let pkg = text("package");
            if pkg.is_empty() {
                return Err("NDEF AAR record requires `package`".into());
            }
            Ok((4, b"android.com:pkg".to_vec(), id, pkg.into_bytes()))
        }
        "external" => {
            let domain = text("domainType");
            if domain.is_empty() {
                return Err("NDEF external record requires `domainType`".into());
            }
            let payload = if let Some(b64) = record.get("payloadBase64").and_then(Value::as_str) {
                base64::engine::general_purpose::STANDARD
                    .decode(b64)
                    .map_err(|e| format!("invalid payloadBase64: {e}"))?
            } else {
                text("data").into_bytes()
            };
            Ok((4, domain.into_bytes(), id, payload))
        }
        "absoluteuri" => {
            let uri = text("uri");
            if uri.is_empty() {
                return Err("NDEF absoluteUri record requires `uri`".into());
            }
            Ok((3, uri.into_bytes(), id, Vec::new()))
        }
        "empty" => Ok((0, Vec::new(), id, Vec::new())),
        "raw" => {
            let tnf = record.get("tnf").and_then(Value::as_u64).unwrap_or(5) as u8;
            let record_type = record
                .get("typeBytes")
                .and_then(Value::as_str)
                .map(|s| s.as_bytes().to_vec())
                .unwrap_or_default();
            let payload = if let Some(b64) = record.get("payloadBase64").and_then(Value::as_str) {
                base64::engine::general_purpose::STANDARD
                    .decode(b64)
                    .map_err(|e| format!("invalid payloadBase64: {e}"))?
            } else {
                text("data").into_bytes()
            };
            Ok((tnf, record_type, id, payload))
        }
        other => Err(format!(
            "Unknown NDEF record kind: {other} (use uri, text, mime, smartposter, aar, external, absoluteUri, raw)"
        )),
    }
}

/// Builds an NDEF message binary from fields: either a single record object or
/// `{ "records": [ ... ] }`.
pub fn build_bytes(fields: &Value) -> Result<Vec<u8>, String> {
    let records: Vec<&Value> = match fields.get("records").and_then(Value::as_array) {
        Some(arr) => {
            if arr.is_empty() {
                return Err("NDEF message needs at least one record".into());
            }
            arr.iter().collect()
        }
        None => vec![fields],
    };
    let mut parts = Vec::new();
    for record in &records {
        parts.push(record_parts(record)?);
    }
    let mut out = Vec::new();
    let count = parts.len();
    for (i, (tnf, kind, id, payload)) in parts.into_iter().enumerate() {
        let piece = encode_record_bytes(tnf, &kind, &id, &payload, i == 0, i + 1 == count)?;
        out.extend_from_slice(&piece);
    }
    Ok(out)
}

/// Parses an NDEF message binary into JSON records.
pub fn parse_bytes(data: &[u8]) -> Result<Value, String> {
    if data.is_empty() {
        return Err("NDEF message is empty".into());
    }
    let mut pos = 0usize;
    let mut records = Vec::new();
    let mut first = true;
    while pos < data.len() {
        let flags = data[pos];
        pos += 1;
        if pos >= data.len() {
            return Err("NDEF record header is truncated".into());
        }
        let tnf = flags & 0x07;
        let mb = flags & 0x80 != 0;
        let me = flags & 0x40 != 0;
        let cf = flags & 0x20 != 0;
        let short = flags & 0x10 != 0;
        let has_id = flags & 0x08 != 0;
        if cf {
            return Err("Chunked NDEF records are not supported".into());
        }
        if first && !mb {
            return Err("First NDEF record is missing the MB flag".into());
        }
        if !first && mb {
            return Err("Only the first NDEF record may set the MB flag".into());
        }
        first = false;
        let type_len = data[pos] as usize;
        pos += 1;
        let payload_len = if short {
            if pos >= data.len() {
                return Err("NDEF short payload length is truncated".into());
            }
            let v = data[pos] as usize;
            pos += 1;
            v
        } else {
            if pos + 4 > data.len() {
                return Err("NDEF payload length is truncated".into());
            }
            let v = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]])
                as usize;
            pos += 4;
            v
        };
        let id_len = if has_id {
            if pos >= data.len() {
                return Err("NDEF id length is truncated".into());
            }
            let v = data[pos] as usize;
            pos += 1;
            v
        } else {
            0
        };
        if pos + type_len + id_len + payload_len > data.len() {
            return Err("NDEF record payload runs past the end of the message".into());
        }
        let record_type = &data[pos..pos + type_len];
        pos += type_len;
        let id = &data[pos..pos + id_len];
        pos += id_len;
        let payload = &data[pos..pos + payload_len];
        pos += payload_len;
        let record = describe_record(tnf, record_type, id, payload)?;
        records.push(record);
        if me {
            if pos != data.len() {
                return Err("NDEF message has trailing bytes after the ME record".into());
            }
            break;
        }
    }
    if pos != data.len() || records.is_empty() {
        return Err("NDEF message is truncated (missing ME record)".into());
    }
    Ok(json!({
        "recordCount": records.len(),
        "size": data.len(),
        "records": records,
        "hex": hex_encode(data),
    }))
}

fn describe_record(
    tnf: u8,
    record_type: &[u8],
    id: &[u8],
    payload: &[u8],
) -> Result<Value, String> {
    let id_text = String::from_utf8_lossy(id).to_string();
    let type_text = String::from_utf8_lossy(record_type).to_string();
    let mut record = json!({
        "tnf": tnf,
        "type": type_text,
        "id": id_text,
        "payloadLength": payload.len(),
    });
    if tnf == 1 && record_type == b"U" {
        record["kind"] = json!("uri");
        record["uri"] = json!(decode_uri_payload(payload).ok_or("NDEF URI payload is empty")?);
    } else if tnf == 1 && record_type == b"T" {
        if payload.is_empty() {
            return Err("NDEF text payload is empty".into());
        }
        let status = payload[0];
        let utf8 = status & 0x80 != 0;
        let lang_len = (status & 0x3f) as usize;
        if 1 + lang_len > payload.len() {
            return Err("NDEF text language length is out of range".into());
        }
        let language = String::from_utf8_lossy(&payload[1..1 + lang_len]).to_string();
        record["kind"] = json!("text");
        record["language"] = json!(language);
        record["utf8"] = json!(utf8);
        record["text"] = json!(String::from_utf8_lossy(&payload[1 + lang_len..]).to_string());
    } else if tnf == 1 && record_type == b"Sp" {
        let nested = parse_bytes(payload)?;
        record["kind"] = json!("smartposter");
        for rec in nested["records"].as_array().into_iter().flatten() {
            if rec["kind"] == "uri" && record.get("uri").is_none() {
                record["uri"] = rec["uri"].clone();
            }
            if rec["kind"] == "text" && record.get("title").is_none() {
                record["title"] = rec["text"].clone();
                record["language"] = rec["language"].clone();
            }
        }
        record["records"] = nested["records"].clone();
    } else if tnf == 2 {
        record["kind"] = json!("mime");
        record["mimeType"] = json!(type_text);
        match String::from_utf8(payload.to_vec()) {
            Ok(text) => record["data"] = json!(text),
            Err(_) => record["payloadHex"] = json!(hex_encode(payload)),
        }
    } else if tnf == 4 && record_type == b"android.com:pkg" {
        record["kind"] = json!("aar");
        record["package"] = json!(String::from_utf8_lossy(payload).to_string());
    } else if tnf == 4 {
        record["kind"] = json!("external");
        record["domainType"] = json!(type_text);
        match String::from_utf8(payload.to_vec()) {
            Ok(text) => record["data"] = json!(text),
            Err(_) => record["payloadHex"] = json!(hex_encode(payload)),
        }
    } else if tnf == 0 {
        record["kind"] = json!("empty");
    } else if tnf == 3 {
        record["kind"] = json!("absoluteUri");
        record["uri"] = json!(type_text);
    } else {
        record["kind"] = json!("raw");
        record["payloadHex"] = json!(hex_encode(payload));
    }
    Ok(record)
}

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

fn hex_decode(text: &str) -> Result<Vec<u8>, String> {
    let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.len() % 2 != 0 || !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("NDEF hex text is malformed".into());
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    for i in (0..clean.len()).step_by(2) {
        out.push(u8::from_str_radix(&clean[i..i + 2], 16).map_err(|e| e.to_string())?);
    }
    Ok(out)
}

/// Decodes a NDEF text payload in Base64 or hex form.
pub fn decode_text(text: &str) -> Result<Vec<u8>, String> {
    let trimmed = text.trim();
    if trimmed.len() >= 2
        && trimmed.len() % 2 == 0
        && trimmed.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return hex_decode(trimmed);
    }
    if let Some(hex) = trimmed.strip_prefix("hex:") {
        return hex_decode(hex);
    }
    let b64 = trimmed.strip_prefix("base64:").unwrap_or(trimmed);
    base64::engine::general_purpose::STANDARD
        .decode(b64.trim())
        .map_err(|e| format!("NDEF payload is not valid Base64: {e}"))
}

/// True when the text looks like a Base64/hex NDEF message.
pub fn looks_like_ndef(text: &str) -> bool {
    match decode_text(text) {
        Ok(bytes) => parse_bytes(&bytes).is_ok(),
        Err(_) => false,
    }
}

/// Builds NDEF fields and returns the payload string (Base64 by default).
pub fn build_payload(fields: &Value) -> Result<String, String> {
    let bytes = build_bytes(fields)?;
    let encoding = fields
        .get("encoding")
        .and_then(Value::as_str)
        .unwrap_or("base64")
        .to_ascii_lowercase();
    if encoding == "hex" {
        Ok(hex_encode(&bytes))
    } else {
        Ok(base64::engine::general_purpose::STANDARD.encode(&bytes))
    }
}

/// Parses an NDEF payload (Base64 or hex) into JSON.
pub fn parse_payload(raw: &str) -> Value {
    match decode_text(raw).and_then(|bytes| parse_bytes(&bytes)) {
        Ok(mut value) => {
            if let Some(obj) = value.as_object_mut() {
                obj.insert("encoding".into(), json!("base64"));
            }
            value
        }
        Err(error) => json!({"recordCount": 0, "records": [], "errors": [error]}),
    }
}

/// Validates NDEF fields; returns human-readable problems.
pub fn validate_fields(fields: &Value) -> Vec<String> {
    match build_bytes(fields) {
        Ok(bytes) => {
            let mut warnings = Vec::new();
            if bytes.len() > 4096 {
                warnings.push(format!(
                    "NDEF message is {} bytes; many NFC tags have less user memory.",
                    bytes.len()
                ));
            }
            warnings
        }
        Err(e) => vec![e],
    }
}
