//! `symbolgen-render` — pure-Rust raster (RGBA/PNG) and vector (SVG) rendering for `Symbol` values.
//!
//! Design properties:
//! * Zero DOM, zero system-font and zero C-library dependencies (runs on all six platforms).
//! * Opaque white background by default (explicit custom colours supported, including hex and CSS names).
//! * Crisp module edges at integer or fractional scales via exact integer boundary mapping.
//! * Rotation (`N`, `R`, `L`, `I`) is performed by exact integer coordinate transforms so SVG and
//!   RGBA layouts match pixel-for-pixel.
//! * HRI text is rendered with a built-in 5x7 bitmap font and emitted as rectangles in SVG, so exported
//!   SVG files never depend on fonts installed on the viewer's machine.

use serde::{Deserialize, Serialize};
use symbolgen_core::{EncodeError, EncodeResult, Geometry, Symbol};

pub mod art_qr;
pub mod canvas;
mod font;
pub mod logo;
pub mod marks;
pub mod mrz_layout;
mod mrz_ocrb;
pub mod templates;

/// Rendering parameters shared by `render_rgba`, `render_png` and `render_svg`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct RenderOptions {
    /// Module scale multiplier (default 2).
    pub scale: Option<f64>,
    /// Horizontal module scale override.
    pub scale_x: Option<f64>,
    /// Vertical module scale override.
    pub scale_y: Option<f64>,
    /// Bar height in millimetres for linear codes; total bar height in millimetres for PDF417.
    pub height: Option<f64>,
    /// Requested maximum width in millimetres (reduces module scale to fit while keeping edges crisp).
    pub width: Option<f64>,
    /// Draw Human-Readable Interpretation text below the symbol.
    pub includetext: bool,
    /// Font size hint in nominal points for HRI.
    pub textsize: Option<f64>,
    /// HRI horizontal alignment: `left`, `center` or `right`.
    pub textxalign: Option<String>,
    /// Extra vertical offset in pixels for HRI.
    pub textyoffset: Option<f64>,
    /// Optional alternate text for HRI (`alttext`).
    pub alttext: Option<String>,
    /// Uniform extra padding in nominal units (multiplied by scale).
    pub padding: Option<f64>,
    /// Extra horizontal padding (`paddingwidth`).
    pub paddingwidth: Option<f64>,
    /// Extra vertical padding (`paddingheight`).
    pub paddingheight: Option<f64>,
    pub paddingtop: Option<f64>,
    pub paddingbottom: Option<f64>,
    pub paddingleft: Option<f64>,
    pub paddingright: Option<f64>,
    /// Foreground bar colour (hex `#RRGGBB`, `RRGGBB`, `#RGB`, or common CSS name).
    pub barcolor: Option<String>,
    /// Background colour. Defaults to opaque `FFFFFF` (white) unless explicitly set to `transparent`.
    pub backgroundcolor: Option<String>,
    /// Rotation: `N` (0 deg), `R` (90 deg clockwise), `L` (90 deg counter-clockwise), `I` (180 deg).
    pub rotate: Option<String>,
    /// PDF417 row height multiplier (default 3).
    pub row_mult: Option<u32>,
    /// Override minimum quiet zone in modules for this render.
    pub quiet_zone: Option<u32>,
}

/// Raw RGBA8 pixel buffer returned by [`render_rgba`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rotation {
    N,
    R,
    L,
    I,
}

impl Rotation {
    fn parse(s: Option<&str>) -> Self {
        match s.unwrap_or("N").trim().to_ascii_uppercase().as_str() {
            "N" | "0" | "0DEG" => Self::N,
            "R" | "90" | "90DEG" | "CW" => Self::R,
            "L" | "270" | "270DEG" | "CCW" => Self::L,
            "I" | "180" | "180DEG" => Self::I,
            _ => Self::N,
        }
    }

    /// Transforms a rectangle into the rotated coordinate space of dimensions `(W, H)`; returns new bounds.
    fn transform(&self, rect: Rect, width: i32, height: i32) -> (Rect, i32, i32) {
        match self {
            Self::N => (rect, width, height),
            Self::R => (
                Rect {
                    x: height - rect.y - rect.h,
                    y: rect.x,
                    w: rect.h,
                    h: rect.w,
                },
                height,
                width,
            ),
            Self::L => (
                Rect {
                    x: rect.y,
                    y: width - rect.x - rect.w,
                    w: rect.h,
                    h: rect.w,
                },
                height,
                width,
            ),
            Self::I => (
                Rect {
                    x: width - rect.x - rect.w,
                    y: height - rect.y - rect.h,
                    w: rect.w,
                    h: rect.h,
                },
                width,
                height,
            ),
        }
    }
}

