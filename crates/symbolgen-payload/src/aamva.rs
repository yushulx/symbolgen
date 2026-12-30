//! AAMVA DL/ID Card Design Standard payload builder and parser (v8/v9/v10).

use crate::aamva_jurisdictions::JURISDICTIONS;
use serde_json::{json, Map, Value};

/// Looks up a jurisdiction record by two-letter code.
pub fn find_jurisdiction(
    code: &str,
) -> Option<(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
)> {
    JURISDICTIONS
        .iter()
        .copied()
        .find(|r| r.0.eq_ignore_ascii_case(code))
}

/// All jurisdiction codes and names.
pub fn list_jurisdictions() -> Value {
    Value::Array(
        JURISDICTIONS
            .iter()
            .map(|r| json!({"code": r.0, "name": r.1, "iin": r.2, "country": r.3}))
            .collect(),
    )
}

/// AAMVA field code to JSON key map for common data elements.
pub const FIELD_CODES: &[(&str, &str, &str)] = &[
    ("DCS", "lastName", "Family name"),
    ("DAC", "firstName", "Given name"),
    ("DAD", "middleName", "Middle name"),
    ("DCA", "vehicleClass", "Vehicle class"),
    ("DCB", "restrictions", "Restrictions"),
    ("DCD", "endorsements", "Endorsements"),
    ("DBA", "expiryDate", "Expiration date"),
    ("DBB", "birthDate", "Date of birth"),
    ("DBD", "issueDate", "Issue date"),
    ("DBC", "sexCode", "Sex"),
    ("DAY", "eyeColor", "Eye colour"),
    ("DAU", "height", "Height"),
    ("DAW", "weightLbs", "Weight"),
    ("DAG", "street", "Street"),
    ("DAI", "city", "City"),
    ("DAJ", "jurisdictionCode", "Jurisdiction"),
    ("DAK", "postal", "Postal code"),
    ("DAQ", "licenseNumber", "License number"),
    ("DCF", "documentDiscriminator", "Document discriminator"),
    ("DCG", "country", "Country"),
    ("DDA", "complianceType", "Compliance type"),
    ("DDB", "cardRevisionDate", "Card revision date"),
    ("DDD", "limitedDuration", "Limited duration"),
    ("DCU", "nameSuffix", "Name suffix"),
    ("DDE", "familyNameTruncation", "Family name truncation"),
    ("DDF", "givenNameTruncation", "Given name truncation"),
    ("DDG", "middleNameTruncation", "Middle name truncation"),
    ("DAZ", "hairColor", "Hair colour"),
    ("DCE", "weightRange", "Weight range"),
    ("DCL", "raceEthnicity", "Race/ethnicity"),
];

fn s(fields: &Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(v) = fields.get(*k) {
            if let Some(x) = v.as_str() {
                return x.to_string();
            }
            if !v.is_null() {
                return v.to_string();
            }
        }
    }
    String::new()
}

fn pad(num: usize, len: usize) -> String {
    format!("{num:0len$}")
}

