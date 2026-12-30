//! ICAO Doc 9303 Machine Readable Zone (MRZ) builder and parser for TD1, TD2, TD3, MRVA and MRVB.

use serde_json::{json, Map, Value};

/// MRZ 7-3-1 check digit calculation.
pub fn check_digit(data: &str) -> char {
    let weights = [7u32, 3, 1];
    let mut total = 0u32;
    for (i, c) in data.chars().enumerate() {
        let up = c.to_ascii_uppercase();
        let v = match up {
            '0'..='9' => up as u32 - '0' as u32,
            'A'..='Z' => up as u32 - 'A' as u32 + 10,
            _ => 0,
        };
        total += v * weights[i % 3];
    }
    char::from_digit(total % 10, 10).unwrap_or('0')
}

/// Basic ICAO Doc 9303 Part 3 Latin transliteration for common diacritics and Cyrillic.
fn transliterate_char(c: char) -> Option<&'static str> {
    Some(match c {
        'A'..='Z' | '0'..='9' | '<' => return None,
        'a'..='z' => return None,
        'Ä' | 'À' | 'Á' | 'Â' | 'Ã' | 'Å' | 'Ā' => "A",
        'ä' | 'à' | 'á' | 'â' | 'ã' | 'å' | 'ā' => "A",
        'Æ' => "AE",
        'æ' => "AE",
        'Ç' | 'Ć' | 'Č' => "C",
        'ç' | 'ć' | 'č' => "C",
        'Ð' | 'Ď' | 'Đ' => "D",
        'ð' | 'ď' | 'đ' => "D",
        'É' | 'È' | 'Ê' | 'Ë' | 'Ē' | 'Ė' | 'Ę' | 'Ě' => "E",
        'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => "E",
        'Ğ' => "G",
        'ğ' => "G",
        'Í' | 'Ì' | 'Î' | 'Ï' | 'Ī' | 'Į' | 'İ' => "I",
        'í' | 'ì' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => "I",
        'Ł' => "L",
        'ł' => "L",
        'Ñ' | 'Ń' | 'Ň' => "N",
        'ñ' | 'ń' | 'ň' => "N",
        'Ö' | 'Ò' | 'Ó' | 'Ô' | 'Õ' | 'Ø' | 'Ō' | 'Ő' => "OE",
        'ö' | 'ò' | 'ó' | 'ô' | 'õ' | 'ø' | 'ō' | 'ő' => "OE",
        'Œ' => "OE",
        'œ' => "OE",
        'Ř' => "R",
        'ř' => "R",
        'Ś' | 'Š' | 'Ş' => "S",
        'ś' | 'š' | 'ş' => "S",
        'ß' => "SS",
        'Ť' | 'Ţ' => "T",
        'ť' | 'ţ' => "T",
        'Ü' | 'Ù' | 'Ú' | 'Û' | 'Ū' | 'Ů' | 'Ű' => "UE",
        'ü' | 'ù' | 'ú' | 'û' | 'ū' | 'ů' | 'ű' => "UE",
        'Ý' => "Y",
        'ý' => "Y",
        'Ź' | 'Ż' | 'Ž' => "Z",
        'ź' | 'ż' | 'ž' => "Z",
        'Þ' => "TH",
        'þ' => "TH",
        // Cyrillic (Russian/Ukrainian/Belarusian/Bulgarian/Serbian basics)
        'А' | 'а' => "A",
        'Б' | 'б' => "B",
        'В' | 'в' => "V",
        'Г' | 'г' => "G",
        'Д' | 'д' => "D",
        'Е' | 'е' => "E",
        'Ё' | 'ё' => "E",
        'Ж' | 'ж' => "ZH",
        'З' | 'з' => "Z",
        'И' | 'и' => "I",
        'Й' | 'й' => "I",
        'К' | 'к' => "K",
        'Л' | 'л' => "L",
        'М' | 'м' => "M",
        'Н' | 'н' => "N",
        'О' | 'о' => "O",
        'П' | 'п' => "P",
        'Р' | 'р' => "R",
        'С' | 'с' => "S",
        'Т' | 'т' => "T",
        'У' | 'у' => "U",
        'Ф' | 'ф' => "F",
        'Х' | 'х' => "KH",
        'Ц' | 'ц' => "TS",
        'Ч' | 'ч' => "CH",
        'Ш' | 'ш' => "SH",
        'Щ' | 'щ' => "SHCH",
        'Ъ' | 'ъ' => "IE",
        'Ы' | 'ы' => "Y",
        'Ь' | 'ь' => "",
        'Э' | 'э' => "E",
        'Ю' | 'ю' => "IU",
        'Я' | 'я' => "IA",
        'Є' | 'є' => "IE",
        'І' | 'і' => "I",
        'Ї' | 'ї' => "YI",
        'Ґ' | 'ґ' => "G",
        _ => return None,
    })
}

