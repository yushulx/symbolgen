//! Glyph sources for text rendering.
//!
//! * **Vector text** — embedded Lato Regular / Bold subsets (SIL Open Font License 1.1,
//!   see `LICENSES/Lato-OFL.txt`), rasterised with real outlines through `ab_glyph`.
//!   All template and mark body text on the raster canvas uses this engine: it has
//!   true proportional advances, lowercase, descenders and two real weights.
//! * **`glyph_columns`** — the original self-authored 5x7 bitmap font, still used by the
//!   SVG / rectangle HRI emitter so exported SVG never depends on installed fonts.

use ab_glyph::{point, Font, FontArc, GlyphId, OutlinedGlyph, PxScale};
use std::sync::OnceLock;

const REGULAR_TTF: &[u8] = include_bytes!("../assets/Lato-Regular-subset.ttf");
const BOLD_TTF: &[u8] = include_bytes!("../assets/Lato-Bold-subset.ttf");

/// One font weight with its rasterisation metrics.
pub(crate) struct Face {
    font: FontArc,
    /// ab_glyph defines `PxScale` against `ascent - descent` (`height_unscaled`), not
    /// units-per-em; glyph outlines and advances must share that same reference or the
    /// glyphs render narrower than their advances (letters drift apart).
    height_units: f32,
    /// Height of the capital `H` in font units; `cap_px` is defined by this height so
    /// template layout (`y_top` + `size_mm` cap box) keeps its vertical semantics.
    cap_units: f32,
}

impl Face {
    fn load(bytes: &'static [u8]) -> Self {
        let font = FontArc::try_from_slice(bytes).expect("embedded font subset is valid");
        let units_per_em = font.units_per_em().unwrap_or(2000.0);
        let height_units = {
            let h = font.height_unscaled();
            if h > 0.0 {
                h
            } else {
                units_per_em
            }
        };
        let cap_units = font
            .outline(font.glyph_id('H'))
            .map(|outline| outline.bounds.max.y - outline.bounds.min.y)
            .filter(|h| *h > 0.0)
            .unwrap_or(units_per_em * 0.72);
        Face {
            font,
            height_units,
            cap_units,
        }
    }

    /// Pixels per font unit at a capital height of `cap_px` pixels.
    fn px_per_unit(&self, cap_px: f64) -> f32 {
        ((cap_px as f32) / self.cap_units).max(1e-5)
    }

    /// `PxScale` (pixels per `ascent - descent`) that renders `cap_px` capital height.
    fn px_scale(&self, cap_px: f64) -> PxScale {
        PxScale::from((self.px_per_unit(cap_px) * self.height_units).max(1.0))
    }

    /// Glyph id for `ch`; unknown printable characters fall back to `?` (never `notdef`).
    fn glyph_id(&self, ch: char) -> GlyphId {
        let id = self.font.glyph_id(ch);
        if id.0 == 0 && !ch.is_whitespace() {
            let fallback = self.font.glyph_id('?');
            if fallback.0 != 0 {
                return fallback;
            }
        }
        id
    }

    fn advance_px(&self, id: GlyphId, px_per_unit: f32) -> f64 {
        self.font.h_advance_unscaled(id) as f64 * px_per_unit as f64
    }
}

/// Coverage mask of a rasterised text run.
///
/// Coordinates in [`TextMask::sample`] are in the run's local space: `x = 0` is the
/// pen start on the baseline, `x` grows right, `y` grows down and the baseline sits
/// at `y = 0` (cap top is therefore at `y = -cap_px`).
pub(crate) struct TextMask {
    pub width: usize,
    pub height: usize,
    /// Position of mask column 0 / row 0 in local space.
    left: f64,
    top: f64,
    coverage: Vec<f32>,
}

impl TextMask {
    pub(crate) fn left(&self) -> f64 {
        self.left
    }

    pub(crate) fn top(&self) -> f64 {
        self.top
    }

    pub(crate) fn coverage(&self, col: usize, row: usize) -> f32 {
        self.coverage[row * self.width + col]
    }