/// Parses a colour string into RGBA8 (supports `transparent`, common CSS names, and 3/6/8-digit hex with or without `#`).
pub fn parse_color(s: &str, default: [u8; 4]) -> [u8; 4] {
    let t = s.trim();
    if t.eq_ignore_ascii_case("transparent") {
        return [0, 0, 0, 0];
    }
    let named: Option<[u8; 4]> = match t.to_ascii_lowercase().as_str() {
        "white" => Some([255, 255, 255, 255]),
        "black" => Some([0, 0, 0, 255]),
        "red" => Some([255, 0, 0, 255]),
        "green" => Some([0, 128, 0, 255]),
        "lime" => Some([0, 255, 0, 255]),
        "blue" => Some([0, 0, 255, 255]),
        "yellow" => Some([255, 255, 0, 255]),
        "gray" | "grey" => Some([128, 128, 128, 255]),
        "silver" => Some([192, 192, 192, 255]),
        "orange" => Some([255, 165, 0, 255]),
        _ => None,
    };
    if let Some(c) = named {
        return c;
    }
    let hex = t.strip_prefix('#').unwrap_or(t);
    let hb = hex.as_bytes();
    match hex.len() {
        3 if hb.iter().all(|b| b.is_ascii_hexdigit()) => {
            let v = |b: u8| -> u8 {
                let c = b.to_ascii_lowercase();
                let n = if c >= b'a' { c - b'a' + 10 } else { c - b'0' };
                n * 17
            };
            [v(hb[0]), v(hb[1]), v(hb[2]), 255]
        }
        6 if hb.iter().all(|b| b.is_ascii_hexdigit()) => {
            let n = u32::from_str_radix(hex, 16).unwrap_or(0);
            [
                ((n >> 16) & 0xFF) as u8,
                ((n >> 8) & 0xFF) as u8,
                (n & 0xFF) as u8,
                255,
            ]
        }
        8 if hb.iter().all(|b| b.is_ascii_hexdigit()) => {
            let n = u32::from_str_radix(hex, 16).unwrap_or(0);
            [
                ((n >> 24) & 0xFF) as u8,
                ((n >> 16) & 0xFF) as u8,
                ((n >> 8) & 0xFF) as u8,
                (n & 0xFF) as u8,
            ]
        }
        _ => default,
    }
}

fn draw_bitmap_text(rects: &mut Vec<Rect>, text: &str, start_x: f64, top_y: f64, target_h: f64) {
    let unit_w = target_h / 7.0;
    let char_pitch = unit_w * 6.0;
    for (ci, ch) in text.chars().enumerate() {
        let cols = font::glyph_columns(ch);
        let ox = start_x + (ci as f64) * char_pitch;
        for c in 0..5usize {
            let bits = cols[c];
            let mut row = 0usize;
            while row < 7 {
                if (bits >> row) & 1 == 0 {
                    row += 1;
                    continue;
                }
                let r_start = row;
                while row < 7 && (bits >> row) & 1 != 0 {
                    row += 1;
                }
                let y0 = (top_y + (r_start as f64) * unit_w).round() as i32;
                let y1 = (top_y + (row as f64) * unit_w).round() as i32;
                let x0 = (ox + (c as f64) * unit_w).round() as i32;
                let x1 = (ox + ((c + 1) as f64) * unit_w).round() as i32;
                if y1 > y0 && x1 > x0 {
                    rects.push(Rect {
                        x: x0,
                        y: y0,
                        w: x1 - x0,
                        h: y1 - y0,
                    });
                }
            }
        }
    }
}

fn text_pixel_width(text: &str, target_h: f64) -> f64 {
    let n = text.chars().count();
    if n == 0 {
        return 0.0;
    }
    (n as f64) * (target_h / 7.0) * 6.0 - (target_h / 7.0)
}

fn rotate_rects(width: i32, height: i32, rects: Vec<Rect>, rot: Rotation) -> (i32, i32, Vec<Rect>) {
    if rot == Rotation::N {
        return (width, height, rects);
    }
    let out = rects
        .into_iter()
        .map(|r| rot.transform(r, width, height).0)
        .collect();
    match rot {
        Rotation::R | Rotation::L => (height, width, out),
        _ => (width, height, out),
    }
}

struct RasterTarget {
    width: u32,
    height: u32,
    data: Vec<u8>,
}

