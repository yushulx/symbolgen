//! Excise tax-stamp payload model: TS1, GS1 element strings, GS1 Digital Link,
//! EU 2018/574 unit and aggregated unique identifiers, documented issuer
//! layouts, automatic detection, validation, random test data and expected
//! scan fields.
//!
//! This module is a pure-logic model (no DOM, no rendering). It mirrors the
//! CodePool tax-stamp profile model field for field so the Rust and JavaScript
//! implementations can be compared directly in tests.

use serde_json::{json, Map, Value};
use std::time::{SystemTime, UNIX_EPOCH};

pub const FNC1: char = '\u{1d}';
pub const SEP: &str = "|";
pub const TS_TAG: &str = "TS1";
pub const TEST_GTIN_BASE: &str = "0950600013435";
const ALNUM: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
const MARKETS: &[&str] = &[
    "XX", "DE", "FR", "ES", "IT", "PL", "SE", "IE", "KE", "AE", "SA", "GB", "US",
];
const CATEGORIES: &[(&str, &str)] = &[
    ("TOBACCO", "Tobacco"),
    ("ALCOHOL", "Alcohol"),
    ("BEVERAGE", "Beverages"),
    ("OTHER", "Other"),
];

const SYMBOLOGIES: &[(&str, &str, &str, &str, bool, bool, bool)] = &[
    // id, label, kind, family, text_capable, gs1_syntax, dl_syntax
    ("qrcode", "QR Code", "2d", "plain", false, false, false),
    (
        "datamatrix",
        "Data Matrix",
        "2d",
        "plain",
        false,
        false,
        false,
    ),
    ("dotcode", "DotCode", "2d", "plain", false, false, false),
    ("code128", "Code 128", "linear", "plain", true, false, false),
    (
        "gs1datamatrix",
        "GS1 DataMatrix",
        "2d",
        "gs1",
        false,
        true,
        false,
    ),
    ("gs1qrcode", "GS1 QR Code", "2d", "gs1", false, true, false),
    ("gs1dotcode", "GS1 DotCode", "2d", "gs1", false, true, false),
    ("gs1-128", "GS1-128", "linear", "gs1", true, true, false),
    (
        "gs1dlqrcode",
        "GS1 Digital Link QR Code",
        "2d",
        "gs1dl",
        false,
        false,
        true,
    ),
    (
        "gs1dldatamatrix",
        "GS1 Digital Link Data Matrix",
        "2d",
        "gs1dl",
        false,
        false,
        true,
    ),
];

const DEFAULT_RENDER_SCALE: f64 = 4.0;
const DEFAULT_RENDER_QUIET: f64 = 12.0;
const DEFAULT_RENDER_HEIGHT: f64 = 12.0;

/* ------------------------------------------------------------------ *
 * Small helpers
 * ------------------------------------------------------------------ */

fn pad_number(number: i64, width: usize) -> String {
    let mut out = number.to_string();
    while out.len() < width {
        out.insert(0, '0');
    }
    out
}

fn get_str(values: &Value, key: &str) -> String {
    match values.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn get_opt_str(values: &Value, key: &str) -> Option<String> {
    match values.get(key) {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        Some(Value::Bool(b)) => Some(b.to_string()),
        _ => None,
    }
}

fn get_bool(values: &Value, key: &str) -> bool {
    values.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn get_number(values: &Value, key: &str) -> Option<f64> {
    match values.get(key) {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                Some(0.0)
            } else {
                t.parse::<f64>().ok()
            }
        }
        _ => None,
    }
}

fn jnum(v: f64) -> Value {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 9.0e15 {
        json!(v as i64)
    } else {
        json!(v)
    }
}

pub fn is_alnum(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn digits_only(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|b| b.is_ascii_digit())
}

/* ------------------------------------------------------------------ *
 * Dates
 * ------------------------------------------------------------------ */

fn civil_from_days(z: i64) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let y = y + if m <= 2 { 1 } else { 0 };
    (y as i32, m, d)
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            if leap {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

fn now_utc_days() -> i64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    secs / 86400
}

fn date_to_iso(year: i32, month: u32, day: u32) -> String {
    format!("{year:04}-{month:02}-{day:02}")
}

fn today_iso() -> String {
    let (y, m, d) = civil_from_days(now_utc_days());
    date_to_iso(y, m, d)
}

fn days_from_now_iso(days: i64) -> String {
    let (y, m, d) = civil_from_days(now_utc_days() + days);
    date_to_iso(y, m, d)
}

fn iso_to_date(value: &str) -> Option<(i32, u32, u32)> {
    let parts: Vec<&str> = value.split('-').collect();
    if parts.len() != 3
        || parts[0].len() != 4
        || parts[1].len() != 2
        || parts[2].len() != 2
        || !parts.iter().all(|p| digits_only(p))
    {
        return None;
    }
    let year: i32 = parts[0].parse().ok()?;
    let month: u32 = parts[1].parse().ok()?;
    let day: u32 = parts[2].parse().ok()?;
    if !(1..=12).contains(&month) || day < 1 || day > days_in_month(year, month) {
        return None;
    }
    Some((year, month, day))
}

fn to_yymmddhh(date: (i32, u32, u32), hour: u32) -> String {
    format!(
        "{}{}{}{}",
        pad_number((date.0 % 100) as i64, 2),
        pad_number(date.1 as i64, 2),
        pad_number(date.2 as i64, 2),
        pad_number(hour as i64, 2)
    )
}

/// Parses `YYMMDDhh` and returns `YYYY-MM-DD HH:00 UTC`, or `None` when invalid.
pub fn read_yymmddhh(value: &str) -> Option<String> {
    if value.len() != 8 || !digits_only(value) {
        return None;
    }
    let yy: u32 = value[0..2].parse().ok()?;
    let mm: u32 = value[2..4].parse().ok()?;
    let dd: u32 = value[4..6].parse().ok()?;
    let hh: u32 = value[6..8].parse().ok()?;
    if !(1..=12).contains(&mm) || !(1..=31).contains(&dd) || hh > 23 {
        return None;
    }
    let year = 2000 + yy as i32;
    if dd > days_in_month(year, mm) {
        return None;
    }
    Some(format!("{:04}-{:02}-{:02} {:02}:00 UTC", year, mm, dd, hh))
}

fn iso_to_gs1_date(value: &str) -> String {
    match iso_to_date(value) {
        Some((y, m, d)) => format!("{}{:02}{:02}", pad_number((y % 100) as i64, 2), m, d),
        None => String::new(),
    }
}

/* ------------------------------------------------------------------ *
 * Check digits
 * ------------------------------------------------------------------ */

fn gs1_check_digit(data: &str) -> char {
    let mut sum = 0u32;
    let mut weight = 3u32;
    for ch in data.chars().rev() {
        let digit = ch.to_digit(10).unwrap_or(0);
        sum += digit * weight;
        weight = if weight == 3 { 1 } else { 3 };
    }
    char::from_digit((10 - (sum % 10)) % 10, 10).unwrap_or('0')
}

/// Appends the GS1 mod-10 check digit to a 13-digit GTIN base.
pub fn gtin14_from_base(base13: &str) -> String {
    format!("{}{}", base13, gs1_check_digit(base13))
}

/// Appends the GS1 mod-10 check digit to a 17-digit SSCC base.
pub fn sscc18_from_base(base17: &str) -> String {
    format!("{}{}", base17, gs1_check_digit(base17))
}

fn is_valid_check_digit(value: &str, family: &str) -> Option<bool> {
    let lengths: &[usize] = if family == "sscc" {
        &[18]
    } else {
        &[8, 12, 13, 14]
    };
    let len = value.chars().count();
    if !lengths.contains(&len) || !digits_only(value) {
        return None;
    }
    let body: String = value.chars().take(len - 1).collect();
    let last = value.chars().last()?;
    Some(gs1_check_digit(&body) == last)
}

/* ------------------------------------------------------------------ *
 * GS1 model (element string parsing and Digital Link rendering)
 * ------------------------------------------------------------------ */

/// The GS1 application identifiers recognised by the tax-stamp profiles.
/// Tuple layout: ai, title, fixed length (0 = variable), max length (0 =
/// unbounded), presentation kind, check-digit family, group.
const GS1_AI_TABLE: &[(&str, &str, usize, usize, &str, &str, &str)] = &[
    ("00", "SSCC", 18, 0, "number", "sscc", "Identification"),
    ("01", "GTIN", 14, 0, "number", "gtin", "Identification"),
    ("02", "CONTENT", 14, 0, "number", "gtin", "Identification"),
    ("10", "BATCH/LOT", 0, 20, "text", "", "Traceability"),
    ("11", "PRODUCTION DATE", 6, 0, "date", "", "Dates"),
    ("12", "DUE DATE", 6, 0, "date", "", "Dates"),
    ("13", "PACKAGING DATE", 6, 0, "date", "", "Dates"),
    ("15", "BEST BEFORE DATE", 6, 0, "date", "", "Dates"),
    ("16", "SELL BY DATE", 6, 0, "date", "", "Dates"),
    ("17", "EXPIRATION DATE", 6, 0, "date", "", "Dates"),
    (
        "20",
        "PRODUCT VARIANT",
        2,
        0,
        "number",
        "",
        "Identification",
    ),
    ("21", "SERIAL NUMBER", 0, 20, "text", "", "Traceability"),
    (
        "22",
        "CONSUMER PRODUCT VARIANT",
        0,
        20,
        "text",
        "",
        "Traceability",
    ),
    ("30", "VARIABLE COUNT", 0, 8, "number", "", "Measurements"),
    (
        "37",
        "COUNT OF TRADE ITEMS",
        0,
        8,
        "number",
        "",
        "Measurements",
    ),
    (
        "235",
        "THIRD PARTY CONTROLLED SERIAL NUMBER",
        0,
        28,
        "text",
        "",
        "Traceability",
    ),
    (
        "240",
        "ADDITIONAL PRODUCT IDENTIFICATION",
        0,
        30,
        "text",
        "",
        "Identification",
    ),
    (
        "241",
        "CUSTOMER PART NUMBER",
        0,
        30,
        "text",
        "",
        "Identification",
    ),
    (
        "242",
        "MTO VARIANT NUMBER",
        0,
        6,
        "text",
        "",
        "Identification",
    ),
    (
        "243",
        "PACKAGING COMPONENT NUMBER",
        0,
        20,
        "text",
        "",
        "Identification",
    ),
    (
        "250",
        "SECONDARY SERIAL NUMBER",
        0,
        30,
        "text",
        "",
        "Traceability",
    ),
    (
        "251",
        "SOURCE ENTITY OF THE INITIAL SERIAL NUMBER",
        0,
        30,
        "text",
        "",
        "Traceability",
    ),
    ("253", "GDTI", 13, 0, "number", "", "Identification"),
    (
        "254",
        "GLN EXTENSION COMPONENT",
        0,
        20,
        "text",
        "",
        "Identification",
    ),
    ("255", "GCN", 13, 0, "number", "", "Identification"),
    ("400", "ORDER NUMBER", 0, 30, "text", "", "Logistics"),
    ("401", "GINC", 0, 30, "text", "", "Logistics"),
    ("402", "GSIN", 17, 0, "number", "", "Logistics"),
    ("403", "ROUTING CODE", 0, 30, "text", "", "Logistics"),
    (
        "410",
        "SHIP TO / DELIVER TO - GLN",
        13,
        0,
        "number",
        "",
        "Parties",
    ),
    (
        "411",
        "BILL TO / INVOICE TO - GLN",
        13,
        0,
        "number",
        "",
        "Parties",
    ),
    ("412", "PURCHASE FROM - GLN", 13, 0, "number", "", "Parties"),
    (
        "413",
        "SHIP FOR / DELIVER FOR - GLN",
        13,
        0,
        "number",
        "",
        "Parties",
    ),
    (
        "414",
        "IDENTIFICATION OF A PHYSICAL LOCATION - GLN",
        13,
        0,
        "number",
        "",
        "Parties",
    ),
    (
        "415",
        "INVOICING PARTY - GLN",
        13,
        0,
        "number",
        "",
        "Parties",
    ),
    (
        "416",
        "PRODUCTION OR SERVICE LOCATION - GLN",
        13,
        0,
        "number",
        "",
        "Parties",
    ),
    ("417", "PARTY - GLN", 13, 0, "number", "", "Parties"),
    ("420", "SHIP TO POSTAL CODE", 0, 20, "text", "", "Parties"),
    (
        "421",
        "SHIP TO POSTAL CODE WITH ISO COUNTRY CODE",
        0,
        12,
        "text",
        "",
        "Parties",
    ),
    ("422", "COUNTRY OF ORIGIN", 3, 0, "text", "", "Parties"),
    (
        "423",
        "COUNTRIES OF PROCESSING",
        0,
        15,
        "text",
        "",
        "Parties",
    ),
    ("424", "COUNTRY OF PROCESSING", 3, 0, "text", "", "Parties"),
    ("425", "COUNTRY OF DISASSEMBLY", 3, 0, "text", "", "Parties"),
    (
        "426",
        "COUNTRY COVERING FULL PRODUCTION CYCLE",
        3,
        0,
        "text",
        "",
        "Parties",
    ),
    (
        "427",
        "COUNTRY SUBDIVISION OF ORIGIN",
        0,
        3,
        "text",
        "",
        "Parties",
    ),
    ("4300", "SHIP TO COMPANY NAME", 0, 35, "text", "", "Parties"),
    ("4301", "SHIP TO CONTACT", 0, 35, "text", "", "Parties"),
    (
        "4302",
        "SHIP TO ADDRESS LINE 1",
        0,
        70,
        "text",
        "",
        "Parties",
    ),
    (
        "4303",
        "SHIP TO ADDRESS LINE 2",
        0,
        70,
        "text",
        "",
        "Parties",
    ),
    ("4304", "SHIP TO SUBDIVISION", 0, 70, "text", "", "Parties"),
    ("4305", "SHIP TO CITY", 0, 70, "text", "", "Parties"),
    ("4306", "SHIP TO REGION", 0, 70, "text", "", "Parties"),
    ("4307", "SHIP TO COUNTRY", 2, 0, "text", "", "Parties"),
    ("4308", "SHIP TO PHONE", 0, 30, "text", "", "Parties"),
    ("4309", "SHIP TO GEO LOCATION", 0, 20, "text", "", "Parties"),
    ("7001", "NSN", 13, 0, "number", "", "Assets"),
    (
        "7002",
        "MEAT CUT AND PROCESSING",
        0,
        30,
        "text",
        "",
        "Assets",
    ),
    (
        "7003",
        "EXPIRATION DATE AND TIME",
        10,
        0,
        "text",
        "",
        "Dates",
    ),
    ("7004", "ACTIVE POTENCY", 0, 4, "text", "", "Assets"),
    ("7005", "HARVEST DATE", 12, 0, "text", "", "Dates"),
    ("7006", "FIRST FREEZE DATE", 12, 0, "text", "", "Dates"),
    ("7007", "HARVEST DATE", 12, 0, "text", "", "Dates"),
    ("7008", "SPECIES FOR FISHERY", 0, 3, "text", "", "Assets"),
    ("7009", "FISHING GEAR TYPE", 0, 10, "text", "", "Assets"),
    ("7010", "PRODUCTION METHOD", 0, 2, "text", "", "Assets"),
    (
        "7020",
        "REFURBISHMENT LOT NUMBER",
        0,
        20,
        "text",
        "",
        "Assets",
    ),
    ("7021", "FUNCTIONAL STAT", 0, 20, "text", "", "Assets"),
    ("7022", "REVISION STAT", 0, 20, "text", "", "Assets"),
    ("7023", "GIAI - ASSEMBLY", 0, 30, "text", "", "Assets"),
    ("7040", "UIC + EXTENSION", 4, 0, "text", "", "Assets"),
    ("710", "NHRN - PZN", 0, 20, "text", "", "Healthcare"),
    ("711", "NHRN - CIP", 0, 20, "text", "", "Healthcare"),
    ("712", "NHRN - CN", 0, 20, "text", "", "Healthcare"),
    ("713", "NHRN - DRN", 0, 20, "text", "", "Healthcare"),
    ("714", "NHRN - AIM", 0, 20, "text", "", "Healthcare"),
    ("715", "NHRN - NDC", 0, 20, "text", "", "Healthcare"),
    (
        "7230",
        "CERTIFICATION REFERENCE",
        0,
        30,
        "text",
        "",
        "Assets",
    ),
    ("7240", "PROTOCOL", 0, 20, "text", "", "Assets"),
    ("8001", "ROLL PRODUCTS", 14, 0, "text", "", "Assets"),
    ("8002", "CMT NUMBER", 0, 20, "text", "", "Assets"),
    ("8003", "GRAI", 0, 30, "text", "", "Assets"),
    ("8004", "GIAI", 0, 30, "text", "", "Assets"),
    (
        "8005",
        "PRICE PER UNIT OF MEASURE",
        6,
        0,
        "text",
        "",
        "Measurements",
    ),
    ("8006", "ITIP", 18, 0, "text", "", "Identification"),
    (
        "8007",
        "INTERNATIONAL BANK ACCOUNT NUMBER",
        0,
        34,
        "text",
        "",
        "Logistics",
    ),
    (
        "8008",
        "PRODUCTION DATE AND TIME",
        0,
        12,
        "text",
        "",
        "Dates",
    ),
    ("8010", "CPID", 0, 30, "text", "", "Identification"),
    (
        "8011",
        "CPID SERIAL NUMBER",
        0,
        12,
        "text",
        "",
        "Identification",
    ),
    ("8012", "SOFTWARE VERSION", 0, 20, "text", "", "Assets"),
    ("8013", "GMN", 0, 30, "text", "", "Assets"),
    (
        "8017",
        "GSRN - PROVIDER",
        18,
        0,
        "number",
        "sscc",
        "Parties",
    ),
    (
        "8018",
        "GSRN - RECIPIENT",
        18,
        0,
        "number",
        "sscc",
        "Parties",
    ),
    ("8019", "SRIN", 0, 10, "text", "", "Assets"),
    (
        "8020",
        "PAYMENT SLIP REFERENCE NUMBER",
        0,
        25,
        "text",
        "",
        "Logistics",
    ),
    ("8026", "ITIP CONTENT", 18, 0, "text", "", "Identification"),
    (
        "90",
        "INTERNAL / IN-COMPANY USE (AI 90)",
        0,
        30,
        "text",
        "",
        "Internal",
    ),
    (
        "91",
        "INTERNAL / IN-COMPANY USE (AI 91)",
        0,
        30,
        "text",
        "",
        "Internal",
    ),
    (
        "92",
        "INTERNAL / IN-COMPANY USE (AI 92)",
        0,
        30,
        "text",
        "",
        "Internal",
    ),
    (
        "93",
        "INTERNAL / IN-COMPANY USE (AI 93)",
        0,
        30,
        "text",
        "",
        "Internal",
    ),
    (
        "94",
        "INTERNAL / IN-COMPANY USE (AI 94)",
        0,
        30,
        "text",
        "",
        "Internal",
    ),
    (
        "95",
        "INTERNAL / IN-COMPANY USE (AI 95)",
        0,
        30,
        "text",
        "",
        "Internal",
    ),
    (
        "96",
        "INTERNAL / IN-COMPANY USE (AI 96)",
        0,
        30,
        "text",
        "",
        "Internal",
    ),
    (
        "97",
        "INTERNAL / IN-COMPANY USE (AI 97)",
        0,
        30,
        "text",
        "",
        "Internal",
    ),
    (
        "98",
        "INTERNAL / IN-COMPANY USE (AI 98)",
        0,
        30,
        "text",
        "",
        "Internal",
    ),
    (
        "99",
        "INTERNAL / IN-COMPANY USE (AI 99)",
        0,
        30,
        "text",
        "",
        "Internal",
    ),
];

