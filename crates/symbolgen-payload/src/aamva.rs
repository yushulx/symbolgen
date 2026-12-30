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
///
/// The primary subfile is `DL` (or `ID` when `cardType` is `"ID"`). Additional subfiles can be
/// appended with `subfiles: [{ "type": "ZV", "elements": [{ "code": "ZVZ", "value": "…" }] }]`
/// (or `lines: ["ZVZ…"]`); the header entry count and every designator offset/length are
/// computed here. An optional `injectErrors` array applies deliberate field-level faults to the
/// finished payload for scanner robustness testing (see [`inject_errors`]).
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
        } else if t.is_empty() || t.eq_ignore_ascii_case("DL") {
            "DL"
        } else {
            return Err(format!(
                "AAMVA cardType must be \"DL\" or \"ID\", got \"{t}\"."
            ));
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
    let primary_body: String = elements
        .iter()
        .map(|(c, v)| format!("{c}{v}"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut subfiles: Vec<(String, String)> = vec![(
        card_type.to_string(),
        format!("{card_type}{primary_body}\r"),
    )];

    if let Some(extras) = fields
        .get("subfiles")
        .or_else(|| fields.get("additionalSubfiles"))
        .and_then(|v| v.as_array())
    {
        for (index, extra) in extras.iter().enumerate() {
            let kind = s(extra, &["type", "subfileType", "cardType"]).to_uppercase();
            if kind.len() != 2
                || !kind
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            {
                return Err(format!(
                    "additional subfile {index}: type must be two uppercase letters or digits (for example \"ZV\"), got \"{kind}\"."
                ));
            }
            let mut lines: Vec<String> = Vec::new();
            if let Some(objs) = extra.get("elements").and_then(|v| v.as_array()) {
                for (j, obj) in objs.iter().enumerate() {
                    if let Some(text) = obj.as_str() {
                        lines.push(text.to_string());
                        continue;
                    }
                    let code = s(obj, &["code", "de", "tag"]).to_uppercase();
                    if code.len() != 3
                        || !code
                            .bytes()
                            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
                    {
                        return Err(format!(
                            "additional subfile {index} element {j}: `code` must be three letters or digits, got \"{code}\"."
                        ));
                    }
                    let value = s(obj, &["value"]);
                    lines.push(format!("{code}{value}"));
                }
            }
            if let Some(raw_lines) = extra.get("lines").and_then(|v| v.as_array()) {
                for line in raw_lines {
                    if let Some(text) = line.as_str() {
                        lines.push(text.to_string());
                    }
                }
            }
            let body = format!("{kind}{}\r", lines.join("\n"));
            subfiles.push((kind, body));
        }
    }

    let entry_count = subfiles.len();
    if entry_count > 99 {
        return Err(format!(
            "AAMVA payload carries at most 99 subfiles, got {entry_count}."
        ));
    }
    let header = format!(
        "@\n\u{1e}\rANSI {}{}{}{}",
        jur.2,
        version,
        jurisdiction_version,
        pad(entry_count, 2)
    );
    let mut offset = header.len() + 10 * entry_count;
    let mut designators = String::new();
    let mut bodies = String::new();
    for (kind, body) in &subfiles {
        let len = body.len();
        if offset > 9999 || len > 9999 {
            return Err(format!(
                "Subfile {kind} offset {offset} or length {len} does not fit the four-digit designator field."
            ));
        }
        designators.push_str(&format!("{kind}{}{}", pad(offset, 4), pad(len, 4)));
        bodies.push_str(body);
        offset += len;
    }
    let payload = format!("{header}{designators}{bodies}");
    if let Some(injections) = fields.get("injectErrors").and_then(|v| v.as_array()) {
        if !injections.is_empty() {
            return inject_errors(&payload, &Value::Array(injections.clone()));
        }
    }
    Ok(payload)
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
    let entries: usize = match entries_str.parse() {
        Ok(n) => n,
        Err(_) => {
            errors.push(format!(
                "Header declares an invalid subfile count \"{entries_str}\"."
            ));
            0
        }
    };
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
        let offset_field = &des[2..6];
        let length_field = &des[6..10];
        let sub_offset: usize = match offset_field.parse() {
            Ok(v) => v,
            Err(_) => {
                errors.push(format!(
                    "Subfile designator {entry} has a non-numeric offset \"{offset_field}\"."
                ));
                des_end
            }
        };
        let sub_len: usize = match length_field.parse() {
            Ok(v) => v,
            Err(_) => {
                errors.push(format!(
                    "Subfile designator {entry} has a non-numeric length \"{length_field}\"."
                ));
                0
            }
        };
        let mut body_start = sub_offset;
        if sub_offset < 21 || sub_offset > raw.len() {
            errors.push(format!(
                "Subfile {sub_type} declares offset {sub_offset}, which is outside the payload."
            ));
            body_start = des_end;
        }
        if body_start.saturating_add(sub_len) > raw.len() {
            errors.push(format!(
                "Subfile {sub_type} declares length {sub_len}, which runs past the end of the payload."
            ));
        }
        let body_end = body_start.saturating_add(sub_len).min(raw.len());
        let body = &raw[body_start.min(raw.len())..body_end];
        let body_type = body.get(0..2).unwrap_or("");
        if !body.is_empty() && body_type != sub_type {
            errors.push(format!(
                "Subfile {entry}: designator type \"{sub_type}\" does not match body type \"{body_type}\"."
            ));
        }
        let content = body.get(2..).unwrap_or("");
        let mut elements: Vec<(String, String)> = Vec::new();
        for line in content.split(['\r', '\n']) {
            if line.len() < 3 {
                continue;
            }
            let code = &line[..3];
            if code
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            {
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
    let subfile_types: Vec<String> = subfiles
        .iter()
        .map(|s| s["type"].as_str().unwrap_or("").to_string())
        .collect();
    json!({
        "ok": errors.is_empty(),
        "header": header,
        "iin": iin,
        "aamvaVersion": aamva_version,
        "jurisdictionVersion": jurisdiction_version,
        "subfileCount": entries,
        "subfileTypes": subfile_types,
        "cardType": subfiles.first().and_then(|s| s["type"].as_str()).unwrap_or(""),
        "jurisdiction": jur.map(|r| json!({"code": r.0, "name": r.1, "country": r.3})),
        "subfiles": subfiles,
        "fields": Value::Object(fields),
        "errors": errors
    })
}

fn valid_mmddyyyy(value: &str) -> bool {
    if value.len() != 8 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let month: u32 = value[0..2].parse().unwrap_or(0);
    let day: u32 = value[2..4].parse().unwrap_or(0);
    let year: u32 = value[4..8].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day) && year >= 1800
}

const EYE_COLORS: &[&str] = &[
    "BLK", "BLU", "BRO", "DIC", "GRY", "GRN", "HAZ", "MAR", "PNK", "UNK",
];
const HAIR_COLORS: &[&str] = &["BAL", "BLK", "BLN", "BRO", "GRY", "RED", "SDY", "UNK"];

/// Field-level validation of AAMVA fields; returns issue objects with `code`, `severity`,
/// `field`, `message` (and where a mechanical fix exists, a `fix` descriptor for `apply_fix`).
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
    let card_type = s(fields, &["cardType", "subfileType"]);
    if !card_type.is_empty()
        && !card_type.eq_ignore_ascii_case("DL")
        && !card_type.eq_ignore_ascii_case("ID")
    {
        issues.push(json!({
            "code": "AAMVA_CARD_TYPE", "severity": "error", "field": "cardType",
            "message": format!("cardType must be \"DL\" or \"ID\", got \"{card_type}\""),
            "fix": {"action": "setField", "field": "cardType", "value": "DL"}
        }));
    }
    for key in ["birthDate", "expiryDate", "issueDate"] {
        let v = s(fields, &[key]);
        if v.is_empty() {
            continue;
        }
        if v.len() != 8 || !v.bytes().all(|b| b.is_ascii_digit()) {
            issues.push(json!({"code": "AAMVA_DATE_FORMAT", "severity": "error", "field": key, "message": format!("{key} must be MMDDYYYY")}));
        } else if !valid_mmddyyyy(&v) {
            issues.push(json!({
                "code": "AAMVA_DATE_INVALID", "severity": "error", "field": key,
                "message": format!("{key} is not a real calendar date: month {:02}/day {:02}", v[0..2].parse::<u32>().unwrap_or(0), v[2..4].parse::<u32>().unwrap_or(0))
            }));
        }
    }
    let sex = s(fields, &["sexCode", "sex", "DBC"]);
    if !sex.is_empty() && !matches!(sex.as_str(), "1" | "2" | "9") {
        issues.push(json!({
            "code": "AAMVA_SEX_CODE", "severity": "error", "field": "sexCode",
            "message": format!("sexCode must be 1 (male), 2 (female) or 9 (not specified), got \"{sex}\"")
        }));
    }
    let eye = s(fields, &["eyeColor", "DAY"]).to_uppercase();
    if !eye.is_empty() && !EYE_COLORS.contains(&eye.as_str()) {
        issues.push(json!({
            "code": "AAMVA_EYE_COLOR", "severity": "error", "field": "eyeColor",
            "message": format!("eyeColor must be one of {}", EYE_COLORS.join(", "))
        }));
    }
    let hair = s(fields, &["hairColor", "DAZ"]).to_uppercase();
    if !hair.is_empty() && !HAIR_COLORS.contains(&hair.as_str()) {
        issues.push(json!({
            "code": "AAMVA_HAIR_COLOR", "severity": "error", "field": "hairColor",
            "message": format!("hairColor must be one of {}", HAIR_COLORS.join(", "))
        }));
    }
    let country = s(fields, &["country", "countryCode", "DCG"]).to_uppercase();
    if !country.is_empty() && country != "USA" && country != "CAN" {
        issues.push(json!({
            "code": "AAMVA_COUNTRY_CODE", "severity": "error", "field": "country",
            "message": "DCG must be USA or CAN",
            "fix": {"action": "setField", "field": "country", "value": "USA"}
        }));
    }
    let length_limits: &[(&str, &[&str], usize, &str)] = &[
        ("vehicleClass", &["vehicleClass", "DCA"], 6, "DCA"),
        ("restrictions", &["restrictions", "DCB"], 12, "DCB"),
        ("endorsements", &["endorsements", "DCD"], 5, "DCD"),
        ("licenseNumber", &["licenseNumber", "DAQ"], 25, "DAQ"),
        ("postal", &["postal", "postalCode", "DAK"], 11, "DAK"),
        (
            "documentDiscriminator",
            &["documentDiscriminator", "DCF"],
            40,
            "DCF",
        ),
    ];
    for (field, keys, limit, code) in length_limits {
        let v = s(fields, keys);
        if v.chars().count() > *limit {
            issues.push(json!({
                "code": "AAMVA_FIELD_TOO_LONG", "severity": "error", "field": field,
                "message": format!("{code} is {} characters; the AAMVA limit is {limit}", v.chars().count())
            }));
        }
    }
    if let Some(subfiles) = fields
        .get("subfiles")
        .or_else(|| fields.get("additionalSubfiles"))
        .and_then(|v| v.as_array())
    {
        if 1 + subfiles.len() > 99 {
            issues.push(json!({
                "code": "AAMVA_TOO_MANY_SUBFILES", "severity": "error", "field": "subfiles",
                "message": format!("AAMVA allows at most 99 subfiles, got {}", 1 + subfiles.len())
            }));
        }
        for (index, extra) in subfiles.iter().enumerate() {
            let kind = s(extra, &["type", "subfileType", "cardType"]).to_uppercase();
            if kind.len() != 2
                || !kind
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
            {
                issues.push(json!({
                    "code": "AAMVA_SUBFILE_TYPE", "severity": "error", "field": format!("subfiles[{index}].type"),
                    "message": format!("subfile {index}: type must be two uppercase letters or digits, got \"{kind}\"")
                }));
            }
        }
    }
    issues
}

/// Applies deliberate field-level faults to a built AAMVA payload for scanner robustness tests.
///
/// Each injection is an object with a `kind`:
///
/// * `{"kind": "fieldValue", "code": "DBB", "value": "99132026"}` — replace a DE value (an
///   optional `"subfile": 1` selects an additional subfile; designator lengths/offsets are
///   recomputed so the rest of the payload stays well formed);
/// * `{"kind": "dropField", "code": "DBB"}` — remove a DE from its subfile;
/// * `{"kind": "duplicateField", "code": "DAQ"}` — repeat a DE inside its subfile;
/// * `{"kind": "separator", "character": "|"}` — replace the `\n` element separators;
/// * `{"kind": "terminator", "character": "!"}` — replace the `\r` segment terminators;
/// * `{"kind": "truncate", "chars": 5}` — drop trailing characters;
/// * `{"kind": "subfileLengthDelta", "index": 0, "delta": 2}` — corrupt a designator length;
/// * `{"kind": "subfileOffsetDelta", "index": 0, "delta": 3}` — corrupt a designator offset.
pub fn inject_errors(payload: &str, injections: &Value) -> Result<String, String> {
    let list = injections
        .as_array()
        .ok_or_else(|| "injectErrors must be an array of injection objects".to_string())?;
    let mut text = payload.to_string();
    for (i, injection) in list.iter().enumerate() {
        let kind = s(injection, &["kind", "type"]);
        match kind.as_str() {
            "fieldValue" | "dropField" | "duplicateField" => {
                let code = s(injection, &["code", "de"]).to_uppercase();
                if code.len() != 3 {
                    return Err(format!(
                        "injection {i}: `code` must be a three-character DE code"
                    ));
                }
                let subfile_index = injection
                    .get("subfile")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(0) as usize;
                let new_value = s(injection, &["value"]);
                text = rewrite_subfile(&text, subfile_index, |lines| {
                    let position = lines.iter().position(|l| l.starts_with(&code));
                    match kind.as_str() {
                        "fieldValue" => {
                            if let Some(pos) = position {
                                lines[pos] = format!("{code}{new_value}");
                            }
                        }
                        "dropField" => {
                            if let Some(pos) = position {
                                lines.remove(pos);
                            }
                        }
                        _ => {
                            if let Some(pos) = position {
                                let dup = lines[pos].clone();
                                lines.insert(pos + 1, dup);
                            }
                        }
                    }
                    Ok(())
                })?;
            }
            "separator" | "terminator" => {
                let ch = s(injection, &["character", "char"]);
                let mut chars = ch.chars();
                let Some(c) = chars.next() else {
                    return Err(format!("injection {i}: `character` must be one character"));
                };
                if chars.next().is_some() {
                    return Err(format!("injection {i}: `character` must be one character"));
                }
                let from = if kind == "separator" { '\n' } else { '\r' };
                text = text.replace(from, &c.to_string());
            }
            "truncate" => {
                let chars = injection
                    .get("chars")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| format!("injection {i}: truncate needs `chars`"))?
                    as usize;
                let len = text.chars().count();
                let keep = len.saturating_sub(chars);
                text = text.chars().take(keep).collect();
            }
            "subfileLengthDelta" | "subfileOffsetDelta" => {
                let index = injection
                    .get("index")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| format!("injection {i}: needs a `subfile`/`index`"))?
                    as usize;
                let delta = injection.get("delta").and_then(|v| v.as_i64()).unwrap_or(0);
                let field_start =
                    21 + index * 10 + if kind == "subfileOffsetDelta" { 2 } else { 6 };
                if field_start + 4 > text.len() {
                    return Err(format!(
                        "injection {i}: subfile index {index} is outside the designator table"
                    ));
                }
                let current: i64 = text[field_start..field_start + 4]
                    .parse()
                    .map_err(|_| format!("injection {i}: designator field is not numeric"))?;
                let next = (current + delta).clamp(0, 9999);
                text.replace_range(field_start..field_start + 4, &pad(next as usize, 4));
            }
            other => return Err(format!("injection {i}: unknown kind \"{other}\"")),
        }
    }
    Ok(text)
}

