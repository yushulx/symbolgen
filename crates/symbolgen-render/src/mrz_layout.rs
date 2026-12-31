//! MRZ physical layout renderer (TD1/TD2/TD3/MRVA/MRVB).
//!
//! Uses the ICAO Doc 9303 physical constants: character pitch 2.54 mm
//! (0.100 in), line spacing 3.20 mm and nominal OCR-B capital height 2.0 mm.
//! Glyphs are filled from the embedded OCR-B outline set in [`crate::mrz_ocrb`]
//! (real OCR-B shapes, anti-aliased) instead of the HRI bitmap font, so the
//! rendered band is shaped like printed MRZ text for OCR / MRZ readers.

use crate::canvas::Canvas;
use crate::mrz_ocrb::{self, Glyph, Seg};
use crate::RgbaImage;

/// Horizontal character pitch in millimetres (ICAO Doc 9303 Part 3).
pub const MRZ_CHAR_PITCH_MM: f64 = 2.54;
/// Vertical line spacing in millimetres (ICAO Doc 9303 Part 3).
pub const MRZ_LINE_HEIGHT_MM: f64 = 3.20;
/// Nominal OCR-B capital height in millimetres (ICAO Doc 9303 Part 3).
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

/// Flattens the glyph outline into closed polygons in glyph-local pixels.
///
/// The origin is the glyph origin on the baseline; `x` grows right and `y` grows
/// down (canvas convention), scaled to output pixels.
fn flatten_glyph(glyph: &Glyph, scale: f64) -> Vec<Vec<(f64, f64)>> {
    let mut polys: Vec<Vec<(f64, f64)>> = Vec::new();
    let mut cur: Vec<(f64, f64)> = Vec::new();
    let mut pen = (0.0f64, 0.0f64);
    let push_contour = |cur: &mut Vec<(f64, f64)>, polys: &mut Vec<Vec<(f64, f64)>>| {
        if cur.len() >= 3 {
            polys.push(std::mem::take(cur));
        } else {
            cur.clear();
        }
    };
    for seg in glyph.segs {
        match *seg {
            Seg::Move(x, y) => {
                push_contour(&mut cur, &mut polys);
                pen = (x as f64 * scale, -(y as f64) * scale);
                cur.push(pen);
            }
            Seg::Line(x, y) => {
                pen = (x as f64 * scale, -(y as f64) * scale);
                cur.push(pen);
            }
            Seg::Quad(cx, cy, ex, ey) => {
                let ctrl = (cx as f64 * scale, -(cy as f64) * scale);
                let end = (ex as f64 * scale, -(ey as f64) * scale);
                // Adaptive subdivision: roughly one segment per 2.5 px of control polygon.
                let ctrl_len = ((ctrl.0 - pen.0).powi(2) + (ctrl.1 - pen.1).powi(2)).sqrt()
                    + ((end.0 - ctrl.0).powi(2) + (end.1 - ctrl.1).powi(2)).sqrt();
                let steps = (ctrl_len / 2.5).ceil().clamp(2.0, 24.0) as usize;
                for i in 1..=steps {
                    let t = i as f64 / steps as f64;
                    let mt = 1.0 - t;
                    let x = mt * mt * pen.0 + 2.0 * mt * t * ctrl.0 + t * t * end.0;
                    let y = mt * mt * pen.1 + 2.0 * mt * t * ctrl.1 + t * t * end.1;
                    cur.push((x, y));
                }
                pen = end;
            }
            Seg::Close => {
                push_contour(&mut cur, &mut polys);
            }
        }
    }
    push_contour(&mut cur, &mut polys);
    polys
}

/// Adds the horizontal coverage of the span `[a, b]` on one sub-scanline to a pixel row.
fn add_span(cov: &mut [f64], w: usize, row: usize, left: f64, a: f64, b: f64) {
    let a = a.max(left);
    let b = b.min(left + w as f64);
    if b <= a {
        return;
    }
    let start = (a - left).floor().max(0.0) as usize;
    let end = ((b - left).ceil() as usize).min(w);
    for col in start..end {
        let px0 = left + col as f64;
        let px1 = px0 + 1.0;
        let overlap = (b.min(px1) - a.max(px0)).max(0.0);
        cov[row * w + col] += overlap;
    }
}