impl RasterTarget {
    fn new(width: u32, height: u32, bg: [u8; 4]) -> Self {
        let mut data = vec![0u8; (width as usize) * (height as usize) * 4];
        for px in data.chunks_exact_mut(4) {
            px.copy_from_slice(&bg);
        }
        Self {
            width,
            height,
            data,
        }
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: [u8; 4]) {
        let x0 = x.max(0).min(self.width as i32);
        let y0 = y.max(0).min(self.height as i32);
        let x1 = (x + w).max(0).min(self.width as i32);
        let y1 = (y + h).max(0).min(self.height as i32);
        for yy in y0..y1 {
            for xx in x0..x1 {
                let idx = (yy as usize * self.width as usize + xx as usize) * 4;
                self.data[idx..idx + 4].copy_from_slice(&color);
            }
        }
    }

    fn fill_circle(&mut self, cx: f64, cy: f64, radius: f64, color: [u8; 4]) {
        let r2 = radius * radius;
        let y0 = ((cy - radius).floor() as i32).max(0);
        let y1 = ((cy + radius).ceil() as i32).min(self.height as i32 - 1);
        let x0 = ((cx - radius).floor() as i32).max(0);
        let x1 = ((cx + radius).ceil() as i32).min(self.width as i32 - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = (x as f64 + 0.5) - cx;
                let dy = (y as f64 + 0.5) - cy;
                if dx * dx + dy * dy <= r2 {
                    let idx = (y as usize * self.width as usize + x as usize) * 4;
                    self.data[idx..idx + 4].copy_from_slice(&color);
                }
            }
        }
    }

    fn fill_hex(&mut self, cx: f64, cy: f64, radius: f64, color: [u8; 4]) {
        let mut vx = [0.0f64; 6];
        let mut vy = [0.0f64; 6];
        for i in 0..6 {
            let ang = (30.0 + 60.0 * i as f64).to_radians();
            vx[i] = cx + radius * ang.cos();
            vy[i] = cy + radius * ang.sin();
        }
        let y0 = ((cy - radius).floor() as i32).max(0);
        let y1 = ((cy + radius).ceil() as i32).min(self.height as i32 - 1);
        let x0 = ((cx - radius).floor() as i32).max(0);
        let x1 = ((cx + radius).ceil() as i32).min(self.width as i32 - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let px = x as f64 + 0.5;
                let py = y as f64 + 0.5;
                let mut inside = true;
                for i in 0..6 {
                    let j = (i + 1) % 6;
                    let cross = (vx[j] - vx[i]) * (py - vy[i]) - (vy[j] - vy[i]) * (px - vx[i]);
                    if cross < 0.0 {
                        inside = false;
                        break;
                    }
                }
                if inside {
                    let idx = (y as usize * self.width as usize + x as usize) * 4;
                    self.data[idx..idx + 4].copy_from_slice(&color);
                }
            }
        }
    }

    fn rotated(&self, rot: Rotation) -> Self {
        let (w, h) = (self.width as usize, self.height as usize);
        let (nw, nh) = match rot {
            Rotation::R | Rotation::L => (h, w),
            _ => (w, h),
        };
        let mut dst = vec![0u8; nw * nh * 4];
        for y in 0..h {
            for x in 0..w {
                let (nx, ny) = match rot {
                    Rotation::N => (x, y),
                    Rotation::R => (h - 1 - y, x),
                    Rotation::L => (y, w - 1 - x),
                    Rotation::I => (w - 1 - x, h - 1 - y),
                };
                let si = (y * w + x) * 4;
                let di = (ny * nw + nx) * 4;
                dst[di..di + 4].copy_from_slice(&self.data[si..si + 4]);
            }
        }
        Self {
            width: nw as u32,
            height: nh as u32,
            data: dst,
        }
    }
}

struct HexParams {
    pl: f64,
    pt: f64,
    pitch_x: f64,
    pitch_y: f64,
    width: u32,
    height: u32,
}