    /// Bilinearly samples coverage at a local-space point.
    pub(crate) fn sample(&self, x: f64, y: f64) -> f32 {
        let fx = x - self.left - 0.5;
        let fy = y - self.top - 0.5;
        if fx <= -1.0 || fy <= -1.0 || fx >= self.width as f64 || fy >= self.height as f64 {
            return 0.0;
        }
        let x0 = fx.floor() as i32;
        let y0 = fy.floor() as i32;
        let tx = (fx - x0 as f64) as f32;
        let ty = (fy - y0 as f64) as f32;
        let fetch = |cx: i32, cy: i32| -> f32 {
            if cx < 0 || cy < 0 || cx >= self.width as i32 || cy >= self.height as i32 {
                0.0
            } else {
                self.coverage[cy as usize * self.width + cx as usize]
            }
        };
        let top = fetch(x0, y0) * (1.0 - tx) + fetch(x0 + 1, y0) * tx;
        let bottom = fetch(x0, y0 + 1) * (1.0 - tx) + fetch(x0 + 1, y0 + 1) * tx;
        top * (1.0 - ty) + bottom * ty
    }
}

pub(crate) struct TextEngine {
    regular: Face,
    bold: Face,
}

impl TextEngine {
    pub(crate) fn shared() -> &'static TextEngine {
        static ENGINE: OnceLock<TextEngine> = OnceLock::new();
        ENGINE.get_or_init(|| TextEngine {
            regular: Face::load(REGULAR_TTF),
            bold: Face::load(BOLD_TTF),
        })
    }

    fn face(&self, bold: bool) -> &Face {
        if bold {
            &self.bold
        } else {
            &self.regular
        }
    }

    /// Advance width of `text` in pixels at a cap height of `cap_px` pixels.
    /// `tracking_px` is extra letter spacing added between characters.
    pub(crate) fn width(&self, text: &str, cap_px: f64, bold: bool, tracking_px: f64) -> f64 {
        let face = self.face(bold);
        let px_per_unit = face.px_per_unit(cap_px);
        let mut total = 0.0;
        let mut count = 0usize;
        for ch in text.chars() {
            if ch == '\n' || ch == '\r' {
                continue;
            }
            total += face.advance_px(face.glyph_id(ch), px_per_unit);
            count += 1;
        }
        if count > 1 {
            total += tracking_px * (count - 1) as f64;
        }
        total
    }

    /// Rasterises one line of `text` at a cap height of `cap_px` pixels.
    ///
    /// `subpixel_x` / `subpixel_y` (in `[0, 1)`) place the pen origin and baseline at
    /// fractional pixel positions so proportionally spaced runs keep even stems.
    /// `tracking_px` is extra letter spacing added between characters.
    pub(crate) fn mask(
        &self,
        text: &str,
        cap_px: f64,
        bold: bool,
        subpixel_x: f64,
        subpixel_y: f64,
        tracking_px: f64,
    ) -> Option<TextMask> {
        let face = self.face(bold);
        let px_per_unit = face.px_per_unit(cap_px);
        let scale = face.px_scale(cap_px);
        let sx = subpixel_x.clamp(0.0, 0.999) as f32;
        let sy = subpixel_y.clamp(0.0, 0.999) as f32;

        let mut pen_x = sx as f64;
        let mut glyphs: Vec<OutlinedGlyph> = Vec::new();
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for ch in text.chars() {
            if ch == '\n' || ch == '\r' {
                continue;
            }
            let id = face.glyph_id(ch);
            let advance = face.advance_px(id, px_per_unit);
            if !ch.is_whitespace() {
                let glyph = id.with_scale_and_position(scale, point(pen_x as f32, sy));
                if let Some(outlined) = face.font.outline_glyph(glyph) {
                    let bounds = outlined.px_bounds();
                    min_x = min_x.min(bounds.min.x);
                    max_x = max_x.max(bounds.max.x);
                    min_y = min_y.min(bounds.min.y);
                    max_y = max_y.max(bounds.max.y);
                    glyphs.push(outlined);
                }
            }
            pen_x += advance + tracking_px;
        }
        if glyphs.is_empty() {
            return None;
        }
        let left = min_x.floor() as i32;
        let top = min_y.floor() as i32;
        let width = (max_x.ceil() as i32 - left).max(0) as usize;
        let height = (max_y.ceil() as i32 - top).max(0) as usize;
        if width == 0 || height == 0 || width > 16_384 || height > 16_384 {
            return None;
        }
        let mut coverage = vec![0.0f32; width * height];
        for glyph in &glyphs {
            let bounds = glyph.px_bounds();
            let gx = bounds.min.x as i32 - left;
            let gy = bounds.min.y as i32 - top;
            glyph.draw(|x, y, c| {
                let col = gx + x as i32;
                let row = gy + y as i32;
                if col >= 0 && row >= 0 && (col as usize) < width && (row as usize) < height {
                    let idx = row as usize * width + col as usize;
                    coverage[idx] += c;
                }
            });
        }
        Some(TextMask {
            width,
            height,
            left: left as f64,
            top: top as f64,
            coverage,
        })
    }
}