/// Transliterates a name into MRZ-legal characters, returning warnings for unmapped characters.
pub fn sanitize_mrz_field(input: &str) -> (String, Vec<String>) {
    let mut out = String::new();
    let mut warnings: Vec<String> = Vec::new();
    for c in input.chars() {
        match c {
            'A'..='Z' | '0'..='9' | '<' => out.push(c),
            ' ' | '-' | '/' | '\'' | '.' | ',' => out.push('<'),
            'a'..='z' => out.push(c.to_ascii_uppercase()),
            _ => {
                if let Some(t) = transliterate_char(c) {
                    out.push_str(t);
                } else {
                    warnings.push(format!(
                        "Character '{c}' cannot be transliterated to MRZ and was replaced by '<'"
                    ));
                    out.push('<');
                }
            }
        }
    }
    (out, warnings)
}

pub fn normalize_country(code: &str) -> String {
    let up = code.trim().to_uppercase();
    match up.as_str() {
        "DEU" => "D".into(),
        "GBR" => "GBR".into(),
        _ => up,
    }
}

fn pad(s: &str, len: usize) -> String {
    let mut v: Vec<char> = s.chars().collect();
    while v.len() < len {
        v.push('<');
    }
    v.truncate(len);
    v.into_iter().collect()
}

fn format_names(s: &str) -> String {
    let (sanitized, _) = sanitize_mrz_field(s);
    sanitized.replace(' ', "<").trim_matches('<').to_string()
}

fn field_str(fields: &Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(v) = fields.get(*k) {
            if let Some(s) = v.as_str() {
                return s.to_string();
            }
        }
    }
    String::new()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MrzFormat {
    Td1,
    Td2,
    Td3,
    Mrva,
    Mrvb,
}

impl MrzFormat {
    pub fn parse(s: &str) -> Option<Self> {
        match s
            .trim()
            .to_ascii_uppercase()
            .replace(['-', '_', ' '], "")
            .as_str()
        {
            "TD1" | "ID1" => Some(Self::Td1),
            "TD2" | "ID2" => Some(Self::Td2),
            "TD3" | "PASSPORT" | "ID3" => Some(Self::Td3),
            "MRVA" | "MRV-A" | "VISA" => Some(Self::Mrva),
            "MRVB" | "MRV-B" => Some(Self::Mrvb),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Td1 => "TD1",
            Self::Td2 => "TD2",
            Self::Td3 => "TD3",
            Self::Mrva => "MRVA",
            Self::Mrvb => "MRVB",
        }
    }
    fn line_lengths(self) -> &'static [usize] {
        match self {
            Self::Td1 => &[30, 30, 30],
            Self::Td2 | Self::Mrvb => &[36, 36],
            Self::Td3 | Self::Mrva => &[44, 44],
        }
    }
}

#[allow(dead_code)]
fn strip_mrz(s: &str) -> String {
    let (v, _) = sanitize_mrz_field(s);
    v
}

