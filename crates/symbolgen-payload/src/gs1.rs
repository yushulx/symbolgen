//! GS1 Application Identifier element-string parsing, validation, fixes and Digital Link conversion.

use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Charset {
    Numeric,
    Alnum,
    Cset82,
    Date,
}

#[derive(Debug, Clone, Copy)]
pub struct AiSpec {
    pub ai: &'static str,
    pub title: &'static str,
    pub fixed: Option<usize>,
    pub max: usize,
    pub charset: Charset,
    pub check_digit: bool,
}

// Common GS1 Application Identifiers (subset of the full spec covering retail, logistics and healthcare).
pub const AI_TABLE: &[AiSpec] = &[
    AiSpec {
        ai: "00",
        title: "SSCC",
        fixed: Some(18),
        max: 18,
        charset: Charset::Numeric,
        check_digit: true,
    },
    AiSpec {
        ai: "01",
        title: "GTIN",
        fixed: Some(14),
        max: 14,
        charset: Charset::Numeric,
        check_digit: true,
    },
    AiSpec {
        ai: "02",
        title: "CONTENT",
        fixed: Some(14),
        max: 14,
        charset: Charset::Numeric,
        check_digit: true,
    },
    AiSpec {
        ai: "10",
        title: "BATCH/LOT",
        fixed: None,
        max: 20,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "11",
        title: "PRODUCTION DATE",
        fixed: Some(6),
        max: 6,
        charset: Charset::Date,
        check_digit: false,
    },
    AiSpec {
        ai: "12",
        title: "DUE DATE",
        fixed: Some(6),
        max: 6,
        charset: Charset::Date,
        check_digit: false,
    },
    AiSpec {
        ai: "13",
        title: "PACKAGING DATE",
        fixed: Some(6),
        max: 6,
        charset: Charset::Date,
        check_digit: false,
    },
    AiSpec {
        ai: "15",
        title: "BEST BEFORE DATE",
        fixed: Some(6),
        max: 6,
        charset: Charset::Date,
        check_digit: false,
    },
    AiSpec {
        ai: "16",
        title: "SELL BY DATE",
        fixed: Some(6),
        max: 6,
        charset: Charset::Date,
        check_digit: false,
    },
    AiSpec {
        ai: "17",
        title: "EXPIRATION DATE",
        fixed: Some(6),
        max: 6,
        charset: Charset::Date,
        check_digit: false,
    },
    AiSpec {
        ai: "20",
        title: "VARIANT",
        fixed: Some(2),
        max: 2,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "21",
        title: "SERIAL",
        fixed: None,
        max: 20,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "22",
        title: "CPV",
        fixed: None,
        max: 20,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "30",
        title: "COUNT",
        fixed: None,
        max: 8,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "37",
        title: "COUNT OF TRADE ITEMS",
        fixed: None,
        max: 8,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "90",
        title: "INTERNAL",
        fixed: None,
        max: 30,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "240",
        title: "ADDITIONAL ID",
        fixed: None,
        max: 30,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "241",
        title: "CUST. PART NO.",
        fixed: None,
        max: 30,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "242",
        title: "MTO VARIANT",
        fixed: None,
        max: 6,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "243",
        title: "PCN",
        fixed: None,
        max: 20,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "250",
        title: "SECONDARY SERIAL",
        fixed: None,
        max: 30,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "251",
        title: "REFERENCE TO SOURCE",
        fixed: None,
        max: 30,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "253",
        title: "GDTI",
        fixed: None,
        max: 30,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "254",
        title: "GLN EXTENSION",
        fixed: None,
        max: 20,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "255",
        title: "GCN",
        fixed: None,
        max: 25,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "3900",
        title: "AMOUNT PAYABLE",
        fixed: None,
        max: 15,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "3910",
        title: "AMOUNT PAYABLE ISO",
        fixed: None,
        max: 18,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "3920",
        title: "PRICE",
        fixed: None,
        max: 15,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "3930",
        title: "PRICE ISO",
        fixed: None,
        max: 18,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "400",
        title: "ORDER NUMBER",
        fixed: None,
        max: 30,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "401",
        title: "GINC",
        fixed: None,
        max: 30,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "402",
        title: "GSIN",
        fixed: Some(17),
        max: 17,
        charset: Charset::Numeric,
        check_digit: true,
    },
    AiSpec {
        ai: "403",
        title: "ROUTE",
        fixed: None,
        max: 30,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "410",
        title: "SHIP TO LOC",
        fixed: Some(13),
        max: 13,
        charset: Charset::Numeric,
        check_digit: true,
    },
    AiSpec {
        ai: "411",
        title: "BILL TO LOC",
        fixed: Some(13),
        max: 13,
        charset: Charset::Numeric,
        check_digit: true,
    },
    AiSpec {
        ai: "412",
        title: "PURCHASE FROM",
        fixed: Some(13),
        max: 13,
        charset: Charset::Numeric,
        check_digit: true,
    },
    AiSpec {
        ai: "413",
        title: "SHIP FOR LOC",
        fixed: Some(13),
        max: 13,
        charset: Charset::Numeric,
        check_digit: true,
    },
    AiSpec {
        ai: "414",
        title: "LOC NO",
        fixed: Some(13),
        max: 13,
        charset: Charset::Numeric,
        check_digit: true,
    },
    AiSpec {
        ai: "415",
        title: "PAY TO",
        fixed: Some(13),
        max: 13,
        charset: Charset::Numeric,
        check_digit: true,
    },
    AiSpec {
        ai: "416",
        title: "PROD/SERV LOC",
        fixed: Some(13),
        max: 13,
        charset: Charset::Numeric,
        check_digit: true,
    },
    AiSpec {
        ai: "417",
        title: "PARTY",
        fixed: Some(13),
        max: 13,
        charset: Charset::Numeric,
        check_digit: true,
    },
    AiSpec {
        ai: "420",
        title: "SHIP TO POST",
        fixed: None,
        max: 20,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "421",
        title: "SHIP TO POST ISO",
        fixed: None,
        max: 15,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "422",
        title: "ORIGIN",
        fixed: Some(3),
        max: 3,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "7001",
        title: "NSN",
        fixed: Some(13),
        max: 13,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "7003",
        title: "EXPIRY TIME",
        fixed: Some(10),
        max: 10,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "8003",
        title: "GRAI",
        fixed: None,
        max: 30,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "8004",
        title: "GIAI",
        fixed: None,
        max: 30,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "8005",
        title: "PRICE PER UNIT",
        fixed: Some(6),
        max: 6,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "8006",
        title: "ITIP",
        fixed: Some(18),
        max: 18,
        charset: Charset::Numeric,
        check_digit: true,
    },
    AiSpec {
        ai: "8008",
        title: "PROD TIME",
        fixed: None,
        max: 12,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "8010",
        title: "CPID",
        fixed: None,
        max: 30,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "8018",
        title: "GSRN",
        fixed: Some(18),
        max: 18,
        charset: Charset::Numeric,
        check_digit: true,
    },
    AiSpec {
        ai: "8019",
        title: "SRIN",
        fixed: None,
        max: 10,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "8020",
        title: "HRN",
        fixed: None,
        max: 25,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "8100",
        title: "INTERNAL EXT",
        fixed: Some(6),
        max: 6,
        charset: Charset::Numeric,
        check_digit: false,
    },
    AiSpec {
        ai: "8110",
        title: "COUPON CODE",
        fixed: None,
        max: 70,
        charset: Charset::Cset82,
        check_digit: false,
    },
    AiSpec {
        ai: "8200",
        title: "PRODUCT URL",
        fixed: None,
        max: 70,
        charset: Charset::Cset82,
        check_digit: false,
    },
];