#[derive(Clone, Copy)]
struct Gs1Ai {
    title: &'static str,
    len: Option<usize>,
    max: Option<usize>,
    kind: &'static str,
    check: Option<&'static str>,
}

fn gs1_ai_lookup(code: &str) -> Option<Gs1Ai> {
    for row in GS1_AI_TABLE {
        if row.0 == code {
            return Some(Gs1Ai {
                title: row.1,
                len: if row.2 > 0 { Some(row.2) } else { None },
                max: if row.3 > 0 { Some(row.3) } else { None },
                kind: row.4,
                check: if row.5.is_empty() { None } else { Some(row.5) },
            });
        }
    }
    None
}

fn gs1_match_ai(text: &str, pos: usize) -> Option<(String, Gs1Ai)> {
    let chars: Vec<char> = text.chars().collect();
    for size in (2..=4).rev() {
        if pos + size > chars.len() {
            continue;
        }
        let code: String = chars[pos..pos + size].iter().collect();
        if !digits_only(&code) {
            continue;
        }
        if let Some(entry) = gs1_ai_lookup(&code) {
            return Some((code, entry));
        }
    }
    None
}

fn gs1_normalize(text: &str) -> String {
    let mut out = text
        .replace("{GS}", SEP)
        .replace("{FNC1}", SEP)
        .replace("]C1", SEP)
        .replace(FNC1, SEP)
        .replace("\r\n", "")
        .replace('\n', "");
    out = out.trim_matches('|').to_string();
    out
}

fn gs1_is_gs1_format(format: Option<&str>) -> bool {
    format
        .map(|f| f.to_ascii_lowercase().contains("gs1"))
        .unwrap_or(false)
}

fn gs1_omits_gtin_ai(format: Option<&str>) -> bool {
    let Some(f) = format else { return false };
    let lower = f.to_ascii_lowercase();
    if lower.contains("composite") {
        return true;
    }
    lower.contains("databar") && !lower.contains("expanded")
}

const GS1_PRIMARY_KEYS: &[&str] = &["01", "8006", "8010", "8013", "8017", "8018"];
const GS1_PATH_QUALIFIERS: &[&str] = &["10", "21", "22", "235", "254", "400", "401", "402", "403"];

