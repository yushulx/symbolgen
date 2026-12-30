//! VIN (ISO 3779 / FMVSS 115) validation, check digit calculation and parsing.

use serde_json::{json, Value};

pub const VIN_WEIGHTS: [u32; 17] = [8, 7, 6, 5, 4, 3, 2, 10, 0, 9, 8, 7, 6, 5, 4, 3, 2];
pub const MODEL_YEAR_CODES: &str = "ABCDEFGHJKLMNPRSTVWXY123456789";
pub const VIN_ALPHABET: &str = "ABCDEFGHJKLMNPRSTUVWXYZ0123456789";

/// Transliteration value of a VIN character for the check-digit calculation.
pub fn vin_char_value(c: char) -> Option<u32> {
    match c {
        '0'..='9' => Some(c as u32 - '0' as u32),
        'A' => Some(1),
        'B' => Some(2),
        'C' => Some(3),
        'D' => Some(4),
        'E' => Some(5),
        'F' => Some(6),
        'G' => Some(7),
        'H' => Some(8),
        'J' => Some(1),
        'K' => Some(2),
        'L' => Some(3),
        'M' => Some(4),
        'N' => Some(5),
        'P' => Some(7),
        'R' => Some(9),
        'S' => Some(2),
        'T' => Some(3),
        'U' => Some(4),
        'V' => Some(5),
        'W' => Some(6),
        'X' => Some(7),
        'Y' => Some(8),
        'Z' => Some(9),
        _ => None,
    }
}

/// Computes the FMVSS 115 / North American check digit (position 9) for a 17-character VIN.
pub fn check_digit(vin: &str) -> Option<char> {
    let chars: Vec<char> = vin.chars().collect();
    if chars.len() != 17 {
        return None;
    }
    let mut sum = 0u32;
    for (i, &c) in chars.iter().enumerate() {
        let v = vin_char_value(c)?;
        sum += v * VIN_WEIGHTS[i];
    }
    let rem = sum % 11;
    Some(if rem == 10 {
        'X'
    } else {
        char::from_digit(rem, 10)?
    })
}

/// Model-year candidates (30-year cycle) for a position-10 year code.
pub fn model_year_candidates(code: char) -> Option<[u32; 2]> {
    let idx = MODEL_YEAR_CODES.find(code)? as u32;
    Some([1980 + idx, 2010 + idx])
}

/// Returns the SAE country/region description for a WMI.
pub fn wmi_region(wmi: &str) -> Option<&'static str> {
    let first = wmi.chars().next()?;
    let region = match first {
        '1' | '4' | '5' => "United States",
        '2' => "Canada",
        '3' => "Mexico",
        '6' => "Australia",
        '7' => "New Zealand",
        '8' => "South America (Argentina, Chile, Peru, Venezuela)",
        '9' => "Brazil",
        'J' => "Japan",
        'K' => "South Korea",
        'L' => "China",
        'M' => "India",
        'N' => "Turkey, Iran",
        'P' => "Philippines",
        'R' => "Taiwan, China",
        'S' => "United Kingdom",
        'T' => "Switzerland, Czech Republic",
        'V' => "France, Spain",
        'W' => "Germany",
        'X' => "Russia",
        'Y' => "Sweden, Finland",
        'Z' => "Italy",
        'A' => "Africa (South Africa, Ghana, ...)",
        'B' => "Africa (Angola, Kenya, ...)",
        'C' => "Africa (Tanzania, ...)",
        'D' => "Africa (Egypt, ...)",
        'E' => "Ethiopia, Mozambique",
        'F' => "Ghana, Nigeria",
        'G' => "DR Congo, Madagascar",
        'H' => "Uganda, Tanzania",
        _ => return None,
    };
    Some(region)
}

/// Normalizes a scanned VIN barcode value (17 chars, or 18-20 with frame/import padding).
pub fn normalize_from_barcode(raw: &str) -> Result<String, String> {
    let text: String = raw
        .to_uppercase()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .collect();
    match text.chars().count() {
        17 => Ok(text),
        18 => Ok(text.chars().skip(1).collect()),
        19 => Ok(text.chars().skip(1).take(17).collect()),
        20 => Ok(text.chars().skip(2).take(17).collect()),
        n => Err(format!(
            "A VIN barcode decodes to 17 characters (or 18-20 with frame/prefix characters) - got {n}."
        )),
    }
}