/// Rewrites the elements of one subfile (0 = primary) and refreshes the designator table.
fn rewrite_subfile<F>(payload: &str, subfile_index: usize, edit: F) -> Result<String, String>
where
    F: FnOnce(&mut Vec<String>) -> Result<(), String>,
{
    if payload.len() < 21 {
        return Err("payload is too short to rewrite".into());
    }
    let entries: usize = payload[19..21]
        .parse()
        .map_err(|_| "payload header has no valid subfile count".to_string())?;
    if subfile_index >= entries {
        return Err(format!(
            "subfile index {subfile_index} is outside the {entries} declared subfiles"
        ));
    }
    let header = &payload[..21];
    let mut table: Vec<(String, usize, usize)> = Vec::new();
    for i in 0..entries {
        let des = &payload[21 + i * 10..21 + i * 10 + 10];
        let offset: usize = des[2..6].parse().unwrap_or(0);
        let length: usize = des[6..10].parse().unwrap_or(0);
        table.push((des[0..2].to_string(), offset, length));
    }
    let mut bodies: Vec<String> = Vec::new();
    for (_, offset, length) in &table {
        if *offset < 21 || offset + length > payload.len() {
            return Err("payload designator table does not describe a well-formed payload".into());
        }
        bodies.push(payload[*offset..*offset + length].to_string());
    }
    let target = &mut bodies[subfile_index];
    let kind = target.get(0..2).unwrap_or("").to_string();
    let body = target
        .get(2..)
        .unwrap_or("")
        .trim_end_matches('\r')
        .to_string();
    let mut lines: Vec<String> = if body.is_empty() {
        Vec::new()
    } else {
        body.split('\n').map(|l| l.to_string()).collect()
    };
    edit(&mut lines)?;
    let suffix = if lines.is_empty() {
        String::new()
    } else {
        format!("{}\r", lines.join("\n"))
    };
    *target = if lines.is_empty() {
        format!("{kind}\r")
    } else {
        format!("{kind}{suffix}")
    };

    let mut rebuilt = String::from(header);
    let table_len = entries * 10;
    let mut next_offset = 21 + table_len;
    for (i, (kind, _, _)) in table.iter().enumerate() {
        let length = bodies[i].len();
        if next_offset > 9999 || length > 9999 {
            return Err("rewritten subfile no longer fits the four-digit designator fields".into());
        }
        rebuilt.push_str(&format!("{kind}{}{}", pad(next_offset, 4), pad(length, 4)));
        next_offset += length;
    }
    for body in &bodies {
        rebuilt.push_str(body);
    }
    Ok(rebuilt)
}