/// Builds an AAMVA payload from a fields object (v8/v9/v10 supported).
pub fn build(fields: &Value) -> Result<String, String> {
    let version = {
        let v = s(fields, &["version", "aamvaVersion"]);
        if v.is_empty() {
            "10".to_string()
        } else {
            v
        }
    };
    let version = match version.as_str() {
        "08" | "8" | "2013" => "08",
        "09" | "9" | "2016" => "09",
        "10" | "2020" => "10",
        other => return Err(format!("Unsupported AAMVA version: {other}")),
    };
    let jurisdiction_code = s(fields, &["jurisdiction", "jurisdictionCode", "state"]);
    let jur = find_jurisdiction(&jurisdiction_code)
        .ok_or_else(|| format!("Unknown AAMVA jurisdiction: {jurisdiction_code}"))?;
    let card_type = {
        let t = s(fields, &["cardType", "subfileType"]);
        if t.eq_ignore_ascii_case("ID") {
            "ID"
        } else {
            "DL"
        }
    };
    let jurisdiction_version = {
        let v = s(fields, &["jurisdictionVersion"]);
        if v.is_empty() {
            "01".to_string()
        } else {
            format!("{:0>2}", v)
        }
    };
    let country = {
        let c = s(fields, &["country", "countryCode"]);
        if c.is_empty() {
            jur.3.to_string()
        } else {
            c
        }
    };
    let license_number = {
        let v = s(fields, &["licenseNumber", "DAQ"]);
        if v.is_empty() {
            "SAMPLE123".to_string()
        } else {
            v
        }
    };
    let mut elements: Vec<(String, String)> = Vec::new();
    let mut add = |code: &str, value: String| {
        if !value.is_empty() {
            elements.push((code.to_string(), value));
        }
    };
    add("DAQ", license_number);
    add(
        "DCS",
        s(fields, &["lastName", "surname", "familyName", "DCS"]),
    );
    add("DAC", s(fields, &["firstName", "givenName", "DAC"]));
    add("DAD", s(fields, &["middleName", "DAD"]));
    if !s(fields, &["nameSuffix", "DCU"]).is_empty() {
        add("DCU", s(fields, &["nameSuffix", "DCU"]));
    }
    add("DCA", {
        let v = s(fields, &["vehicleClass", "DCA"]);
        if v.is_empty() {
            "C".to_string()
        } else {
            v
        }
    });
    add("DCB", {
        let v = s(fields, &["restrictions", "DCB"]);
        if v.is_empty() {
            "NONE".to_string()
        } else {
            v
        }
    });
    add("DCD", {
        let v = s(fields, &["endorsements", "DCD"]);
        if v.is_empty() {
            "NONE".to_string()
        } else {
            v
        }
    });
    let issue = s(fields, &["issueDate", "DBD", "cardRevisionDate"]);
    add("DBD", issue.clone());
    add("DBB", s(fields, &["birthDate", "dateOfBirth", "DBB"]));
    add("DBA", s(fields, &["expiryDate", "expirationDate", "DBA"]));
    add("DBC", s(fields, &["sexCode", "sex", "DBC"]));
    add("DAU", s(fields, &["height", "DAU"]));
    add("DAY", s(fields, &["eyeColor", "DAY"]));
    add("DAZ", s(fields, &["hairColor", "DAZ"]));
    add("DAG", s(fields, &["street", "address", "DAG"]));
    add("DAI", s(fields, &["city", "DAI"]));
    add("DAJ", {
        let v = s(fields, &["jurisdictionCode", "DAJ"]);
        if v.is_empty() {
            jur.0.to_string()
        } else {
            v
        }
    });
    add("DAK", s(fields, &["postal", "postalCode", "DAK"]));
    add("DCF", {
        let v = s(fields, &["documentDiscriminator", "DCF"]);
        if v.is_empty() {
            "00000000000000000000".to_string()
        } else {
            v
        }
    });
    add("DCG", country);
    add("DDA", {
        let v = s(fields, &["complianceType", "DDA"]);
        if v.is_empty() {
            "F".to_string()
        } else {
            v
        }
    });
    add("DDB", issue);
    add("DDD", {
        let v = s(fields, &["limitedDuration", "DDD"]);
        if v.is_empty() {
            "1".to_string()
        } else {
            v
        }
    });
    add("DAW", s(fields, &["weightLbs", "weight", "DAW"]));
    // Include any extra DE codes present as fields.
    for (code, key, _) in FIELD_CODES {
        let v = s(fields, &[key, code]);
        if !v.is_empty() && !elements.iter().any(|(c, _)| c == code) {
            elements.push((code.to_string(), v));
        }
    }
    let subfile_body: String = elements
        .iter()
        .map(|(c, v)| format!("{c}{v}"))
        .collect::<Vec<_>>()
        .join("\n");
    let subfile = format!("{card_type}{subfile_body}\r");
    let entry_count = 1usize;
    let header = format!(
        "@\n\u{1e}\rANSI {}{}{}{}",
        jur.2,
        version,
        jurisdiction_version,
        pad(entry_count, 2)
    );
    let offset = header.len() + 10 * entry_count;
    let designator = format!("{card_type}{}{}", pad(offset, 4), pad(subfile.len(), 4));
    Ok(format!("{header}{designator}{subfile}"))
}