/// Analyzes a 17-character VIN under the `"na"` (FMVSS 115) or `"eu"` (ISO 3779) standard.
pub fn analyze(vin: &str, standard: &str) -> Value {
    let up = vin.trim().to_uppercase();
    let chars: Vec<char> = up.chars().collect();
    if chars.len() != 17 {
        return json!({
            "ok": false,
            "standard": standard,
            "vin": Value::Null,
            "errors": [format!("A VIN is exactly 17 characters from A-Z and 0-9 - got {}.", chars.len())]
        });
    }
    if let Some(bad_pos) = chars.iter().position(|c| matches!(c, 'I' | 'O' | 'Q')) {
        return json!({
            "ok": false,
            "standard": standard,
            "vin": Value::Null,
            "errors": [format!("The letters I, O and Q are never used in a VIN - found position {} ({}).", bad_pos + 1, chars[bad_pos])]
        });
    }
    if let Some((bad_pos, bad_ch)) = chars
        .iter()
        .enumerate()
        .find(|(_, c)| vin_char_value(**c).is_none())
    {
        return json!({
            "ok": false,
            "standard": standard,
            "vin": Value::Null,
            "errors": [format!("Invalid VIN character at position {} ({})", bad_pos + 1, bad_ch)]
        });
    }
    let expected = check_digit(&up).unwrap();
    let actual = chars[8];
    let check_verified = actual == expected;
    let wmi: String = chars[0..3].iter().collect();
    let vds: String = chars[3..9].iter().collect();
    let serial: String = chars[11..17].iter().collect();
    let mut notes: Vec<String> = Vec::new();
    if standard == "eu" {
        notes.push(
            "Europe (ISO 3779) has no check digit rule - position 9 is shown but not judged."
                .into(),
        );
    } else if !check_verified {
        notes.push(format!(
            "Position 9 is \"{actual}\", but the North American check-digit rule expects \"{expected}\"."
        ));
    }
    if standard == "na" && !chars[12..17].iter().all(|c| c.is_ascii_digit()) {
        notes
            .push("The North American rule requires the last five characters to be digits.".into());
    }
    json!({
        "ok": true,
        "standard": standard,
        "vin": up,
        "wmi": wmi,
        "region": wmi_region(&wmi),
        "vds": vds,
        "checkChar": actual.to_string(),
        "checkExpected": expected.to_string(),
        "checkVerified": check_verified,
        "modelYears": model_year_candidates(chars[9]),
        "plant": chars[10].to_string(),
        "serial": serial,
        "lastFiveNumeric": chars[12..17].iter().all(|c| c.is_ascii_digit()),
        "notes": notes,
        "errors": []
    })
}

/// Builds a VIN from fields `{ wmi, vds, year, plant, serial, standard }`, computing the check digit for NA.
pub fn build(fields: &Value) -> Result<String, String> {
    let get = |k: &str| {
        fields
            .get(k)
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_uppercase()
    };
    let standard = fields
        .get("standard")
        .and_then(|v| v.as_str())
        .unwrap_or("na");
    let mut wmi = get("wmi");
    if wmi.is_empty() {
        wmi = get("wmiPrefix");
    }
    if wmi.len() != 3 {
        return Err("wmi must be exactly 3 characters".into());
    }
    let vds = get("vds");
    if vds.len() != 5 {
        return Err("vds must be exactly 5 characters".into());
    }
    let year = get("year");
    let year_char = if year.len() == 1 {
        year.chars().next().unwrap()
    } else if let Ok(y) = year.parse::<u32>() {
        let code = ((y % 30) as usize).min(MODEL_YEAR_CODES.len() - 1);
        MODEL_YEAR_CODES.chars().nth(code).unwrap()
    } else {
        return Err("year must be a year code character or a 4-digit year".into());
    };
    let plant = get("plant");
    if plant.len() != 1 {
        return Err("plant must be exactly 1 character".into());
    }
    let serial = get("serial");
    if serial.len() != 6 || !serial.chars().all(|c| c.is_ascii_digit()) {
        return Err("serial must be six digits".into());
    }
    let prefix: String = format!("{wmi}{vds}0{year_char}{plant}{serial}");
    if prefix
        .chars()
        .any(|c| vin_char_value(c).is_none() || matches!(c, 'I' | 'O' | 'Q'))
    {
        return Err("VIN contains invalid characters (I, O, Q are not allowed)".into());
    }
    let check = if standard == "eu" {
        fields
            .get("position9")
            .and_then(|v| v.as_str())
            .unwrap_or("X")
            .to_uppercase()
    } else {
        check_digit(&prefix).unwrap().to_string()
    };
    Ok(format!("{wmi}{vds}{check}{year_char}{plant}{serial}"))
}

/// Generates a deterministic random valid VIN using a simple LCG seeded by `seed`.
pub fn random_vin(seed: u64, standard: &str) -> Value {
    let wmis = [
        ("1HG", "Honda - United States"),
        ("JTD", "Toyota - Japan"),
        ("WVW", "Volkswagen - Germany"),
        ("1FT", "Ford - United States"),
        ("WBA", "BMW - Germany"),
        ("5YJ", "Tesla - United States"),
        ("2T1", "Toyota - Canada"),
        ("LVS", "Ford - China"),
        ("KNA", "Kia - South Korea"),
        ("3VW", "Volkswagen - Mexico"),
    ];
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> usize {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) as usize
        }
    }
    let mut rng = Lcg(seed.wrapping_add(0x9E3779B97F4A7C15));
    let pick = wmis[rng.next() % wmis.len()];
    let alphabet: Vec<char> = VIN_ALPHABET.chars().collect();
    let mut vds = String::new();
    for _ in 0..5 {
        let idx = rng.next() % alphabet.len();
        vds.push(alphabet[idx]);
    }
    let year_idx = rng.next() % MODEL_YEAR_CODES.len();
    let year = MODEL_YEAR_CODES.chars().nth(year_idx).unwrap();
    let plant_alphabet = "ABCDEFGHJKLMNPRSTVWXYZ";
    let plant_idx = rng.next() % plant_alphabet.len();
    let plant = plant_alphabet.chars().nth(plant_idx).unwrap();
    let mut serial = String::new();
    for _ in 0..6 {
        serial.push(char::from(b'0' + (rng.next() % 10) as u8));
    }
    let na = standard != "eu";
    let placeholder = format!("{}{}0{}{}{}", pick.0, vds, year, plant, serial);
    let pos9 = if na {
        check_digit(&placeholder).unwrap().to_string()
    } else if rng.next() % 2 == 0 {
        "X".to_string()
    } else {
        let idx = rng.next() % alphabet.len();
        alphabet[idx].to_string()
    };
    let vin = format!("{}{}{}{}{}{}", pick.0, vds, pos9, year, plant, serial);
    json!({ "vin": vin, "wmiNote": pick.1, "standard": if na { "na" } else { "eu" } })
}