fn hex_params(symbol: &Symbol, opts: &RenderOptions) -> HexParams {
    let scale = opts.scale.unwrap_or(2.0).max(0.5);
    let sx = opts.scale_x.unwrap_or(scale).max(0.5);
    let sy = opts.scale_y.unwrap_or(scale).max(0.5);
    // Horizontal hex pitch ~3.5 px per scale unit, vertical row pitch 3.0 px per scale unit.
    let pitch_x = sx * 3.5;
    let pitch_y = sy * 3.5 * 0.8660254;
    if let Geometry::HexGrid { cols, rows, .. } = &symbol.geometry {
        let qz_mods = opts.quiet_zone.unwrap_or(symbol.meta.quiet_zone) as f64;
        let qz_px = (qz_mods * pitch_x).max(opts.padding.unwrap_or(0.0) * scale);
        let pl = qz_px
            + (opts.paddingwidth.unwrap_or(0.0) * sx).round()
            + (opts.paddingleft.unwrap_or(0.0) * sx).round();
        let pr = (opts.paddingwidth.unwrap_or(0.0) * sx).round()
            + (opts.paddingright.unwrap_or(0.0) * sx).round();
        let pt = qz_px
            + (opts.paddingheight.unwrap_or(0.0) * sy).round()
            + (opts.paddingtop.unwrap_or(0.0) * sy).round();
        let pb = (opts.paddingheight.unwrap_or(0.0) * sy).round()
            + (opts.paddingbottom.unwrap_or(0.0) * sy).round();
        let width = (*cols as f64 + 1.5) * pitch_x + pl + pr;
        let height = (*rows as f64 + 0.5) * pitch_y + pt + pb;
        return HexParams {
            pl,
            pt,
            pitch_x,
            pitch_y,
            width: width.ceil().max(1.0) as u32,
            height: height.ceil().max(1.0) as u32,
        };
    }
    HexParams {
        pl: 0.0,
        pt: 0.0,
        pitch_x,
        pitch_y,
        width: 100,
        height: 100,
    }
}

fn hex_cell_center(cell: [u16; 2], hp: &HexParams) -> (f64, f64) {
    // Pointy-top hexagons on a staggered triangular lattice (odd rows shifted by half pitch).
    let offset = if cell[1] % 2 == 1 { 0.5 } else { 0.0 };
    (
        hp.pl + (cell[0] as f64 + offset + 0.5) * hp.pitch_x,
        hp.pt + (cell[1] as f64 + 0.5) * hp.pitch_y,
    )
}

/// Default MaxiCode bullseye bands from outermost to innermost `(radius in row-pitch units, is_dark)`.
const DEFAULT_BULLSEYE_BANDS: [(f64, bool); 6] = [
    (4.3814, true),
    (3.6229, false),
    (2.8644, true),
    (2.1058, false),
    (1.3359, true),
    (0.5774, false),
];

/// Renders a symbol into an RGBA8 pixel buffer (white opaque background by default).
pub fn render_rgba(symbol: &Symbol, opts: &RenderOptions) -> RgbaImage {
    let fg = parse_color(opts.barcolor.as_deref().unwrap_or("000000"), [0, 0, 0, 255]);
    let bg = parse_color(
        opts.backgroundcolor.as_deref().unwrap_or("FFFFFF"),
        [255, 255, 255, 255],
    );
    let rot = Rotation::parse(opts.rotate.as_deref());

    if let Geometry::HexGrid { cells, rings, .. } = &symbol.geometry {
        let hp = hex_params(symbol, opts);
        let mut img = RasterTarget::new(hp.width, hp.height, bg);
        let (bx, by) = if let Some(&(cx, cy, _)) = rings.first() {
            (
                hp.pl + cx as f64 * hp.pitch_x,
                hp.pt + cy as f64 * hp.pitch_y,
            )
        } else {
            (hp.pl + 14.0 * hp.pitch_x, hp.pt + 17.1667 * hp.pitch_y)
        };
        if rings.is_empty() {
            for &(r, dark) in &DEFAULT_BULLSEYE_BANDS {
                img.fill_circle(bx, by, r * hp.pitch_x, if dark { fg } else { bg });
            }
        } else {
            for (idx, &(_, _, r)) in rings.iter().enumerate() {
                let col = if idx % 2 == 0 { fg } else { bg };
                img.fill_circle(bx, by, r.abs() as f64 * hp.pitch_x, col);
            }
        }
        for &cell in cells {
            let (hx, hy) = hex_cell_center(cell, &hp);
            img.fill_hex(hx, hy, hp.pitch_x * 0.52, fg);
        }
        let out = img.rotated(rot);
        return RgbaImage {
            width: out.width,
            height: out.height,
            data: out.data,
        };
    }

    let (rw, rh, rects) = layout_rects(symbol, opts, rot);
    let mut img = RasterTarget::new(rw, rh, bg);
    for r in &rects {
        img.fill_rect(r.x, r.y, r.w, r.h, fg);
    }
    RgbaImage {
        width: rw,
        height: rh,
        data: img.data,
    }
}