/// Looks up an AI definition, including the 3N / 4N families (`390x`, `391x`, `392x`, `393x`, `394x`, `395x`, `91..99`).
pub fn lookup_ai(ai: &str) -> Option<AiSpec> {
    if let Some(spec) = AI_TABLE.iter().find(|s| s.ai == ai) {
        return Some(*spec);
    }
    let base: Option<AiSpec> = if ai.len() == 4
        && (ai.starts_with("390")
            || ai.starts_with("391")
            || ai.starts_with("392")
            || ai.starts_with("393"))
    {
        Some(AiSpec {
            ai: "3900",
            title: "MEASUREMENT",
            fixed: None,
            max: 18,
            charset: Charset::Numeric,
            check_digit: false,
        })
    } else if ai.len() == 4 && (ai.starts_with("394") || ai.starts_with("395")) {
        Some(AiSpec {
            ai: "3900",
            title: "PERCENTAGE",
            fixed: None,
            max: 18,
            charset: Charset::Numeric,
            check_digit: false,
        })
    } else if ai.len() == 4 && ai.starts_with("700") {
        Some(AiSpec {
            ai: "7001",
            title: "NHRN",
            fixed: None,
            max: 30,
            charset: Charset::Cset82,
            check_digit: false,
        })
    } else if ai.len() == 4 && ai.starts_with("710") {
        Some(AiSpec {
            ai: "710",
            title: "NHRN",
            fixed: None,
            max: 30,
            charset: Charset::Cset82,
            check_digit: false,
        })
    } else if ai.len() == 4 && ai.starts_with("71") {
        Some(AiSpec {
            ai: "710",
            title: "NHRN",
            fixed: None,
            max: 30,
            charset: Charset::Cset82,
            check_digit: false,
        })
    } else if ai.len() == 4 && ai.starts_with("72") {
        Some(AiSpec {
            ai: "710",
            title: "NHRN",
            fixed: None,
            max: 30,
            charset: Charset::Cset82,
            check_digit: false,
        })
    } else if ai.len() == 2 && ai.as_bytes()[0] == b'9' && ai.as_bytes()[1].is_ascii_digit() {
        Some(AiSpec {
            ai: "90",
            title: "INTERNAL",
            fixed: None,
            max: 90,
            charset: Charset::Cset82,
            check_digit: false,
        })
    } else {
        None
    };
    base.map(|b| AiSpec { ai: b.ai, ..b })
}