// ---------------------------------------------------------------------------
// Built-in 5x7 bitmap font for SVG / rectangle HRI labels.
// Self-authored geometric glyphs; each entry holds 5 column bytes with bit 0 at
// the top row. SVG output emits these as rectangles so exported files never
// depend on fonts installed on the viewer's machine.
// ---------------------------------------------------------------------------

#[allow(dead_code)]
pub const GLYPH_WIDTH: u32 = 5;
#[allow(dead_code)]
pub const GLYPH_HEIGHT: u32 = 7;
#[allow(dead_code)]
pub const GLYPH_ADVANCE: u32 = 6; // 5 columns plus 1-column spacing

pub fn glyph_columns(ch: char) -> [u8; 5] {
    let ch = ch.to_ascii_uppercase();
    match ch {
        ' ' => [0, 0, 0, 0, 0],
        '#' => [18, 63, 18, 63, 18],
        '$' => [36, 42, 127, 42, 18],
        '%' => [67, 51, 8, 102, 97],
        '(' => [0, 28, 34, 65, 0],
        ')' => [0, 65, 34, 28, 0],
        '*' => [8, 42, 28, 42, 8],
        '+' => [8, 8, 62, 8, 8],
        '-' => [0, 8, 8, 8, 0],
        '.' => [0, 96, 96, 0, 0],
        '/' => [96, 16, 8, 4, 3],
        '0' => [62, 81, 73, 69, 62],
        '1' => [0, 66, 127, 64, 0],
        '2' => [98, 81, 73, 73, 70],
        '3' => [65, 73, 73, 73, 54],
        '4' => [24, 20, 18, 127, 16],
        '5' => [39, 69, 69, 69, 57],
        '6' => [60, 74, 73, 73, 48],
        '7' => [1, 113, 9, 5, 3],
        '8' => [54, 73, 73, 73, 54],
        '9' => [6, 73, 73, 41, 30],
        ':' => [0, 54, 54, 0, 0],
        ';' => [0, 54, 54, 0, 24],
        ',' => [64, 32, 0, 0, 0],
        '!' => [0, 0, 125, 0, 0],
        '?' => [2, 1, 81, 9, 6],
        '|' => [0, 0, 127, 0, 0],
        '_' => [64, 64, 64, 64, 64],
        '@' => [62, 65, 93, 85, 62],
        '&' => [54, 73, 86, 32, 80],
        '<' => [8, 20, 34, 65, 0],
        '=' => [20, 20, 20, 20, 20],
        '>' => [0, 65, 34, 20, 8],
        'A' => [126, 9, 9, 9, 126],
        'B' => [127, 73, 73, 73, 54],
        'C' => [62, 65, 65, 65, 34],
        'D' => [127, 65, 65, 65, 62],
        'E' => [127, 73, 73, 73, 65],
        'F' => [127, 9, 9, 9, 1],
        'G' => [62, 65, 73, 73, 122],
        'H' => [127, 8, 8, 8, 127],
        'I' => [0, 65, 127, 65, 0],
        'J' => [32, 64, 65, 63, 1],
        'K' => [127, 8, 20, 34, 65],
        'L' => [127, 64, 64, 64, 64],
        'M' => [127, 2, 12, 2, 127],
        'N' => [127, 2, 4, 8, 127],
        'O' => [62, 65, 65, 65, 62],
        'P' => [127, 9, 9, 9, 6],
        'Q' => [62, 65, 81, 33, 94],
        'R' => [127, 9, 25, 41, 70],
        'S' => [70, 73, 73, 73, 49],
        'T' => [1, 1, 127, 1, 1],
        'U' => [63, 64, 64, 64, 63],
        'V' => [31, 32, 64, 32, 31],
        'W' => [127, 32, 24, 32, 127],
        'X' => [99, 20, 8, 20, 99],
        'Y' => [3, 4, 120, 4, 3],
        'Z' => [97, 81, 73, 69, 67],
        '[' => [0, 127, 65, 65, 0],
        ']' => [0, 65, 65, 127, 0],
        _ => [0x7F, 0x41, 0x41, 0x41, 0x7F], // fallback box glyph for uncommon printable symbols
    }
}
