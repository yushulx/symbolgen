//! Excise tax-stamp payload profiles (synthetic TS1, GS1, GS1 Digital Link, EU 2018/574 unit/aggregated, raw).

use crate::gs1;
use serde_json::{json, Value};

pub const PROFILES: &[(&str, &str, &str)] = &[
    (
        "synthetic",
        "Generic Synthetic Tax Stamp (TS1)",
        "datamatrix",
    ),
    ("gs1", "GS1 Serialization", "gs1datamatrix"),
    ("gs1dl", "GS1 Digital Link", "gs1dlqrcode"),
    ("eu-unit", "EU Unit UI (Reg. 2018/574 Art. 8)", "datamatrix"),
    (
        "eu-aggregated",
        "EU Aggregated UI (Reg. 2018/574 Art. 11)",
        "code128",
    ),
    ("raw", "Custom Raw", "qrcode"),
];

fn get(fields: &Value, key: &str) -> String {
    fields
        .get(key)
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        })
        .unwrap_or_default()
}

fn yy_mm_dd_hh(date: &str, hour: &str) -> Result<String, String> {
    let d: Vec<&str> = date.split('-').collect();
    if d.len() != 3 || d[0].len() != 4 || d[1].len() != 2 || d[2].len() != 2 {
        return Err(format!("stampDate must be YYYY-MM-DD, got \"{date}\""));
    }
    let y: u32 = d[0]
        .parse()
        .map_err(|_| "stampDate year is invalid".to_string())?;
    let m: u32 = d[1]
        .parse()
        .map_err(|_| "stampDate month is invalid".to_string())?;
    let day: u32 = d[2]
        .parse()
        .map_err(|_| "stampDate day is invalid".to_string())?;
    let h: u32 = hour
        .parse()
        .map_err(|_| format!("stampHour must be 00-23, got \"{hour}\""))?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&day) || h > 23 {
        return Err("stampDate/stampHour out of range".into());
    }
    Ok(format!("{:02}{:02}{:02}{:02}", y % 100, m, day, h))
}

fn strip_ts(v: &str) -> String {
    v.strip_prefix("TS1|").unwrap_or(v).to_string()
}

/// Builds the bare payload string for a tax-stamp profile.
pub fn build(profile: &str, fields: &Value) -> Result<Value, String> {
    let id = profile.trim().to_ascii_lowercase();
    let auth = json!("not_verified");
    let built = match id.as_str() {
        "synthetic" => {
            let keys = [
                "ISS", "SER", "CAT", "REF", "NAME", "LOT", "DATE", "TIME", "CTY", "MFR",
            ];
            let mut parts: Vec<String> = Vec::new();
            for k in keys {
                let v = get(fields, k);
                if !v.is_empty() {
                    parts.push(format!("{k}={v}"));
                }
            }
            if parts.is_empty() {
                return Err("Synthetic tax stamp requires at least one TS1 field".into());
            }
            let payload = format!("TS1|{}", parts.join("|"));
            json!({"payload": payload.clone(), "encoderText": payload, "displayPayload": payload})
        }
        "gs1" => {
            let mut els: Vec<gs1::Element> = Vec::new();
            let gtin = get(fields, "gtin");
            if !gtin.is_empty() {
                let g = if gtin.len() == 13 {
                    gs1::with_check_digit(&gtin).unwrap_or(gtin.clone())
                } else {
                    gtin
                };
                els.push(gs1::Element {
                    ai: "01".into(),
                    value: g,
                });
            }
            if !get(fields, "productionDate").is_empty() {
                let d = get(fields, "productionDate").replace('-', "");
                let d = if d.len() == 8 { d[2..].to_string() } else { d };
                els.push(gs1::Element {
                    ai: "11".into(),
                    value: d,
                });
            }
            if !get(fields, "expiryDate").is_empty() {
                let d = get(fields, "expiryDate").replace('-', "");
                let d = if d.len() == 8 { d[2..].to_string() } else { d };
                els.push(gs1::Element {
                    ai: "17".into(),
                    value: d,
                });
            }
            if !get(fields, "lot").is_empty() {
                els.push(gs1::Element {
                    ai: "10".into(),
                    value: get(fields, "lot"),
                });
            }
            if !get(fields, "serial").is_empty() {
                els.push(gs1::Element {
                    ai: "21".into(),
                    value: get(fields, "serial"),
                });
            }
            if els.is_empty() {
                return Err("GS1 tax stamp requires gtin, lot or serial".into());
            }
            let payload = gs1::to_fnc1_string(&els);
            let hri = gs1::to_hri(&els);
            let display = payload.replace('\u{1d}', "|");
            let digital_link = gs1::to_digital_link(&els, None).ok();
            json!({
                "payload": payload, "encoderText": hri, "displayPayload": display, "hri": hri,
                "digitalLink": digital_link
            })
        }
        "gs1dl" => {
            let host = {
                let h = get(fields, "host");
                if h.is_empty() {
                    "https://id.gs1.org".to_string()
                } else {
                    h
                }
            };
            let mut els = vec![gs1::Element {
                ai: "01".into(),
                value: get(fields, "gtin"),
            }];
            if !get(fields, "lot").is_empty() {
                els.push(gs1::Element {
                    ai: "10".into(),
                    value: get(fields, "lot"),
                });
            }
            if !get(fields, "serial").is_empty() {
                els.push(gs1::Element {
                    ai: "21".into(),
                    value: get(fields, "serial"),
                });
            }
            if els[0].value.is_empty() {
                return Err("GS1 Digital Link requires gtin".into());
            }
            let uri = gs1::to_digital_link(&els, Some(&host))?;
            json!({"payload": uri.clone(), "encoderText": uri, "displayPayload": uri, "digitalLink": uri})
        }
        "eu-unit" | "eu-aggregated" => {
            let issuer = get(fields, "issuerCode");
            let serial = get(fields, "serial");
            if issuer.is_empty() || serial.is_empty() {
                return Err("EU tax stamp requires issuerCode and serial".into());
            }
            let third = if id == "eu-unit" {
                get(fields, "productCode")
            } else {
                get(fields, "facilityCode")
            };
            if third.is_empty() {
                return Err(if id == "eu-unit" {
                    "EU unit stamp requires productCode".into()
                } else {
                    "EU aggregated stamp requires facilityCode".into()
                });
            }
            let stamp = yy_mm_dd_hh(&get(fields, "stampDate"), &get(fields, "stampHour"))?;
            let payload = format!("{issuer}{serial}{third}{stamp}");
            json!({"payload": payload.clone(), "encoderText": payload, "displayPayload": payload, "timestamp": stamp})
        }
        "raw" => {
            let payload = get(fields, "text");
            if payload.is_empty() {
                return Err("Raw profile requires `text`".into());
            }
            json!({"payload": payload.clone(), "encoderText": payload, "displayPayload": payload})
        }
        other => return Err(format!("Unknown tax-stamp profile: {other}")),
    };
    Ok(json!({
        "ok": true,
        "profile": id,
        "builder": built,
        "authenticationStatus": auth
    }))
}