/// Builds an MRZ document from a JSON fields object.
pub fn build(fields: &Value) -> Result<Value, String> {
    let fmt_name = field_str(fields, &["format", "documentFormat", "type"]);
    let format = if fmt_name.is_empty() {
        MrzFormat::Td3
    } else {
        MrzFormat::parse(&fmt_name).ok_or_else(|| format!("Unknown MRZ format: {fmt_name}"))?
    };
    let mut warnings: Vec<String> = Vec::new();

    let mut sanitize = |raw: &str, label: &str| -> String {
        let (s, w) = sanitize_mrz_field(raw);
        for msg in w {
            warnings.push(format!("{label}: {msg}"));
        }
        s
    };
    let surname = format_names(&sanitize(
        &field_str(fields, &["surname", "lastName", "familyName"]),
        "surname",
    ));
    let given = format_names(&sanitize(
        &field_str(fields, &["givenNames", "given_names", "firstName"]),
        "givenNames",
    ));
    let doc_num_raw = sanitize(
        &field_str(fields, &["documentNumber", "document_number", "number"]),
        "documentNumber",
    );
    let doc_num = pad(&doc_num_raw, 9);
    let issuing_raw = field_str(
        fields,
        &["issuingState", "issuing_state", "countryCode", "country"],
    );
    let issuing = pad(&normalize_country(&issuing_raw), 3);
    let nationality_raw = field_str(fields, &["nationality", "nationalityCode"]);
    let nationality = pad(
        &normalize_country(if nationality_raw.is_empty() {
            &issuing_raw
        } else {
            &nationality_raw
        }),
        3,
    );
    let birth = pad(
        &field_str(fields, &["birthDate", "birth_date", "dateOfBirth"]),
        6,
    );
    let expiry = pad(
        &field_str(fields, &["expiryDate", "expiry_date", "dateOfExpiry"]),
        6,
    );
    let sex = {
        let s = field_str(fields, &["sex", "gender"]).to_uppercase();
        if s.is_empty() {
            "<".to_string()
        } else {
            pad(&s, 1)
        }
    };
    let doc_type_default = match format {
        MrzFormat::Td1 | MrzFormat::Td2 => "I",
        MrzFormat::Mrva | MrzFormat::Mrvb => "V",
        MrzFormat::Td3 => "P",
    };
    let doc_type = {
        let s = field_str(fields, &["documentType", "document_type", "docType"]);
        if s.is_empty() {
            doc_type_default.to_string()
        } else {
            sanitize(&s, "documentType")
        }
    };
    let doc_type = pad(&doc_type, 2);
    let names = format!("{surname}<<{given}");
    let inject = field_str(fields, &["injectError", "inject_error"]);

    let mut check_digits = Map::new();

    let lines: Vec<String> = match format {
        MrzFormat::Td3 | MrzFormat::Mrva => {
            let line1 = format!("{doc_type}{issuing}{}", pad(&names, 39));
            let doc_chk = check_digit(&doc_num);
            let birth_chk = check_digit(&birth);
            let expiry_chk = check_digit(&expiry);
            let opt_len = if format == MrzFormat::Td3 { 14 } else { 16 };
            let optional = pad(
                &sanitize(
                    &field_str(fields, &["optionalData", "optional_data"]),
                    "optionalData",
                ),
                opt_len,
            );
            let mut line2 = format!(
                "{doc_num}{doc_chk}{nationality}{birth}{birth_chk}{sex}{expiry}{expiry_chk}{optional}"
            );
            check_digits.insert("documentNumber".into(), json!(doc_chk.to_string()));
            check_digits.insert("birthDate".into(), json!(birth_chk.to_string()));
            check_digits.insert("expiryDate".into(), json!(expiry_chk.to_string()));
            if format == MrzFormat::Td3 {
                let opt_chk = check_digit(&optional);
                let composite_data = format!(
                    "{doc_num}{doc_chk}{birth}{birth_chk}{expiry}{expiry_chk}{optional}{opt_chk}"
                );
                let composite = check_digit(&composite_data);
                check_digits.insert("optionalData".into(), json!(opt_chk.to_string()));
                check_digits.insert("composite".into(), json!(composite.to_string()));
                let mut composite = composite;
                let doc_chk2 = check_digit(&doc_num);
                let birth_chk2 = birth_chk;
                let expiry_chk2 = expiry_chk;
                match inject.as_str() {
                    "documentNumberCheck" => {
                        let bad = wrong_digit(doc_chk2);
                        check_digits.insert("documentNumber".into(), json!(bad.to_string()));
                        return finalize(format, vec![line1, format!("{doc_num}{bad}{nationality}{birth}{birth_chk2}{sex}{expiry}{expiry_chk2}{optional}{opt_chk}{composite}")], &check_digits, warnings, fields);
                    }
                    "birthDateCheck" => {
                        let bad = wrong_digit(birth_chk2);
                        check_digits.insert("birthDate".into(), json!(bad.to_string()));
                        return finalize(format, vec![line1, format!("{doc_num}{doc_chk2}{nationality}{birth}{bad}{sex}{expiry}{expiry_chk2}{optional}{opt_chk}{composite}")], &check_digits, warnings, fields);
                    }
                    "expiryDateCheck" => {
                        let bad = wrong_digit(expiry_chk2);
                        check_digits.insert("expiryDate".into(), json!(bad.to_string()));
                        return finalize(format, vec![line1, format!("{doc_num}{doc_chk2}{nationality}{birth}{birth_chk2}{sex}{expiry}{bad}{optional}{opt_chk}{composite}")], &check_digits, warnings, fields);
                    }
                    "composite" => {
                        composite = wrong_digit(composite);
                        check_digits.insert("composite".into(), json!(composite.to_string()));
                    }
                    "documentNumberChar" => {
                        let mut chars: Vec<char> = doc_num.chars().collect();
                        chars[0] = if chars[0] == 'A' { 'B' } else { 'A' };
                        let bad_doc: String = chars.into_iter().collect();
                        return finalize(format, vec![line1, format!("{bad_doc}{doc_chk2}{nationality}{birth}{birth_chk2}{sex}{expiry}{expiry_chk2}{optional}{opt_chk}{composite}")], &check_digits, warnings, fields);
                    }
                    _ => {}
                }
                line2 = format!(
                    "{doc_num}{doc_chk2}{nationality}{birth}{birth_chk2}{sex}{expiry}{expiry_chk2}{optional}{opt_chk}{composite}"
                );
            } else if !inject.is_empty() {
                // MRVA has no composite digit; inject single field check digit errors.
                if inject == "documentNumberCheck" {
                    let bad = wrong_digit(doc_chk);
                    check_digits.insert("documentNumber".into(), json!(bad.to_string()));
                    line2.replace_range(9..10, &bad.to_string());
                }
            }
            vec![line1, line2]
        }
        MrzFormat::Td2 | MrzFormat::Mrvb => {
            let line1 = format!("{doc_type}{issuing}{}", pad(&names, 31));
            let doc_chk = check_digit(&doc_num);
            let birth_chk = check_digit(&birth);
            let expiry_chk = check_digit(&expiry);
            let opt_len = if format == MrzFormat::Td2 { 7 } else { 8 };
            let optional = pad(
                &sanitize(
                    &field_str(fields, &["optionalData", "optional_data"]),
                    "optionalData",
                ),
                opt_len,
            );
            check_digits.insert("documentNumber".into(), json!(doc_chk.to_string()));
            check_digits.insert("birthDate".into(), json!(birth_chk.to_string()));
            check_digits.insert("expiryDate".into(), json!(expiry_chk.to_string()));
            let line2 = if format == MrzFormat::Td2 {
                let composite_data =
                    format!("{doc_num}{doc_chk}{birth}{birth_chk}{expiry}{expiry_chk}{optional}");
                let composite = check_digit(&composite_data);
                check_digits.insert("composite".into(), json!(composite.to_string()));
                format!("{doc_num}{doc_chk}{nationality}{birth}{birth_chk}{sex}{expiry}{expiry_chk}{optional}{composite}")
            } else {
                format!("{doc_num}{doc_chk}{nationality}{birth}{birth_chk}{sex}{expiry}{expiry_chk}{optional}")
            };
            vec![line1, line2]
        }
        MrzFormat::Td1 => {
            let doc_chk = check_digit(&doc_num);
            let optional1 = pad(
                &sanitize(
                    &field_str(fields, &["optionalData1", "optional_data1"]),
                    "optionalData1",
                ),
                15,
            );
            let optional2 = pad(
                &sanitize(
                    &field_str(fields, &["optionalData2", "optional_data2"]),
                    "optionalData2",
                ),
                11,
            );
            let line1 = format!("{doc_type}{issuing}{doc_num}{doc_chk}{optional1}");
            let birth_chk = check_digit(&birth);
            let expiry_chk = check_digit(&expiry);
            let composite_data = format!(
                "{doc_num}{doc_chk}{optional1}{birth}{birth_chk}{expiry}{expiry_chk}{optional2}"
            );
            let composite = check_digit(&composite_data);
            check_digits.insert("documentNumber".into(), json!(doc_chk.to_string()));
            check_digits.insert("birthDate".into(), json!(birth_chk.to_string()));
            check_digits.insert("expiryDate".into(), json!(expiry_chk.to_string()));
            check_digits.insert("composite".into(), json!(composite.to_string()));
            let line2 = format!(
                "{birth}{birth_chk}{sex}{expiry}{expiry_chk}{nationality}{optional2}{composite}"
            );
            let line3 = pad(&names, 30);
            vec![line1, line2, line3]
        }
    };
    finalize(format, lines, &check_digits, warnings, fields)
}