/// Parses an AAMVA barcode payload into header, subfiles and decoded fields.
pub fn parse(raw: &str) -> Value {
    let mut errors: Vec<String> = Vec::new();
    if raw.len() < 21 {
        return json!({"ok": false, "errors": ["AAMVA payload is too short"], "fields": {}});
    }
    if !raw.starts_with("@\n\u{1e}\rANSI ") {
        errors.push("Missing AAMVA compliance indicator header".into());
    }
    let header = &raw[..raw.len().min(21)];
    let iin = raw.get(9..15).unwrap_or("").to_string();
    let aamva_version = raw.get(15..17).unwrap_or("").to_string();
    let jurisdiction_version = raw.get(17..19).unwrap_or("").to_string();
    let entries_str = raw.get(19..21).unwrap_or("00");
    let entries: usize = entries_str.parse().unwrap_or(0);
    if entries == 0 {
        errors.push("Header declares zero subfiles".into());
    }
    let mut subfiles: Vec<Value> = Vec::new();
    let mut fields: Map<String, Value> = Map::new();
    let mut offset = 21usize;
    for entry in 0..entries {
        let des_end = (offset + 10).min(raw.len());
        if des_end - offset < 10 {
            errors.push(format!("Subfile designator {entry} is truncated"));
            break;
        }
        let des = &raw[offset..des_end];
        let sub_type = &des[0..2];
        let sub_offset: usize = des[2..6].parse().unwrap_or(0);
        let sub_len: usize = des[6..10].parse().unwrap_or(0);
        let body_start = if sub_offset >= 21 && sub_offset < raw.len() {
            sub_offset
        } else {
            des_end
        };
        let body_end = (body_start + sub_len).min(raw.len());
        let body = &raw[body_start..body_end];
        let content = body.get(2..).unwrap_or("");
        let mut elements: Vec<(String, String)> = Vec::new();
        for line in content.split(['\r', '\n']) {
            if line.len() < 3 {
                continue;
            }
            let code = &line[..3];
            if code.chars().all(|c| c.is_ascii_uppercase()) {
                elements.push((code.to_string(), line[3..].to_string()));
            }
        }
        for (code, value) in &elements {
            let key = FIELD_CODES
                .iter()
                .find(|(c, _, _)| c == code)
                .map(|(_, k, _)| k.to_string())
                .unwrap_or_else(|| code.clone());
            fields.entry(key).or_insert_with(|| json!(value));
        }
        subfiles.push(json!({
            "type": sub_type,
            "offset": sub_offset,
            "length": sub_len,
            "elements": elements.iter().map(|(c, v)| json!({"code": c, "value": v})).collect::<Vec<_>>()
        }));
        offset += 10;
    }
    let jur_code = fields
        .get("jurisdictionCode")
        .and_then(|v| v.as_str())
        .map(|v| v.to_string())
        .unwrap_or_else(|| match find_jurisdiction(raw.get(21..23).unwrap_or("")) {
            Some(r) => r.0.to_string(),
            None => raw.get(21..23).unwrap_or("").to_string(),
        });
    let jur = find_jurisdiction(&jur_code);
    json!({
        "ok": errors.is_empty(),
        "header": header,
        "iin": iin,
        "aamvaVersion": aamva_version,
        "jurisdictionVersion": jurisdiction_version,
        "subfileCount": entries,
        "jurisdiction": jur.map(|r| json!({"code": r.0, "name": r.1, "country": r.3})),
        "subfiles": subfiles,
        "fields": Value::Object(fields),
        "errors": errors
    })
}

/// Lightweight field validation used by the generic validate API.
pub fn validate_fields(fields: &Value) -> Vec<Value> {
    let mut issues = Vec::new();
    let code = s(fields, &["jurisdiction", "jurisdictionCode", "state"]);
    if code.is_empty() {
        issues.push(json!({"code": "AAMVA_JURISDICTION_REQUIRED", "severity": "error", "field": "jurisdiction", "message": "A two-letter jurisdiction code is required"}));
    } else if find_jurisdiction(&code).is_none() {
        issues.push(json!({"code": "AAMVA_UNKNOWN_JURISDICTION", "severity": "error", "field": "jurisdiction", "message": format!("Unknown AAMVA jurisdiction: {code}")}));
    }
    let version = s(fields, &["version", "aamvaVersion"]);
    if !version.is_empty()
        && !matches!(
            version.as_str(),
            "08" | "8" | "09" | "9" | "10" | "2020" | "2013" | "2016"
        )
    {
        issues.push(json!({"code": "AAMVA_VERSION", "severity": "error", "field": "version", "message": "AAMVA version must be 08, 09 or 10"}));
    }
    for key in ["birthDate", "expiryDate", "issueDate"] {
        let v = s(fields, &[key]);
        if !v.is_empty() && (v.len() != 8 || !v.bytes().all(|b| b.is_ascii_digit())) {
            issues.push(json!({"code": "AAMVA_DATE_FORMAT", "severity": "error", "field": key, "message": format!("{key} must be MMDDYYYY")}));
        }
    }
    issues
}
