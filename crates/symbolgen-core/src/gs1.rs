//! GS1 Application Identifier (AI) element-string parsing and FNC1 separator rules.

use crate::error::{EncodeError, EncodeResult};

/// One parsed GS1 Application Identifier element (`(AI)` plus its value).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gs1Element {
    pub ai: String,
    pub value: String,
}

/// Two-digit AI prefixes whose elements have fixed length and therefore never
/// require a trailing FNC1 separator before the next element.
/// Mirrors GS1 General Specifications fixed-length rules used by BWIPP `gs1process`.
pub fn is_fixed_length_prefix(ai: &str) -> bool {
    let p: String = ai.chars().take(2).collect();
    matches!(
        p.as_str(),
        "00" | "01"
            | "02"
            | "03"
            | "04"
            | "11"
            | "12"
            | "13"
            | "14"
            | "15"
            | "16"
            | "17"
            | "18"
            | "19"
            | "20"
            | "31"
            | "32"
            | "33"
            | "34"
            | "35"
            | "36"
            | "41"
    )
}

/// Parses a bracketed GS1 element string such as `(01)09506000134352(10)ABC` into elements.
/// Also accepts strings already separated by ASCII GS (`0x1D`) characters.
pub fn parse_ai_elements(input: &str) -> EncodeResult<Vec<Gs1Element>> {
    let s = input.trim();
    if s.is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    if !s.starts_with('(') {
        // Raw element string separated by ASCII GS (29) or `]` prefixes.
        let mut out = Vec::new();
        for chunk in s.split('\u{1d}') {
            let c = chunk.trim_start_matches(']');
            if c.is_empty() {
                continue;
            }
            // Heuristic raw parse for digit-prefix AIs (2, 3, or 4 digit AI).
            if c.len() < 3 || !c.bytes().all(|b| b.is_ascii_digit() || b == 0x1d) && c.len() < 5 {
                return Err(EncodeError::payload(
                    "gs1",
                    format!("cannot parse unbracketed GS1 segment {c:?}; use (AI)value syntax"),
                ));
            }
            // Prefer 4-digit AI prefixes if they are known 3xxx/8xxx/9xxx, else 2-digit.
            let ai_len = if c.len() >= 5
                && (c.starts_with('3') || c.starts_with('8') || c.starts_with('9'))
            {
                if c.as_bytes().get(2).is_some_and(|b| b.is_ascii_digit()) && c.starts_with("30")
                    || c.starts_with("37")
                    || c.starts_with("39")
                {
                    2
                } else {
                    4
                }
            } else {
                2
            };
            out.push(Gs1Element {
                ai: c[..ai_len].to_string(),
                value: c[ai_len..].to_string(),
            });
        }
        return Ok(out);
    }

    let chars: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut out: Vec<Gs1Element> = Vec::new();
    while i < chars.len() {
        while i < chars.len() && chars[i].is_whitespace() {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        if chars[i] != '(' {
            return Err(EncodeError::payload(
                "gs1",
                format!("expected '(' starting an AI at character {i} in {input:?}"),
            ));
        }
        i += 1;
        let start = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        let ai_len = i - start;
        if !(2..=4).contains(&ai_len) || i >= chars.len() || chars[i] != ')' {
            return Err(EncodeError::payload(
                "gs1",
                format!("malformed application identifier near character {start} in {input:?}"),
            ));
        }
        let ai: String = chars[start..i].iter().collect();
        i += 1; // skip ')'
        let val_start = i;
        while i < chars.len() {
            if chars[i] == '(' {
                // Lookahead: only treat as the next AI if it is '(', 2..=4 digits, ')'.
                let mut j = i + 1;
                while j < chars.len() && chars[j].is_ascii_digit() {
                    j += 1;
                }
                let digits = j - (i + 1);
                if (2..=4).contains(&digits) && j < chars.len() && chars[j] == ')' {
                    break;
                }
            }
            i += 1;
        }
        let value: String = chars[val_start..i].iter().collect();
        out.push(Gs1Element { ai, value });
    }
    if out.is_empty() {
        return Err(EncodeError::payload("gs1", "no AI elements parsed"));
    }
    Ok(out)
}

/// Returns `(element_index_needs_fnc1_after, ...)` flags for each element except trailing requirement.
pub fn separator_flags(elements: &[Gs1Element]) -> Vec<bool> {
    let n = elements.len();
    elements
        .iter()
        .enumerate()
        .map(|(i, el)| i + 1 < n && !is_fixed_length_prefix(&el.ai))
        .collect()
}

/// Builds the bracketed HRI string from parsed elements.
pub fn to_hri(elements: &[Gs1Element]) -> String {
    let mut s = String::new();
    for el in elements {
        s.push('(');
        s.push_str(&el.ai);
        s.push(')');
        s.push_str(&el.value);
    }
    s
}

/// Builds a byte stream with ASCII GS (`0x1D`) at FNC1 separator positions (useful for verification and QR byte mode).
pub fn to_gs_separated_bytes(elements: &[Gs1Element]) -> Vec<u8> {
    let flags = separator_flags(elements);
    let mut out = Vec::new();
    for (i, el) in elements.iter().enumerate() {
        out.extend_from_slice(el.ai.as_bytes());
        out.extend_from_slice(el.value.as_bytes());
        if flags[i] {
            out.push(0x1d);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bracketed_ai_and_separators() {
        let els = parse_ai_elements("(01)09506000134352(10)L2601A(17)281130").unwrap();
        assert_eq!(els.len(), 3);
        assert_eq!(els[0].ai, "01");
        // AI 01 is fixed-length so no separator needed after it; AI 10 is variable-length and not last so FNC1 required.
        let flags = separator_flags(&els);
        assert_eq!(flags, vec![false, true, false]);
        assert_eq!(to_hri(&els), "(01)09506000134352(10)L2601A(17)281130");
    }
}