/// GS1 Mod-10 check digit (weight 3,1 from right).
pub fn check_digit(digits: &str) -> Option<char> {
    let mut sum = 0u32;
    let mut weight = 3u32;
    for c in digits.chars().rev() {
        let d = c.to_digit(10)?;
        sum += d * weight;
        weight = if weight == 3 { 1 } else { 3 };
    }
    char::from_digit((10 - (sum % 10)) % 10, 10)
}

/// Appends the GS1 Mod-10 check digit to a data string.
pub fn with_check_digit(data_without: &str) -> Option<String> {
    Some(format!("{data_without}{}", check_digit(data_without)?))
}

pub fn gtin_valid(gtin: &str) -> bool {
    if gtin.len() != 14 || !gtin.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let body = &gtin[..13];
    check_digit(body)
        .map(|c| c == gtin.chars().last().unwrap())
        .unwrap_or(false)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    pub ai: String,
    pub value: String,
}

impl Element {
    pub fn spec(&self) -> Option<AiSpec> {
        lookup_ai(&self.ai)
    }
    pub fn needs_separator(&self) -> bool {
        self.spec().map(|s| s.fixed.is_none()).unwrap_or(false)
    }
}

pub fn is_cset82(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(
            c,
            '!' | '"'
                | '%'
                | '&'
                | '\''
                | '('
                | ')'
                | '*'
                | '+'
                | ','
                | '-'
                | '.'
                | '/'
                | ':'
                | ';'
                | '<'
                | '='
                | '>'
                | '?'
                | '_'
        )
}