fn percent_encode_uri_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric()
            || matches!(
                b,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            )
        {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode_uri(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).ok()?;
            let v = u8::from_str_radix(hex, 16).ok()?;
            out.push(v);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn form_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Renders GS1 elements as a Digital Link URI (`https://id.gs1.org` resolver).
pub fn gs1_to_digital_link(elements: &[(&str, &str)]) -> Option<String> {
    if elements.is_empty() {
        return None;
    }
    let primary = elements
        .iter()
        .find(|(ai, _)| GS1_PRIMARY_KEYS.contains(ai))?;
    let mut path = format!("/{}/{}", primary.0, percent_encode_uri_component(primary.1));
    let mut query: Vec<String> = Vec::new();
    for (ai, value) in elements {
        if std::ptr::eq(*ai, primary.0) && value == &primary.1 {
            continue;
        }
        if GS1_PATH_QUALIFIERS.contains(ai) {
            path.push_str(&format!("/{}/{}", ai, percent_encode_uri_component(value)));
        } else {
            query.push(format!("{}={}", ai, percent_encode_uri_component(value)));
        }
    }
    let mut uri = format!("https://id.gs1.org{path}");
    if !query.is_empty() {
        uri.push('?');
        uri.push_str(&query.join("&"));
    }
    Some(uri)
}

fn gs1_to_hri(elements: &[(String, String)]) -> String {
    let mut out = String::new();
    for (ai, value) in elements {
        out.push('(');
        out.push_str(ai);
        out.push(')');
        out.push_str(value);
    }
    out
}

fn format_gs1_date(value: &str) -> Option<(String, bool)> {
    if value.len() != 6 || !digits_only(value) {
        return None;
    }
    let yy: u32 = value[0..2].parse().ok()?;
    let month: u32 = value[2..4].parse().ok()?;
    let mut day: u32 = value[4..6].parse().ok()?;
    let year = if yy <= 49 {
        2000 + yy as i32
    } else {
        1900 + yy as i32
    };
    if !(1..=12).contains(&month) {
        return None;
    }
    let last_day = days_in_month(year, month);
    let exact = day != 0;
    if !exact {
        day = last_day;
    }
    if day < 1 || day > last_day {
        return None;
    }
    Some((format!("{year:04}-{month:02}-{day:02}"), exact))
}

#[derive(Clone)]
struct Gs1Element {
    ai: String,
    title: String,
    value: String,
    display: String,
    note: Option<String>,
    invalid: bool,
    verified: bool,
}

#[derive(Clone)]
struct Gs1Parsed {
    element_string: String,
    elements: Vec<Gs1Element>,
    warnings: Vec<String>,
    errors: Vec<String>,
    hri: String,
    digital_link: Option<String>,
}

fn gs1_build_element(ai: &str, entry: &Gs1Ai, raw: &str) -> Gs1Element {
    let mut el = Gs1Element {
        ai: ai.to_string(),
        title: entry.title.to_string(),
        value: raw.to_string(),
        display: raw.to_string(),
        note: None,
        invalid: false,
        verified: false,
    };
    match entry.kind {
        "date" => match format_gs1_date(raw) {
            Some((iso, exact)) => {
                el.display = iso;
                if !exact {
                    el.note =
                        Some("Day not specified — shown as the last day of the month.".into());
                }
            }
            None => {
                el.note = Some("Not a valid YYMMDD date.".into());
                el.invalid = true;
            }
        },
        "number" => {
            if let Some(family) = entry.check {
                match is_valid_check_digit(raw, family) {
                    Some(false) => {
                        let last = raw.chars().last().unwrap_or('?');
                        let body: String = raw
                            .chars()
                            .take(raw.chars().count().saturating_sub(1))
                            .collect();
                        let expected = gs1_check_digit(&body);
                        el.invalid = true;
                        el.note = Some(format!(
                            "Check digit is wrong — expected {expected}, the symbol carries {last}. The symbol was probably misread."
                        ));
                    }
                    Some(true) => el.verified = true,
                    None => {}
                }
            }
        }
        _ => {}
    }
    el
}

fn gs1_parse_element_string(text: &str, prefix_gtin: bool, _format: Option<&str>) -> Gs1Parsed {
    let mut warnings: Vec<String> = Vec::new();
    let mut errors: Vec<String> = Vec::new();
    let mut elements: Vec<Gs1Element> = Vec::new();
    let mut text = text.to_string();

    if text.is_empty() {
        errors.push("The barcode decoded to an empty string.".into());
        return Gs1Parsed {
            element_string: text,
            elements,
            warnings,
            errors,
            hri: String::new(),
            digital_link: None,
        };
    }

    let separated = text.contains(SEP);
    if prefix_gtin && gs1_match_ai(&text, 0).is_none() {
        let digits: String = text.chars().take_while(|c| c.is_ascii_digit()).collect();
        let rest_ok = text
            .chars()
            .nth(digits.len())
            .map(|c| c == '|')
            .unwrap_or(true);
        if (12..=14).contains(&digits.len()) && rest_ok {
            text = format!("01{text}");
            warnings.push(
                "The symbol carries a GTIN with no AI; AI 01 was inferred from the symbology."
                    .into(),
            );
        }
    }

    let chars: Vec<char> = text.chars().collect();
    let mut pos = 0usize;
    let mut guard = 0usize;
    while pos < chars.len() {
        guard += 1;
        if guard > 200 {
            errors.push(
                "Parsing stopped after 200 elements — the string does not look like GS1 data."
                    .into(),
            );
            break;
        }
        if chars[pos] == '|' {
            pos += 1;
            continue;
        }
        let match_ai = gs1_match_ai(&text, pos);
        let Some((code, entry)) = match_ai else {
            let rest: String = chars[pos..].iter().collect();
            let shown = if rest.chars().count() > 24 {
                format!("\"{}…\"", rest.chars().take(24).collect::<String>())
            } else {
                format!("\"{rest}\"")
            };
            errors.push(format!(
                "Unrecognised AI at offset {pos} ({shown}). The element string cannot be split reliably past this point."
            ));
            break;
        };
        pos += code.chars().count();
        let value: String;
        if let Some(len) = entry.len {
            value = chars[pos..chars.len().min(pos + len)].iter().collect();
            pos += value.chars().count();
            if value.chars().count() < len {
                errors.push(format!(
                    "AI {code} ({}) needs {len} characters but only {} remain.",
                    entry.title,
                    value.chars().count()
                ));
            }
        } else {
            let end = chars[pos..].iter().position(|c| *c == '|').map(|i| pos + i);
            match end {
                None => {
                    value = chars[pos..].iter().collect();
                    pos = chars.len();
                    if !separated && !elements.is_empty() {
                        warnings.push(format!(
                            "The decoder returned no FNC1 separators, so the length of AI {code} was taken from the AI table rather than from a separator. Check the value against the label if it looks short."
                        ));
                    }
                }
                Some(e) => {
                    value = chars[pos..e].iter().collect();
                    pos = e;
                }
            }
            if value.is_empty() {
                errors.push(format!("AI {code} ({}) has no data.", entry.title));
            }
            if let Some(max) = entry.max {
                if value.chars().count() > max {
                    warnings.push(format!(
                        "AI {code} carries {} characters; the maximum is {max}.",
                        value.chars().count()
                    ));
                }
            }
        }
        elements.push(gs1_build_element(&code, &entry, &value));
    }

    let pairs: Vec<(String, String)> = elements
        .iter()
        .map(|e| (e.ai.clone(), e.value.clone()))
        .collect();
    let hri = gs1_to_hri(&pairs);
    let refs: Vec<(&str, &str)> = elements
        .iter()
        .map(|e| (e.ai.as_str(), e.value.as_str()))
        .collect();
    let digital_link = gs1_to_digital_link(&refs);
    Gs1Parsed {
        element_string: text,
        elements,
        warnings,
        errors,
        hri,
        digital_link,
    }
}

fn gs1_parse(raw_text: &str, format: Option<&str>) -> Gs1Parsed {
    let text = gs1_normalize(raw_text);
    let direct = gs1_parse_element_string(&text, gs1_omits_gtin_ai(format), format);
    if !direct.errors.is_empty() && (12..=14).contains(&text.len()) && digits_only(&text) {
        let mut as_gtin = gs1_parse_element_string(&format!("01{text}"), false, format);
        if as_gtin.errors.is_empty() {
            as_gtin.warnings.insert(0,
                "The symbol carries a GTIN with no application identifier. AI 01 was inferred: a DataBar, ITF-14 or EAN-13 encodes the GTIN and nothing else.".into(),
            );
            return as_gtin;
        }
    }
    direct
}

/* ------------------------------------------------------------------ *
 * Field specifications and profiles
 * ------------------------------------------------------------------ */

#[derive(Clone, Copy, PartialEq, Eq)]
enum FieldKind {
    Text,
    Enum,
    Date,
    Time,
    Hour,
    Market,
    Url,
    Textarea,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pattern {
    None,
    UpperHyphen,
    CodeRef,
}

#[derive(Clone)]
struct FieldSpec {
    id: &'static str,
    label: &'static str,
    required: bool,
    max: usize,
    digits: usize,
    check_digit: bool,
    alnum: bool,
    gs1_text: bool,
    printable: bool,
    forbid_delims: bool,
    must_start_with: Option<&'static str>,
    pattern: Pattern,
    pattern_note: &'static str,
    kind: FieldKind,
    values: &'static [(&'static str, &'static str)],
    hint: &'static str,
    placeholder: &'static str,
}

impl FieldSpec {
    fn new(id: &'static str, label: &'static str, kind: FieldKind) -> Self {
        FieldSpec {
            id,
            label,
            required: false,
            max: 0,
            digits: 0,
            check_digit: false,
            alnum: false,
            gs1_text: false,
            printable: false,
            forbid_delims: false,
            must_start_with: None,
            pattern: Pattern::None,
            pattern_note: "",
            kind,
            values: &[],
            hint: "",
            placeholder: "",
        }
    }
}

fn synthetic_fields() -> Vec<FieldSpec> {
    vec![
        FieldSpec {
            required: true,
            max: 16,
            pattern: Pattern::UpperHyphen,
            pattern_note: "uppercase letters, digits and hyphens",
            must_start_with: Some("TEST"),
            hint: "Fictional. Must begin with TEST so a generated payload can never be mistaken for a government-issued identifier.",
            placeholder: "TEST-01",
            ..FieldSpec::new("ISS", "Test issuer identifier", FieldKind::Text)
        },
        FieldSpec {
            required: true,
            max: 32,
            pattern: Pattern::UpperHyphen,
            pattern_note: "uppercase letters, digits and hyphens",
            hint: "Unique within the dataset. This is the field a track-and-trace system keys on.",
            placeholder: "0000000001",
            ..FieldSpec::new("SER", "Tax stamp serial number", FieldKind::Text)
        },
        FieldSpec {
            kind: FieldKind::Enum,
            values: CATEGORIES,
            hint: "Excise regimes differ by category; the demo keeps the four common ones.",
            ..FieldSpec::new("CAT", "Product category", FieldKind::Enum)
        },
        FieldSpec {
            max: 32,
            pattern: Pattern::CodeRef,
            pattern_note: "uppercase letters, digits, dot, underscore, hyphen",
            placeholder: "PRD-0001",
            ..FieldSpec::new("REF", "Product reference", FieldKind::Text)
        },
        FieldSpec {
            max: 64,
            printable: true,
            forbid_delims: true,
            hint: "Free text. The separator and the key/value delimiter are not allowed inside it.",
            placeholder: "Test Cigarettes 20s",
            ..FieldSpec::new("NAME", "Product name", FieldKind::Text)
        },
        FieldSpec {
            max: 20,
            pattern: Pattern::CodeRef,
            pattern_note: "uppercase letters, digits, dot, underscore, hyphen",
            placeholder: "L2601A",
            ..FieldSpec::new("LOT", "Batch number", FieldKind::Text)
        },
        FieldSpec {
            hint: "YYYY-MM-DD.",
            ..FieldSpec::new("DATE", "Production date", FieldKind::Date)
        },
        FieldSpec {
            hint: "HH:MM, 24-hour. Optional.",
            ..FieldSpec::new("TIME", "Production time", FieldKind::Time)
        },
        FieldSpec {
            hint: "ISO 3166-1 alpha-2. XX is the reserved \"no country\" code — use it for test data.",
            ..FieldSpec::new("CTY", "Country / market", FieldKind::Market)
        },
        FieldSpec {
            max: 32,
            pattern: Pattern::CodeRef,
            pattern_note: "uppercase letters, digits, dot, underscore, hyphen",
            placeholder: "MFR-TEST-01",
            ..FieldSpec::new("MFR", "Manufacturer reference", FieldKind::Text)
        },
    ]
}

fn gs1_fields() -> Vec<FieldSpec> {
    vec![
        FieldSpec {
            digits: 14,
            check_digit: true,
            hint: "14 digits. The last is the mod-10 check digit and is recalculated from the first 13 as you type. Leave empty if you are using an SSCC instead.",
            placeholder: "09506000134352",
            ..FieldSpec::new("gtin", "GTIN (AI 01)", FieldKind::Text)
        },
        FieldSpec {
            digits: 18,
            check_digit: true,
            hint: "18 digits, check digit recalculated from the first 17. A logistic unit carries an SSCC instead of a GTIN — GS1 does not allow both in one element string.",
            placeholder: "109506000000000017",
            ..FieldSpec::new("sscc", "SSCC (AI 00)", FieldKind::Text)
        },
        FieldSpec {
            max: 20,
            gs1_text: true,
            placeholder: "L2601A",
            ..FieldSpec::new("lot", "Batch / lot (AI 10)", FieldKind::Text)
        },
        FieldSpec {
            hint: "Encoded as YYMMDD.",
            ..FieldSpec::new("productionDate", "Production date (AI 11)", FieldKind::Date)
        },
        FieldSpec {
            hint: "Encoded as YYMMDD.",
            ..FieldSpec::new("expiryDate", "Expiry date (AI 17)", FieldKind::Date)
        },
        FieldSpec {
            max: 20,
            gs1_text: true,
            placeholder: "S00000001",
            ..FieldSpec::new("serial", "Serial number (AI 21)", FieldKind::Text)
        },
        FieldSpec {
            max: 28,
            gs1_text: true,
            hint: "Used when a third party — a tax authority or a traceability provider — controls the serialisation rather than the brand owner.",
            placeholder: "TPC00000001",
            ..FieldSpec::new(
                "tpc",
                "Third-party controlled serial (AI 235)",
                FieldKind::Text,
            )
        },
        FieldSpec {
            max: 30,
            gs1_text: true,
            hint: "AIs 91–99 are reserved for in-company use. Capped at 30 characters here to match the reused GS1 parser table.",
            placeholder: "LINE-07",
            ..FieldSpec::new("internal", "Company internal (AI 91)", FieldKind::Text)
        },
    ]
}

fn gs1dl_fields() -> Vec<FieldSpec> {
    vec![
        FieldSpec {
            required: true,
            hint: "The GS1-operated resolver id.gs1.org is the default. Any host is accepted, but nothing here ever opens the URL — a decoded link is untrusted input.",
            placeholder: "https://id.gs1.org",
            ..FieldSpec::new("host", "Resolver host", FieldKind::Url)
        },
        FieldSpec {
            required: true,
            digits: 14,
            check_digit: true,
            placeholder: "09506000134352",
            ..FieldSpec::new("gtin", "GTIN (AI 01)", FieldKind::Text)
        },
        FieldSpec {
            max: 20,
            gs1_text: true,
            placeholder: "S00000001",
            ..FieldSpec::new("serial", "Serial number (AI 21)", FieldKind::Text)
        },
        FieldSpec {
            max: 20,
            gs1_text: true,
            placeholder: "L2601A",
            ..FieldSpec::new("lot", "Batch / lot (AI 10)", FieldKind::Text)
        },
        FieldSpec {
            ..FieldSpec::new("expiryDate", "Expiry date (AI 17)", FieldKind::Date)
        },
        FieldSpec {
            ..FieldSpec::new("productionDate", "Production date (AI 11)", FieldKind::Date)
        },
        FieldSpec {
            max: 28,
            gs1_text: true,
            hint: "An alternative to the lot / serial qualifier chain, not an addition to it. GS1 Digital Link allows /01/…/235/… on its own; combining it with AI 10 or AI 21 is not a valid key-qualifier sequence.",
            ..FieldSpec::new(
                "tpc",
                "Third-party controlled serial (AI 235)",
                FieldKind::Text,
            )
        },
    ]
}

fn eu_unit_fields() -> Vec<FieldSpec> {
    vec![
        FieldSpec {
            required: true,
            max: 16,
            alnum: true,
            hint: "Art. 8(1)(a) puts this first. The demo default TESTEU is fictional — real ID issuer codes are assigned under Art. 3(4) and are not generated here.",
            placeholder: "TESTEU",
            ..FieldSpec::new("issuerCode", "ID issuer code", FieldKind::Text)
        },
        FieldSpec {
            required: true,
            max: 40,
            alnum: true,
            hint: "Art. 8(1)(b). The Regulation asks for a sequence whose probability of being guessed is below one in ten thousand; random test data here is 9 characters.",
            ..FieldSpec::new("serial", "Serial number", FieldKind::Text)
        },
        FieldSpec {
            required: true,
            max: 20,
            alnum: true,
            hint: "Art. 8(1)(c). Opaque: it resolves to place of manufacture, facility, machine, product description, intended market and shipment route only inside the issuer's repository. Nothing here decodes it.",
            placeholder: "42Gf",
            ..FieldSpec::new("productCode", "Product code", FieldKind::Text)
        },
        FieldSpec {
            required: true,
            ..FieldSpec::new("stampDate", "Production date (UTC)", FieldKind::Date)
        },
        FieldSpec {
            required: true,
            hint: "Art. 8(1)(d): the timestamp is the last element, YYMMDDhh, eight characters.",
            ..FieldSpec::new("stampHour", "Production hour (UTC)", FieldKind::Hour)
        },
    ]
}

fn eu_aggregated_fields() -> Vec<FieldSpec> {
    vec![
        FieldSpec {
            required: true,
            max: 16,
            alnum: true,
            placeholder: "TESTEU",
            ..FieldSpec::new("issuerCode", "ID issuer code", FieldKind::Text)
        },
        FieldSpec {
            required: true,
            max: 60,
            alnum: true,
            ..FieldSpec::new("serial", "Serial number", FieldKind::Text)
        },
        FieldSpec {
            required: true,
            max: 30,
            alnum: true,
            hint: "Art. 11(1)(c): the identifier code of the facility where aggregation happened (Art. 16). Replaces the product code used at unit level.",
            placeholder: "TESTEU0001",
            ..FieldSpec::new("facilityCode", "Facility code", FieldKind::Text)
        },
        FieldSpec {
            required: true,
            ..FieldSpec::new("stampDate", "Aggregation date (UTC)", FieldKind::Date)
        },
        FieldSpec {
            required: true,
            ..FieldSpec::new("stampHour", "Aggregation hour (UTC)", FieldKind::Hour)
        },
    ]
}

fn raw_fields() -> Vec<FieldSpec> {
    vec![FieldSpec {
        required: true,
        max: 2000,
        hint: "Whatever you type is encoded verbatim. Use it to reproduce a payload from a real specification you hold, or to test how a reader handles odd data.",
        ..FieldSpec::new("text", "Raw payload", FieldKind::Textarea)
    }]
}

#[derive(Clone)]
struct ProfileDef {
    id: &'static str,
    name: &'static str,
    version: &'static str,
    kind: &'static str,
    generator: bool,
    symbologies: Vec<&'static str>,
    default_symbology: &'static str,
    tag: &'static str,
    summary: &'static str,
    fields: Vec<FieldSpec>,
}

fn profile_defs() -> Vec<ProfileDef> {
    vec![
        ProfileDef {
            id: "synthetic",
            name: "Generic Synthetic Tax Stamp",
            version: "1",
            kind: "synthetic",
            generator: true,
            symbologies: vec!["qrcode", "datamatrix", "dotcode", "code128"],
            default_symbology: "datamatrix",
            tag: "Demo format",
            summary: "A tagged key=value format invented for this demo. It is documented in full below and is NOT a tax stamp standard.",
            fields: synthetic_fields(),
        },
        ProfileDef {
            id: "gs1",
            name: "GS1 Serialization",
            version: "1",
            kind: "gs1",
            generator: true,
            symbologies: vec!["gs1datamatrix", "gs1qrcode", "gs1dotcode", "gs1-128"],
            default_symbology: "gs1datamatrix",
            tag: "GS1",
            summary: "A GS1 element string: application identifiers, length-driven parsing, FNC1 separators and mod-10 check digits.",
            fields: gs1_fields(),
        },
        ProfileDef {
            id: "gs1dl",
            name: "GS1 Digital Link",
            version: "1",
            kind: "gs1dl",
            generator: true,
            symbologies: vec!["gs1dlqrcode", "gs1dldatamatrix", "qrcode", "datamatrix"],
            default_symbology: "gs1dlqrcode",
            tag: "GS1",
            summary: "The same GS1 data expressed as a web URI: primary key and qualifiers in the path, attributes in the query string.",
            fields: gs1dl_fields(),
        },
        ProfileDef {
            id: "eu-unit",
            name: "EU Tobacco Unit-Level UI",
            version: "1",
            kind: "eu-unit",
            generator: true,
            symbologies: vec!["datamatrix", "qrcode", "dotcode"],
            default_symbology: "datamatrix",
            tag: "Educational",
            summary: "The generic structure of Regulation (EU) 2018/574 Art. 8(1): issuer code, serial number, product code, YYMMDDhh timestamp, at most 50 alphanumeric characters. Field widths are declared, not detected.",
            fields: eu_unit_fields(),
        },
        ProfileDef {
            id: "eu-aggregated",
            name: "EU Tobacco Aggregated-Level UI",
            version: "1",
            kind: "eu-aggregated",
            generator: true,
            symbologies: vec!["datamatrix", "qrcode", "code128"],
            default_symbology: "code128",
            tag: "Educational",
            summary: "Art. 11(1): issuer code, serial number, facility code, YYMMDDhh timestamp, at most 100 alphanumeric characters. Code 128 is permitted at this level.",
            fields: eu_aggregated_fields(),
        },
        ProfileDef {
            id: "raw",
            name: "Custom Raw Payload",
            version: "1",
            kind: "raw",
            generator: true,
            symbologies: vec!["qrcode", "datamatrix", "dotcode", "code128"],
            default_symbology: "qrcode",
            tag: "Any",
            summary: "Encode arbitrary text. No structure is assumed and none is validated.",
            fields: raw_fields(),
        },
        ProfileDef {
            id: "ie-qcswsc",
            name: "Ireland ID Issuer (QCSWSC)",
            version: "2.04",
            kind: "issuer",
            generator: false,
            symbologies: vec![],
            default_symbology: "",
            tag: "Documented issuer",
            summary: "Parsing only. Fixed widths taken from the Ireland ID Issuer published identifier structure: issuer code 6, serial 9 (type character + 8), product code 4 at unit level or facility code 4 at aggregated level, timestamp 8.",
            fields: vec![],
        },
        ProfileDef {
            id: "allexis-qcall",
            name: "Allexis (QCALL)",
            version: "2019-05-24",
            kind: "issuer",
            generator: false,
            symbologies: vec![],
            default_symbology: "",
            tag: "Documented issuer",
            summary: "Parsing only. Allexis publishes an encoded form that replaces the issuer code QCALL with the qualifier 5RQCALLU: (unit level) or 5RQCALLA: (aggregated). Serial 9, product code 4, facility code 9, timestamp 8.",
            fields: vec![],
        },
        ProfileDef {
            id: "unknown",
            name: "Unknown Profile",
            version: "—",
            kind: "unknown",
            generator: false,
            symbologies: vec![],
            default_symbology: "",
            tag: "Fallback",
            summary: "The barcode decoded, but the payload matches no profile this page knows. The raw text is preserved untouched.",
            fields: vec![],
        },
    ]
}

fn find_profile(id: &str) -> Option<ProfileDef> {
    profile_defs().into_iter().find(|p| p.id == id)
}

fn profile_name(id: &str) -> String {
    find_profile(id)
        .map(|p| p.name.to_string())
        .unwrap_or_else(|| "Unknown Profile".to_string())
}

fn profile_version(id: &str) -> String {
    find_profile(id)
        .map(|p| p.version.to_string())
        .unwrap_or_else(|| "—".to_string())
}

/// Describes the tax-stamp profiles (fields, symbologies, generator flags) as JSON.
pub fn profiles() -> Value {
    Value::Array(
        profile_defs()
            .into_iter()
            .map(|p| {
                let fields: Vec<Value> = p
                    .fields
                    .iter()
                    .map(|f| {
                        json!({
                            "id": f.id,
                            "label": f.label,
                            "required": f.required,
                            "max": f.max,
                            "hint": f.hint,
                            "placeholder": f.placeholder,
                            "type": match f.kind {
                                FieldKind::Enum => "enum",
                                FieldKind::Date => "date",
                                FieldKind::Time => "time",
                                FieldKind::Hour => "hour",
                                FieldKind::Market => "market",
                                FieldKind::Url => "url",
                                FieldKind::Textarea => "textarea",
                                FieldKind::Text => "text",
                            },
                            "values": f.values.iter().map(|(id, label)| json!({"id": id, "label": label})).collect::<Vec<_>>(),
                        })
                    })
                    .collect();
                json!({
                    "id": p.id,
                    "name": p.name,
                    "version": p.version,
                    "kind": p.kind,
                    "generator": p.generator,
                    "symbologies": p.symbologies,
                    "defaultSymbology": p.default_symbology,
                    "tag": p.tag,
                    "summary": p.summary,
                    "fields": fields,
                })
            })
            .collect(),
    )
}

fn default_symbology(profile_id: &str) -> Option<String> {
    find_profile(profile_id).map(|p| p.default_symbology.to_string())
}

/* ------------------------------------------------------------------ *
 * Validation
 * ------------------------------------------------------------------ */

fn valid_url(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let rest = if let Some(r) = lower.strip_prefix("https://") {
        r
    } else if let Some(r) = lower.strip_prefix("http://") {
        r
    } else {
        return false;
    };
    let host_len = rest
        .find(|c: char| c.is_whitespace() || matches!(c, '/' | '?' | '#'))
        .unwrap_or(rest.len());
    host_len > 0
}

fn is_cset82(value: &str) -> bool {
    value.bytes().all(|b| {
        matches!(b,
            0x21..=0x22 | 0x25..=0x2F | 0x30..=0x39 | 0x3A..=0x3F | 0x41..=0x5A | 0x5F | 0x61..=0x7A)
    })
}

fn validate_field(spec: &FieldSpec, raw: Option<&Value>) -> Option<String> {
    let value = match raw {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    };
    if value.is_empty() {
        return if spec.required {
            Some("Required.".into())
        } else {
            None
        };
    }
    let len = value.chars().count();
    if spec.digits > 0 {
        if !digits_only(&value) {
            return Some("Digits only.".into());
        }
        if len != spec.digits {
            return Some(format!("Exactly {} digits required.", spec.digits));
        }
        if spec.check_digit {
            let body: String = value.chars().take(len - 1).collect();
            let last = value.chars().last().unwrap_or('?');
            let expected = gs1_check_digit(&body);
            if expected != last {
                return Some(format!("Check digit is {last}, expected {expected}."));
            }
        }
        return None;
    }
    match spec.kind {
        FieldKind::Enum => {
            let allowed: Vec<&str> = spec.values.iter().map(|(id, _)| *id).collect();
            if !allowed.contains(&value.as_str()) {
                return Some(format!("Pick one of: {}.", allowed.join(", ")));
            }
            return None;
        }
        FieldKind::Date => {
            return if iso_to_date(&value).is_some() {
                None
            } else {
                Some("Use a real date in YYYY-MM-DD form.".into())
            };
        }
        FieldKind::Time => {
            let b = value.as_bytes();
            let ok = b.len() == 5
                && b[2] == b':'
                && b[0].is_ascii_digit()
                && b[1].is_ascii_digit()
                && b[3].is_ascii_digit()
                && b[4].is_ascii_digit();
            let ok = ok && {
                let hh: u32 = value[0..2].parse().unwrap_or(99);
                let mm: u32 = value[3..5].parse().unwrap_or(99);
                hh <= 23 && mm <= 59
            };
            return if ok {
                None
            } else {
                Some("Use HH:MM on a 24-hour clock.".into())
            };
        }
        FieldKind::Hour => {
            let ok = value.len() == 2
                && digits_only(&value)
                && value.parse::<u32>().map(|h| h <= 23).unwrap_or(false);
            return if ok {
                None
            } else {
                Some("Use a two-digit hour, 00 to 23.".into())
            };
        }
        FieldKind::Market => {
            let ok = value.len() == 2 && value.bytes().all(|b| b.is_ascii_uppercase());
            return if ok {
                None
            } else {
                Some("Two uppercase letters (ISO 3166-1 alpha-2).".into())
            };
        }
        FieldKind::Url => {
            return if valid_url(&value) {
                None
            } else {
                Some("Start with http:// or https:// and a host.".into())
            };
        }
        _ => {}
    }
    if spec.alnum && !is_alnum(&value) {
        return Some("Letters and digits only — the EU unique identifier is alphanumeric.".into());
    }
    if spec.gs1_text && !is_cset82(&value) {
        return Some("GS1 data characters only (ASCII 33–126 minus \" % & ' < >).".into());
    }
    if spec.printable && !value.bytes().all(|b| (0x20..=0x7E).contains(&b)) {
        return Some("Printable ASCII only.".into());
    }
    if spec.forbid_delims && (value.contains('|') || value.contains('=')) {
        return Some("The characters | and = are reserved as delimiters.".into());
    }
    let pattern_ok = match spec.pattern {
        Pattern::None => true,
        Pattern::UpperHyphen => value
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-'),
        Pattern::CodeRef => value.bytes().all(|b| {
            b.is_ascii_uppercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
        }),
    };
    if !pattern_ok {
        let note = if spec.pattern_note.is_empty() {
            "see the field hint"
        } else {
            spec.pattern_note
        };
        return Some(format!("Allowed: {note}."));
    }
    if let Some(prefix) = spec.must_start_with {
        if !value.starts_with(prefix) {
            return Some(format!(
                "Must start with {prefix} — this page only issues test identifiers."
            ));
        }
    }
    if spec.max > 0 && len > spec.max {
        return Some(format!(
            "At most {} characters (currently {len}).",
            spec.max
        ));
    }
    None
}

fn is_custom_key(key: &str) -> bool {
    if !key.starts_with("X-") {
        return false;
    }
    let rest = &key[2..];
    (1..=12).contains(&rest.len())
        && rest
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'-')
}

/// Validates profile fields and returns `{ ok, errors, warnings }`.
pub fn validate_values(profile_id: &str, values: &Value) -> Value {
    let mut errors = Map::new();
    let mut warnings: Vec<String> = Vec::new();
    let Some(profile) = find_profile(profile_id) else {
        errors.insert("_".into(), json!("Unknown profile."));
        return json!({"ok": false, "errors": errors, "warnings": warnings});
    };

    for spec in &profile.fields {
        if let Some(message) = validate_field(spec, values.get(spec.id)) {
            errors.insert(spec.id.to_string(), json!(message));
        }
    }

    if profile_id == "synthetic" {
        if let Some(obj) = values.as_object() {
            for key in obj.keys() {
                if !key.starts_with("X-") {
                    continue;
                }
                let val = get_str(values, key);
                if !is_custom_key(key) {
                    errors.insert(
                        key.clone(),
                        json!(
                            "Custom keys must look like X-NAME (uppercase, up to 12 characters)."
                        ),
                    );
                } else if val.chars().count() > 64 {
                    errors.insert(
                        key.clone(),
                        json!("Custom values are limited to 64 characters."),
                    );
                } else if val.contains('|') || val.contains('=') {
                    errors.insert(
                        key.clone(),
                        json!("The characters | and = are reserved as delimiters."),
                    );
                }
            }
        }
    }

    if profile_id == "gs1" {
        let has_gtin = !get_str(values, "gtin").is_empty();
        let has_sscc = !get_str(values, "sscc").is_empty();
        if !has_gtin && !has_sscc {
            errors.insert(
                "gtin".into(),
                json!("Provide a GTIN (AI 01) or an SSCC (AI 00)."),
            );
        } else if has_gtin && has_sscc {
            errors.insert(
                "sscc".into(),
                json!("GS1 does not allow AI 00 and AI 01 in the same element string. A logistic unit carries an SSCC; a trade item carries a GTIN."),
            );
        }
        if !has_gtin
            && (!get_str(values, "serial").is_empty()
                || !get_str(values, "lot").is_empty()
                || !get_str(values, "tpc").is_empty())
        {
            warnings.push(
                "Without a GTIN the serial and lot identify a logistic unit, not a trade item. That is valid GS1, but a retail scanner will not resolve it.".into(),
            );
        }
    }

    if profile_id == "gs1dl"
        && !get_str(values, "tpc").is_empty()
        && (!get_str(values, "lot").is_empty() || !get_str(values, "serial").is_empty())
    {
        errors.insert(
            "tpc".into(),
            json!("AI 235 replaces the lot / serial qualifier chain in a Digital Link path; it cannot be combined with AI 10 or AI 21. Clear the lot and serial, or clear this."),
        );
    }

    if profile_id == "eu-unit" || profile_id == "eu-aggregated" {
        let limit = if profile_id == "eu-unit" { 50 } else { 100 };
        let parts: [String; 3] = if profile_id == "eu-unit" {
            [
                get_str(values, "issuerCode"),
                get_str(values, "serial"),
                get_str(values, "productCode"),
            ]
        } else {
            [
                get_str(values, "issuerCode"),
                get_str(values, "serial"),
                get_str(values, "facilityCode"),
            ]
        };
        let total: usize = parts.iter().map(|p| p.chars().count()).sum::<usize>() + 8;
        if total > limit {
            errors.insert(
                "serial".into(),
                json!(format!(
                    "The whole identifier is {total} characters; Art. {} allows at most {limit}.",
                    if profile_id == "eu-unit" {
                        "8(1)"
                    } else {
                        "11(1)"
                    }
                )),
            );
        }
    }

    let ok = errors.is_empty();
    json!({"ok": ok, "errors": errors, "warnings": warnings})
}

/* ------------------------------------------------------------------ *
 * Encoding
 * ------------------------------------------------------------------ */

struct Built {
    payload: String,
    encoder_text: String,
    hri: Option<String>,
    digital_link: Option<String>,
    timestamp: Option<String>,
}

struct Gs1Row {
    ai: &'static str,
    value: String,
}

fn gs1_rows(values: &Value) -> Vec<Gs1Row> {
    let slots: &[(&str, &str, bool)] = &[
        ("gtin", "01", false),
        ("sscc", "00", false),
        ("productionDate", "11", true),
        ("expiryDate", "17", true),
        ("lot", "10", false),
        ("serial", "21", false),
        ("tpc", "235", false),
        ("internal", "91", false),
    ];
    let mut rows = Vec::new();
    for (id, ai, is_date) in slots {
        let value = get_str(values, id);
        if value.is_empty() {
            continue;
        }
        rows.push(Gs1Row {
            ai,
            value: if *is_date {
                iso_to_gs1_date(&value)
            } else {
                value
            },
        });
    }
    rows
}

fn gs1_element_string(rows: &[Gs1Row]) -> String {
    let mut out = String::new();
    for (index, row) in rows.iter().enumerate() {
        out.push_str(row.ai);
        out.push_str(&row.value);
        let fixed = gs1_ai_lookup(row.ai).and_then(|e| e.len).is_some();
        if index + 1 < rows.len() && !fixed {
            out.push(FNC1);
        }
    }
    out
}

fn gs1_hri(rows: &[Gs1Row]) -> String {
    rows.iter()
        .map(|r| format!("({}){}", r.ai, r.value))
        .collect::<Vec<_>>()
        .join("")
}

fn build_gs1(values: &Value) -> Built {
    let rows = gs1_rows(values);
    let payload = gs1_element_string(&rows);
    let hri = gs1_hri(&rows);
    let parsed = gs1_parse(&payload, None);
    Built {
        payload,
        encoder_text: hri.clone(),
        hri: Some(hri),
        digital_link: parsed.digital_link,
        timestamp: None,
    }
}

const DL_PRIMARY: &[&str] = &["01", "8006", "8010", "8013", "8017", "8018"];
const DL_PATH_QUALIFIERS: &[&str] = &["10", "21", "22", "235", "254", "400", "401", "402", "403"];

fn build_digital_link(values: &Value) -> Result<Built, String> {
    let host_raw = get_str(values, "host");
    let host = if host_raw.is_empty() {
        "https://id.gs1.org".to_string()
    } else {
        host_raw
    };
    let host = host.trim_end_matches('/').to_string();
    let slots: &[(&str, &str, bool)] = &[
        ("gtin", "01", false),
        ("lot", "10", false),
        ("serial", "21", false),
        ("tpc", "235", false),
        ("expiryDate", "17", true),
        ("productionDate", "11", true),
    ];
    let mut rows: Vec<Gs1Row> = Vec::new();
    for (id, ai, is_date) in slots {
        let value = get_str(values, id);
        if value.is_empty() {
            continue;
        }
        rows.push(Gs1Row {
            ai,
            value: if *is_date {
                iso_to_gs1_date(&value)
            } else {
                value
            },
        });
    }
    let Some(primary_index) = rows.iter().position(|r| DL_PRIMARY.contains(&r.ai)) else {
        return Err("A Digital Link needs a primary key.".into());
    };
    let primary = &rows[primary_index];
    let mut path = format!(
        "/{}/{}",
        primary.ai,
        percent_encode_uri_component(&primary.value)
    );
    let mut query: Vec<String> = Vec::new();
    for (index, row) in rows.iter().enumerate() {
        if index == primary_index {
            continue;
        }
        if DL_PATH_QUALIFIERS.contains(&row.ai) {
            path.push_str(&format!(
                "/{}/{}",
                row.ai,
                percent_encode_uri_component(&row.value)
            ));
        } else {
            query.push(format!(
                "{}={}",
                row.ai,
                percent_encode_uri_component(&row.value)
            ));
        }
    }
    let mut uri = format!("{host}{path}");
    if !query.is_empty() {
        uri.push('?');
        uri.push_str(&query.join("&"));
    }
    Ok(Built {
        payload: uri.clone(),
        encoder_text: uri.clone(),
        hri: None,
        digital_link: Some(uri),
        timestamp: None,
    })
}

fn build_eu(values: &Value, kind: &str) -> Built {
    let date = iso_to_date(&get_str(values, "stampDate"));
    let hour = get_number(values, "stampHour").unwrap_or(0.0) as u32;
    let stamp = date.map(|d| to_yymmddhh(d, hour)).unwrap_or_default();
    let tail = if kind == "eu-unit" {
        get_str(values, "productCode")
    } else {
        get_str(values, "facilityCode")
    };
    let payload = format!(
        "{}{}{}{}",
        get_str(values, "issuerCode"),
        get_str(values, "serial"),
        tail,
        stamp
    );
    Built {
        payload: payload.clone(),
        encoder_text: payload,
        hri: None,
        digital_link: None,
        timestamp: Some(stamp),
    }
}

fn encode_synthetic(values: &Value) -> String {
    let mut parts: Vec<String> = vec![TS_TAG.to_string()];
    for spec in synthetic_fields() {
        let value = get_str(values, spec.id);
        if value.is_empty() {
            continue;
        }
        parts.push(format!("{}={}", spec.id, value));
    }
    let mut custom: Vec<String> = values
        .as_object()
        .map(|obj| {
            obj.keys()
                .filter(|k| k.starts_with("X-"))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    custom.sort();
    for key in custom {
        let value = get_str(values, &key);
        if value.is_empty() {
            continue;
        }
        parts.push(format!("{key}={value}"));
    }
    parts.join(SEP)
}

fn build_built(profile_id: &str, values: &Value) -> Result<Built, String> {
    match profile_id {
        "synthetic" => {
            let payload = encode_synthetic(values);
            Ok(Built {
                payload: payload.clone(),
                encoder_text: payload,
                hri: None,
                digital_link: None,
                timestamp: None,
            })
        }
        "gs1" => Ok(build_gs1(values)),
        "gs1dl" => build_digital_link(values),
        "eu-unit" => Ok(build_eu(values, "eu-unit")),
        "eu-aggregated" => Ok(build_eu(values, "eu-aggregated")),
        "raw" => {
            let text = get_str(values, "text");
            Ok(Built {
                payload: text.clone(),
                encoder_text: text,
                hri: None,
                digital_link: None,
                timestamp: None,
            })
        }
        _ => Err("This profile cannot be generated.".into()),
    }
}

fn encoder_args(built: &Built, symbology_id: &str, render: &Value) -> Result<Value, String> {
    let Some(sym) = SYMBOLOGIES.iter().find(|s| s.0 == symbology_id) else {
        return Err(format!("Unknown symbology: {symbology_id}"));
    };
    let opts = if render.is_object() {
        render
    } else {
        &Value::Null
    };
    let scale_raw = get_number(opts, "scale").unwrap_or(0.0);
    let scale = if scale_raw == 0.0 || scale_raw.is_nan() {
        DEFAULT_RENDER_SCALE
    } else {
        scale_raw
    };
    let scale = scale.clamp(1.0, 12.0);
    let quiet_raw = get_number(opts, "quietZone");
    let mut quiet = match quiet_raw {
        Some(v) if !v.is_nan() => v,
        _ => DEFAULT_RENDER_QUIET,
    };
    quiet = quiet.clamp(0.0, 60.0);
    let matrix = sym.2 == "2d";

    let strip_hash = |key: &str, fallback: &str| -> String {
        let raw = get_opt_str(opts, key).unwrap_or_else(|| fallback.to_string());
        raw.replace('#', "")
    };

    let mut out = Map::new();
    out.insert("symbology".into(), json!(sym.0));
    out.insert("text".into(), json!(built.encoder_text));
    out.insert(
        "scale".into(),
        jnum(if matrix { scale * 2.0 } else { scale }),
    );
    out.insert(
        "paddingwidth".into(),
        jnum(if matrix { quiet / 2.0 } else { quiet }),
    );
    out.insert(
        "paddingheight".into(),
        jnum(if matrix { quiet / 2.0 } else { quiet }),
    );
    out.insert(
        "backgroundcolor".into(),
        json!(strip_hash("backgroundcolor", "FFFFFF")),
    );
    out.insert("barcolor".into(), json!(strip_hash("barcolor", "000000")));

    let rotate = get_opt_str(opts, "rotate")
        .unwrap_or_else(|| "N".to_string())
        .to_ascii_uppercase();
    if matches!(rotate.as_str(), "R" | "L" | "I") {
        out.insert("rotate".into(), json!(rotate));
    }

    if sym.0.ends_with("qrcode") || sym.0.contains("gs1dlqrcode") {
        let level = get_opt_str(opts, "eclevel")
            .unwrap_or_else(|| "H".to_string())
            .to_ascii_uppercase();
        if matches!(level.as_str(), "L" | "M" | "Q" | "H") {
            out.insert("ecLevel".into(), json!(level));
        }
    }

    if sym.0.contains("datamatrix") {
        let size = get_opt_str(opts, "datamatrixSize").unwrap_or_else(|| "auto".to_string());
        if size != "auto" {
            let mut parts = size.split('x');
            let rows = parts.next().and_then(|p| p.parse::<f64>().ok());
            let cols = parts.next().and_then(|p| p.parse::<f64>().ok());
            if let (Some(r), Some(c)) = (rows, cols) {
                out.insert("rows".into(), jnum(r));
                out.insert("columns".into(), jnum(c));
            }
        }
    }

    if sym.0.ends_with("dotcode") {
        let rows = get_number(opts, "dotRows").unwrap_or(0.0);
        let columns = get_number(opts, "dotColumns").unwrap_or(0.0);
        if rows != 0.0 && columns != 0.0 {
            if ((rows + columns) as i64) % 2 == 0 {
                return Err(format!(
                    "DotCode needs an odd sum of rows and columns — {rows} + {columns} = {} is even.",
                    jnum(rows + columns)
                ));
            }
            out.insert("rows".into(), jnum(rows));
            out.insert("columns".into(), jnum(columns));
        }
    }

    if sym.2 == "linear" {
        let h_raw = get_number(opts, "height").unwrap_or(0.0);
        let height = if h_raw == 0.0 {
            DEFAULT_RENDER_HEIGHT
        } else {
            h_raw
        }
        .clamp(4.0, 40.0);
        out.insert("height".into(), jnum(height));
        if get_bool(opts, "includeText") && sym.4 {
            out.insert("includetext".into(), json!(true));
            out.insert("textsize".into(), json!(10));
            out.insert("textyoffset".into(), json!(2));
            out.insert("textxalign".into(), json!("center"));
        }
    }
    Ok(Value::Object(out))
}

/// Encodes a profile and returns `{ ok, profile, symbology, payload, displayPayload,
/// hri, digitalLink, encoder, errors, warnings }`.
pub fn encode(profile_id: &str, values: &Value, symbology_id: &str, render: &Value) -> Value {
    let validation = validate_values(profile_id, values);
    let mut errors = validation["errors"].clone();
    let warnings: Vec<String> = validation["warnings"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut out = json!({
        "ok": false,
        "profile": profile_id,
        "symbology": symbology_id,
        "payload": "",
        "displayPayload": "",
        "hri": Value::Null,
        "digitalLink": Value::Null,
        "encoder": Value::Null,
        "errors": errors,
        "warnings": warnings,
    });
    let profile = find_profile(profile_id);
    let is_generator = profile.as_ref().map(|p| p.generator).unwrap_or(false);
    if !is_generator {
        errors["_"] = json!("This profile is parsing-only.");
        out["errors"] = errors;
        return out;
    }
    if validation["ok"] != json!(true) {
        return out;
    }
    let built = match build_built(profile_id, values) {
        Ok(b) => b,
        Err(e) => {
            errors["_"] = json!(e);
            out["errors"] = errors;
            return out;
        }
    };
    out["payload"] = json!(built.payload);
    out["displayPayload"] = json!(built.payload.replace(FNC1, SEP));
    out["hri"] = match &built.hri {
        Some(h) => json!(h),
        None => Value::Null,
    };
    out["digitalLink"] = match &built.digital_link {
        Some(d) => json!(d),
        None => Value::Null,
    };
    match encoder_args(&built, symbology_id, render) {
        Ok(args) => {
            out["encoder"] = args;
            out["ok"] = json!(true);
            out["warnings"] = json!(warnings);
            out
        }
        Err(e) => {
            errors["_"] = json!(e);
            out["errors"] = errors;
            out
        }
    }
}

/* ------------------------------------------------------------------ *
 * Parsing
 * ------------------------------------------------------------------ */

fn base_result(raw_text: &str, profile_id: &str, symbology: Option<&str>) -> Value {
    json!({
        "symbology": symbology,
        "profile": profile_id,
        "profileName": profile_name(profile_id),
        "profileVersion": profile_version(profile_id),
        "rawPayload": raw_text,
        "displayPayload": raw_text.replace(FNC1, SEP),
        "fields": [],
        "values": {},
        "unknown": {},
        "parseStatus": "success",
        "validationErrors": [],
        "warnings": [],
        "authenticationStatus": "not_verified",
        "synthetic": false,
        "candidates": [],
        "hri": Value::Null,
        "digitalLink": Value::Null,
    })
}

fn push_error(result: &mut Value, message: impl Into<String>) {
    if let Some(arr) = result["validationErrors"].as_array_mut() {
        arr.push(json!(message.into()));
    }
}

fn push_warning(result: &mut Value, message: impl Into<String>) {
    if let Some(arr) = result["warnings"].as_array_mut() {
        arr.push(json!(message.into()));
    }
}

fn push_field(
    result: &mut Value,
    id: &str,
    label: &str,
    value: &str,
    status: &str,
    note: Option<&str>,
    display: Option<&str>,
) {
    let field = json!({
        "id": id,
        "label": label,
        "value": value,
        "display": display.unwrap_or(value),
        "status": status,
        "note": note,
    });
    if let Some(arr) = result["fields"].as_array_mut() {
        arr.push(field);
    }
}

fn finish(mut result: Value) -> Value {
    let has_errors = result["validationErrors"]
        .as_array()
        .map(|a| !a.is_empty())
        .unwrap_or(false);
    if has_errors {
        let has_fields = result["fields"]
            .as_array()
            .map(|a| !a.is_empty())
            .unwrap_or(false);
        result["parseStatus"] = json!(if has_fields { "partial" } else { "failed" });
    }
    let mut values = Map::new();
    if let Some(fields) = result["fields"].as_array() {
        for f in fields {
            if let (Some(id), Some(value)) = (f["id"].as_str(), f.get("value")) {
                values.insert(id.to_string(), value.clone());
            }
        }
    }
    result["values"] = Value::Object(values);
    result
}

fn parse_synthetic(text: &str, symbology: Option<&str>) -> Value {
    let mut result = base_result(text, "synthetic", symbology);
    result["synthetic"] = json!(true);
    let specs = synthetic_fields();
    let tokens: Vec<&str> = text.split(SEP).collect();
    let mut seen: Vec<String> = Vec::new();
    for (i, token) in tokens.iter().enumerate().skip(1) {
        let token = *token;
        if token.is_empty() {
            continue;
        }
        let Some(eq) = token.find('=') else {
            let shown: String = token.chars().take(24).collect();
            push_error(
                &mut result,
                format!("Segment {i} (\"{shown}\") is not KEY=VALUE."),
            );
            continue;
        };
        if eq == 0 {
            let shown: String = token.chars().take(24).collect();
            push_error(
                &mut result,
                format!("Segment {i} (\"{shown}\") is not KEY=VALUE."),
            );
            continue;
        }
        let key = &token[..eq];
        let value = &token[eq + 1..];
        if seen.iter().any(|k| k == key) {
            push_error(&mut result, format!("Key {key} appears more than once."));
            continue;
        }
        seen.push(key.to_string());
        let spec = specs.iter().find(|s| s.id == key);
        match spec {
            None => {
                result["unknown"][key] = json!(value);
                if is_custom_key(key) {
                    push_field(
                        &mut result,
                        key,
                        "Custom field",
                        value,
                        "ok",
                        Some("Custom extension field — preserved, not interpreted."),
                        None,
                    );
                } else {
                    push_warning(
                        &mut result,
                        format!("Unrecognised key {key} was preserved but not interpreted."),
                    );
                    push_field(
                        &mut result,
                        key,
                        "Unrecognised key",
                        value,
                        "warn",
                        Some("Not part of the documented TS1 field set."),
                        None,
                    );
                }
            }
            Some(spec) => {
                let problem = validate_field(spec, Some(&json!(value)));
                let mut display = value.to_string();
                if spec.kind == FieldKind::Enum {
                    if let Some((_, label)) = spec.values.iter().find(|(id, _)| *id == value) {
                        display = format!("{label} ({value})");
                    }
                }
                if let Some(p) = &problem {
                    push_error(&mut result, format!("{}: {p}", spec.label));
                }
                push_field(
                    &mut result,
                    key,
                    spec.label,
                    value,
                    if problem.is_some() { "error" } else { "ok" },
                    problem.as_deref(),
                    Some(&display),
                );
            }
        }
    }
    for spec in &specs {
        if spec.required && !seen.iter().any(|k| k == spec.id) {
            push_error(
                &mut result,
                format!("{} ({}) is missing.", spec.label, spec.id),
            );
        }
    }
    push_warning(
        &mut result,
        "TS1 is this demo's own test format. It is not ISO 22382, not a national tax stamp specification, and carries no authority signature.",
    );
    finish(result)
}

fn parse_raw(text: &str, symbology: Option<&str>) -> Value {
    let mut result = base_result(text, "raw", symbology);
    push_field(
        &mut result,
        "text",
        "Raw payload",
        text,
        "ok",
        Some("No structure assumed. The decoded text is shown exactly as the reader returned it."),
        None,
    );
    push_warning(
        &mut result,
        "Custom raw payload: nothing was validated because no format was declared.",
    );
    finish(result)
}

fn parse_gs1(text: &str, symbology: Option<&str>) -> Value {
    let mut result = base_result(text, "gs1", symbology);
    let parsed = gs1_parse(text, symbology);
    result["displayPayload"] = json!(parsed.element_string);
    result["hri"] = json!(parsed.hri);
    result["digitalLink"] = match &parsed.digital_link {
        Some(d) => json!(d),
        None => Value::Null,
    };
    for element in &parsed.elements {
        let mut note = element.note.clone();
        let status = if element.invalid {
            "error"
        } else if note.is_some() {
            "warn"
        } else {
            "ok"
        };
        if element.verified {
            note = Some("Check digit verified.".to_string());
        }
        if element.invalid {
            push_error(
                &mut result,
                format!(
                    "AI {} ({}): {}",
                    element.ai,
                    element.title,
                    note.as_deref()
                        .unwrap_or("the value does not satisfy this application identifier.")
                ),
            );
        }
        push_field(
            &mut result,
            &format!("AI{}", element.ai),
            &format!("AI ({}) {}", element.ai, element.title),
            &element.value,
            status,
            note.as_deref(),
            Some(&element.display),
        );
    }
    for message in &parsed.errors {
        push_error(&mut result, message.clone());
    }
    for message in &parsed.warnings {
        push_warning(&mut result, message.clone());
    }
    if parsed.elements.is_empty() && parsed.errors.is_empty() {
        push_error(&mut result, "No GS1 application identifier was recognised.");
    }
    push_warning(
        &mut result,
        "A well-formed GS1 element string proves only that the data is structured correctly. It says nothing about whether duty was paid.",
    );
    finish(result)
}

struct DlLink {
    host: String,
    pairs: Vec<(String, String)>,
    attributes: Vec<(String, String)>,
}

fn read_digital_link(text: &str) -> Option<DlLink> {
    let lower = text.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return None;
    }
    let scheme_end = text.find("://")? + 3;
    let scheme = &text[..scheme_end];
    let rest = &text[scheme_end..];
    let auth_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..auth_end];
    if authority.is_empty() {
        return None;
    }
    let after = &rest[auth_end..];
    let no_frag = match after.find('#') {
        Some(i) => &after[..i],
        None => after,
    };
    let (pathname, query) = match no_frag.find('?') {
        Some(i) => (&no_frag[..i], &no_frag[i + 1..]),
        None => (no_frag, ""),
    };
    let segments: Vec<&str> = pathname.split('/').filter(|s| !s.is_empty()).collect();
    if segments.len() < 2 || segments.len() % 2 != 0 {
        return None;
    }
    let mut pairs: Vec<(String, String)> = Vec::new();
    for chunk in segments.chunks(2) {
        let ai = chunk[0].to_string();
        let value = percent_decode_uri(chunk[1])?;
        let known =
            gs1_ai_lookup(&ai).is_some() || ((2..=4).contains(&ai.len()) && digits_only(&ai));
        if !known {
            return None;
        }
        pairs.push((ai, value));
    }
    if !DL_PRIMARY.contains(&pairs[0].0.as_str()) {
        return None;
    }
    let mut attributes: Vec<(String, String)> = Vec::new();
    for part in query.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = match part.split_once('=') {
            Some((k, v)) => (k, v),
            None => (part, ""),
        };
        attributes.push((form_decode(k), form_decode(v)));
    }
    Some(DlLink {
        host: format!("{scheme}{authority}"),
        pairs,
        attributes,
    })
}

/// Returns `true` when the text is a GS1 Digital Link URI.
pub fn is_digital_link(text: &str) -> bool {
    read_digital_link(text).is_some()
}

fn append_gs1_element(result: &mut Value, ai: &str, value: &str, origin: &str) {
    let Some(entry) = gs1_ai_lookup(ai) else {
        result["unknown"][format!("AI{ai}")] = json!(value);
        push_warning(
            result,
            format!(
                "AI {ai} is not in the GS1 table this page uses; the value was preserved but not interpreted."
            ),
        );
        push_field(
            result,
            &format!("AI{ai}"),
            &format!("AI ({ai}) unrecognised"),
            value,
            "warn",
            Some(origin),
            None,
        );
        return;
    };
    let mut display = value.to_string();
    let mut note: Option<String> = None;
    let mut status = "ok";
    if entry.kind == "date" {
        match format_gs1_date(value) {
            Some((iso, exact)) => {
                display = iso;
                if !exact {
                    note =
                        Some("Day not specified — shown as the last day of the month.".to_string());
                }
            }
            None => {
                status = "error";
                note = Some("Not a valid YYMMDD date.".to_string());
            }
        }
    }
    if let Some(family) = entry.check {
        match is_valid_check_digit(value, family) {
            Some(true) => note = Some("Check digit verified.".to_string()),
            _ => {
                status = "error";
                note = Some("Check digit mismatch.".to_string());
            }
        }
    }
    let len = value.chars().count();
    if let Some(max) = entry.max {
        if len > max {
            status = "error";
            note = Some(format!(
                "AI {ai} allows at most {max} characters; read {len}."
            ));
        }
    }
    if let Some(fixed) = entry.len {
        if len != fixed {
            status = "error";
            note = Some(format!(
                "AI {ai} is fixed at {fixed} characters; read {len}."
            ));
        }
    }
    if status == "error" {
        push_error(
            result,
            format!(
                "AI {ai}: {}",
                note.as_deref()
                    .unwrap_or("the value does not satisfy this application identifier.")
            ),
        );
    }
    let field_note = match &note {
        Some(n) => format!("{n} ({origin})"),
        None => origin.to_string(),
    };
    push_field(
        result,
        &format!("AI{ai}"),
        &format!("AI ({ai}) {}", entry.title),
        value,
        status,
        Some(&field_note),
        Some(&display),
    );
}

fn parse_digital_link(text: &str, symbology: Option<&str>) -> Value {
    let mut result = base_result(text, "gs1dl", symbology);
    let Some(link) = read_digital_link(text) else {
        push_error(
            &mut result,
            "Not a GS1 Digital Link URI: the path must start with a primary identification key such as /01/<GTIN>.",
        );
        return finish(result);
    };
    result["digitalLink"] = json!(text);
    push_field(
        &mut result,
        "host",
        "Resolver host",
        &link.host,
        "ok",
        Some("Shown as text only. A decoded URL is untrusted input and is never opened."),
        None,
    );
    for (ai, value) in &link.pairs {
        append_gs1_element(&mut result, ai, value, "path segment");
    }
    let path_qualifiers: Vec<&str> = link
        .pairs
        .iter()
        .skip(1)
        .map(|(ai, _)| ai.as_str())
        .collect();
    if link.pairs[0].0 == "01" && !path_qualifiers.is_empty() {
        const GTIN_QUALIFIERS: &[&str] = &["22", "10", "21"];
        let chain: Vec<&str> = path_qualifiers
            .iter()
            .copied()
            .filter(|ai| GTIN_QUALIFIERS.contains(ai))
            .collect();
        let mut ordered = true;
        for (index, ai) in chain.iter().enumerate() {
            if index == 0 {
                continue;
            }
            let prev = chain[index - 1];
            let pos = |q: &str| GTIN_QUALIFIERS.iter().position(|x| *x == q).unwrap_or(0);
            if pos(ai) <= pos(prev) {
                ordered = false;
            }
        }
        let has_235 = path_qualifiers.contains(&"235");
        if !ordered || (has_235 && path_qualifiers.len() > 1) {
            let mut names = path_qualifiers.clone();
            names.sort_by_key(|ai| match *ai {
                "22" => 0,
                "10" => 1,
                "21" => 2,
                _ => 3,
            });
            push_warning(
                &mut result,
                format!(
                    "The path qualifiers ({}) are not a valid GS1 Digital Link key-qualifier sequence for a GTIN. The expected order is 22 → 10 → 21, and AI 235 stands alone.",
                    names.join(", ")
                ),
            );
        }
    }
    for (ai, value) in &link.attributes {
        if gs1_ai_lookup(ai).is_none() {
            result["unknown"][ai] = json!(value);
            push_field(
                &mut result,
                &format!("attr-{ai}"),
                &format!("Attribute {ai}"),
                value,
                "ok",
                Some("Non-AI query attribute (for example linkType). Preserved, not interpreted."),
                None,
            );
            continue;
        }
        if DL_PATH_QUALIFIERS.contains(&ai.as_str()) {
            push_warning(
                &mut result,
                format!(
                    "AI {ai} is a path qualifier but appeared in the query string. GS1 Digital Link expects it in the path."
                ),
            );
        }
        append_gs1_element(&mut result, ai, value, "query attribute");
    }
    push_warning(
        &mut result,
        "The URI is shown, never opened. Resolving it would contact a third party and is outside what a barcode reader can vouch for.",
    );
    finish(result)
}

const EU_WIDTH_NOTE: &str = "The Regulation fixes only the element order, the alphanumeric character set, the length cap and the YYMMDDhh timestamp. The issuer code, serial and product / facility widths come from the ID issuer's published coding structure — the widths used here are declared, not detected.";

fn parse_eu(text: &str, symbology: Option<&str>, kind: &str, options: &Value) -> Value {
    let mut result = base_result(text, kind, symbology);
    let raw = text;
    let limit = if kind == "eu-unit" { 50 } else { 100 };
    let article = if kind == "eu-unit" { "8(1)" } else { "11(1)" };
    let tail_label = if kind == "eu-unit" {
        "Product code"
    } else {
        "Facility code"
    };
    let tail_id = if kind == "eu-unit" {
        "productCode"
    } else {
        "facilityCode"
    };

    if !is_alnum(raw) {
        push_error(
            &mut result,
            "The identifier must be alphanumeric (Annex II Ch. I names the invariant set of ISO 646:1991). This payload contains other characters.",
        );
        return finish(result);
    }
    let raw_len = raw.chars().count();
    if raw_len > limit {
        push_error(
            &mut result,
            format!(
                "Art. {article} caps the identifier at {limit} characters; this one is {raw_len}."
            ),
        );
    }
    if raw_len < 12 {
        push_error(
            &mut result,
            "Too short to hold an issuer code, a serial and an 8-character timestamp.",
        );
        return finish(result);
    }
    let chars: Vec<char> = raw.chars().collect();
    let stamp: String = chars[raw_len - 8..].iter().collect();
    let read = read_yymmddhh(&stamp);
    if read.is_none() {
        push_error(
            &mut result,
            format!(
                "The last eight characters (\"{stamp}\") are not a valid YYMMDDhh timestamp, which Art. {article} requires in last position."
            ),
        );
    }
    push_field(
        &mut result,
        "timestamp",
        "Timestamp (YYMMDDhh, UTC)",
        &stamp,
        if read.is_some() { "ok" } else { "error" },
        if read.is_some() {
            None
        } else {
            Some("Not a valid YYMMDDhh value.")
        },
        read.as_deref(),
    );

    let body: String = chars[..raw_len - 8].iter().collect();
    let issuer_length = options
        .get("issuerCodeLength")
        .and_then(Value::as_f64)
        .filter(|v| *v > 0.0)
        .unwrap_or(6.0) as usize;
    let issuer_length = issuer_length.clamp(1, 16);
    let tail_key = if kind == "eu-unit" {
        "productCodeLength"
    } else {
        "facilityCodeLength"
    };
    let tail_default = if kind == "eu-unit" { 4.0 } else { 9.0 };
    let tail_length = options
        .get(tail_key)
        .and_then(Value::as_f64)
        .filter(|v| *v > 0.0)
        .unwrap_or(tail_default) as usize;
    let tail_length = tail_length.clamp(1, 30);

    let body_chars: Vec<char> = body.chars().collect();
    let issuer: String = body_chars.iter().take(issuer_length).collect();
    let issuer_field = json!({
        "id": "issuerCode",
        "label": "ID issuer code",
        "value": issuer,
        "display": issuer,
        "status": "ok",
        "note": format!("First {issuer_length} characters, as declared. Art. {article}(a)."),
    });
    if let Some(arr) = result["fields"].as_array_mut() {
        arr.insert(0, issuer_field);
    }
    if issuer.to_ascii_uppercase().starts_with("TEST") {
        result["synthetic"] = json!(true);
    }

    if body_chars.len() <= issuer_length + tail_length {
        let middle: String = body_chars.iter().skip(issuer_length).collect();
        push_field(
            &mut result,
            "middleBlock",
            &format!("Serial number + {}", tail_label.to_lowercase()),
            &middle,
            "opaque",
            Some(&format!(
                "The declared widths do not fit this payload, so the serial / {} boundary cannot be located. The block is preserved verbatim rather than guessed.",
                tail_label.to_lowercase()
            )),
            None,
        );
        push_warning(
            &mut result,
            format!(
                "Could not split the middle block with the declared widths (issuer {issuer_length}, {} {tail_length}). Select the matching ID issuer profile if you know it.",
                tail_label.to_lowercase()
            ),
        );
    } else {
        let middle: Vec<char> = body_chars.iter().skip(issuer_length).copied().collect();
        let serial_len = middle.len().saturating_sub(tail_length);
        let serial: String = middle[..serial_len].iter().collect();
        let tail: String = middle[serial_len..].iter().collect();
        push_field(
            &mut result,
            "serial",
            "Serial number",
            &serial,
            "ok",
            Some(&format!(
                "Art. {article}(b). Width derived from the declared layout."
            )),
            None,
        );
        push_field(
            &mut result,
            tail_id,
            tail_label,
            &tail,
            "opaque",
            Some(&format!(
                "Art. {article}(c). Opaque by design: it resolves to manufacturing place, facility, machine, product description, market and shipment route only inside the ID issuer's repository. Nothing here decodes it."
            )),
            None,
        );
    }

    push_warning(&mut result, EU_WIDTH_NOTE);
    if kind == "eu-unit" && raw_len <= 50 {
        push_warning(
            &mut result,
            "This payload also fits the aggregated-level structure (Art. 11(1), up to 100 characters). The Regulation puts no discriminator in the payload, so unit level is an assumption — select the profile manually if you know the packaging level.",
        );
    }
    push_warning(
        &mut result,
        "This is the generic regulatory structure, not an ID issuer's encoding. A real unit packet also carries a separate security feature under Implementing Decision (EU) 2018/576, which a barcode cannot reproduce.",
    );
    finish(result)
}

fn parse_ireland(text: &str, symbology: Option<&str>) -> Value {
    let mut result = base_result(text, "ie-qcswsc", symbology);
    let chars: Vec<char> = text.chars().collect();
    let valid = chars.len() == 27
        && text.starts_with("QCSWSC")
        && matches!(chars[6], '1' | '2')
        && chars[7..19].iter().all(|c| c.is_ascii_alphanumeric())
        && chars[19..27].iter().all(|c| c.is_ascii_digit());
    if !valid {
        push_error(
            &mut result,
            "Does not match the published Ireland ID Issuer layout: QCSWSC + type (1) + random sequence (8) + product or facility code (4) + YYMMDDhh (8), 27 characters in total.",
        );
        return finish(result);
    }
    let kind: String = chars[6].to_string();
    let serial_rest: String = chars[7..15].iter().collect();
    let tail: String = chars[15..19].iter().collect();
    let stamp: String = chars[19..27].iter().collect();
    let level = if kind == "1" {
        "Unit level"
    } else {
        "Aggregated level"
    };
    let read = read_yymmddhh(&stamp);
    if read.is_none() {
        push_error(
            &mut result,
            "The trailing timestamp is not a valid YYMMDDhh value.",
        );
    }
    push_field(
        &mut result,
        "issuerCode",
        "ID issuer code",
        "QCSWSC",
        "ok",
        Some("Ireland ID Issuer."),
        None,
    );
    push_field(
        &mut result,
        "identifierType",
        "Identifier type",
        &kind,
        "ok",
        Some(level),
        None,
    );
    let serial = format!("{kind}{serial_rest}");
    push_field(
        &mut result,
        "serial",
        "Serial number",
        &serial,
        "ok",
        Some("Type character plus the 8-character random sequence, as published."),
        None,
    );
    let (tail_id, tail_label) = if kind == "1" {
        ("productCode", "Product code")
    } else {
        ("facilityCode", "Facility code")
    };
    push_field(
        &mut result,
        tail_id,
        tail_label,
        &tail,
        "opaque",
        Some("Opaque reference resolved inside the issuer's repository."),
        None,
    );
    push_field(
        &mut result,
        "timestamp",
        "Timestamp (YYMMDDhh, UTC)",
        &stamp,
        if read.is_some() { "ok" } else { "error" },
        None,
        if read.is_some() {
            read.as_deref()
        } else {
            Some(&stamp)
        },
    );
    push_warning(
        &mut result,
        "Layout quoted from the Ireland ID Issuer identifier structure document, revision 2.04. Parsing only — this page does not issue identifiers under a real issuer code.",
    );
    finish(result)
}

fn parse_allexis(text: &str, symbology: Option<&str>) -> Value {
    let mut result = base_result(text, "allexis-qcall", symbology);
    let chars: Vec<char> = text.chars().collect();
    let encoded = text.starts_with("5RQCALL")
        && chars.len() >= 9
        && matches!(chars[7], 'U' | 'A')
        && chars[8] == ':';
    let mut level: Option<&str> = None;
    let prefix_length: usize;
    if encoded {
        prefix_length = 9;
        level = Some(if chars[7] == 'U' {
            "unit"
        } else {
            "aggregated"
        });
    } else if text.starts_with("QCALL") {
        prefix_length = 5;
    } else {
        push_error(
            &mut result,
            "Does not start with the Allexis qualifier 5RQCALLU: / 5RQCALLA: or with the bare issuer code QCALL.",
        );
        return finish(result);
    }
    let rest_chars: Vec<char> = chars[prefix_length.min(chars.len())..].to_vec();
    if level.is_none() {
        if rest_chars.len() == 21 {
            level = Some("unit");
        } else if rest_chars.len() == 26 {
            level = Some("aggregated");
        }
    }
    let Some(level) = level else {
        push_error(
            &mut result,
            format!(
                "The bare QCALL form is {} characters after the issuer code; the published layouts need 21 (unit level) or 26 (aggregated level). The level cannot be determined without guessing.",
                rest_chars.len()
            ),
        );
        return finish(result);
    };
    let tail_length = if level == "unit" { 4 } else { 9 };
    let expected = 9 + tail_length + 8;
    if rest_chars.len() != expected {
        push_error(
            &mut result,
            format!(
                "Expected {expected} characters after the prefix for the {level}-level layout, read {}.",
                rest_chars.len()
            ),
        );
        return finish(result);
    }
    let serial: String = rest_chars[..9].iter().collect();
    let tail: String = rest_chars[9..9 + tail_length].iter().collect();
    let stamp: String = rest_chars[9 + tail_length..].iter().collect();
    let read = read_yymmddhh(&stamp);
    if read.is_none() {
        push_error(
            &mut result,
            "The trailing timestamp is not a valid YYMMDDhh value.",
        );
    }
    if encoded {
        let qualifier: String = chars[..9].iter().collect();
        push_field(
            &mut result,
            "qualifier",
            "Data qualifier",
            &qualifier,
            "ok",
            Some("Mandatory qualifier 5R plus issuer code QCALL plus the level marker."),
            None,
        );
    }
    push_field(
        &mut result,
        "issuerCode",
        "ID issuer code",
        "QCALL",
        "ok",
        Some("Allexis."),
        None,
    );
    push_field(
        &mut result,
        "level",
        "Packaging level",
        level,
        "ok",
        Some(if level == "unit" {
            "Unit packet"
        } else {
            "Aggregated packaging"
        }),
        None,
    );
    push_field(
        &mut result,
        "serial",
        "Serial number",
        &serial,
        "ok",
        Some("9 characters, as published."),
        None,
    );
    if level == "unit" {
        push_field(
            &mut result,
            "productCode",
            "Product code",
            &tail,
            "opaque",
            Some("Opaque reference resolved inside the issuer's repository."),
            None,
        );
    } else {
        push_field(
            &mut result,
            "facilityCode",
            "Facility code",
            &tail,
            "opaque",
            Some("Opaque reference resolved inside the issuer's repository."),
            None,
        );
    }
    push_field(
        &mut result,
        "timestamp",
        "Timestamp (YYMMDDhh, UTC)",
        &stamp,
        if read.is_some() { "ok" } else { "error" },
        None,
        if read.is_some() {
            read.as_deref()
        } else {
            Some(&stamp)
        },
    );
    push_warning(
        &mut result,
        "Layout quoted from the Allexis \"Encoding of Unique Identifiers\" document (2019). The issuer's country coverage has changed since publication, so treat this as a documented layout, not a current country mapping. Parsing only.",
    );
    push_warning(
        &mut result,
        "Allexis also states that the value transmitted to the repository carries no data identifiers — the 5R…: prefix belongs to the data carrier only.",
    );
    finish(result)
}

fn eu_shape(text: &str) -> Option<(&'static str, Option<&'static str>)> {
    let len = text.chars().count();
    if !is_alnum(text) || !(12..=100).contains(&len) {
        return None;
    }
    let chars: Vec<char> = text.chars().collect();
    let tail: String = chars[len - 8..].iter().collect();
    read_yymmddhh(&tail)?;
    if len <= 50 {
        Some(("eu-unit", Some("eu-aggregated")))
    } else {
        Some(("eu-aggregated", None))
    }
}

fn allexis_bare_shape(text: &str) -> bool {
    if !text.starts_with("QCALL") {
        return false;
    }
    let rest: Vec<char> = text.chars().skip(5).collect();
    (rest.len() == 21 || rest.len() == 26) && rest.iter().all(|c| c.is_ascii_alphanumeric())
}

fn ireland_shape(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    chars.len() == 27
        && text.starts_with("QCSWSC")
        && matches!(chars[6], '1' | '2')
        && chars[7..19].iter().all(|c| c.is_ascii_alphanumeric())
        && chars[19..27].iter().all(|c| c.is_ascii_digit())
}

/// Reports which tax-stamp profile fits a payload, with candidates and an
/// ambiguity flag when two readings are close.
pub fn detect(text: &str, format: Option<&str>) -> Value {
    let raw = text.to_string();
    let mut candidates: Vec<(String, i64, String)> = Vec::new();
    if raw.is_empty() {
        return json!({"profileId": "unknown", "confidence": 0, "candidates": [], "ambiguous": false});
    }
    if raw.starts_with(&format!("{TS_TAG}{SEP}")) {
        candidates.push((
            "synthetic".into(),
            100,
            "Starts with the TS1| tag this demo defines.".into(),
        ));
    }
    let allexis_encoded = raw.starts_with("5RQCALL")
        && raw
            .chars()
            .nth(7)
            .map(|c| c == 'U' || c == 'A')
            .unwrap_or(false)
        && raw.chars().nth(8) == Some(':');
    if allexis_encoded || allexis_bare_shape(&raw) {
        candidates.push((
            "allexis-qcall".into(),
            95,
            "Carries the Allexis issuer code QCALL and a published layout length.".into(),
        ));
    }
    if ireland_shape(&raw) {
        candidates.push((
            "ie-qcswsc".into(),
            92,
            "Matches the published Ireland ID Issuer layout exactly.".into(),
        ));
    }
    if read_digital_link(&raw).is_some() {
        candidates.push((
            "gs1dl".into(),
            88,
            "A URI whose path begins with a GS1 primary identification key.".into(),
        ));
    }

    let gs1 = gs1_parse(&raw, format);
    let announces_gs1 = gs1_is_gs1_format(format)
        || raw.starts_with(FNC1)
        || raw.starts_with("{GS}")
        || raw.starts_with("{FNC1}")
        || raw.starts_with("]C1");
    if gs1.errors.is_empty() && !gs1.elements.is_empty() {
        let count = gs1.elements.len();
        let mut confidence: i64 = if count >= 2 { 70 } else { 52 };
        if announces_gs1 {
            confidence += 15;
        }
        candidates.push((
            "gs1".into(),
            confidence,
            format!(
                "Splits cleanly into {count} GS1 application identifier{}{}.",
                if count == 1 { "" } else { "s" },
                if announces_gs1 {
                    ", and the symbol announces GS1"
                } else {
                    ""
                }
            ),
        ));
    } else if !gs1.elements.is_empty() {
        candidates.push((
            "gs1".into(),
            35,
            "Begins as a GS1 element string but does not parse cleanly — a truncated or misread element.".into(),
        ));
    }

    if let Some((primary, also_fits)) = eu_shape(&raw) {
        let article = if primary == "eu-unit" { "8" } else { "11" };
        candidates.push((
            primary.into(),
            40,
            format!(
                "Alphanumeric, within the Art. {article} length cap, and ends in a valid YYMMDDhh timestamp. The middle block is issuer-specific, so this is a shape match rather than a positive identification."
            ),
        ));
        if let Some(other) = also_fits {
            candidates.push((
                other.into(),
                30,
                "The same payload also fits the 100-character aggregated-level cap. The Regulation provides no in-payload discriminator between the two levels.".into(),
            ));
        }
    }

    candidates.sort_by_key(|a| std::cmp::Reverse(a.1));
    if candidates.is_empty() {
        return json!({"profileId": "unknown", "confidence": 0, "candidates": [], "ambiguous": false});
    }
    let top = candidates[0].clone();
    let runner = candidates.get(1).cloned();
    let ambiguous = runner
        .as_ref()
        .map(|r| r.1 >= 35 && (top.1 - r.1) < 15)
        .unwrap_or(false);
    let cand_json: Vec<Value> = candidates
        .iter()
        .map(|(id, confidence, reason)| {
            json!({"id": id, "confidence": confidence, "reason": reason})
        })
        .collect();
    json!({
        "profileId": if ambiguous { "unknown" } else { top.0.as_str() },
        "confidence": top.1,
        "candidates": cand_json,
        "ambiguous": ambiguous,
    })
}

fn parse_unknown(text: &str, symbology: Option<&str>, detection: &Value) -> Value {
    let mut result = base_result(text, "unknown", symbology);
    result["candidates"] = detection["candidates"].clone();
    push_field(
        &mut result,
        "raw",
        "Decoded text",
        text,
        "ok",
        Some("Preserved exactly as the reader returned it."),
        None,
    );
    if detection["ambiguous"] == json!(true) {
        result["parseStatus"] = json!("ambiguous");
        let names: Vec<String> = detection["candidates"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .take(3)
                    .map(|c| {
                        let id = c["id"].as_str().unwrap_or("unknown");
                        format!("{} ({})", profile_name(id), c["confidence"])
                    })
                    .collect()
            })
            .unwrap_or_default();
        push_warning(
            &mut result,
            format!(
                "More than one profile fits this payload equally well: {}. Select the profile manually rather than letting the page guess.",
                names.join(", ")
            ),
        );
    } else {
        push_warning(
            &mut result,
            "No supported profile matches this payload. That is not a decode failure — the symbol was read correctly, its application format is simply unknown to this page. National tax stamp schemes are often proprietary.",
        );
    }
    finish(result)
}

