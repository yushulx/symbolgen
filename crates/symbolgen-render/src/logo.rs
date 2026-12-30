//! Logo embedding safety budget and occlusion validation for QR symbols.
//!
//! The budget is deliberately conservative: half of the nominal QR recovery
//! capacity for the selected error-correction level (L 3.5 %, M 7.5 %,
//! Q 12.5 %, H 15 % of the data modules). Function and header modules
//! (finders, separators, timing, alignment, dark module, format and version
//! information) must never be covered.

use serde::{Deserialize, Serialize};
use symbolgen_core::{SegmentGroup, Symbol, SymbologyId};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogoBudgetReport {
    pub ok: bool,
    pub ec_level: String,
    pub data_modules: usize,
    pub protected_modules: usize,
    pub covered_modules: usize,
    pub covered_percent: f64,
    pub budget_percent: f64,
    pub protected_overlap: usize,
    pub max_logo_modules: usize,
    pub recommendation: String,
}

/// Conservative logo coverage budget (percent of data modules) per QR EC level.
pub fn budget_percent_for_ec(ec_level: &str) -> f64 {
    match ec_level.to_ascii_uppercase().as_str() {
        "L" => 3.5,
        "M" => 7.5,
        "Q" => 12.5,
        "H" => 15.0,
        _ => 7.5,
    }
}

fn cell_in_rect(cell: [usize; 2], rect: (f64, f64, f64, f64)) -> bool {
    let (x, y, w, h) = rect;
    let cx = cell[1] as f64 + 0.5;
    let cy = cell[0] as f64 + 0.5;
    cx >= x && cx <= x + w && cy >= y && cy <= y + h
}

/// Evaluates whether a logo rectangle (in module coordinates relative to the
/// module matrix origin) fits the QR error-correction budget.
///
/// Returns an error when the symbol is not a QR family 2D symbol.
pub fn evaluate_logo_budget(
    symbol: &Symbol,
    logo_rect_modules: (f64, f64, f64, f64),
) -> Result<LogoBudgetReport, String> {
    if !matches!(
        symbol.symbology,
        SymbologyId::QrCode
            | SymbologyId::Gs1QrCode
            | SymbologyId::Gs1QrDigitalLink
            | SymbologyId::MicroQrCode
    ) {
        return Err("Logo budget applies to QR family symbols".to_string());
    }
    let ec_level = symbol
        .meta
        .ec_level
        .clone()
        .unwrap_or_else(|| "M".to_string());
    let mut data_cells: Vec<[usize; 2]> = Vec::new();
    let mut protected_cells: Vec<[usize; 2]> = Vec::new();
    for seg in &symbol.segments {
        for cell in &seg.cells {
            match seg.group {
                SegmentGroup::Data | SegmentGroup::ErrorCorrection => data_cells.push(*cell),
                SegmentGroup::Function | SegmentGroup::Header => protected_cells.push(*cell),
            }
        }
    }
    data_cells.sort_unstable();
    data_cells.dedup();
    protected_cells.sort_unstable();
    protected_cells.dedup();
    let covered_modules = data_cells
        .iter()
        .filter(|cell| cell_in_rect(**cell, logo_rect_modules))
        .count();
    let protected_overlap = protected_cells
        .iter()
        .filter(|cell| cell_in_rect(**cell, logo_rect_modules))
        .count();
    let data_modules = data_cells.len();
    let budget_percent = budget_percent_for_ec(&ec_level);
    let covered_percent = if data_modules > 0 {
        covered_modules as f64 * 100.0 / data_modules as f64
    } else {
        0.0
    };
    let max_logo_modules = (data_modules as f64 * budget_percent / 100.0).floor() as usize;
    let ok = protected_overlap == 0 && covered_modules <= max_logo_modules;
    let recommendation = if ok {
        format!(
            "Logo covers {covered_percent:.2}% of data modules (budget {budget_percent:.1}% at level {ec_level})."
        )
    } else if protected_overlap > 0 {
        format!(
            "Logo overlaps {protected_overlap} function/format modules; move or shrink it so finder, timing, alignment and format modules stay clear."
        )
    } else {
        format!(
            "Logo covers {covered_percent:.2}% of data modules, above the {budget_percent:.1}% budget at level {ec_level}; shrink the logo, move it off the data modules or raise the error correction level."
        )
    };
    Ok(LogoBudgetReport {
        ok,
        ec_level,
        data_modules,
        protected_modules: protected_cells.len(),
        covered_modules,
        covered_percent,
        budget_percent,
        protected_overlap,
        max_logo_modules,
        recommendation,
    })
}