/// Parses bracketed `(AI)value` or GS-separated raw element strings.
pub fn parse_elements(input: &str) -> Result<Vec<Element>, String> {
    let s = input.trim();
    if s.is_empty() {
        return Err("Empty GS1 element string".into());
    }
    if s.starts_with('(') {
        let mut out = Vec::new();
        let chars: Vec<char> = s.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            if i >= chars.len() {
                break;
            }
            if chars[i] != '(' {
                return Err(format!("Expected '(' starting an AI at character {i}"));
            }
            i += 1;
            let start = i;
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let ai: String = chars[start..i].iter().collect();
            if !(2..=4).contains(&ai.len()) || i >= chars.len() || chars[i] != ')' {
                return Err(format!(
                    "Malformed application identifier near character {start}"
                ));
            }
            i += 1;
            let val_start = i;
            while i < chars.len() {
                if chars[i] == '(' {
                    let mut j = i + 1;
                    while j < chars.len() && chars[j].is_ascii_digit() {
                        j += 1;
                    }
                    if (2..=4).contains(&(j - (i + 1))) && j < chars.len() && chars[j] == ')' {
                        break;
                    }
                }
                i += 1;
            }
            let value: String = chars[val_start..i].iter().collect();
            out.push(Element {
                ai,
                value: value.replace('\u{1d}', ""),
            });
        }
        if out.is_empty() {
            return Err("No GS1 AI elements found".into());
        }
        return Ok(out);
    }
    // Raw element string separated by ASCII GS (0x1D); unknown separators make length ambiguous.
    let mut out = Vec::new();
    for chunk in s.split('\u{1d}') {
        let mut rest = chunk.trim_start_matches(']');
        while !rest.is_empty() {
            let ai_len = if rest.len() >= 4 {
                let cand4 = &rest[..4];
                let cand3 = &rest[..3];
                if lookup_ai(cand4).is_some() && !lookup_ai(&rest[..2]).is_some() {
                    4
                } else if rest.starts_with("240")
                    || rest.starts_with("241")
                    || rest.starts_with("242")
                    || rest.starts_with("243")
                    || rest.starts_with("250")
                    || rest.starts_with("251")
                    || rest.starts_with("253")
                    || rest.starts_with("254")
                    || rest.starts_with("255")
                    || rest.starts_with("400")
                    || rest.starts_with("401")
                    || rest.starts_with("402")
                    || rest.starts_with("403")
                    || rest.starts_with("700")
                    || rest.starts_with("800")
                    || rest.starts_with("801")
                    || rest.starts_with("802")
                    || rest.starts_with("810")
                    || rest.starts_with("811")
                    || rest.starts_with("820")
                {
                    if rest.starts_with("7001")
                        || rest.starts_with("7003")
                        || rest.starts_with("8003")
                        || rest.starts_with("8004")
                        || rest.starts_with("8005")
                        || rest.starts_with("8006")
                        || rest.starts_with("8008")
                        || rest.starts_with("8010")
                        || rest.starts_with("8018")
                        || rest.starts_with("8019")
                        || rest.starts_with("8020")
                        || rest.starts_with("8100")
                        || rest.starts_with("8110")
                        || rest.starts_with("8200")
                    {
                        4
                    } else {
                        3
                    }
                } else if lookup_ai(&rest[..2]).is_some() {
                    2
                } else if lookup_ai(cand3).is_some() {
                    let _ = cand3;
                    3
                } else {
                    2
                }
            } else if rest.len() >= 3 && lookup_ai(&rest[..3]).is_some() {
                3
            } else {
                2
            };
            if rest.len() < ai_len {
                return Err("Truncated GS1 AI".into());
            }
            let ai = &rest[..ai_len];
            let spec = lookup_ai(ai).ok_or_else(|| format!("Unknown GS1 AI: {ai}"))?;
            rest = &rest[ai_len..];
            let (value, remainder) = if let Some(fixed) = spec.fixed {
                if rest.len() < fixed {
                    return Err(format!("AI {ai} requires {fixed} characters"));
                }
                (&rest[..fixed], &rest[fixed..])
            } else {
                if let Some(pos) = rest.find('\u{1d}') {
                    (&rest[..pos], &rest[pos + 1..])
                } else {
                    (rest, "")
                }
            };
            out.push(Element {
                ai: ai.to_string(),
                value: value.to_string(),
            });
            rest = remainder;
        }
    }
    Ok(out)
}

/// Renders elements as bracketed HRI form `(AI)value...`.
pub fn to_hri(elements: &[Element]) -> String {
    let mut out = String::new();
    for el in elements {
        out.push('(');
        out.push_str(&el.ai);
        out.push(')');
        out.push_str(&el.value);
    }
    out
}

/// Renders elements as GS1 raw data with ASCII GS separators after variable-length elements.
pub fn to_fnc1_string(elements: &[Element]) -> String {
    let mut out = String::new();
    for (i, el) in elements.iter().enumerate() {
        out.push_str(&el.ai);
        out.push_str(&el.value);
        if i + 1 < elements.len() && el.needs_separator() {
            out.push('\u{1d}');
        }
    }
    out
}