/// Parses a tax-stamp payload. `options` accepts `profileId` (manual override),
/// `format` (reader symbology name), `issuerCodeLength`, `productCodeLength`
/// and `facilityCodeLength`.
pub fn parse(raw: &str, options: &Value) -> Value {
    let raw = raw.to_string();
    let format = options
        .get("format")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty());
    let requested = options
        .get("profileId")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && *s != "auto");
    let detection = detect(&raw, format);
    let profile_id = requested.map(str::to_string).unwrap_or_else(|| {
        detection["profileId"]
            .as_str()
            .unwrap_or("unknown")
            .to_string()
    });

    if raw.is_empty() {
        let mut empty = base_result("", "unknown", format);
        empty["parseStatus"] = json!("failed");
        push_error(&mut empty, "The barcode decoded to an empty string.");
        return finish(empty);
    }

    let mut result = match profile_id.as_str() {
        "synthetic" => parse_synthetic(&raw, format),
        "gs1" => parse_gs1(&raw, format),
        "gs1dl" => parse_digital_link(&raw, format),
        "eu-unit" => parse_eu(&raw, format, "eu-unit", options),
        "eu-aggregated" => parse_eu(&raw, format, "eu-aggregated", options),
        "ie-qcswsc" => parse_ireland(&raw, format),
        "allexis-qcall" => parse_allexis(&raw, format),
        "raw" => parse_raw(&raw, format),
        _ => parse_unknown(&raw, format, &detection),
    };
    result["candidates"] = detection["candidates"].clone();
    result["detectedProfile"] = detection["profileId"].clone();
    let detected_id = detection["profileId"].as_str().unwrap_or("unknown");
    let forced = requested.map(|r| r != detected_id).unwrap_or(false);
    result["profileForced"] = json!(forced);
    if forced {
        let name = result["profileName"]
            .as_str()
            .unwrap_or("Unknown Profile")
            .to_string();
        let warning = format!(
            "Profile selected manually ({name}). Automatic detection suggested {}.",
            profile_name(detected_id)
        );
        if let Some(arr) = result["warnings"].as_array_mut() {
            arr.insert(0, json!(warning));
        }
    }
    result["authenticationStatus"] = json!("not_verified");
    result
}

