//! HIBCC (Health Industry Bar Code) primary data payload profile.
//!
//! Builds the HIBCC primary data string `+LIC(4) + PCN + check` where the
//! check character is the mod-43 sum (starting at 41) over the Code 39
//! alphabet `0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-. $/+%`. Matches BWIPP
//! `hibccode128` / `hibccode39` output (`+A123BJC5D6E71G` style).

use serde_json::{json, Value};

const HB_CHARS: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-. $/+%";

fn char_value(c: char) -> Option<usize> {
    HB_CHARS.chars().position(|x| x == c)
}

/// Computes the HIBCC mod-43 check character (Code 39 alphabet, sum offset 41).
pub fn check_char(data: &str) -> Result<char, String> {
    let mut sum: usize = 41;
    for ch in data.chars() {
        let value =
            char_value(ch).ok_or_else(|| format!("Character '{ch}' is not valid in HIBCC data"))?;
        sum += value;
    }
    let index = sum % 43;
    HB_CHARS
        .chars()
        .nth(index)
        .ok_or_else(|| "HIBCC check character index out of range".into())
}

fn text(fields: &Value, keys: &[&str]) -> String {
    for key in keys {
        if let Some(value) = fields.get(*key).and_then(Value::as_str) {
            if !value.is_empty() {
                return value.trim().to_ascii_uppercase();
            }
        }
    }
    String::new()
}

/// Builds the HIBCC primary barcode data string (`+` + LIC + PCN + check).
pub fn build(fields: &Value) -> Result<String, String> {
    let lic = text(fields, &["lic", "labelerId", "labelerIdentificationCode"]);
    if lic.chars().count() != 4 {
        return Err(format!(
            "HIBCC lic must be the 4-character Labeler Identification Code, got \"{lic}\""
        ));
    }
    if let Some(bad) = lic.chars().find(|c| char_value(*c).is_none()) {
        return Err(format!(
            "HIBCC lic contains invalid character '{bad}' (allowed: 0-9 A-Z - . space $ / + %)"
        ));
    }
    let pcn = text(
        fields,
        &["productNumber", "pcn", "productCode", "catalogNumber"],
    );
    if pcn.is_empty() {
        return Err("HIBCC requires productNumber (product/catalog number)".into());
    }
    let pcn_chars = pcn.chars().count();
    if pcn_chars > 18 {
        return Err(format!(
            "HIBCC productNumber is limited to 18 characters, got {pcn_chars}"
        ));
    }
    if let Some(bad) = pcn.chars().find(|c| char_value(*c).is_none()) {
        return Err(format!(
            "HIBCC productNumber contains invalid character '{bad}' (allowed: 0-9 A-Z - . space $ / + %)"
        ));
    }
    let data_id = fields
        .get("dataIdentifier")
        .and_then(Value::as_str)
        .unwrap_or("+");
    if data_id != "+" {
        return Err(format!(
            "HIBCC primary data identifier must be '+', got \"{data_id}\""
        ));
    }
    let body = format!("{lic}{pcn}");
    let check = check_char(&body)?;
    let provided = text(fields, &["checkCharacter", "checkDigit"]);
    if !provided.is_empty() {
        let mut chars = provided.chars();
        let given = chars.next().unwrap_or(' ');
        if chars.next().is_some() || given != check {
            return Err(format!(
                "HIBCC checkCharacter is '{given}', expected '{check}'"
            ));
        }
    }
    Ok(format!("+{body}{check}"))
}

/// Parses HIBCC barcode data into structured fields with check verdicts.
pub fn parse(raw: &str) -> Value {
    let trimmed = raw.trim().trim_matches('*');
    let data = trimmed.trim_start_matches('+').to_ascii_uppercase();
    let mut errors = Vec::new();
    if !trimmed.starts_with('+') {
        errors.push("HIBCC primary data should start with the '+' data identifier".to_string());
    }
    let chars: Vec<char> = data.chars().collect();
    if chars.len() < 6 {
        return json!({
            "ok": false,
            "raw": data,
            "errors": ["HIBCC data is shorter than LIC (4) + product (1) + check (1)"],
        });
    }
    if let Some(bad) = chars.iter().find(|c| char_value(**c).is_none()) {
        errors.push(format!("Invalid HIBCC character '{bad}'"));
    }
    let lic: String = chars[..4].iter().collect();
    let pcn: String = chars[4..chars.len() - 1].iter().collect();
    let given: char = *chars.last().unwrap_or(&' ');
    let expected = check_char(&data[..data.len() - given.len_utf8()]).unwrap_or('?');
    let check_valid = expected == given;
    if !check_valid {
        errors.push(format!(
            "HIBCC check character is '{given}', expected '{expected}'"
        ));
    }
    let product_len = pcn.chars().count();
    if product_len > 18 {
        errors.push(format!(
            "HIBCC product number is {product_len} characters; maximum is 18"
        ));
    }
    json!({
        "profile": "hibcc",
        "ok": errors.is_empty(),
        "raw": format!("+{data}"),
        "dataIdentifier": "+",
        "lic": lic,
        "productNumber": pcn,
        "checkCharacter": given.to_string(),
        "expectedCheckCharacter": expected.to_string(),
        "checkValid": check_valid,
        "errors": errors,
    })
}

/// Validates HIBCC fields.
pub fn validate_fields(fields: &Value) -> Vec<String> {
    match build(fields) {
        Ok(_) => Vec::new(),
        Err(e) => vec![e],
    }
}

/// Independent expected fields for a HIBCC input.
pub fn expected_fields(fields: &Value) -> Value {
    match build(fields) {
        Ok(data) => {
            let core = &data[1..];
            let lic = core.chars().take(4).collect::<String>();
            let check = core
                .chars()
                .last()
                .map(|c| c.to_string())
                .unwrap_or_default();
            let pcn: String = core
                .chars()
                .skip(4)
                .take(core.chars().count().saturating_sub(5))
                .collect();
            json!({
                "profile": "hibcc",
                "lic": lic,
                "productNumber": pcn,
                "checkCharacter": check,
                "barcodeData": data,
            })
        }
        Err(e) => json!({"profile": "hibcc", "errors": [e]}),
    }
}