/// Builds a GS1 element list from either `{ elements: [...] }` or common named fields.
pub fn elements_from_fields(fields: &Value) -> Result<Vec<Element>, String> {
    if let Some(arr) = fields.get("elements").and_then(|v| v.as_array()) {
        let mut out = Vec::new();
        for item in arr {
            let ai = item
                .get("ai")
                .and_then(|v| v.as_str())
                .ok_or("element requires string `ai`")?;
            let value = item
                .get("value")
                .map(|v| {
                    v.as_str()
                        .map(|s| s.to_string())
                        .unwrap_or_else(|| v.to_string())
                })
                .ok_or("element requires `value`")?;
            out.push(Element {
                ai: ai.to_string(),
                value,
            });
        }
        return Ok(out);
    }
    let mut out = Vec::new();
    let add = |out: &mut Vec<Element>, ai: &str, value: String| {
        if !value.is_empty() {
            out.push(Element {
                ai: ai.to_string(),
                value,
            });
        }
    };
    let s = |keys: &[&str]| -> String {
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
    };
    add(&mut out, "00", s(&["sscc"]));
    let gtin = s(&["gtin", "ai01"]);
    if !gtin.is_empty() {
        let g = if gtin.len() == 13 {
            with_check_digit(&gtin).unwrap_or(gtin.clone())
        } else {
            gtin
        };
        add(&mut out, "01", g);
    }
    add(&mut out, "11", s(&["productionDate", "prodDate"]));
    add(&mut out, "17", s(&["expiryDate", "expirationDate"]));
    add(&mut out, "15", s(&["bestBefore"]));
    add(&mut out, "10", s(&["lot", "batch", "lotNumber"]));
    add(&mut out, "21", s(&["serial", "serialNumber"]));
    add(&mut out, "20", s(&["variant"]));
    add(&mut out, "30", s(&["count"]));
    add(&mut out, "240", s(&["additionalId"]));
    add(&mut out, "400", s(&["orderNumber"]));
    add(&mut out, "90", s(&["internal"]));
    if out.is_empty() {
        return Err("No GS1 fields or elements supplied".into());
    }
    Ok(out)
}

/// Validates and optionally fixes a GS1 element list. Returns `(issues, fixed_elements)`.
pub fn validate_elements(elements: &[Element]) -> (Vec<Value>, Vec<Element>) {
    let mut issues: Vec<Value> = Vec::new();
    let mut fixed: Vec<Element> = Vec::new();
    for el in elements {
        let mut el2 = el.clone();
        match lookup_ai(&el.ai) {
            None => issues.push(json!({
                "code": "GS1_UNKNOWN_AI", "severity": "error", "field": el.ai,
                "message": format!("Unknown GS1 AI: {}", el.ai), "fix": Value::Null
            })),
            Some(spec) => {
                if let Some(fixed_len) = spec.fixed {
                    if el.value.chars().count() != fixed_len {
                        issues.push(json!({
                            "code": "GS1_FIXED_LENGTH", "severity": "error", "field": el.ai,
                            "message": format!("AI {} requires exactly {fixed_len} characters (got {})", el.ai, el.value.chars().count()),
                            "fix": Value::Null
                        }));
                    }
                } else if el.value.chars().count() > spec.max {
                    issues.push(json!({
                        "code": "GS1_VALUE_TOO_LONG", "severity": "error", "field": el.ai,
                        "message": format!("AI {} value is too long ({} > {})", el.ai, el.value.chars().count(), spec.max),
                        "fix": Value::Null
                    }));
                }
                match spec.charset {
                    Charset::Numeric | Charset::Date => {
                        if !el.value.chars().all(|c| c.is_ascii_digit()) {
                            issues.push(json!({
                                "code": "GS1_NON_NUMERIC", "severity": "error", "field": el.ai,
                                "message": format!("AI {} requires numeric characters", el.ai), "fix": Value::Null
                            }));
                        } else if spec.charset == Charset::Date {
                            let d = &el.value;
                            let month =
                                d.get(2..4).and_then(|m| m.parse::<u32>().ok()).unwrap_or(0);
                            let day = d.get(4..6).and_then(|m| m.parse::<u32>().ok()).unwrap_or(0);
                            if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
                                issues.push(json!({
                                    "code": "GS1_BAD_DATE", "severity": "error", "field": el.ai,
                                    "message": format!("AI {} value {} is not a valid YYMMDD date", el.ai, el.value), "fix": Value::Null
                                }));
                            }
                        }
                    }
                    Charset::Cset82 => {
                        if let Some(bad) = el.value.chars().find(|c| !is_cset82(*c)) {
                            issues.push(json!({
                                "code": "GS1_BAD_CSET82", "severity": "error", "field": el.ai,
                                "message": format!("AI {} contains invalid CSET 82 character '{}'", el.ai, bad), "fix": Value::Null
                            }));
                        }
                    }
                    Charset::Alnum => {}
                }
                if spec.check_digit && el.value.chars().all(|c| c.is_ascii_digit()) {
                    let len = el.value.len();
                    if len >= 2 {
                        let body = &el.value[..len - 1];
                        if let Some(expect) = check_digit(body) {
                            let actual = el.value.chars().last().unwrap();
                            if actual != expect {
                                let corrected = format!("{body}{expect}");
                                issues.push(json!({
                                    "code": "GS1_BAD_CHECK_DIGIT", "severity": "error", "field": el.ai,
                                    "message": format!("AI {} check digit is {actual}, expected {expect}", el.ai),
                                    "fix": { "action": "replaceValue", "ai": el.ai, "value": corrected }
                                }));
                                el2.value = corrected;
                            }
                        }
                    }
                }
            }
        }
        fixed.push(el2);
    }
    (issues, fixed)
}