fn wrong_digit(orig: char) -> char {
    let d = orig.to_digit(10).unwrap_or(0);
    char::from_digit((d + 1) % 10, 10).unwrap_or('0')
}

fn finalize(
    format: MrzFormat,
    lines: Vec<String>,
    check_digits: &Map<String, Value>,
    warnings: Vec<String>,
    fields: &Value,
) -> Result<Value, String> {
    for (line, &expected) in lines.iter().zip(format.line_lengths().iter()) {
        if line.chars().count() != expected {
            return Err(format!(
                "Internal MRZ line length mismatch: got {}, expected {expected}",
                line.chars().count()
            ));
        }
    }
    let text = lines.join("\n");
    let parsed = parse_text(&text);
    let mut normalized = fields.clone();
    if let Some(obj) = normalized.as_object_mut() {
        obj.insert("format".into(), json!(format.label()));
        obj.insert("mrzText".into(), json!(text));
    }
    Ok(json!({
        "ok": true,
        "format": format.label(),
        "lines": lines,
        "text": text,
        "checkDigits": check_digits,
        "warnings": warnings,
        "fields": normalized,
        "parsed": parsed
    }))
}

/// Parses raw MRZ text (newlines or single string) into structured fields and check verdicts.
pub fn parse_text(raw: &str) -> Value {
    let cleaned = raw.replace("\r", "");
    let lines: Vec<&str> = cleaned
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .collect();
    if lines.is_empty() {
        return json!({"format": null, "fields": {}, "checks": {}, "errors": ["No MRZ lines found."]});
    }
    let format = match (lines.len(), lines[0].chars().count()) {
        (3, 30) => Some(MrzFormat::Td1),
        (2, 36) => {
            if lines[0].starts_with('V') {
                Some(MrzFormat::Mrvb)
            } else {
                Some(MrzFormat::Td2)
            }
        }
        (2, 44) => {
            let first = lines[0].chars().next().unwrap_or(' ');
            if first == 'V' {
                Some(MrzFormat::Mrva)
            } else {
                Some(MrzFormat::Td3)
            }
        }
        _ => None,
    };
    let Some(fmt) = format else {
        return json!({
            "format": null,
            "fields": {},
            "checks": {},
            "errors": [format!("Unrecognized MRZ layout: {} line(s) of lengths {:?}", lines.len(), lines.iter().map(|l| l.chars().count()).collect::<Vec<_>>())]
        });
    };
    let chars = |line: &str| -> Vec<char> { line.chars().collect() };
    let sub = |line: &str, start: usize, end: usize| -> String {
        let c = chars(line);
        c.into_iter().skip(start).take(end - start).collect()
    };
    let mut fields = Map::new();
    let mut checks = Map::new();
    let mut errors: Vec<String> = Vec::new();
    let mut set_check = |checks: &mut Map<String, Value>, name: &str, ok: bool| {
        checks.insert(name.into(), json!(ok));
        if !ok {
            errors.push(format!("{name} check digit mismatch"));
        }
    };
    match fmt {
        MrzFormat::Td1 => {
            let l1 = lines[0];
            let l2 = lines[1];
            let l3 = lines[2];
            fields.insert(
                "documentType".into(),
                json!(sub(l1, 0, 2).trim_end_matches('<').to_string()),
            );
            fields.insert("issuingState".into(), json!(sub(l1, 2, 5)));
            let doc_num = sub(l1, 5, 14);
            fields.insert(
                "documentNumber".into(),
                json!(doc_num.trim_end_matches('<').to_string()),
            );
            fields.insert(
                "optionalData1".into(),
                json!(sub(l1, 15, 30).trim_end_matches('<').to_string()),
            );
            let birth = sub(l2, 0, 6);
            let birth_chk = sub(l2, 6, 7);
            let expiry = sub(l2, 8, 14);
            let expiry_chk = sub(l2, 14, 15);
            fields.insert("birthDate".into(), json!(birth));
            fields.insert("sex".into(), json!(sub(l2, 7, 8)));
            fields.insert("expiryDate".into(), json!(expiry));
            fields.insert("nationality".into(), json!(sub(l2, 15, 18)));
            fields.insert(
                "optionalData2".into(),
                json!(sub(l2, 18, 29).trim_end_matches('<').to_string()),
            );
            set_check(
                &mut checks,
                "documentNumber",
                check_digit(&doc_num).to_string() == sub(l1, 14, 15),
            );
            set_check(
                &mut checks,
                "birthDate",
                check_digit(&birth).to_string() == birth_chk,
            );
            set_check(
                &mut checks,
                "expiryDate",
                check_digit(&expiry).to_string() == expiry_chk,
            );
            let composite_data = format!(
                "{doc_num}{}{}{birth}{birth_chk}{expiry}{expiry_chk}{}",
                sub(l1, 14, 15),
                sub(l1, 15, 30),
                sub(l2, 18, 29)
            );
            set_check(
                &mut checks,
                "composite",
                check_digit(&composite_data).to_string() == sub(l2, 29, 30),
            );
            let (surname, given) = split_names(&sub(l3, 0, 30));
            fields.insert("surname".into(), json!(surname));
            fields.insert("givenNames".into(), json!(given));
        }
        MrzFormat::Td2 | MrzFormat::Mrvb | MrzFormat::Td3 | MrzFormat::Mrva => {
            let l1 = lines[0];
            let l2 = lines[1];
            fields.insert(
                "documentType".into(),
                json!(sub(l1, 0, 2).trim_end_matches('<').to_string()),
            );
            fields.insert("issuingState".into(), json!(sub(l1, 2, 5)));
            let names_len = if l1.chars().count() == 36 { 31 } else { 39 };
            let (surname, given) = split_names(&sub(l1, 5, 5 + names_len));
            fields.insert("surname".into(), json!(surname));
            fields.insert("givenNames".into(), json!(given));
            let doc_num = sub(l2, 0, 9);
            let doc_chk = sub(l2, 9, 10);
            fields.insert(
                "documentNumber".into(),
                json!(doc_num.trim_end_matches('<').to_string()),
            );
            fields.insert("nationality".into(), json!(sub(l2, 10, 13)));
            let birth = sub(l2, 13, 19);
            let birth_chk = sub(l2, 19, 20);
            fields.insert("birthDate".into(), json!(birth));
            fields.insert("sex".into(), json!(sub(l2, 20, 21)));
            let expiry = sub(l2, 21, 27);
            let expiry_chk = sub(l2, 27, 28);
            fields.insert("expiryDate".into(), json!(expiry));
            set_check(
                &mut checks,
                "documentNumber",
                check_digit(&doc_num).to_string() == doc_chk,
            );
            set_check(
                &mut checks,
                "birthDate",
                check_digit(&birth).to_string() == birth_chk,
            );
            set_check(
                &mut checks,
                "expiryDate",
                check_digit(&expiry).to_string() == expiry_chk,
            );
            match fmt {
                MrzFormat::Td3 => {
                    let optional = sub(l2, 28, 42);
                    let opt_chk = sub(l2, 42, 43);
                    fields.insert(
                        "optionalData".into(),
                        json!(optional.trim_end_matches('<').to_string()),
                    );
                    set_check(
                        &mut checks,
                        "optionalData",
                        check_digit(&optional).to_string() == opt_chk,
                    );
                    let composite_data = format!("{doc_num}{doc_chk}{birth}{birth_chk}{expiry}{expiry_chk}{optional}{opt_chk}");
                    set_check(
                        &mut checks,
                        "composite",
                        check_digit(&composite_data).to_string() == sub(l2, 43, 44),
                    );
                }
                MrzFormat::Mrva => {
                    fields.insert(
                        "optionalData".into(),
                        json!(sub(l2, 28, 44).trim_end_matches('<').to_string()),
                    );
                }
                MrzFormat::Td2 => {
                    let optional = sub(l2, 28, 35);
                    fields.insert(
                        "optionalData".into(),
                        json!(optional.trim_end_matches('<').to_string()),
                    );
                    let composite_data = format!(
                        "{doc_num}{doc_chk}{birth}{birth_chk}{expiry}{expiry_chk}{optional}"
                    );
                    set_check(
                        &mut checks,
                        "composite",
                        check_digit(&composite_data).to_string() == sub(l2, 35, 36),
                    );
                }
                MrzFormat::Mrvb => {
                    fields.insert(
                        "optionalData".into(),
                        json!(sub(l2, 28, 36).trim_end_matches('<').to_string()),
                    );
                }
                _ => {}
            }
        }
    }
    let all_checks_valid = checks.values().all(|v| v.as_bool().unwrap_or(false));
    json!({
        "format": fmt.label(),
        "fields": Value::Object(fields),
        "checks": Value::Object(checks),
        "allChecksValid": all_checks_valid,
        "errors": errors
    })
}

