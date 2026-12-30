//! Structured payload profiles for SymbolGen.
//!
//! Each profile provides a consistent contract: `build` (canonical payload text), `validate`
//! (machine-readable issues with optional fix descriptors), `parse` (structured fields and
//! checksum verdicts) and `expected` (ground truth for scanner test tables).

pub mod aamva;
pub mod aamva_jurisdictions;
pub mod bcbp;
pub mod emv;
pub mod gs1;
pub mod hibcc;
pub mod isbt128;
pub mod mrz;
pub mod ndef;
pub mod taxstamp;
pub mod uic9183;
pub mod vcard;
pub mod vin;

use serde_json::{json, Value};

/// Names of all supported payload profiles.
pub const PROFILE_NAMES: &[&str] = &[
    "gs1", "aamva", "bcbp", "emv", "vin", "mrz", "taxstamp", "vcard", "ndef", "hibcc", "isbt128",
    "uic9183",
];

/// Describes a payload profile for dynamic form generation.
pub fn list_profiles() -> Value {
    Value::Array(
        PROFILE_NAMES
            .iter()
            .map(|name| {
                let (description, symbologies) = match *name {
                    "gs1" => (
                        "GS1 Application Identifier element strings and Digital Link URIs",
                        vec![
                            "gs1-128",
                            "gs1datamatrix",
                            "gs1qrcode",
                            "gs1dotcode",
                            "gs1-128composite",
                            "gs1composite",
                        ],
                    ),
                    "aamva" => (
                        "AAMVA DL/ID Card Design Standard (v8/v9/v10)",
                        vec!["pdf417"],
                    ),
                    "bcbp" => (
                        "IATA Resolution 792 Bar Coded Boarding Pass",
                        vec!["pdf417", "azteccode", "qrcode", "datamatrix"],
                    ),
                    "emv" => (
                        "EMVCo Merchant-Presented Mode payment QR TLV payload",
                        vec!["qrcode"],
                    ),
                    "vin" => (
                        "ISO 3779 / FMVSS 115 Vehicle Identification Number",
                        vec!["code39", "code128", "qrcode", "datamatrix"],
                    ),
                    "mrz" => (
                        "ICAO Doc 9303 Machine Readable Zone (TD1/TD2/TD3/MRVA/MRVB) text and document datasets",
                        vec!["pdf417", "azteccode", "qrcode", "datamatrix"],
                    ),
                    "taxstamp" => (
                        "Excise tax-stamp profiles (TS1, GS1, GS1 Digital Link, EU 2018/574, raw)",
                        vec![
                            "datamatrix",
                            "qrcode",
                            "dotcode",
                            "code128",
                            "gs1datamatrix",
                        ],
                    ),
                    "vcard" => ("vCard 2.1 / 3.0 / 4.0 contact payload", vec!["qrcode"]),
                    "ndef" => (
                        "NFC Forum NDEF message (URI, Text, Smart Poster, MIME, AAR, external) as Base64 or hex",
                        vec!["qrcode", "datamatrix", "azteccode"],
                    ),
                    "hibcc" => (
                        "HIBCC Health Industry Bar Code primary data (LIC, product number, mod-43 check character)",
                        vec!["code128", "code39", "datamatrix", "pdf417", "qrcode"],
                    ),
                    "isbt128" => (
                        "ISBT 128-style blood/tissue product data content (DIN, product code, expiry, ABO/Rh, check value)",
                        vec!["code128", "datamatrix"],
                    ),
                    "uic9183" => (
                        "UIC 918.3 / TAP TSI rail ticket TLB records (U_HEAD, U_TLAY, carrier records)",
                        vec!["azteccode", "pdf417", "qrcode", "datamatrix"],
                    ),
                    _ => ("", vec![]),
                };
                json!({
                    "id": name,
                    "description": description,
                    "symbologies": symbologies
                })
            })
            .collect(),
    )
}