fn layout_rects(symbol: &Symbol, opts: &RenderOptions, rot: Rotation) -> (u32, u32, Vec<Rect>) {
    let scale = opts.scale.unwrap_or(2.0).max(0.5);
    let sx = opts.scale_x.unwrap_or(scale).max(0.5);
    let sy = opts.scale_y.unwrap_or(scale).max(0.5);
    let mut rects: Vec<Rect> = Vec::new();

    match &symbol.geometry {
        Geometry::Linear { runs, .. } => {
            let total_modules: f64 = runs.iter().map(|&w| w as f64).sum();
            let mut eff_sx = sx;
            if let Some(w_mm) = opts.width {
                if w_mm > 0.0 {
                    let max_px = w_mm / 25.4 * 72.0 * scale;
                    if total_modules * eff_sx > max_px {
                        eff_sx = (max_px / total_modules).max(0.5);
                    }
                }
            }
            let bar_h_px = if let Some(h_mm) = opts.height {
                (h_mm / 25.4 * 72.0 * sy).round().max(4.0) as i32
            } else {
                (10.0 / 25.4 * 72.0 * sy).round().max(10.0) as i32
            };

            let qz_mods = opts.quiet_zone.unwrap_or(symbol.meta.quiet_zone) as f64;
            let qz_px = (qz_mods * eff_sx).round() as i32;
            let pw = (opts.paddingwidth.unwrap_or(0.0).max(0.0) * eff_sx).round() as i32;
            let p = (opts.padding.unwrap_or(0.0).max(0.0) * scale).round() as i32;
            let pl =
                qz_px + pw + p + (opts.paddingleft.unwrap_or(0.0).max(0.0) * eff_sx).round() as i32;
            let pr = qz_px
                + pw
                + p
                + (opts.paddingright.unwrap_or(0.0).max(0.0) * eff_sx).round() as i32;

            let ph_extra = (opts.paddingheight.unwrap_or(0.0).max(0.0) * sy).round() as i32
                + (opts.padding.unwrap_or(0.0).max(0.0) * scale).round() as i32;
            let pt = ph_extra + (opts.paddingtop.unwrap_or(0.0).max(0.0) * sy).round() as i32;

            let mut mod_cursor = 0.0f64;
            for (i, &w) in runs.iter().enumerate() {
                let x0 = (pl as f64 + mod_cursor * eff_sx).round() as i32;
                mod_cursor += f64::from(w);
                let x1 = (pl as f64 + mod_cursor * eff_sx).round() as i32;
                if i % 2 == 0 && x1 > x0 {
                    rects.push(Rect {
                        x: x0,
                        y: pt,
                        w: x1 - x0,
                        h: bar_h_px,
                    });
                }
            }

            let bar_w_px = (total_modules * eff_sx).round() as i32;
            let mut bottom = pt + bar_h_px;
            let pad_y_bottom =
                ph_extra + (opts.paddingbottom.unwrap_or(0.0).max(0.0) * sy).round() as i32;

            if opts.includetext {
                let hri = opts.alttext.as_deref().unwrap_or(&symbol.meta.hri);
                if !hri.is_empty() {
                    let font_h = (opts.textsize.unwrap_or(10.0) * sy * 0.6).round().max(8.0);
                    let gap = (font_h * 0.2).round().max(2.0) as i32
                        + opts.textyoffset.unwrap_or(0.0).round() as i32;
                    let tw = text_pixel_width(hri, font_h);
                    let align = opts
                        .textxalign
                        .as_deref()
                        .unwrap_or("center")
                        .to_ascii_lowercase();
                    let tx = match align.as_str() {
                        "left" => pl as f64,
                        "right" => (pl + bar_w_px) as f64 - tw,
                        _ => pl as f64 + (bar_w_px as f64 - tw) / 2.0,
                    };
                    draw_bitmap_text(&mut rects, hri, tx, bottom as f64 + gap as f64, font_h);
                    bottom += gap + font_h.ceil() as i32;
                }
            }

            let total_w = (pl + bar_w_px + pr).max(1);
            let total_h = (bottom + pad_y_bottom).max(1);
            let (w, h, out) = rotate_rects(total_w, total_h, rects, rot);
            (w as u32, h as u32, out)
        }
        Geometry::LinearVariable {
            widths,
            bar_heights_in,
            bar_baselines_in,
            height_in,
        } => {
            let total_units: f64 = widths.iter().map(|&w| f64::from(w)).sum();
            let mut eff_sx = sx;
            if let Some(w_mm) = opts.width {
                if w_mm > 0.0 {
                    let max_px = w_mm / 25.4 * 72.0 * scale;
                    if total_units * eff_sx > max_px {
                        eff_sx = (max_px / total_units).max(0.5);
                    }
                }
            }
            let ref_h_mm = f64::from(*height_in) * 25.4;
            let h_mm = opts.height.unwrap_or(ref_h_mm);
            let h_factor = if *height_in > 0.0 {
                (h_mm / 25.4) / f64::from(*height_in)
            } else {
                1.0
            };
            let band_h_px = (h_mm / 25.4 * 72.0 * sy).round().max(4.0) as i32;

            let qz_mods = opts.quiet_zone.unwrap_or(symbol.meta.quiet_zone) as f64;
            let qz_px = (qz_mods * eff_sx).round() as i32;
            let pw = (opts.paddingwidth.unwrap_or(0.0).max(0.0) * eff_sx).round() as i32;
            let p = (opts.padding.unwrap_or(0.0).max(0.0) * scale).round() as i32;
            let pl =
                qz_px + pw + p + (opts.paddingleft.unwrap_or(0.0).max(0.0) * eff_sx).round() as i32;
            let pr = qz_px
                + pw
                + p
                + (opts.paddingright.unwrap_or(0.0).max(0.0) * eff_sx).round() as i32;
            let ph_extra = (opts.paddingheight.unwrap_or(0.0).max(0.0) * sy).round() as i32 + p;
            let pt = ph_extra + (opts.paddingtop.unwrap_or(0.0).max(0.0) * sy).round() as i32;

            let mut cursor = 0.0f64;
            let mut bar_idx = 0usize;
            for (i, &w) in widths.iter().enumerate() {
                let x0 = (pl as f64 + cursor * eff_sx).round() as i32;
                cursor += f64::from(w);
                let x1 = (pl as f64 + cursor * eff_sx).round() as i32;
                if i % 2 == 0 {
                    let bh = bar_heights_in.get(bar_idx).copied().unwrap_or(*height_in) as f64;
                    let bb = bar_baselines_in.get(bar_idx).copied().unwrap_or(0.0) as f64;
                    let bh_px = (bh * h_factor * 72.0 * sy).round().max(1.0) as i32;
                    let bb_px = (bb * h_factor * 72.0 * sy).round().max(0.0) as i32;
                    let y_top = pt + (band_h_px - bb_px - bh_px).max(0);
                    if x1 > x0 {
                        rects.push(Rect {
                            x: x0,
                            y: y_top,
                            w: x1 - x0,
                            h: bh_px.min(band_h_px),
                        });
                    }
                    bar_idx += 1;
                }
            }

            let bar_w_px = (total_units * eff_sx).round() as i32;
            let mut bottom = pt + band_h_px;
            let pad_y_bottom =
                ph_extra + (opts.paddingbottom.unwrap_or(0.0).max(0.0) * sy).round() as i32;
            if opts.includetext {
                let hri = opts.alttext.as_deref().unwrap_or(&symbol.meta.hri);
                if !hri.is_empty() {
                    let font_h = (opts.textsize.unwrap_or(10.0) * sy * 0.6).round().max(8.0);
                    let gap = (font_h * 0.2).round().max(2.0) as i32
                        + opts.textyoffset.unwrap_or(0.0).round() as i32;
                    let tw = text_pixel_width(hri, font_h);
                    let tx = pl as f64 + (bar_w_px as f64 - tw) / 2.0;
                    draw_bitmap_text(&mut rects, hri, tx, bottom as f64 + gap as f64, font_h);
                    bottom += gap + font_h.ceil() as i32;
                }
            }
            let total_w = (pl + bar_w_px + pr).max(1);
            let total_h = (bottom + pad_y_bottom).max(1);
            let (w, h, out) = rotate_rects(total_w, total_h, rects, rot);
            (w as u32, h as u32, out)
        }
        Geometry::Matrix {
            width,
            height,
            dark,
        } => {
            let is_pdf417 = symbol.symbology == symbolgen_core::SymbologyId::Pdf417;
            let qz_mods = opts.quiet_zone.unwrap_or(symbol.meta.quiet_zone) as f64;
            let p_px = (opts.padding.unwrap_or(0.0).max(0.0) * scale).round() as i32;
            let pw_px = (opts.paddingwidth.unwrap_or(0.0).max(0.0) * sx).round() as i32;
            let ph_px = (opts.paddingheight.unwrap_or(0.0).max(0.0) * sy).round() as i32;

            let pl = (qz_mods * sx).round() as i32
                + pw_px
                + p_px
                + (opts.paddingleft.unwrap_or(0.0).max(0.0) * sx).round() as i32;
            let pr = (qz_mods * sx).round() as i32
                + pw_px
                + p_px
                + (opts.paddingright.unwrap_or(0.0).max(0.0) * sx).round() as i32;
            let pt = (qz_mods * sy).round() as i32
                + ph_px
                + p_px
                + (opts.paddingtop.unwrap_or(0.0).max(0.0) * sy).round() as i32;
            let pb = (qz_mods * sy).round() as i32
                + ph_px
                + p_px
                + (opts.paddingbottom.unwrap_or(0.0).max(0.0) * sy).round() as i32;

            let rows = *height as usize;
            let cols = *width as usize;
            let total_bar_h: f64 = if is_pdf417 {
                if let Some(h_mm) = opts.height {
                    (h_mm / 25.4 * 72.0 * sy).round().max((rows as f64) * 2.0)
                } else {
                    let rm = opts.row_mult.unwrap_or(3).max(1) as f64;
                    (rows as f64) * rm * sy
                }
            } else {
                (rows as f64) * sy
            };

            let mut row_y = Vec::with_capacity(rows + 1);
            for r in 0..=rows {
                row_y.push(
                    ((pt as f64) + total_bar_h * (r as f64 / rows.max(1) as f64)).round() as i32,
                );
            }

            for r in 0..rows {
                let y0 = row_y[r];
                let y1 = row_y[r + 1];
                let mut c = 0usize;
                while c < cols {
                    let v = dark[r * cols + c];
                    let start = c;
                    while c < cols && dark[r * cols + c] == v {
                        c += 1;
                    }
                    if v != 0 {
                        let x0 = (pl as f64 + start as f64 * sx).round() as i32;
                        let x1 = (pl as f64 + c as f64 * sx).round() as i32;
                        if x1 > x0 && y1 > y0 {
                            rects.push(Rect {
                                x: x0,
                                y: y0,
                                w: x1 - x0,
                                h: y1 - y0,
                            });
                        }
                    }
                }
            }

            let bar_w_px = (cols as f64 * sx).round() as i32;
            let mut bottom = pt + total_bar_h.round() as i32;
            if opts.includetext {
                let hri = opts.alttext.as_deref().unwrap_or(&symbol.meta.hri);
                if !hri.is_empty() {
                    let font_h = (opts.textsize.unwrap_or(10.0) * sy * 0.55).round().max(8.0);
                    let gap = (font_h * 0.25).round().max(2.0) as i32
                        + opts.textyoffset.unwrap_or(0.0).round() as i32;
                    let tw = text_pixel_width(hri, font_h);
                    let align = opts
                        .textxalign
                        .as_deref()
                        .unwrap_or("center")
                        .to_ascii_lowercase();
                    let tx = match align.as_str() {
                        "left" => pl as f64,
                        "right" => (pl + bar_w_px) as f64 - tw,
                        _ => pl as f64 + (bar_w_px as f64 - tw) / 2.0,
                    };
                    draw_bitmap_text(&mut rects, hri, tx, bottom as f64 + gap as f64, font_h);
                    bottom += gap + font_h.ceil() as i32 + 4;
                }
            }

            let total_w = (pl + bar_w_px + pr).max(1);
            let total_h = (bottom + pb).max(1);
            let (w, h, out) = rotate_rects(total_w, total_h, rects, rot);
            (w as u32, h as u32, out)
        }
        Geometry::HexGrid { .. } => (100, 100, Vec::new()),
    }
}

