//! vCard 2.1 / 3.0 / 4.0 text builder and parser (pure Rust, deterministic CRLF output).

use serde_json::{json, Map, Value};

fn escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace(',', "\\,")
        .replace(';', "\\;")
}

fn fold(line: &str) -> String {
    if line.len() <= 75 {
        return line.to_string();
    }
    let bytes = line.as_bytes();
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut first = true;
    while start < bytes.len() {
        let limit = if first { 75 } else { 74 };
        let mut end = (start + limit).min(bytes.len());
        while end > start && (bytes[end - 1] & 0xC0) == 0x80 {
            end -= 1;
        }
        if end == start {
            end = (start + limit).min(bytes.len());
        }
        let chunk = &line[start..end];
        out.push(if first {
            chunk.to_string()
        } else {
            format!(" {chunk}")
        });
        first = false;
        start = end;
    }
    out.join("\r\n")
}

fn field(fields: &Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(v) = fields.get(*k) {
            if let Some(s) = v.as_str() {
                return s.to_string();
            }
        }
    }
    String::new()
}

/// Builds a vCard payload from contact fields.
pub fn build(fields: &Value) -> Result<String, String> {
    let version = {
        let v = field(fields, &["version"]);
        if v.is_empty() {
            "3.0".to_string()
        } else {
            v
        }
    };
    if !matches!(version.as_str(), "2.1" | "3.0" | "4.0") {
        return Err(format!("Unsupported vCard version: {version}"));
    }
    let given = field(
        fields,
        &["givenName", "firstName", "given_name", "first_name"],
    );
    let family = field(
        fields,
        &["familyName", "lastName", "family_name", "last_name"],
    );
    let full = field(fields, &["fullName", "full_name", "name"]);
    let company = field(fields, &["company", "org", "organization"]);
    let title = field(fields, &["jobTitle", "title", "job_title"]);
    let email = field(fields, &["email"]);
    let phone = field(fields, &["phone", "telephone", "tel"]);
    let website = field(fields, &["website", "url", "web"]);
    let address = field(fields, &["address", "adr"]);
    let note = field(fields, &["note", "comment"]);
    let full_name = if !full.is_empty() {
        full
    } else {
        [given.as_str(), family.as_str()]
            .iter()
            .filter(|s| !s.is_empty())
            .cloned()
            .collect::<Vec<_>>()
            .join(" ")
    };
    if full_name.is_empty() && company.is_empty() && email.is_empty() && phone.is_empty() {
        return Err("A vCard requires at least a name, company, email or phone".into());
    }
    let mut lines: Vec<String> = Vec::new();
    lines.push("BEGIN:VCARD".into());
    lines.push(format!("VERSION:{version}"));
    if !given.is_empty() || !family.is_empty() {
        lines.push(format!("N:{};{};;;", escape(&family), escape(&given)));
    }
    if !full_name.is_empty() {
        lines.push(format!("FN:{}", escape(&full_name)));
    }
    if !company.is_empty() {
        lines.push(format!("ORG:{}", escape(&company)));
    }
    if !title.is_empty() {
        lines.push(format!("TITLE:{}", escape(&title)));
    }
    if !email.is_empty() {
        if version == "2.1" {
            lines.push(format!("EMAIL;INTERNET:{}", escape(&email)));
        } else {
            lines.push(format!("EMAIL;TYPE=INTERNET:{}", escape(&email)));
        }
    }
    if !phone.is_empty() {
        if version == "2.1" {
            lines.push(format!("TEL;WORK;VOICE:{}", escape(&phone)));
        } else {
            lines.push(format!("TEL;TYPE=WORK,VOICE:{}", escape(&phone)));
        }
    }
    if !website.is_empty() {
        lines.push(format!("URL;TYPE=WORK:{}", escape(&website)));
    }
    if !address.is_empty() {
        lines.push(format!(
            "ADR;TYPE=WORK:;;{};;;;",
            escape(&address).replace('\n', "\\n")
        ));
    }
    if !note.is_empty() {
        lines.push(format!("NOTE:{}", escape(&note)));
    }
    lines.push("END:VCARD".into());
    Ok(lines
        .iter()
        .map(|l| fold(l))
        .collect::<Vec<_>>()
        .join("\r\n"))
}

/// Parses a vCard string into fields and a raw property map.
pub fn parse(raw: &str) -> Value {
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut unfolded: Vec<String> = Vec::new();
    for line in normalized.lines() {
        if line.starts_with(' ') || line.starts_with('\t') {
            if let Some(last) = unfolded.last_mut() {
                last.push_str(&line[1..]);
            }
        } else if !line.trim().is_empty() {
            unfolded.push(line.to_string());
        }
    }
    let unescape = |v: &str| -> String {
        v.replace("\\n", "\n")
            .replace("\\,", ",")
            .replace("\\;", ";")
            .replace("\\\\", "\\")
    };
    let mut props: Map<String, Value> = Map::new();
    let mut errors: Vec<String> = Vec::new();
    let mut has_begin = false;
    let mut has_end = false;
    for line in &unfolded {
        let upper = line.to_uppercase();
        if upper == "BEGIN:VCARD" {
            has_begin = true;
            continue;
        }
        if upper == "END:VCARD" {
            has_end = true;
            continue;
        }
        let Some((left, right)) = line.split_once(':') else {
            errors.push(format!("Malformed vCard line: {line}"));
            continue;
        };
        let key = left.split(';').next().unwrap_or("").trim().to_uppercase();
        let value = unescape(right);
        let entry = props.entry(key.to_lowercase()).or_insert_with(|| json!([]));
        if let Some(arr) = entry.as_array_mut() {
            arr.push(json!({ "meta": left, "value": value }));
        }
    }
    let first = |key: &str| -> String {
        props
            .get(key)
            .and_then(|v| v.as_array())
            .and_then(|a| a.first())
            .and_then(|e| e.get("value"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let n = first("n");
    let parts: Vec<&str> = n.split(';').collect();
    let family = parts.first().copied().unwrap_or("").to_string();
    let given = parts.get(1).copied().unwrap_or("").to_string();
    let fnv = first("fn");
    let (given_name, family_name) = if given.is_empty() && family.is_empty() && !fnv.is_empty() {
        let mut it = fnv.splitn(2, ' ');
        (
            it.next().unwrap_or("").to_string(),
            it.next().unwrap_or("").to_string(),
        )
    } else {
        (given, family)
    };
    if !has_begin {
        errors.push("Missing BEGIN:VCARD".into());
    }
    if !has_end {
        errors.push("Missing END:VCARD".into());
    }
    json!({
        "fields": {
            "version": first("version"),
            "fullName": if fnv.is_empty() { format!("{given_name} {family_name}").trim().to_string() } else { fnv },
            "givenName": given_name,
            "familyName": family_name,
            "company": first("org"),
            "jobTitle": first("title"),
            "email": first("email"),
            "phone": first("tel"),
            "website": first("url"),
            "address": first("adr"),
            "note": first("note")
        },
        "properties": Value::Object(props),
        "errors": errors
    })
}

/// Byte length and QR capacity summary for vCard payload previews.
pub fn capacity_summary(payload: &str) -> Value {
    let bytes = payload.len();
    json!({
        "bytes": bytes,
        "qrMaxBytes": { "L": 2953, "M": 2331, "Q": 1663, "H": 1273 }
    })
}