/* ------------------------------------------------------------------ *
 * Defaults and random test data
 * ------------------------------------------------------------------ */

fn defaults_built(profile_id: &str) -> Value {
    match profile_id {
        "synthetic" => json!({
            "ISS": "TEST-01", "SER": "0000000001", "CAT": "TOBACCO", "REF": "PRD-0001",
            "NAME": "Test Cigarettes 20s", "LOT": "L2601A", "DATE": today_iso(), "TIME": "09:00",
            "CTY": "XX", "MFR": "MFR-TEST-01"
        }),
        "gs1" => json!({
            "gtin": gtin14_from_base(TEST_GTIN_BASE), "sscc": "", "lot": "L2601A",
            "productionDate": today_iso(), "expiryDate": days_from_now_iso(540),
            "serial": "S00000001", "tpc": "", "internal": ""
        }),
        "gs1dl" => json!({
            "host": "https://id.gs1.org", "gtin": gtin14_from_base(TEST_GTIN_BASE),
            "serial": "S00000001", "lot": "L2601A", "expiryDate": "", "productionDate": "", "tpc": ""
        }),
        "eu-unit" => json!({
            "issuerCode": "TESTEU", "serial": "TST000001", "productCode": "42Gf",
            "stampDate": today_iso(), "stampHour": "09"
        }),
        "eu-aggregated" => json!({
            "issuerCode": "TESTEU", "serial": "TST000001", "facilityCode": "TESTEU001",
            "stampDate": today_iso(), "stampHour": "09"
        }),
        "raw" => json!({ "text": "EXCISE-TEST-0000000001" }),
        _ => json!({}),
    }
}

