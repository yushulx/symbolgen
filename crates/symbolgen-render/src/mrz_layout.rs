//! MRZ physical layout renderer (TD1/TD2/TD3/MRVA/MRVB).
//!
//! Uses the ICAO Doc 9303 physical constants: character pitch 2.54 mm
//! (0.100 in) and line spacing 3.20 mm, with an OCR-B-style monospace glyph
//! grid rendered by the built-in bitmap font (no external fonts).

use crate::canvas::Canvas;
use crate::RgbaImage;

/// Horizontal character pitch in millimetres (ICAO Doc 9303 Part 3).
pub const MRZ_CHAR_PITCH_MM: f64 = 2.54;
/// Vertical line spacing in millimetres (ICAO Doc 9303 Part 3).
pub const MRZ_LINE_HEIGHT_MM: f64 = 3.20;
/// Nominal glyph height in millimetres.
pub const MRZ_CHAR_HEIGHT_MM: f64 = 2.0;

#[derive(Debug, Clone)]
pub struct MrzBlockResult {
    pub image: RgbaImage,
    pub width: u32,
    pub height: u32,
    /// Detected or supplied MRZ format label (`TD1`, `TD2`, `TD3`, `MRVA`, `MRVB`).
    pub format: String,
    pub line_count: usize,
    pub chars_per_line: Vec<usize>,
    pub char_pitch_mm: f64,
    pub line_height_mm: f64,
    /// MRZ band rectangle relative to the rendered image in millimetres: `[x, y, w, h]`.
    pub band_mm: [f64; 4],
}

/// Identifies the MRZ format from the line lengths and number of lines.
pub fn detect_format(lines: &[String]) -> Option<&'static str> {
    let lengths: Vec<usize> = lines.iter().map(|l| l.chars().count()).collect();
    match lengths.as_slice() {
        [30, 30, 30] => Some("TD1"),
        [36, 36] => Some("TD2"),
        [44, 44] => Some("TD3"),
        _ => None,
    }
}

/// Returns the expected line lengths for a format label.
pub fn format_line_lengths(format: &str) -> Option<&'static [usize]> {
    match format
        .trim()
        .to_ascii_uppercase()
        .replace(['-', '_', ' '], "")
        .as_str()
    {
        "TD1" | "ID1" => Some(&[30, 30, 30]),
        "TD2" | "ID2" => Some(&[36, 36]),
        "TD3" | "PASSPORT" | "ID3" => Some(&[44, 44]),
        "MRVA" => Some(&[44, 44]),
        "MRVB" => Some(&[36, 36]),
        _ => None,
    }
}

fn dpi_px(mm: f64, dpi: f64) -> u32 {
    (mm / 25.4 * dpi).round().max(1.0) as u32
}

/// Renders MRZ lines at their physical pitch; returns the RGBA image plus geometry.
pub fn render_mrz_lines(
    lines: &[String],
    format_hint: Option<&str>,
    dpi: f64,
    margin_mm: f64,
    ink: [u8; 4],
    background: [u8; 4],
) -> Result<MrzBlockResult, String> {
    if lines.is_empty() {
        return Err("MRZ layout needs at least one line".to_string());
    }
    let dpi = if dpi > 0.0 { dpi } else { 300.0 };
    let format = format_hint
        .map(|s| s.to_ascii_uppercase())
        .or_else(|| detect_format(lines).map(str::to_string))
        .ok_or_else(|| {
            "Cannot determine MRZ format from line lengths; pass a format hint".to_string()
        })?;
    let expected =
        format_line_lengths(&format).ok_or_else(|| format!("Unknown MRZ format: {format}"))?;
    if lines.len() != expected.len() {
        return Err(format!(
            "{format} needs {} lines, got {}",
            expected.len(),
            lines.len()
        ));
    }
    let chars_per_line: Vec<usize> = lines.iter().map(|l| l.chars().count()).collect();
    for (i, (&got, &want)) in chars_per_line.iter().zip(expected.iter()).enumerate() {
        if got != want {
            return Err(format!(
                "{format} line {} must be {want} characters, got {got}",
                i + 1
            ));
        }
    }
    let max_chars = *chars_per_line.iter().max().unwrap_or(&44);
    let width_mm = max_chars as f64 * MRZ_CHAR_PITCH_MM + 2.0 * margin_mm;
    let height_mm = lines.len() as f64 * MRZ_LINE_HEIGHT_MM + 2.0 * margin_mm;
    let width = dpi_px(width_mm, dpi);
    let height = dpi_px(height_mm, dpi);
    let mut canvas = Canvas::new(width, height, background);
    let pitch_px = MRZ_CHAR_PITCH_MM / 25.4 * dpi;
    let line_px = MRZ_LINE_HEIGHT_MM / 25.4 * dpi;
    let char_px = MRZ_CHAR_HEIGHT_MM / 25.4 * dpi;
    let scale = (char_px / 7.0).max(1.0);
    let margin_px = margin_mm / 25.4 * dpi;
    for (row, line) in lines.iter().enumerate() {
        let bg_y = margin_px + row as f64 * line_px;
        let y = bg_y + (line_px - 7.0 * scale) / 2.0;
        for (col, ch) in line.chars().enumerate() {
            if ch == ' ' {
                continue;
            }
            let x = margin_px + col as f64 * pitch_px + (pitch_px - 5.0 * scale) / 2.0;
            canvas.draw_text(x, y, &ch.to_string(), scale, ink);
        }
    }
    let band_mm = [
        margin_mm,
        margin_mm,
        max_chars as f64 * MRZ_CHAR_PITCH_MM,
        lines.len() as f64 * MRZ_LINE_HEIGHT_MM,
    ];
    Ok(MrzBlockResult {
        image: canvas.into_image(),
        width,
        height,
        format,
        line_count: lines.len(),
        chars_per_line,
        char_pitch_mm: MRZ_CHAR_PITCH_MM,
        line_height_mm: MRZ_LINE_HEIGHT_MM,
        band_mm,
    })
}

/// Returns the MRZ band rectangle `[x_mm, y_mm, w_mm, h_mm]` for a page size and format.
pub fn mrz_band_rect(
    format: &str,
    page_width_mm: f64,
    page_height_mm: f64,
    margin_mm: f64,
) -> Option<[f64; 4]> {
    let lengths = format_line_lengths(format)?;
    let chars = *lengths.iter().max()?;
    let w = chars as f64 * MRZ_CHAR_PITCH_MM;
    let h = lengths.len() as f64 * MRZ_LINE_HEIGHT_MM;
    let x = (page_width_mm - w) / 2.0;
    let y = page_height_mm - margin_mm - h;
    Some([x, y, w, h])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raster_mrz_draws_filler_chevrons() {
        let fillers = vec!["<".repeat(44), "<".repeat(44)];
        let block = render_mrz_lines(
            &fillers,
            Some("td3"),
            300.0,
            0.0,
            [0, 0, 0, 255],
            [255, 255, 255, 255],
        )
        .expect("render filler lines");
        let dark = block.image.data.chunks(4).filter(|px| px[0] < 128).count();
        assert!(
            dark > 0,
            "MRZ filler '<' glyphs must be drawn in raster output"
        );

        let spaces = vec![" ".repeat(44), " ".repeat(44)];
        let blank = render_mrz_lines(
            &spaces,
            Some("td3"),
            300.0,
            0.0,
            [0, 0, 0, 255],
            [255, 255, 255, 255],
        )
        .expect("render blank lines");
        let blank_dark = blank.image.data.chunks(4).filter(|px| px[0] < 128).count();
        assert_eq!(blank_dark, 0, "spaces must stay blank");
    }
}