fn issue(code: &str, severity: &str, field: Option<&str>, message: impl Into<String>) -> Value {
    json!({
        "code": code,
        "severity": severity,
        "field": field,
        "message": message.into(),
        "fix": Value::Null
    })
}

/// Builds the canonical payload string for a profile.
pub fn build_payload(profile: &str, fields: &Value) -> Result<String, String> {
    let p = profile.trim().to_ascii_lowercase();
    match p.as_str() {
        "gs1" => {
            let els = gs1::elements_from_fields(fields)?;
            if fields.get("format").and_then(|v| v.as_str()) == Some("fnc1") {
                Ok(gs1::to_fnc1_string(&els))
            } else {
                Ok(gs1::to_hri(&els))
            }
        }
        "gs1dl" | "gs1digitallink" => gs1::digital_link_from_fields(fields),
        "aamva" => aamva::build(fields),
        "bcbp" => bcbp::encode(fields),
        "emv" => emv::build_payload(fields),
        "vin" => vin::build(fields),
        "mrz" => {
            let built = mrz::build(fields)?;
            built["text"]
                .as_str()
                .map(|s| s.to_string())
                .ok_or_else(|| "MRZ build failed".into())
        }
        "taxstamp" => {
            let sub = fields
                .get("profile")
                .and_then(|v| v.as_str())
                .unwrap_or("synthetic");
            taxstamp::payload(sub, fields)
        }
        "vcard" => vcard::build(fields),
        "ndef" => ndef::build_payload(fields),
        "hibcc" => hibcc::build(fields),
        "isbt128" => isbt128::build(fields),
        "uic9183" => uic9183::build(fields),
        other => Err(format!("Unknown payload profile: {other}")),
    }
}