fn percent_encode_uri_component(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Converts GS1 elements to a GS1 Digital Link URI.
pub fn to_digital_link(elements: &[Element], host: Option<&str>) -> Result<String, String> {
    if elements.is_empty() {
        return Err("No GS1 elements for Digital Link".into());
    }
    let primary = if elements[0].ai == "00" || elements[0].ai == "01" || elements[0].ai == "414" {
        &elements[0]
    } else {
        &elements[0]
    };
    let base = host.unwrap_or("https://id.gs1.org").trim_end_matches('/');
    let mut url = format!(
        "{base}/{}/{}",
        primary.ai,
        percent_encode_uri_component(&primary.value)
    );
    let mut query: Vec<String> = Vec::new();
    for el in elements.iter().skip(1) {
        if el.ai.len() == 2 && el.ai != "10" && el.ai != "21" {
            query.push(format!(
                "{}={}",
                percent_encode_uri_component(&el.ai),
                percent_encode_uri_component(&el.value)
            ));
        } else {
            url.push_str(&format!(
                "/{}/{}",
                percent_encode_uri_component(&el.ai),
                percent_encode_uri_component(&el.value)
            ));
        }
    }
    if !query.is_empty() {
        url.push('?');
        url.push_str(&query.join("&"));
    }
    Ok(url)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Converts a GS1 Digital Link URI into GS1 elements.
pub fn from_digital_link(uri: &str) -> Result<Vec<Element>, String> {
    let after_scheme = uri
        .split("://")
        .nth(1)
        .ok_or("Digital Link must be an absolute URI")?;
    let (host, rest) = after_scheme.split_once('/').unwrap_or((after_scheme, ""));
    let _ = host;
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < segs.len() {
        let ai = percent_decode(segs[i]);
        let value = percent_decode(segs[i + 1]);
        if lookup_ai(&ai).is_some() {
            out.push(Element { ai, value });
        }
        i += 2;
    }
    if !query.is_empty() {
        for pair in query.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                let ai = percent_decode(k);
                if lookup_ai(&ai).is_some() {
                    out.push(Element {
                        ai,
                        value: percent_decode(v),
                    });
                }
            }
        }
    }
    if out.is_empty() {
        return Err("No GS1 AIs found in Digital Link URI".into());
    }
    Ok(out)
}