/// Default form values for a profile.
pub fn defaults(profile_id: &str) -> Value {
    defaults_built(profile_id)
}

struct Rng {
    a: u32,
}

impl Rng {
    fn new(seed: u32) -> Self {
        Rng {
            a: if seed == 0 { 1 } else { seed },
        }
    }
    fn next(&mut self) -> f64 {
        self.a = self.a.wrapping_add(0x6D2B_79F5);
        let a = self.a as i32;
        let mut t = (a ^ ((a as u32) >> 15) as i32).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ ((t as u32) >> 7) as i32).wrapping_mul(61 | t));
        t ^= (t as u32 >> 14) as i32;
        ((t as u32) as f64) / 4_294_967_296.0
    }
}

fn rand_int(rng: &mut Rng, min: i64, max: i64) -> i64 {
    min + ((rng.next() * (max - min + 1) as f64).floor() as i64)
}

fn pick<'a>(rng: &mut Rng, list: &'a [&'a str]) -> &'a str {
    let index = (rng.next() * list.len() as f64).floor() as usize;
    list[index.min(list.len() - 1)]
}

fn rand_string(rng: &mut Rng, length: usize, alphabet: &str) -> String {
    let chars: Vec<char> = alphabet.chars().collect();
    let mut out = String::new();
    for _ in 0..length {
        let index = (rng.next() * chars.len() as f64).floor() as usize;
        out.push(chars[index.min(chars.len() - 1)]);
    }
    out
}

/// Deterministic random test values for a profile.
pub fn random_values(profile_id: &str, seed: u32) -> Value {
    let mut rng = Rng::new(seed);
    let mut base = defaults_built(profile_id);
    match profile_id {
        "synthetic" => {
            let category = {
                let index = (rng.next() * CATEGORIES.len() as f64).floor() as usize;
                CATEGORIES[index.min(CATEGORIES.len() - 1)].0
            };
            let names: &[&str] = match category {
                "TOBACCO" => &[
                    "Test Cigarettes 20s",
                    "Test Roll-Your-Own 30g",
                    "Test Cigarillos 10s",
                ],
                "ALCOHOL" => &["Test Whisky 70cl", "Test Vodka 100cl", "Test Beer 50cl"],
                "BEVERAGE" => &[
                    "Test Cola 33cl",
                    "Test Energy Drink 25cl",
                    "Test Water 50cl",
                ],
                _ => &["Test Aerosol 200ml", "Test Lubricant 1L", "Test Solvent 5L"],
            };
            base["ISS"] = json!(format!("TEST-{:02}", rand_int(&mut rng, 1, 99)));
            base["SER"] = json!(pad_number(rand_int(&mut rng, 1, 999_999_999), 10));
            base["CAT"] = json!(category);
            base["REF"] = json!(format!("PRD-{:04}", rand_int(&mut rng, 1, 9999)));
            base["NAME"] = json!(pick(&mut rng, names));
            let lot_letter = pick(&mut rng, &["A", "B", "C"]);
            base["LOT"] = json!(format!("L{:04}{}", rand_int(&mut rng, 1, 9999), lot_letter));
            base["DATE"] = json!(days_from_now_iso(-rand_int(&mut rng, 0, 400)));
            base["TIME"] = json!(format!(
                "{:02}:{:02}",
                rand_int(&mut rng, 0, 23),
                rand_int(&mut rng, 0, 59)
            ));
            let market = pick(&mut rng, MARKETS);
            base["CTY"] = json!(market);
            base["MFR"] = json!(format!("MFR-TEST-{:02}", rand_int(&mut rng, 1, 99)));
        }
        "gs1" => {
            let gtin_body = format!("0950600{:06}", rand_int(&mut rng, 0, 999_999));
            base["gtin"] = json!(gtin14_from_base(&gtin_body));
            base["serial"] = json!(format!("S{:08}", rand_int(&mut rng, 1, 99_999_999)));
            let letter = pick(&mut rng, &["A", "B", "C"]);
            base["lot"] = json!(format!("L{:04}{}", rand_int(&mut rng, 1, 9999), letter));
            base["productionDate"] = json!(days_from_now_iso(-rand_int(&mut rng, 0, 400)));
            base["expiryDate"] = json!(days_from_now_iso(rand_int(&mut rng, 90, 900)));
            base["tpc"] = if rng.next() < 0.4 {
                json!(format!("TPC{:08}", rand_int(&mut rng, 1, 99_999_999)))
            } else {
                json!("")
            };
            base["internal"] = if rng.next() < 0.4 {
                json!(format!("LINE-{:02}", rand_int(&mut rng, 1, 20)))
            } else {
                json!("")
            };
        }
        "gs1dl" => {
            let gtin_body = format!("0950600{:06}", rand_int(&mut rng, 0, 999_999));
            base["gtin"] = json!(gtin14_from_base(&gtin_body));
            base["serial"] = json!(format!("S{:08}", rand_int(&mut rng, 1, 99_999_999)));
            base["lot"] = json!(format!("L{:04}", rand_int(&mut rng, 1, 9999)));
        }
        "eu-unit" => {
            base["issuerCode"] = json!("TESTEU");
            base["serial"] = json!(rand_string(&mut rng, 9, ALNUM));
            base["productCode"] = json!(rand_string(&mut rng, 4, ALNUM));
            base["stampDate"] = json!(days_from_now_iso(-rand_int(&mut rng, 0, 400)));
            base["stampHour"] = json!(format!("{:02}", rand_int(&mut rng, 0, 23)));
        }
        "eu-aggregated" => {
            base["issuerCode"] = json!("TESTEU");
            base["serial"] = json!(rand_string(&mut rng, 9, ALNUM));
            base["facilityCode"] = json!(format!("TESTEU{:03}", rand_int(&mut rng, 1, 999)));
            base["stampDate"] = json!(days_from_now_iso(-rand_int(&mut rng, 0, 400)));
            base["stampHour"] = json!(format!("{:02}", rand_int(&mut rng, 0, 23)));
        }
        "raw" => {
            base["text"] = json!(format!(
                "EXCISE-TEST-{:010}",
                rand_int(&mut rng, 1, 999_999_999)
            ));
        }
        _ => {}
    }
    base
}

/* ------------------------------------------------------------------ *
 * Independent ground truth
 * ------------------------------------------------------------------ */

fn push_expected(fields: &mut Vec<Value>, id: &str, label: &str, value: Option<String>) {
    let Some(value) = value else { return };
    if value.is_empty() {
        return;
    }
    fields.push(json!({"id": id, "label": label, "value": value}));
}

/// Builds the expected scan fields from the inputs (not from `parse`).
pub fn expected_fields(profile_id: &str, values: &Value, _layout: &Value) -> Value {
    let mut fields: Vec<Value> = Vec::new();
    match profile_id {
        "synthetic" => {
            for spec in synthetic_fields() {
                push_expected(
                    &mut fields,
                    spec.id,
                    spec.label,
                    get_opt_str(values, spec.id),
                );
            }
            let mut custom: Vec<String> = values
                .as_object()
                .map(|obj| obj.keys().filter(|k| is_custom_key(k)).cloned().collect())
                .unwrap_or_default();
            custom.sort();
            for key in custom {
                push_expected(&mut fields, &key, "Custom field", get_opt_str(values, &key));
            }
        }
        "gs1" => {
            for row in gs1_rows(values) {
                let title = gs1_ai_lookup(row.ai).map(|e| e.title).unwrap_or("");
                push_expected(
                    &mut fields,
                    &format!("AI{}", row.ai),
                    &format!("AI ({}) {title}", row.ai),
                    Some(row.value),
                );
            }
        }
        "gs1dl" => {
            let host = get_opt_str(values, "host").unwrap_or_else(|| "https://id.gs1.org".into());
            push_expected(&mut fields, "host", "Resolver host", Some(host));
            for (id, ai, is_date) in [
                ("gtin", "01", false),
                ("lot", "10", false),
                ("serial", "21", false),
                ("tpc", "235", false),
                ("expiryDate", "17", true),
                ("productionDate", "11", true),
            ] {
                let value = get_str(values, id);
                if value.is_empty() {
                    continue;
                }
                let value = if is_date {
                    iso_to_gs1_date(&value)
                } else {
                    value
                };
                push_expected(
                    &mut fields,
                    &format!("AI{ai}"),
                    &format!("AI ({ai})"),
                    Some(value),
                );
            }
        }
        "eu-unit" | "eu-aggregated" => {
            let is_unit = profile_id == "eu-unit";
            let date = iso_to_date(&get_str(values, "stampDate"));
            let stamp = date
                .map(|d| to_yymmddhh(d, get_number(values, "stampHour").unwrap_or(0.0) as u32))
                .unwrap_or_default();
            push_expected(
                &mut fields,
                "issuerCode",
                "ID issuer code",
                get_opt_str(values, "issuerCode"),
            );
            push_expected(
                &mut fields,
                "serial",
                "Serial number",
                get_opt_str(values, "serial"),
            );
            if is_unit {
                push_expected(
                    &mut fields,
                    "productCode",
                    "Product code",
                    get_opt_str(values, "productCode"),
                );
            } else {
                push_expected(
                    &mut fields,
                    "facilityCode",
                    "Facility code",
                    get_opt_str(values, "facilityCode"),
                );
            }
            push_expected(
                &mut fields,
                "timestamp",
                "Timestamp (YYMMDDhh, UTC)",
                Some(stamp),
            );
        }
        "raw" => {
            push_expected(
                &mut fields,
                "text",
                "Raw payload",
                get_opt_str(values, "text"),
            );
        }
        _ => {}
    }
    Value::Array(fields)
}

/* ------------------------------------------------------------------ *
 * Public profile helpers used by the generic payload facade
 * ------------------------------------------------------------------ */

/// Builds the profile payload and returns the builder object
/// `{ ok, profile, builder: { payload, encoderText, displayPayload, hri, digitalLink, timestamp }, authenticationStatus }`.
pub fn build(profile: &str, fields: &Value) -> Result<Value, String> {
    let id = profile.trim().to_ascii_lowercase();
    let Some(def) = find_profile(&id) else {
        return Err(format!("Unknown tax-stamp profile: {profile}"));
    };
    if !def.generator {
        return Err("This profile cannot be generated.".into());
    }
    let built = build_built(&id, fields)?;
    Ok(json!({
        "ok": true,
        "profile": id,
        "builder": {
            "payload": built.payload,
            "encoderText": built.encoder_text,
            "displayPayload": built.payload.replace(FNC1, SEP),
            "hri": built.hri,
            "digitalLink": built.digital_link,
            "timestamp": built.timestamp,
        },
        "authenticationStatus": "not_verified",
    }))
}

/// Builds and returns the canonical payload string for a profile.
pub fn payload(profile: &str, fields: &Value) -> Result<String, String> {
    let built = build(profile, fields)?;
    built["builder"]["payload"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| "Profile did not produce a payload".to_string())
}

/// Encodes a profile with the default symbology and no render overrides.
pub fn encode_default(profile: &str, values: &Value) -> Value {
    let id = profile.trim().to_ascii_lowercase();
    let sym = default_symbology(&id).unwrap_or_default();
    encode(&id, values, &sym, &json!({}))
}

/// Returns the profile identifiers that can generate payloads.
pub fn generator_profiles() -> Vec<&'static str> {
    profile_defs()
        .into_iter()
        .filter(|p| p.generator)
        .map(|p| p.id)
        .collect()
}

/// Returns the default encoder symbology id for a profile.
pub fn default_symbology_id(profile_id: &str) -> Option<String> {
    default_symbology(profile_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_and_dates_validate_leap_years() {
        assert!(read_yymmddhh("26023014").is_none());
        assert!(read_yymmddhh("26022914").is_none());
        assert!(read_yymmddhh("28022914").is_some());
        assert!(read_yymmddhh("26120324").is_none());
        assert!(read_yymmddhh("26120323").is_some());
        assert_eq!(iso_to_gs1_date("2028-11-30"), "281130");
        assert_eq!(today_iso().len(), 10);
    }
}