/// Builds and returns the canonical payload string for a profile.
pub fn payload(profile: &str, fields: &Value) -> Result<String, String> {
    let built = build(profile, fields)?;
    built["builder"]["payload"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| "Profile did not produce a payload".to_string())
}

/// Parses a payload using a declared profile (or simple detection when profile is `auto`).
pub fn parse(profile: &str, raw: &str) -> Value {
    let id = profile.trim().to_ascii_lowercase();
    let detected = if id == "auto" || id.is_empty() {
        if raw.starts_with("TS1|") {
            "synthetic"
        } else if raw.starts_with("http://") || raw.starts_with("https://") {
            "gs1dl"
        } else if raw.starts_with('(') || raw.chars().all(|c| c.is_ascii_digit() || c == '\u{1d}') {
            "gs1"
        } else if character_is_eu(raw) {
            "eu"
        } else {
            "raw"
        }
    } else if id == "eu-unit" || id == "eu-aggregated" {
        "eu"
    } else {
        id.as_str()
    };
    match detected {
        "synthetic" => {
            let mut fields = serde_json::Map::new();
            for part in strip_ts(raw).split('|') {
                if let Some((k, v)) = part.split_once('=') {
                    fields.insert(k.to_string(), json!(v));
                }
            }
            json!({"profile": "synthetic", "authenticationStatus": "not_verified", "fields": Value::Object(fields), "errors": []})
        }
        "gs1" => {
            let parsed = gs1::parse(raw);
            json!({"profile": "gs1", "authenticationStatus": "not_verified", "fields": parsed, "errors": []})
        }
        "gs1dl" => {
            let parsed = gs1::parse(raw);
            json!({"profile": "gs1dl", "authenticationStatus": "not_verified", "fields": parsed, "errors": []})
        }
        "eu" => {
            let bytes = raw.len();
            json!({
                "profile": "eu-unit-or-aggregated",
                "authenticationStatus": "not_verified",
                "fields": { "raw": raw, "length": bytes, "timestamp": if bytes >= 8 { &raw[bytes-8..] } else { "" } },
                "ambiguous": true,
                "errors": []
            })
        }
        _ => {
            json!({"profile": "raw", "authenticationStatus": "not_verified", "fields": {"text": raw}, "errors": []})
        }
    }
}

fn character_is_eu(raw: &str) -> bool {
    raw.len() >= 8
        && raw[raw.len() - 8..].bytes().all(|b| b.is_ascii_digit())
        && raw.as_bytes()[0].is_ascii_alphabetic()
}

/// Expected scan result fields for a profile/input pair.
pub fn expected_fields(profile: &str, fields: &Value) -> Value {
    let built = build(profile, fields);
    match built {
        Ok(v) => json!({
            "profile": profile,
            "authenticationStatus": "not_verified",
            "expectedPayload": v["builder"]["payload"],
            "expectedHri": v["builder"]["encoderText"],
            "digitalLink": v["builder"]["digitalLink"]
        }),
        Err(e) => {
            json!({"profile": profile, "authenticationStatus": "not_verified", "errors": [e]})
        }
    }
}