/// Advanced GS1 Digital Link decomposition: base URL, primary key, path
/// qualifiers, GS1 AI query parameters (`?10=...`) and non-GS1 attributes
/// (`?linkType=gs1:pip`), plus malformed segments.
pub fn parse_digital_link_uri(uri: &str) -> Value {
    let Some((scheme, after_scheme)) = uri.split_once("://") else {
        return json!({"errors": ["Digital Link must be an absolute URI"], "primaryKey": Value::Null});
    };
    let (host, rest) = after_scheme.split_once('/').unwrap_or((after_scheme, ""));
    let base = format!("{scheme}://{host}");
    let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
    let segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let mut primary_key = Value::Null;
    let mut qualifiers: Vec<Value> = Vec::new();
    let mut unknown: Vec<Value> = Vec::new();
    let mut i = 0usize;
    while i < segs.len() {
        let key = percent_decode(segs[i]);
        let value = segs.get(i + 1).map(|v| percent_decode(v));
        let Some(value) = value else {
            unknown.push(json!({"key": key, "value": Value::Null, "where": "path", "reason": "missing value segment"}));
            break;
        };
        i += 2;
        match lookup_ai(&key) {
            Some(spec) => {
                let entry = json!({"ai": key, "title": spec.title, "value": value});
                if primary_key.is_null() {
                    primary_key = entry;
                } else {
                    qualifiers.push(entry);
                }
            }
            None => {
                unknown.push(json!({"key": key, "value": value, "where": "path", "reason": "not a GS1 Application Identifier"}));
            }
        }
    }
    let mut query_elements: Vec<Value> = Vec::new();
    let mut attributes: Vec<Value> = Vec::new();
    if !query.is_empty() {
        for pair in query.split('&') {
            if pair.is_empty() {
                continue;
            }
            match pair.split_once('=') {
                Some((k, v)) => {
                    let key = percent_decode(k);
                    let value = percent_decode(v);
                    match lookup_ai(&key) {
                        Some(spec) => query_elements.push(json!({"ai": key, "title": spec.title, "value": value})),
                        None => attributes.push(json!({"key": key, "value": value})),
                    }
                }
                None => unknown.push(json!({"key": percent_decode(pair), "value": Value::Null, "where": "query", "reason": "query item has no '=' separator"})),
            }
        }
    }
    let link_type = attributes
        .iter()
        .find(|a| a.get("key").and_then(Value::as_str) == Some("linkType"))
        .and_then(|a| a.get("value").cloned());
    json!({
        "baseUrl": base,
        "primaryKey": primary_key,
        "qualifiers": qualifiers,
        "queryElements": query_elements,
        "attributes": attributes,
        "linkType": link_type,
        "unknown": unknown,
        "hasQualifiers": !qualifiers.is_empty() || !query_elements.is_empty(),
    })
}

/// Parses and summarizes a GS1 element string.
pub fn parse(input: &str) -> Value {
    let is_dl = input.starts_with("http://") || input.starts_with("https://");
    let parsed = if is_dl {
        from_digital_link(input)
    } else {
        parse_elements(input)
    };
    match parsed {
        Ok(elements) => {
            let (issues, fixed) = validate_elements(&elements);
            let digital_link = if is_dl {
                parse_digital_link_uri(input)
            } else {
                Value::Null
            };
            json!({
                "inputKind": if is_dl { "digitalLink" } else { "elementString" },
                "elements": elements.iter().map(|e| json!({"ai": e.ai, "title": e.spec().map(|s| s.title), "value": e.value})).collect::<Vec<_>>(),
                "hri": to_hri(&elements),
                "fnc1": to_fnc1_string(&elements),
                "issues": issues,
                "normalized": fixed.iter().map(|e| json!({"ai": e.ai, "value": e.value})).collect::<Vec<_>>(),
                "digitalLink": digital_link
            })
        }
        Err(e) => {
            json!({ "elements": [], "issues": [{"code": "GS1_PARSE", "severity": "error", "message": e}], "errors": [e] })
        }
    }
}

/// Builds a Digital Link URI from fields.
pub fn digital_link_from_fields(fields: &Value) -> Result<String, String> {
    let elements = elements_from_fields(fields)?;
    let host = fields.get("host").and_then(|v| v.as_str());
    to_digital_link(&elements, host)
}

/// Summarizes fields for the generic validate API.
pub fn validate_fields(fields: &Value) -> Value {
    match elements_from_fields(fields) {
        Ok(elements) => {
            let (issues, fixed) = validate_elements(&elements);
            let ok = issues
                .iter()
                .all(|i| i.get("severity").and_then(|s| s.as_str()) != Some("error"));
            json!({
                "ok": ok,
                "issues": issues,
                "canonicalPayload": to_hri(&fixed),
                "normalizedFields": { "elements": fixed.iter().map(|e| json!({"ai": e.ai, "value": e.value})).collect::<Vec<_>>() }
            })
        }
        Err(e) => json!({
            "ok": false,
            "issues": [{"code": "GS1_FIELDS", "severity": "error", "message": e}],
            "canonicalPayload": Value::Null
        }),
    }
}

/// AI metadata listing for form generation.
pub fn list_ais() -> Value {
    Value::Array(
        AI_TABLE
            .iter()
            .map(|s| {
                json!({
                    "ai": s.ai,
                    "title": s.title,
                    "fixed": s.fixed,
                    "max": s.max,
                    "charset": match s.charset { Charset::Numeric => "N", Charset::Alnum => "AN", Charset::Cset82 => "X", Charset::Date => "date" },
                    "checkDigit": s.check_digit
                })
            })
            .collect(),
    )
}