/// Encodes an RGBA8 image as PNG bytes.
pub fn encode_png_image(img: &RgbaImage) -> EncodeResult<Vec<u8>> {
    let mut out = Vec::with_capacity((img.width as usize) * (img.height as usize) * 2);
    {
        let mut encoder = png::Encoder::new(&mut out, img.width, img.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| EncodeError::payload("png", format!("PNG header error: {e}")))?;
        writer
            .write_image_data(&img.data)
            .map_err(|e| EncodeError::payload("png", format!("PNG encode error: {e}")))?;
    }
    Ok(out)
}

/// Renders a symbol to PNG bytes.
pub fn render_png(symbol: &Symbol, opts: &RenderOptions) -> EncodeResult<Vec<u8>> {
    let img = render_rgba(symbol, opts);
    encode_png_image(&img)
}

fn color_hex(c: [u8; 4]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

/// Renders a symbol to a self-contained SVG document with `viewBox="0 0 W H"` and vector-rect HRI.
pub fn render_svg(symbol: &Symbol, opts: &RenderOptions) -> String {
    let bg = parse_color(
        opts.backgroundcolor.as_deref().unwrap_or("FFFFFF"),
        [255, 255, 255, 255],
    );
    let fg = parse_color(opts.barcolor.as_deref().unwrap_or("000000"), [0, 0, 0, 255]);
    let rot = Rotation::parse(opts.rotate.as_deref());
    let bg_rect = if bg[3] > 0 {
        format!(
            "<rect width=\"100%\" height=\"100%\" fill=\"{}\"/>\n",
            color_hex(bg)
        )
    } else {
        String::new()
    };

    if let Geometry::HexGrid { cells, rings, .. } = &symbol.geometry {
        let hp = hex_params(symbol, opts);
        let mut body = bg_rect.clone();
        let (bx, by) = if let Some(&(cx, cy, _)) = rings.first() {
            (
                hp.pl + cx as f64 * hp.pitch_x,
                hp.pt + cy as f64 * hp.pitch_y,
            )
        } else {
            (hp.pl + 14.0 * hp.pitch_x, hp.pt + 17.1667 * hp.pitch_y)
        };
        if rings.is_empty() {
            for &(r, dark) in &DEFAULT_BULLSEYE_BANDS {
                body.push_str(&format!(
                    "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\" fill=\"{}\"/>\n",
                    bx,
                    by,
                    r * hp.pitch_x,
                    color_hex(if dark { fg } else { bg })
                ));
            }
        } else {
            for (idx, &(_, _, r)) in rings.iter().enumerate() {
                let col = if idx % 2 == 0 { fg } else { bg };
                body.push_str(&format!(
                    "<circle cx=\"{:.2}\" cy=\"{:.2}\" r=\"{:.2}\" fill=\"{}\"/>\n",
                    bx,
                    by,
                    r.abs() as f64 * hp.pitch_x,
                    color_hex(col)
                ));
            }
        }
        for &cell in cells {
            let (cx, cy) = hex_cell_center(cell, &hp);
            let rad = hp.pitch_x * 0.52;
            let mut pts = Vec::new();
            for i in 0..6 {
                let ang = (30.0 + 60.0 * i as f64).to_radians();
                pts.push(format!(
                    "{:.2},{:.2}",
                    cx + rad * ang.cos(),
                    cy + rad * ang.sin()
                ));
            }
            body.push_str(&format!(
                "<polygon points=\"{}\" fill=\"{}\"/>\n",
                pts.join(" "),
                color_hex(fg)
            ));
        }
        if rot == Rotation::N {
            return format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" width=\"{}\" height=\"{}\">\n{}</svg>\n",
                hp.width, hp.height, hp.width, hp.height, body
            );
        }
        let (tw, th, g_open, g_close) = match rot {
            Rotation::R => (
                hp.height,
                hp.width,
                format!("<g transform=\"translate({} 0) rotate(90)\">", hp.height),
                "</g>",
            ),
            Rotation::L => (
                hp.height,
                hp.width,
                format!("<g transform=\"translate(0 {}) rotate(-90)\">", hp.width),
                "</g>",
            ),
            Rotation::I => (
                hp.width,
                hp.height,
                format!(
                    "<g transform=\"translate({} {}) rotate(180)\">",
                    hp.width, hp.height
                ),
                "</g>",
            ),
            Rotation::N => unreachable!(),
        };
        return format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" width=\"{}\" height=\"{}\">\n{}{}{}{}</svg>\n",
            tw, th, tw, th, bg_rect, g_open, body.strip_prefix(&bg_rect).unwrap_or(&body), g_close
        );
    }

    let (rw, rh, rects) = layout_rects(symbol, opts, rot);
    let mut d = String::new();
    for r in &rects {
        if r.w > 0 && r.h > 0 {
            d.push_str(&format!("M{} {}h{}v{}h-{}z", r.x, r.y, r.w, r.h, r.w));
        }
    }
    let fg_path = if d.is_empty() {
        String::new()
    } else {
        format!("<path fill=\"{}\" d=\"{}\"/>\n", color_hex(fg), d)
    };
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {} {}\" width=\"{}\" height=\"{}\">\n{}{}</svg>\n",
        rw, rh, rw, rh, bg_rect, fg_path
    )
}