fn split_names(field: &str) -> (String, String) {
    let trimmed = field.trim_end_matches('<');
    let mut parts = trimmed.splitn(2, "<<");
    let surname = parts
        .next()
        .unwrap_or("")
        .replace('<', " ")
        .trim()
        .to_string();
    let given = parts
        .next()
        .unwrap_or("")
        .replace('<', " ")
        .trim()
        .to_string();
    (surname, given)
}

/// Summarizes expected scanner fields for ground-truth tables.
pub fn expected_fields(fields: &Value) -> Value {
    let format = field_str(fields, &["format"]);
    let fmt = if format.is_empty() {
        MrzFormat::Td3
    } else {
        MrzFormat::parse(&format).unwrap_or(MrzFormat::Td3)
    };
    let text = if let Ok(built) = build(fields) {
        built
            .get("text")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    } else {
        String::new()
    };
    json!({
        "format": fmt.label(),
        "text": text,
        "fields": {
            "documentNumber": field_str(fields, &["documentNumber", "document_number"]),
            "surname": field_str(fields, &["surname"]).to_uppercase(),
            "givenNames": field_str(fields, &["givenNames", "given_names"]).to_uppercase(),
            "nationality": normalize_country(&field_str(fields, &["nationality"])),
            "birthDate": field_str(fields, &["birthDate", "birth_date"]),
            "sex": field_str(fields, &["sex"]),
            "expiryDate": field_str(fields, &["expiryDate", "expiry_date"])
        }
    })
}