/// Fills the glyph polygons with the non-zero winding rule and scanline anti-aliasing.
fn fill_glyph(
    canvas: &mut Canvas,
    glyph: &Glyph,
    origin_x: f64,
    baseline_y: f64,
    scale: f64,
    ink: [u8; 4],
) {
    let polys = flatten_glyph(glyph, scale);
    if polys.is_empty() {
        return;
    }
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for poly in &polys {
        for &(x, y) in poly {
            let px = origin_x + x;
            let py = baseline_y + y;
            min_x = min_x.min(px);
            max_x = max_x.max(px);
            min_y = min_y.min(py);
            max_y = max_y.max(py);
        }
    }
    let x0 = (min_x.floor() as i64 - 1).clamp(0, i64::from(canvas.width())) as usize;
    let y0 = (min_y.floor() as i64 - 1).clamp(0, i64::from(canvas.height())) as usize;
    let x1 = (max_x.ceil() as i64 + 1).clamp(0, i64::from(canvas.width())) as usize;
    let y1 = (max_y.ceil() as i64 + 1).clamp(0, i64::from(canvas.height())) as usize;
    if x0 >= x1 || y0 >= y1 {
        return;
    }
    let w = x1 - x0;
    let h = y1 - y0;
    let mut cov = vec![0.0f64; w * h];
    const SUBROWS: usize = 6;
    let mut crossings: Vec<(f64, i8)> = Vec::new();
    for row in 0..h {
        for s in 0..SUBROWS {
            let sy = y0 as f64 + row as f64 + (s as f64 + 0.5) / SUBROWS as f64;
            crossings.clear();
            for poly in &polys {
                let n = poly.len();
                for i in 0..n {
                    let (ax, ay) = poly[i];
                    let (bx, by) = poly[(i + 1) % n];
                    let ax = ax + origin_x;
                    let ay = ay + baseline_y;
                    let bx = bx + origin_x;
                    let by = by + baseline_y;
                    let (lo, hi) = if ay < by { (ay, by) } else { (by, ay) };
                    if sy < lo || sy >= hi {
                        continue;
                    }
                    let t = (sy - ay) / (by - ay);
                    let x = ax + t * (bx - ax);
                    let dir = if by > ay { 1 } else { -1 };
                    crossings.push((x, dir));
                }
            }
            if crossings.len() < 2 {
                continue;
            }
            crossings.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
            let mut winding = 0i32;
            let mut prev_x = 0.0f64;
            for &(x, dir) in &crossings {
                if winding != 0 {
                    add_span(&mut cov, w, row, x0 as f64, prev_x, x);
                }
                winding += i32::from(dir);
                prev_x = x;
            }
        }
    }
    let inv = 1.0 / SUBROWS as f64;
    for row in 0..h {
        for col in 0..w {
            let coverage = (cov[row * w + col] * inv).clamp(0.0, 1.0);
            if coverage > 0.002 {
                canvas.blend((x0 + col) as i32, (y0 + row) as i32, ink, coverage);
            }
        }
    }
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
    let scale = char_px / mrz_ocrb::CAP_HEIGHT_UNITS;
    let margin_px = margin_mm / 25.4 * dpi;
    let fallback = mrz_ocrb::glyph('<').expect("filler glyph");
    for (row, line) in lines.iter().enumerate() {
        let line_top = margin_px + row as f64 * line_px;
        let baseline = line_top + (line_px + char_px) / 2.0;
        for (col, ch) in line.chars().enumerate() {
            if ch == ' ' {
                continue;
            }
            let glyph = mrz_ocrb::glyph(ch).unwrap_or(fallback);
            let advance_px = f64::from(glyph.advance) * scale;
            let cell_x = margin_px + col as f64 * pitch_px;
            let origin_x = cell_x + (pitch_px - advance_px) / 2.0;
            fill_glyph(&mut canvas, glyph, origin_x, baseline, scale, ink);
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

    #[test]
    fn ocrb_glyphs_cover_the_mrz_charset() {
        for ch in "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789<".chars() {
            let glyph = mrz_ocrb::glyph(ch).unwrap_or_else(|| panic!("missing glyph {ch}"));
            assert!(glyph.segs.len() > 4, "glyph {ch} outline is empty");
        }
        assert!(mrz_ocrb::glyph('a').is_some(), "case-insensitive lookup");
    }

    #[test]
    fn ocrb_render_is_anti_aliased_and_periodic() {
        // TD3 line 1 at 300 dpi: 30 px pitch, glyphs centred in their 2.54 mm cells.
        let line = "P<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<<<<<<<<<".to_string();
        let lines = vec![line.clone(), " ".repeat(44)];
        let block = render_mrz_lines(
            &lines,
            Some("td3"),
            300.0,
            0.0,
            [0, 0, 0, 255],
            [255, 255, 255, 255],
        )
        .unwrap();
        let pitch = MRZ_CHAR_PITCH_MM / 25.4 * 300.0;
        let cell = pitch.round() as usize;
        let cell_pixels = |col: usize| -> Vec<u8> {
            let x0 = (col as f64 * pitch) as usize;
            let mut out = Vec::with_capacity(cell * block.height as usize);
            for row in 0..block.height as usize {
                for k in 0..cell {
                    let idx = (row * block.width as usize + x0 + k) * 4;
                    if idx + 3 < block.image.data.len() {
                        out.push(block.image.data[idx]);
                    }
                }
            }
            out
        };
        let has_antialiased = block
            .image
            .data
            .chunks(4)
            .any(|px| px[0] > 24 && px[0] < 232);
        assert!(has_antialiased, "glyph edges must be anti-aliased");

        // Every repeated character must rasterise to exactly the same cell bitmap.
        let mut seen: Vec<(char, Vec<u8>)> = Vec::new();
        let mut compared = 0;
        for (col, ch) in line.chars().enumerate() {
            let pixels = cell_pixels(col);
            if let Some((_, first)) = seen.iter().find(|(c, _)| *c == ch) {
                assert_eq!(
                    first, &pixels,
                    "column {col} ('{ch}') must match earlier cell"
                );
                compared += 1;
            } else {
                seen.push((ch, pixels));
            }
        }
        assert!(compared > 0, "test line should contain repeated characters");
    }
}
