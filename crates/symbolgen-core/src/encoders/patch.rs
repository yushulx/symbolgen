//! TWAIN / Kodak PATCH code encoder (document separator patch codes).
//!
//! A PATCH code is a fixed-width linear mark made of four bars separated by three narrow
//! spaces. Each bar is either wide (0.20 in) or narrow (0.08 in), giving six valid patterns:
//! Patch 1 (WWNN), Patch 2 (WNNW), Patch 3 (WNWN), Patch 4 / Toggle (NWWN), Patch 6 (NNWW)
//! and Patch T / Transfer (NWNW).

use crate::error::{EncodeError, EncodeResult};
use crate::model::{
    EncodeOptions, Geometry, Segment, SegmentGroup, SegmentRole, Symbol, SymbolMeta, SymbologyId,
};

/// Module width: 0.04 in (the pattern is 20 modules = 0.80 in wide).
const NARROW: u16 = 2; // 0.08 in
const WIDE: u16 = 5; // 0.20 in
const SPACE: u16 = 2; // 0.08 in

struct PatchPattern {
    label: &'static str,
    bars: [u16; 4],
}

fn resolve_pattern(text: &str) -> EncodeResult<PatchPattern> {
    let key: String = text
        .chars()
        .filter(|c| !matches!(c, ' ' | '-' | '_'))
        .collect::<String>()
        .to_ascii_uppercase();
    let pattern = match key.as_str() {
        "1" | "PATCH1" | "WWNN" | "1100" => PatchPattern {
            label: "Patch 1",
            bars: [WIDE, WIDE, NARROW, NARROW],
        },
        "2" | "PATCH2" | "WNNW" | "1001" => PatchPattern {
            label: "Patch 2",
            bars: [WIDE, NARROW, NARROW, WIDE],
        },
        "3" | "PATCH3" | "WNWN" | "1010" => PatchPattern {
            label: "Patch 3",
            bars: [WIDE, NARROW, WIDE, NARROW],
        },
        "4" | "PATCH4" | "TOGGLE" | "PATCH4TOGGLE" | "NWWN" | "0110" => PatchPattern {
            label: "Patch 4",
            bars: [NARROW, WIDE, WIDE, NARROW],
        },
        "6" | "PATCH6" | "NNWW" | "0011" => PatchPattern {
            label: "Patch 6",
            bars: [NARROW, NARROW, WIDE, WIDE],
        },
        "T" | "PATCHT" | "TRANSFER" | "TRANSFERPATCH" | "NWNW" | "0101" => PatchPattern {
            label: "Patch T",
            bars: [NARROW, WIDE, NARROW, WIDE],
        },
        _ => {
            return Err(EncodeError::payload(
                "patch",
                "Patch code requires 1, 2, 3, 4, 6, T or its 4-bit pattern (for example 1100)",
            ));
        }
    };
    Ok(pattern)
}

/// Encodes a TWAIN PATCH code (Patch 1, 2, 3, 4, 6 or T) into a linear symbol.
pub fn encode_patch_code(text: &str, _opts: &EncodeOptions) -> EncodeResult<Symbol> {
    if text.trim().is_empty() {
        return Err(EncodeError::EmptyInput);
    }
    let pattern = resolve_pattern(text)?;
    let runs = vec![
        pattern.bars[0],
        SPACE,
        pattern.bars[1],
        SPACE,
        pattern.bars[2],
        SPACE,
        pattern.bars[3],
    ];
    let segments = pattern
        .bars
        .iter()
        .enumerate()
        .map(|(i, &width)| Segment {
            id: format!("bar-{}", i + 1),
            label: if width == WIDE {
                "Wide bar"
            } else {
                "Narrow bar"
            }
            .to_string(),
            role: SegmentRole::Data,
            group: SegmentGroup::Data,
            runs: vec![i * 2],
            cells: Vec::new(),
            text: None,
        })
        .collect();
    Ok(Symbol {
        symbology: SymbologyId::Patch,
        geometry: Geometry::Linear {
            runs,
            bar_heights: Vec::new(),
        },
        segments,
        codewords: None,
        meta: SymbolMeta {
            symbology: SymbologyId::Patch,
            version: None,
            ec_level: None,
            mask: None,
            rows: None,
            columns: None,
            eci: None,
            symbology_identifier: SymbologyId::Patch.symbology_identifier().to_string(),
            hri: pattern.label.to_string(),
            quiet_zone: SymbologyId::Patch.default_quiet_zone(),
        },
    })
}