/// Validates a profile's fields and returns `{ ok, issues, normalizedFields, canonicalPayload }`.
pub fn validate_payload(profile: &str, fields: &Value) -> Value {
    let p = profile.trim().to_ascii_lowercase();
    match p.as_str() {
        "gs1" | "gs1dl" | "gs1digitallink" => gs1::validate_fields(fields),
        "aamva" => {
            let issues = aamva::validate_fields(fields);
            let built = aamva::build(fields);
            let ok = issues.is_empty() && built.is_ok();
            json!({
                "ok": ok,
                "issues": issues,
                "canonicalPayload": built.ok(),
                "normalizedFields": fields
            })
        }
        "bcbp" => {
            let problems = bcbp::validate_fields(fields);
            let issues: Vec<Value> = problems
                .iter()
                .map(|m| issue("BCBP_VALIDATION", "error", None, m.clone()))
                .collect();
            let built = bcbp::encode(fields);
            json!({
                "ok": problems.is_empty() && built.is_ok(),
                "issues": issues,
                "canonicalPayload": built.ok(),
                "normalizedFields": fields
            })
        }
        "emv" => {
            let problems = emv::validate_fields(fields);
            let issues: Vec<Value> = problems
                .iter()
                .map(|m| issue("EMV_VALIDATION", "error", None, m.clone()))
                .collect();
            let built = emv::build_payload(fields);
            json!({
                "ok": problems.is_empty() && built.is_ok(),
                "issues": issues,
                "canonicalPayload": built.ok(),
                "normalizedFields": fields
            })
        }
        "vin" => {
            let standard = fields
                .get("standard")
                .and_then(|v| v.as_str())
                .unwrap_or("na");
            let vin_text = fields
                .get("vin")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .or_else(|| vin::build(fields).ok())
                .unwrap_or_default();
            let analysis = vin::analyze(&vin_text, standard);
            let mut issues: Vec<Value> = Vec::new();
            if let Some(errs) = analysis.get("errors").and_then(|v| v.as_array()) {
                for e in errs {
                    issues.push(issue(
                        "VIN_INVALID",
                        "error",
                        Some("vin"),
                        e.as_str().unwrap_or("").to_string(),
                    ));
                }
            }
            if analysis.get("ok").and_then(|v| v.as_bool()) == Some(true)
                && standard != "eu"
                && analysis.get("checkVerified").and_then(|v| v.as_bool()) == Some(false)
            {
                let expected = analysis
                    .get("checkExpected")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let mut chars: Vec<char> = vin_text.chars().collect();
                if chars.len() == 17 {
                    chars[8] = expected.chars().next().unwrap_or('0');
                }
                let fixed: String = chars.into_iter().collect();
                issues.push(json!({
                    "code": "VIN_CHECK_DIGIT", "severity": "error", "field": "vin",
                    "message": format!("VIN check digit should be {expected}"),
                    "fix": { "action": "setVin", "vin": fixed }
                }));
            }
            let ok = issues
                .iter()
                .all(|i| i.get("severity").and_then(|s| s.as_str()) != Some("error"));
            json!({
                "ok": ok,
                "issues": issues,
                "normalizedFields": { "vin": analysis.get("vin").cloned().unwrap_or(Value::Null) },
                "canonicalPayload": analysis.get("vin").and_then(|v| v.as_str()).map(|s| s.to_string()).or(Some(vin_text)),
                "analysis": analysis
            })
        }
        "mrz" => {
            let built = mrz::build(fields);
            match built {
                Ok(v) => {
                    let checks = v["parsed"]["checks"].clone();
                    let mut issues: Vec<Value> = Vec::new();
                    if let Some(obj) = checks.as_object() {
                        for (field, okv) in obj {
                            if okv.as_bool() == Some(false) {
                                issues.push(issue(
                                    "MRZ_CHECK_DIGIT",
                                    "error",
                                    Some(field),
                                    format!("{field} check digit is invalid"),
                                ));
                            }
                        }
                    }
                    let warnings: Vec<Value> = v["warnings"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default()
                        .iter()
                        .map(|w| {
                            issue(
                                "MRZ_TRANSLITERATION",
                                "warning",
                                None,
                                w.as_str().unwrap_or("").to_string(),
                            )
                        })
                        .collect();
                    let mut all = issues;
                    all.extend(warnings);
                    json!({
                        "ok": all.iter().all(|i| i["severity"] != "error"),
                        "issues": all,
                        "canonicalPayload": v["text"],
                        "normalizedFields": v["fields"],
                        "checkDigits": v["checkDigits"]
                    })
                }
                Err(e) => json!({
                    "ok": false,
                    "issues": [issue("MRZ_BUILD", "error", None, e)],
                    "canonicalPayload": Value::Null
                }),
            }
        }
        "taxstamp" => {
            let sub = fields
                .get("profile")
                .and_then(|v| v.as_str())
                .unwrap_or("synthetic");
            match taxstamp::build(sub, fields) {
                Ok(v) => json!({
                    "ok": true,
                    "issues": [],
                    "canonicalPayload": v["builder"]["payload"],
                    "normalizedFields": fields,
                    "authenticationStatus": "not_verified"
                }),
                Err(e) => json!({
                    "ok": false,
                    "issues": [issue("TAXSTAMP_BUILD", "error", None, e)],
                    "canonicalPayload": Value::Null,
                    "authenticationStatus": "not_verified"
                }),
            }
        }
        "vcard" => match vcard::build(fields) {
            Ok(payload) => json!({
                "ok": true,
                "issues": [],
                "canonicalPayload": payload,
                "normalizedFields": fields,
                "capacity": vcard::capacity_summary(&payload)
            }),
            Err(e) => json!({
                "ok": false,
                "issues": [issue("VCARD_BUILD", "error", None, e)],
                "canonicalPayload": Value::Null
            }),
        },
        "ndef" => {
            let problems = ndef::validate_fields(fields);
            let built = ndef::build_payload(fields);
            let all_errors = built.is_err();
            let issues: Vec<Value> = problems
                .iter()
                .map(|m| {
                    issue(
                        "NDEF_VALIDATION",
                        if all_errors { "error" } else { "warning" },
                        None,
                        m.clone(),
                    )
                })
                .collect();
            json!({
                "ok": built.is_ok(),
                "issues": issues,
                "canonicalPayload": built.clone().ok(),
                "normalizedFields": fields,
                "messageBytes": built.as_ref().ok().map(|p| ndef::decode_text(p).map(|b| b.len()).unwrap_or(0))
            })
        }
        "hibcc" => {
            let problems = hibcc::validate_fields(fields);
            let issues: Vec<Value> = problems
                .iter()
                .map(|m| issue("HIBCC_VALIDATION", "error", None, m.clone()))
                .collect();
            let built = hibcc::build(fields);
            json!({
                "ok": problems.is_empty() && built.is_ok(),
                "issues": issues,
                "canonicalPayload": built.ok(),
                "normalizedFields": fields
            })
        }
        "isbt128" => {
            let problems = isbt128::validate_fields(fields);
            let issues: Vec<Value> = problems
                .iter()
                .map(|m| issue("ISBT128_VALIDATION", "error", None, m.clone()))
                .collect();
            let built = isbt128::build(fields);
            json!({
                "ok": problems.is_empty() && built.is_ok(),
                "issues": issues,
                "canonicalPayload": built.ok(),
                "normalizedFields": fields
            })
        }
        "uic9183" => {
            let problems = uic9183::validate_fields(fields);
            let issues: Vec<Value> = problems
                .iter()
                .map(|m| issue("UIC9183_VALIDATION", "error", None, m.clone()))
                .collect();
            let built = uic9183::build(fields);
            let parsed = built
                .as_ref()
                .map(|p| uic9183::parse(p))
                .unwrap_or(Value::Null);
            json!({
                "ok": problems.is_empty() && built.is_ok(),
                "issues": issues,
                "canonicalPayload": built.ok(),
                "normalizedFields": fields,
                "recordCount": parsed["recordCount"],
            })
        }
        other => json!({
            "ok": false,
            "issues": [issue("UNKNOWN_PROFILE", "error", Some("profile"), format!("Unknown payload profile: {other}"))],
            "canonicalPayload": Value::Null
        }),
    }
}

/// Parses raw payload text using the requested profile (or `"auto"` sniffing).
pub fn parse_payload(profile: &str, raw: &str) -> Value {
    let p = profile.trim().to_ascii_lowercase();
    let p = if p == "auto" || p.is_empty() {
        if raw.starts_with("BEGIN:VCARD") {
            "vcard"
        } else if emv::looks_like_cpm(raw) {
            "emv"
        } else if raw.starts_with("http://") || raw.starts_with("https://") {
            "gs1dl"
        } else if raw.contains('\u{1e}') && raw.starts_with("@\n") {
            "aamva"
        } else if raw.starts_with("TS1|") {
            "taxstamp"
        } else if raw.starts_with('(') || (raw.starts_with('0') && raw.contains("6304")) {
            if emv::looks_like_emv(raw) {
                "emv"
            } else {
                "gs1"
            }
        } else if raw.len() == 17 && raw.chars().all(|c| c.is_ascii_alphanumeric()) {
            "vin"
        } else if raw.starts_with("U_HEAD") && uic9183::looks_like(raw) {
            "uic9183"
        } else if raw.starts_with('=') && raw.contains('>') && raw.contains('|') {
            "isbt128"
        } else if ndef::looks_like_ndef(raw) {
            "ndef"
        } else {
            "mrz-or-raw"
        }
    } else {
        p.as_str()
    };
    match p {
        "gs1" | "gs1dl" | "gs1digitallink" => gs1::parse(raw),
        "aamva" => aamva::parse(raw),
        "bcbp" => bcbp::decode(raw),
        "emv" => emv::parse_payload(raw),
        "vin" => match vin::normalize_from_barcode(raw) {
            Ok(v) => vin::analyze(&v, "na"),
            Err(e) => json!({"ok": false, "errors": [e]}),
        },
        "mrz" => mrz::parse_text(raw),
        "mrz-or-raw" => {
            let m = mrz::parse_text(raw);
            if m.get("format").and_then(|v| v.as_str()).is_some() {
                m
            } else {
                json!({"profile": "raw", "text": raw, "fields": {"text": raw}})
            }
        }
        "taxstamp" => taxstamp::parse(raw, &json!({})),
        "vcard" => vcard::parse(raw),
        "ndef" => ndef::parse_payload(raw),
        "hibcc" => hibcc::parse(raw),
        "isbt128" => isbt128::parse(raw),
        "uic9183" => uic9183::parse(raw),
        other => json!({"errors": [format!("Unknown payload profile: {other}")]}),
    }
}

/// Applies a structured fix action (from a validation issue) to a fields object.
pub fn apply_fix(fields: &Value, fix: &Value) -> Value {
    let mut out = fields.clone();
    let Some(action) = fix.get("action").and_then(|v| v.as_str()) else {
        return out;
    };
    match action {
        "replaceValue" => {
            if let (Some(ai), Some(value)) = (
                fix.get("ai").and_then(|v| v.as_str()),
                fix.get("value").and_then(|v| v.as_str()),
            ) {
                if let Some(elements) = out.get_mut("elements").and_then(|v| v.as_array_mut()) {
                    for el in elements.iter_mut() {
                        if el.get("ai").and_then(|v| v.as_str()) == Some(ai) {
                            if let Some(obj) = el.as_object_mut() {
                                obj.insert("value".into(), json!(value));
                            }
                        }
                    }
                } else if let Some(obj) = out.as_object_mut() {
                    let key = match ai {
                        "01" => "gtin",
                        "00" => "sscc",
                        "10" => "lot",
                        "21" => "serial",
                        _ => ai,
                    };
                    obj.insert(key.into(), json!(value));
                }
            }
            out
        }
        "setVin" => {
            if let (Some(vinv), Some(obj)) =
                (fix.get("vin").and_then(|v| v.as_str()), out.as_object_mut())
            {
                obj.insert("vin".into(), json!(vinv));
            }
            out
        }
        "setField" => {
            if let (Some(field), Some(value)) =
                (fix.get("field").and_then(|v| v.as_str()), fix.get("value"))
            {
                if let Some(obj) = out.as_object_mut() {
                    obj.insert(field.into(), value.clone());
                }
            }
            out
        }
        _ => out,
    }
}

/// Ground-truth fields expected from scanning the generated payload.
pub fn expected_fields(profile: &str, fields: &Value) -> Value {
    match profile.trim().to_ascii_lowercase().as_str() {
        "mrz" => mrz::expected_fields(fields),
        "taxstamp" => {
            let sub = fields
                .get("profile")
                .and_then(|v| v.as_str())
                .unwrap_or("synthetic");
            taxstamp::expected_fields(sub, fields, &json!({}))
        }
        "vin" => {
            let standard = fields
                .get("standard")
                .and_then(|v| v.as_str())
                .unwrap_or("na");
            let vin_text = fields
                .get("vin")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| vin::build(fields).unwrap_or_default());
            vin::analyze(&vin_text, standard)
        }
        "hibcc" => hibcc::expected_fields(fields),
        "isbt128" => isbt128::expected_fields(fields),
        "uic9183" => uic9183::expected_fields(fields),
        "ndef" => {
            let built = build_payload("ndef", fields);
            let parsed = built
                .as_ref()
                .map(|p| ndef::parse_payload(p))
                .unwrap_or(Value::Null);
            json!({
                "profile": "ndef",
                "payload": built.clone().ok(),
                "payloadHex": parsed["hex"],
                "recordCount": parsed["recordCount"],
                "records": parsed["records"],
                "errors": parsed["errors"],
            })
        }
        other => json!({
            "profile": other,
            "canonicalPayload": build_payload(other, fields).ok(),
            "authenticationStatus": if other == "taxstamp" { json!("not_verified") } else { Value::Null }
        }),
    }
}
