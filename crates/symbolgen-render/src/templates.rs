//! Data-driven document and label templates rendered to RGBA / PNG.
//!
//! Every template accepts a JSON request (`fields` plus optional `dpi`) and
//! produces a raster page. Body text is drawn with the embedded vector face
//! (Lato Regular/Bold, SIL OFL 1.1); MRZ bands use the embedded OCR-B outlines
//! and barcodes use the module grid.

use crate::canvas::Canvas;
use crate::logo::evaluate_logo_budget;
use crate::mrz_layout::{self, MRZ_CHAR_PITCH_MM, MRZ_LINE_HEIGHT_MM};
use crate::{encode_png_image, RgbaImage};
use serde_json::{json, Map, Value};
use symbolgen_core::{encode_with_options, EncodeOptions, Symbol, SymbologyId};
use symbolgen_payload::{aamva, bcbp, gs1, mrz as payload_mrz};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextAlign {
    Left,
    Center,
    Right,
}

pub const TEMPLATE_NAMES: &[&str] = &[
    "bare_symbol",
    "product_label",
    "gs1_shipping_label",
    "gs1_sunrise_2027",
    "gs1_udi_label",
    "aamva_card",
    "boarding_pass_paper",
    "boarding_pass_wallet",
    "mrz_passport_page",
    "mrz_id_card",
    "mrz_visa",
    "tax_stamp_scene_label",
];

/// Rendered template page (RGBA pixels + metadata).
#[derive(Debug, Clone)]
pub struct TemplateOutput {
    pub template: String,
    pub width: u32,
    pub height: u32,
    pub width_mm: f64,
    pub height_mm: f64,
    pub dpi: f64,
    pub image: RgbaImage,
    pub meta: Value,
}

impl TemplateOutput {
    pub fn png(&self) -> Result<Vec<u8>, String> {
        encode_png_image(&self.image).map_err(|e| e.to_string())
    }
}

fn field<'a>(fields: &'a Value, key: &str) -> Option<&'a Value> {
    fields.get(key)
}

fn str_or(fields: &Value, key: &str, default: &str) -> String {
    field(fields, key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(default)
        .to_string()
}

fn num_or(fields: &Value, key: &str, default: f64) -> f64 {
    field(fields, key)
        .and_then(Value::as_f64)
        .unwrap_or(default)
}

fn encode_one(symbology: &str, text: &str, options: Option<&Value>) -> Result<Symbol, String> {
    let sym = SymbologyId::from_name(symbology)
        .ok_or_else(|| format!("Unknown symbology: {symbology}"))?;
    let opts = match options {
        Some(v) if v.is_object() => {
            serde_json::from_value::<EncodeOptions>(v.clone()).map_err(|e| e.to_string())?
        }
        _ => EncodeOptions::default(),
    };
    encode_with_options(sym, text, &opts).map_err(|e| e.to_string())
}

pub(crate) struct Doc {
    pub(crate) dpi: f64,
    pub(crate) ppm: f64,
    pub(crate) width_mm: f64,
    pub(crate) height_mm: f64,
    pub(crate) canvas: Canvas,
}

impl Doc {
    pub(crate) fn new(width_mm: f64, height_mm: f64, dpi: f64, background: [u8; 4]) -> Self {
        let ppm = dpi / 25.4;
        let width = (width_mm * ppm).round().max(1.0) as u32;
        let height = (height_mm * ppm).round().max(1.0) as u32;
        let img = RgbaImage {
            width,
            height,
            data: vec![0u8; (width as usize) * (height as usize) * 4],
        };
        let mut canvas = Canvas { image: img };
        canvas.fill(background);
        Doc {
            dpi,
            ppm,
            width_mm,
            height_mm,
            canvas,
        }
    }

    pub(crate) fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: [u8; 3]) {
        self.canvas.fill_rect(
            x * self.ppm,
            y * self.ppm,
            w * self.ppm,
            h * self.ppm,
            [color[0], color[1], color[2], 255],
        );
    }

    pub(crate) fn stroke_rect(&mut self, x: f64, y: f64, w: f64, h: f64, t: f64, color: [u8; 3]) {
        self.canvas.stroke_rect(
            x * self.ppm,
            y * self.ppm,
            w * self.ppm,
            h * self.ppm,
            t * self.ppm,
            [color[0], color[1], color[2], 255],
        );
    }

    pub(crate) fn line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64, t: f64, color: [u8; 3]) {
        self.canvas.draw_line(
            x1 * self.ppm,
            y1 * self.ppm,
            x2 * self.ppm,
            y2 * self.ppm,
            t * self.ppm,
            [color[0], color[1], color[2], 255],
        );
    }

    pub(crate) fn dashed_line(
        &mut self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        t: f64,
        dash: f64,
        gap: f64,
        color: [u8; 3],
    ) {
        self.canvas.draw_dashed_line(
            x1 * self.ppm,
            y1 * self.ppm,
            x2 * self.ppm,
            y2 * self.ppm,
            t * self.ppm,
            dash * self.ppm,
            gap * self.ppm,
            [color[0], color[1], color[2], 255],
        );
    }

    pub(crate) fn fill_circle(&mut self, cx: f64, cy: f64, r: f64, color: [u8; 3]) {
        self.canvas.fill_circle(
            cx * self.ppm,
            cy * self.ppm,
            r * self.ppm,
            [color[0], color[1], color[2], 255],
        );
    }

    pub(crate) fn stroke_circle(&mut self, cx: f64, cy: f64, r: f64, t: f64, color: [u8; 3]) {
        self.canvas.stroke_circle(
            cx * self.ppm,
            cy * self.ppm,
            r * self.ppm,
            t * self.ppm,
            [color[0], color[1], color[2], 255],
        );
    }

    pub(crate) fn stroke_ellipse(
        &mut self,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        t: f64,
        color: [u8; 3],
    ) {
        self.canvas.stroke_ellipse(
            cx * self.ppm,
            cy * self.ppm,
            rx * self.ppm,
            ry * self.ppm,
            t * self.ppm,
            [color[0], color[1], color[2], 255],
        );
    }

    pub(crate) fn fill_ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, color: [u8; 3]) {
        self.canvas.fill_ellipse(
            cx * self.ppm,
            cy * self.ppm,
            rx * self.ppm,
            ry * self.ppm,
            [color[0], color[1], color[2], 255],
        );
    }

    /// Draws text with its cap-height box starting at `y_top_mm`.
    /// `size_mm` is the capital-letter height; lowercase and descenders extend below
    /// the box by the font's natural proportions.
    pub(crate) fn text(
        &mut self,
        x: f64,
        y_top: f64,
        text: &str,
        size_mm: f64,
        color: [u8; 3],
        align: TextAlign,
        bold: bool,
    ) {
        let cap_px = (size_mm * self.ppm).max(0.5);
        let baseline = y_top * self.ppm + cap_px;
        let rgba = [color[0], color[1], color[2], 255];
        let pen_x = match align {
            TextAlign::Left => x * self.ppm,
            TextAlign::Center => x * self.ppm - Canvas::text_width(text, cap_px, bold) / 2.0,
            TextAlign::Right => x * self.ppm - Canvas::text_width(text, cap_px, bold),
        };
        self.canvas
            .draw_text(pen_x, baseline, text, cap_px, bold, rgba);
    }

    /// Draws text with extra letter spacing (`tracking` is in cap-height units, 0 = normal).
    pub(crate) fn text_tracked(
        &mut self,
        x: f64,
        y_top: f64,
        text: &str,
        size_mm: f64,
        color: [u8; 3],
        align: TextAlign,
        bold: bool,
        tracking: f64,
    ) {
        let cap_px = (size_mm * self.ppm).max(0.5);
        let baseline = y_top * self.ppm + cap_px;
        let tracking_px = tracking * cap_px;
        let rgba = [color[0], color[1], color[2], 255];
        let width = Canvas::text_width_tracked(text, cap_px, bold, tracking_px);
        let pen_x = match align {
            TextAlign::Left => x * self.ppm,
            TextAlign::Center => x * self.ppm - width / 2.0,
            TextAlign::Right => x * self.ppm - width,
        };
        self.canvas
            .draw_text_tracked(pen_x, baseline, text, cap_px, bold, tracking_px, rgba);
    }

    pub(crate) fn header_gradient(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        radius: f64,
        left: [u8; 3],
        right: [u8; 3],
    ) {
        self.canvas.fill_header_gradient(
            x * self.ppm,
            y * self.ppm,
            w * self.ppm,
            h * self.ppm,
            radius * self.ppm,
            [left[0], left[1], left[2], 255],
            [right[0], right[1], right[2], 255],
        );
    }

    pub(crate) fn round_corners(&mut self, radius_mm: f64) {
        self.canvas.round_corners(radius_mm * self.ppm);
    }

    /// Width of `text` in millimetres at the given font size.
    pub(crate) fn text_width(&self, text: &str, size_mm: f64) -> f64 {
        if text.is_empty() {
            return 0.0;
        }
        let cap_px = (size_mm * self.ppm).max(0.5);
        Canvas::text_width(text, cap_px, false) / self.ppm
    }

    /// Returns the font size to use so that `text` fits inside `max_width_mm`.
    /// Measured with the Bold weight (slightly wider) so Bold fits never overflow.
    pub(crate) fn fit_size(&self, text: &str, preferred_mm: f64, max_width_mm: f64) -> f64 {
        if text.is_empty() || max_width_mm <= 0.0 {
            return preferred_mm;
        }
        let cap_px = (preferred_mm * self.ppm).max(0.5);
        let width = Canvas::text_width(text, cap_px, true) / self.ppm;
        if width > max_width_mm && width > 0.0 {
            (preferred_mm * max_width_mm / width).max(0.8)
        } else {
            preferred_mm
        }
    }

    /// Draws text scaled down if needed to fit `max_width_mm`; returns the font size used.
    pub(crate) fn text_fit(
        &mut self,
        x: f64,
        y_top: f64,
        text: &str,
        size_mm: f64,
        color: [u8; 3],
        align: TextAlign,
        max_width_mm: f64,
        bold: bool,
    ) -> f64 {
        let size = self.fit_size(text, size_mm, max_width_mm);
        self.text(x, y_top, text, size, color, align, bold);
        size
    }

    /// Wraps `text` into lines no wider than `max_width_mm` at `size_mm`.
    pub(crate) fn wrap_text(&self, text: &str, size_mm: f64, max_width_mm: f64) -> Vec<String> {
        let mut out = Vec::new();
        for raw in text.lines() {
            let mut line = String::new();
            for word in raw.split_whitespace() {
                let candidate = if line.is_empty() {
                    word.to_string()
                } else {
                    format!("{line} {word}")
                };
                if !line.is_empty() && self.text_width(&candidate, size_mm) > max_width_mm {
                    out.push(std::mem::take(&mut line));
                    line = word.to_string();
                } else {
                    line = candidate;
                }
            }
            out.push(line);
        }
        out
    }

    pub(crate) fn rotated_text(
        &mut self,
        cx: f64,
        cy: f64,
        text: &str,
        size_mm: f64,
        angle: f64,
        color: [u8; 3],
        bold: bool,
    ) {
        let cap_px = (size_mm * self.ppm).max(0.5);
        self.canvas.draw_text_rotated(
            cx * self.ppm,
            cy * self.ppm,
            text,
            cap_px,
            angle,
            bold,
            [color[0], color[1], color[2], 255],
        );
    }

    /// Draws a symbol with its top-left quiet-zone corner at `(x, y)`; returns the total size in mm.
    pub(crate) fn symbol(
        &mut self,
        symbol: &Symbol,
        x: f64,
        y: f64,
        module_mm: f64,
        color: [u8; 3],
    ) -> (f64, f64) {
        let (w, h, modules) = symbol.core_matrix();
        let qz = symbol.meta.quiet_zone as f64;
        for row in 0..h {
            for col in 0..w {
                if modules[(row * w + col) as usize] != 0 {
                    self.rect(
                        x + (col as f64 + qz) * module_mm,
                        y + (row as f64 + qz) * module_mm,
                        module_mm,
                        module_mm,
                        color,
                    );
                }
            }
        }
        (
            (w as f64 + 2.0 * qz) * module_mm,
            (h as f64 + 2.0 * qz) * module_mm,
        )
    }

    /// Draws a linear symbol stretched to `height_mm`; horizontal quiet zones are
    /// reserved inside `max_width_mm`. Bars start exactly at `y`.
    pub(crate) fn linear_symbol(
        &mut self,
        symbol: &Symbol,
        x: f64,
        y: f64,
        max_width_mm: f64,
        height_mm: f64,
        color: [u8; 3],
    ) -> (f64, f64) {
        let (w, _, modules) = symbol.core_matrix();
        let qz = symbol.meta.quiet_zone as f64;
        let total = w as f64 + 2.0 * qz;
        let module_mm = max_width_mm / total;
        for col in 0..w {
            if modules[col as usize] != 0 {
                self.rect(
                    x + (col as f64 + qz) * module_mm,
                    y,
                    module_mm,
                    height_mm,
                    color,
                );
            }
        }
        (max_width_mm, height_mm)
    }

    pub(crate) fn mrz_lines(
        &mut self,
        lines: &[String],
        format_hint: Option<&str>,
        x: f64,
        y: f64,
        color: [u8; 3],
    ) -> Result<(), String> {
        let block = mrz_layout::render_mrz_lines(
            lines,
            format_hint,
            self.dpi,
            0.0,
            [color[0], color[1], color[2], 255],
            [0, 0, 0, 0],
        )?;
        // Blit the glyph coverage so the band background shows through and edges stay smooth.
        let src = &block.image;
        for py in 0..src.height {
            for px in 0..src.width {
                let idx = ((py * src.width + px) * 4) as usize;
                let coverage = src.data[idx + 3] as f64 / 255.0;
                if coverage > 0.0 {
                    let tx = x * self.ppm + px as f64;
                    let ty = y * self.ppm + py as f64;
                    self.canvas.blend(
                        tx.floor() as i32,
                        ty.floor() as i32,
                        [color[0], color[1], color[2], 255],
                        coverage,
                    );
                }
            }
        }
        Ok(())
    }

    pub(crate) fn watermark(&mut self, text: &str, color: [u8; 3]) {
        let size = (self.width_mm.min(self.height_mm) * 0.06).clamp(2.6, 4.6);
        let step_x = self.width_mm * 0.52;
        let step_y = self.height_mm * 0.36;
        let mut y = self.height_mm * 0.22;
        while y < self.height_mm + step_y * 0.4 {
            let mut x = self.width_mm * 0.12;
            while x < self.width_mm + step_x * 0.4 {
                self.rotated_text(x, y, text, size, -0.32, color, false);
                x += step_x;
            }
            y += step_y;
        }
    }

    pub(crate) fn finish(self, template: &str, mut meta: Value) -> TemplateOutput {
        if let Value::Object(map) = &mut meta {
            map.insert("template".into(), json!(template));
            map.insert("widthMm".into(), json!(self.width_mm));
            map.insert("heightMm".into(), json!(self.height_mm));
            map.insert("dpi".into(), json!(self.dpi));
            map.insert("width".into(), json!(self.canvas.width()));
            map.insert("height".into(), json!(self.canvas.height()));
        }
        let width = self.canvas.width();
        let height = self.canvas.height();
        TemplateOutput {
            template: template.to_string(),
            width,
            height,
            width_mm: self.width_mm,
            height_mm: self.height_mm,
            dpi: self.dpi,
            image: self.canvas.into_image(),
            meta,
        }
    }
}

pub(crate) const BLACK: [u8; 3] = [20, 20, 20];
pub(crate) const INK: [u8; 3] = [16, 16, 16];
pub(crate) const WHITE: [u8; 3] = [255, 255, 255];
pub(crate) const GRAY: [u8; 3] = [110, 110, 110];
/// Shared header gradient used by every template header band.
pub(crate) const HEADER_L: [u8; 3] = [29, 63, 143];
pub(crate) const HEADER_R: [u8; 3] = [57, 109, 213];

fn render_bare_symbol(
    fields: &Value,
    dpi: f64,
    logo: Option<&RgbaImage>,
) -> Result<TemplateOutput, String> {
    let symbology = str_or(fields, "symbology", "qrcode");
    let text = str_or(fields, "text", "HELLO");
    let symbol = encode_one(&symbology, &text, fields.get("options"))?;
    let margin = num_or(fields, "marginMm", 3.0);
    let (cw, ch, _) = symbol.core_matrix();
    let qz = symbol.meta.quiet_zone as f64;
    let is_matrix = ch > 1;
    let module_mm = num_or(fields, "moduleMm", if is_matrix { 0.8 } else { 0.33 });
    let bar_height = num_or(fields, "heightMm", 15.0);
    let width_mm = (cw as f64 + 2.0 * qz) * module_mm + 2.0 * margin;
    let height_mm = if is_matrix {
        (ch as f64 + 2.0 * qz) * module_mm + 2.0 * margin
    } else {
        bar_height + 2.0 * qz * module_mm + 2.0 * margin
    };
    let mut doc = Doc::new(width_mm, height_mm, dpi, [255, 255, 255, 255]);
    let (drawn_w, drawn_h) = if is_matrix {
        doc.symbol(&symbol, margin, margin, module_mm, INK)
    } else {
        let (w, h) = doc.linear_symbol(
            &symbol,
            margin,
            margin,
            width_mm - 2.0 * margin,
            bar_height,
            INK,
        );
        (w, h)
    };
    let mut meta = json!({
        "symbology": symbology,
        "text": text,
        "moduleMm": module_mm,
        "quietZoneModules": qz,
        "symbolWidthMm": drawn_w,
        "symbolHeightMm": drawn_h,
        "hri": symbol.meta.hri,
    });
    if let Some(logo_img) = logo {
        let allow_over = field(fields, "allowOverBudget")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let logo_modules = 5.0;
        let rect = (
            cw as f64 / 2.0 - logo_modules / 2.0,
            ch as f64 / 2.0 - logo_modules / 2.0,
            logo_modules,
            logo_modules,
        );
        let report = evaluate_logo_budget(&symbol, rect)?;
        if !report.ok && !allow_over {
            return Err(format!("Logo rejected: {}", report.recommendation));
        }
        let size_mm = logo_modules * module_mm;
        let cx = width_mm / 2.0;
        let cy = height_mm / 2.0;
        let bx = cx - size_mm / 2.0 - 0.4;
        let by = cy - size_mm / 2.0 - 0.4;
        doc.rect(bx, by, size_mm + 0.8, size_mm + 0.8, WHITE);
        let logo_w = (size_mm * dpi / 25.4).round() as u32;
        let scaled = resize_rgba(logo_img, logo_w.max(1), logo_w.max(1));
        doc.canvas.draw_image(
            (bx + 0.4) * doc.ppm,
            (by + 0.4) * doc.ppm,
            size_mm * doc.ppm,
            size_mm * doc.ppm,
            &scaled,
        );
        meta["logo"] = json!({
            "modules": logo_modules,
            "ok": report.ok,
            "coveredPercent": report.covered_percent,
            "budgetPercent": report.budget_percent,
            "recommendation": report.recommendation,
            "ecLevel": report.ec_level,
        });
    }
    Ok(doc.finish("bare_symbol", meta))
}

fn resize_rgba(img: &RgbaImage, width: u32, height: u32) -> RgbaImage {
    let mut out = vec![0u8; (width as usize) * (height as usize) * 4];
    if img.width == 0 || img.height == 0 {
        return RgbaImage {
            width,
            height,
            data: out,
        };
    }
    for y in 0..height {
        for x in 0..width {
            let sx = (x as f64 / width as f64 * img.width as f64).floor() as u32;
            let sy = (y as f64 / height as f64 * img.height as f64).floor() as u32;
            let s = ((sy.min(img.height - 1) * img.width + sx.min(img.width - 1)) * 4) as usize;
            let d = ((y * width + x) * 4) as usize;
            out[d..d + 4].copy_from_slice(&img.data[s..s + 4]);
        }
    }
    RgbaImage {
        width,
        height,
        data: out,
    }
}

/// Draws a barcode inside a box, adapting to 2D matrices, wide stacked symbols and linear codes.
fn draw_symbol_in_box(doc: &mut Doc, symbol: &Symbol, x: f64, y: f64, w: f64, h: f64) {
    let (cw, ch, _) = symbol.core_matrix();
    let qz = symbol.meta.quiet_zone as f64;
    if ch > 1 {
        let aspect = cw as f64 / ch as f64;
        if aspect >= 2.5 {
            // Wide stacked symbol (for example PDF417): keep the module width readable
            // and give rows a taller pitch so the code fills the box height.
            let module_mm = w / (cw as f64 + 2.0 * qz);
            let usable_h = (h - 2.0 * qz * module_mm).max(1.0);
            let row_mm = (usable_h / ch as f64).clamp(0.45, 3.0);
            let drawn_h = ch as f64 * row_mm + 2.0 * qz * module_mm;
            let top = y + ((h - drawn_h) / 2.0).max(0.0);
            let drawn_w = (cw as f64 + 2.0 * qz) * module_mm;
            doc.rect(x - 1.0, y - 1.0, w + 2.0, h + 2.0, WHITE);
            doc.symbol_rows(symbol, x + (w - drawn_w) / 2.0, top, module_mm, row_mm, INK);
        } else {
            let module_mm = (w / (cw as f64 + 2.0 * qz)).min(h / (ch as f64 + 2.0 * qz));
            let drawn_w = (cw as f64 + 2.0 * qz) * module_mm;
            let drawn_h = (ch as f64 + 2.0 * qz) * module_mm;
            doc.rect(x - 1.0, y - 1.0, w + 2.0, h + 2.0, WHITE);
            doc.symbol(
                symbol,
                x + (w - drawn_w) / 2.0,
                y + (h - drawn_h) / 2.0,
                module_mm,
                INK,
            );
        }
    } else {
        let bar_h = h.clamp(4.0, 18.0);
        doc.rect(x - 1.0, y - 1.0, w + 2.0, h + 2.0, WHITE);
        doc.linear_symbol(symbol, x, y + (h - bar_h) / 2.0, w, bar_h, INK);
    }
}

fn render_product_label(fields: &Value, dpi: f64) -> Result<TemplateOutput, String> {
    let width = num_or(fields, "widthMm", 60.0);
    let height = num_or(fields, "heightMm", 40.0);
    let name = str_or(fields, "name", "Demo Product 500 g");
    let price = str_or(fields, "price", "4.99");
    let currency = str_or(fields, "currency", "USD");
    let symbology = str_or(fields, "symbology", "ean13");
    let text = str_or(fields, "text", "5901234123457");
    let symbol = encode_one(&symbology, &text, fields.get("options"))?;
    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    doc.stroke_rect(1.2, 1.2, width - 2.4, height - 2.4, 0.3, [70, 70, 74]);

    // Product name on its own line so it never collides with the price block.
    doc.text_fit(
        4.0,
        3.8,
        &name,
        2.4,
        INK,
        TextAlign::Left,
        width - 8.0,
        true,
    );
    let price_text = format!("{currency} {price}");
    let price_size = doc.fit_size(&price_text, 4.3, width - 8.0);
    doc.text(
        width - 4.0,
        8.2,
        &price_text,
        price_size,
        INK,
        TextAlign::Right,
        true,
    );
    let divider_y = (8.2 + price_size + 2.4).max(14.5);
    doc.line(4.0, divider_y, width - 4.0, divider_y, 0.2, [190, 190, 190]);

    let left = 4.0;
    let avail_w = width - 8.0;
    let top = divider_y + 2.2;
    let footer_h = 5.2;
    let is_matrix = symbol.core_matrix().1 > 1;
    let hri_h = if is_matrix { 0.0 } else { 3.9 };
    let avail_h = (height - footer_h - top - hri_h - 1.2).max(4.0);
    if is_matrix {
        let (cw, ch, _) = symbol.core_matrix();
        let qz = symbol.meta.quiet_zone as f64;
        let total_w = cw as f64 + 2.0 * qz;
        let total_h = ch as f64 + 2.0 * qz;
        let module_mm = (avail_w / total_w).min(avail_h / total_h).min(1.2);
        let drawn_w = total_w * module_mm;
        let drawn_h = total_h * module_mm;
        doc.symbol(
            &symbol,
            (width - drawn_w) / 2.0,
            top + (avail_h - drawn_h) / 2.0,
            module_mm,
            INK,
        );
    } else {
        let bar_h = avail_h.clamp(6.0, 16.0);
        doc.linear_symbol(&symbol, left, top, avail_w, bar_h, INK);
        doc.text_fit(
            width / 2.0,
            top + bar_h + 1.2,
            &symbol.meta.hri,
            2.2,
            INK,
            TextAlign::Center,
            avail_w,
            false,
        );
    }
    doc.text(
        4.0,
        height - 4.4,
        "SPECIMEN",
        1.7,
        GRAY,
        TextAlign::Left,
        false,
    );
    doc.text(
        width - 4.0,
        height - 4.2,
        &symbology.to_ascii_uppercase(),
        1.4,
        GRAY,
        TextAlign::Right,
        false,
    );
    Ok(doc.finish(
        "product_label",
        json!({"name": name, "price": price, "currency": currency, "symbology": symbology, "text": text}),
    ))
}
fn gs1_elements_to_fnc1(hri: &str) -> Result<String, String> {
    let els = gs1::parse_elements(hri)?;
    Ok(gs1::to_fnc1_string(&els))
}

fn render_gs1_shipping_label(fields: &Value, dpi: f64) -> Result<TemplateOutput, String> {
    let width = num_or(fields, "widthMm", 100.0);
    let height = num_or(fields, "heightMm", 150.0);
    let sscc = str_or(fields, "sscc", "109506000000000017");
    let top_hri = match field(fields, "top").and_then(Value::as_str) {
        Some(s) => s.to_string(),
        None => format!("(00){sscc}(420)12345"),
    };
    let bottom_hri = str_or(fields, "bottom", "(10)L2601A(17)281130(21)S00000001");
    let top_text = gs1_elements_to_fnc1(&top_hri)?;
    let bottom_text = gs1_elements_to_fnc1(&bottom_hri)?;
    let top_symbol = encode_one("gs1-128", &top_text, None)?;
    let bottom_symbol = encode_one("gs1-128", &bottom_text, None)?;
    let recipient = str_or(
        fields,
        "recipient",
        "ACME RECEIVING\n100 WAREHOUSE WAY\nNEW YORK NY 10001",
    );
    let destination = str_or(fields, "destination", "NEW YORK, NY\nHUB 07 / DOCK 12");
    let margin = 6.0;
    let inner_w = width - 2.0 * margin;
    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    doc.stroke_rect(1.5, 1.5, width - 3.0, height - 3.0, 0.4, BLACK);

    // Header band.
    let header_bottom = 18.0;
    doc.header_gradient(
        2.0,
        2.0,
        width - 4.0,
        header_bottom - 2.0,
        1.0,
        HEADER_L,
        HEADER_R,
    );
    let spec_w = doc.text_width("SPECIMEN", 2.3);
    doc.text(
        width - margin,
        8.1,
        "SPECIMEN",
        2.3,
        [200, 210, 225],
        TextAlign::Right,
        true,
    );
    let title_size = doc.fit_size("GS1-128 SHIPPING LABEL", 4.4, inner_w - spec_w - 4.0);
    doc.text(
        margin,
        header_bottom / 2.0 - title_size / 2.0 + 0.4,
        "GS1-128 SHIPPING LABEL",
        title_size,
        WHITE,
        TextAlign::Left,
        true,
    );

    // Recipient block.
    doc.text(margin, 23.8, "SHIP TO", 1.8, GRAY, TextAlign::Left, true);
    let recipient_lines: Vec<String> = recipient
        .lines()
        .map(|line| line.trim().to_string())
        .filter(|line| !line.is_empty())
        .take(4)
        .collect();
    let mut y = 27.4;
    for line in &recipient_lines {
        doc.text_fit(margin, y, line, 2.9, INK, TextAlign::Left, inner_w, true);
        y += 5.2;
    }
    let rule1 = (y + 2.0).max(47.0);
    doc.line(margin, rule1, width - margin, rule1, 0.3, BLACK);

    // SSCC / routing barcode.
    let label1_y = rule1 + 3.2;
    doc.text(
        margin,
        label1_y,
        "SSCC / ROUTING",
        1.8,
        GRAY,
        TextAlign::Left,
        false,
    );
    let bar1_y = label1_y + 4.0;
    let bar1_h = 22.0;
    doc.linear_symbol(&top_symbol, margin, bar1_y, inner_w, bar1_h, INK);
    let top_hri_text = split_hri_groups(&top_hri);
    let hri1_y = bar1_y + bar1_h + 2.4;
    doc.text_fit(
        margin,
        hri1_y,
        &top_hri_text,
        2.4,
        INK,
        TextAlign::Left,
        inner_w,
        false,
    );
    let rule2 = (hri1_y + 6.0).max(91.0);
    doc.dashed_line(margin, rule2, width - margin, rule2, 0.3, 2.0, 1.5, GRAY);

    // Traceability barcode.
    let label2_y = rule2 + 3.4;
    doc.text(
        margin,
        label2_y,
        "CONTENTS / TRACEABILITY",
        1.8,
        GRAY,
        TextAlign::Left,
        false,
    );
    let bar2_y = label2_y + 4.0;
    let bar2_h = 18.0;
    doc.linear_symbol(&bottom_symbol, margin, bar2_y, inner_w, bar2_h, INK);
    let bottom_hri_text = split_hri_groups(&bottom_hri);
    let mut hri_y = bar2_y + bar2_h + 2.4;
    for line in doc.wrap_text(&bottom_hri_text, 2.4, inner_w) {
        doc.text_fit(
            margin,
            hri_y,
            &line,
            2.4,
            INK,
            TextAlign::Left,
            inner_w,
            false,
        );
        hri_y += 4.0;
    }

    // Destination block at the bottom.
    let rule3 = (hri_y + 2.4).max(height - 24.0);
    doc.line(margin, rule3, width - margin, rule3, 0.25, [190, 190, 190]);
    doc.text(
        margin,
        rule3 + 2.8,
        "DESTINATION",
        1.7,
        GRAY,
        TextAlign::Left,
        true,
    );
    let mut dest_y = rule3 + 6.2;
    for line in destination
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(3)
    {
        doc.text_fit(
            margin,
            dest_y,
            &line.to_ascii_uppercase(),
            2.6,
            INK,
            TextAlign::Left,
            inner_w,
            true,
        );
        dest_y += 4.5;
    }
    doc.text(
        width / 2.0,
        height - 7.0,
        "TEST LABEL - NOT FOR SHIPMENT",
        1.8,
        GRAY,
        TextAlign::Center,
        false,
    );
    Ok(doc.finish(
        "gs1_shipping_label",
        json!({"sscc": sscc, "top": top_hri, "bottom": bottom_hri, "topHri": top_hri, "bottomHri": bottom_hri}),
    ))
}
fn split_hri_groups(hri: &str) -> String {
    // Rebuild "(01)123(10)ABC" into readable groups separated by spaces.
    let els = gs1::parse_elements(hri).unwrap_or_default();
    els.iter()
        .map(|e| format!("({}){}", e.ai, e.value))
        .collect::<Vec<_>>()
        .join(" ")
}

fn ean13_from_gtin14(gtin: &str) -> String {
    if gtin.len() == 14 {
        gtin[1..].to_string()
    } else {
        gtin.to_string()
    }
}

fn render_gs1_sunrise(fields: &Value, dpi: f64) -> Result<TemplateOutput, String> {
    let width = num_or(fields, "widthMm", 70.0);
    let height = num_or(fields, "heightMm", 45.0);
    let gtin = str_or(fields, "gtin", "09506000134352");
    let lot = str_or(fields, "lot", "L2601A");
    let expiry = str_or(fields, "expiry", "281130");
    let serial = str_or(fields, "serial", "S00000001");
    let name = str_or(fields, "name", "Demo Product 500 g");
    let price = str_or(fields, "price", "4.99");
    let hri = format!("(01){gtin}(17){expiry}(10){lot}(21){serial}");
    let fnc1 = gs1_elements_to_fnc1(&hri)?;
    let dm = encode_one("gs1datamatrix", &fnc1, None)?;
    let ean_text = ean13_from_gtin14(&gtin);
    let ean = encode_one("ean13", &ean_text, None).ok();

    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    doc.stroke_rect(1.2, 1.2, width - 2.4, height - 2.4, 0.3, BLACK);
    let header_bottom = 8.2;
    doc.header_gradient(
        1.2,
        1.2,
        width - 2.4,
        header_bottom - 1.2,
        0.8,
        HEADER_L,
        HEADER_R,
    );
    let spec_w = doc.text_width("SPECIMEN", 1.9);
    doc.text(
        width - 3.5,
        3.8,
        "SPECIMEN",
        1.9,
        [200, 210, 225],
        TextAlign::Right,
        true,
    );
    let title_size = doc.fit_size("GS1 SUNRISE 2027", 2.4, width - 8.0 - spec_w - 3.0);
    doc.text(
        3.5,
        header_bottom / 2.0 - title_size / 2.0 + 0.25,
        "GS1 SUNRISE 2027",
        title_size,
        WHITE,
        TextAlign::Left,
        true,
    );

    // Name and price row.
    let price_text = format!("USD {price}");
    let price_size = doc.fit_size(&price_text, 2.7, width * 0.46);
    let price_w = doc.text_width(&price_text, price_size);
    doc.text(
        width - 4.0,
        10.2,
        &price_text,
        price_size,
        INK,
        TextAlign::Right,
        true,
    );
    doc.text_fit(
        4.0,
        10.4,
        &name,
        2.25,
        INK,
        TextAlign::Left,
        (width - 8.0 - price_w - 3.0).max(12.0),
        true,
    );

    // Left: GS1 DataMatrix.
    let dm_x = 4.0;
    let dm_y = 15.2;
    let dm_w = (width * 0.38).max(18.0);
    let dm_h = 20.5;
    let (cw, ch, _) = dm.core_matrix();
    let qz = dm.meta.quiet_zone as f64;
    let module_mm = (dm_w / (cw as f64 + 2.0 * qz)).min(dm_h / (ch as f64 + 2.0 * qz));
    let drawn_w = (cw as f64 + 2.0 * qz) * module_mm;
    let drawn_h = (ch as f64 + 2.0 * qz) * module_mm;
    doc.rect(dm_x, dm_y, dm_w, dm_h, WHITE);
    doc.symbol(
        &dm,
        dm_x + (dm_w - drawn_w) / 2.0,
        dm_y + (dm_h - drawn_h) / 2.0,
        module_mm,
        INK,
    );
    doc.text(
        dm_x + dm_w / 2.0,
        dm_y + dm_h + 1.2,
        "GS1 DataMatrix",
        1.55,
        GRAY,
        TextAlign::Center,
        false,
    );

    // Right: EAN-13 plus lot, expiry and serial.
    let right_x = dm_x + dm_w + 4.0;
    let right_w = width - 4.0 - right_x;
    if let Some(ean_sym) = &ean {
        let bar_h = 10.5;
        doc.linear_symbol(ean_sym, right_x, 15.8, right_w, bar_h, INK);
        doc.text_fit(
            right_x + right_w / 2.0,
            15.8 + bar_h + 1.2,
            &ean_sym.meta.hri,
            1.9,
            INK,
            TextAlign::Center,
            right_w,
            false,
        );
    }
    let mut info_y = 30.8;
    doc.text_fit(
        right_x,
        info_y,
        &format!("LOT {lot}"),
        1.95,
        INK,
        TextAlign::Left,
        right_w,
        false,
    );
    info_y += 3.5;
    let expiry_text = if expiry.len() == 6 {
        format!(
            "EXP 20{}-{}-{}",
            &expiry[0..2],
            &expiry[2..4],
            &expiry[4..6]
        )
    } else {
        format!("EXP {expiry}")
    };
    doc.text_fit(
        right_x,
        info_y,
        &expiry_text,
        1.95,
        INK,
        TextAlign::Left,
        right_w,
        false,
    );
    info_y += 3.5;
    doc.text_fit(
        right_x,
        info_y,
        &format!("SN {serial}"),
        1.75,
        GRAY,
        TextAlign::Left,
        right_w,
        false,
    );

    doc.text_fit(
        4.0,
        height - 4.4,
        &format!("(01){gtin}"),
        1.6,
        GRAY,
        TextAlign::Left,
        width - 8.0,
        false,
    );
    Ok(doc.finish(
        "gs1_sunrise_2027",
        json!({"gtin": gtin, "lot": lot, "expiry": expiry, "serial": serial, "hri": hri, "ean13": ean_text}),
    ))
}
fn render_gs1_udi(fields: &Value, dpi: f64) -> Result<TemplateOutput, String> {
    let width = num_or(fields, "widthMm", 100.0);
    let height = num_or(fields, "heightMm", 60.0);
    let gtin = str_or(fields, "gtin", "09506000134352");
    let lot = str_or(fields, "lot", "L2601A");
    let expiry = str_or(fields, "expiry", "281130");
    let production = str_or(fields, "productionDate", "260307");
    let serial = str_or(fields, "serial", "S00000001");
    let manufacturer = str_or(fields, "manufacturer", "DEMO MEDICAL DEVICES INC.");
    let device = str_or(fields, "deviceName", "Demo Sterile Catheter Kit");
    let hri = format!("(01){gtin}(11){production}(17){expiry}(10){lot}(21){serial}");
    let fnc1 = gs1_elements_to_fnc1(&hri)?;
    let dm = encode_one("gs1datamatrix", &fnc1, None)?;
    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    doc.stroke_rect(1.2, 1.2, width - 2.4, height - 2.4, 0.3, BLACK);

    // Header band.
    let header_bottom = 10.5;
    doc.header_gradient(
        1.2,
        1.2,
        width - 2.4,
        header_bottom - 1.2,
        0.8,
        HEADER_L,
        HEADER_R,
    );
    let spec_w = doc.text_width("SPECIMEN", 2.0);
    doc.text(
        width - 4.0,
        4.3,
        "SPECIMEN",
        2.0,
        [200, 210, 225],
        TextAlign::Right,
        true,
    );
    let title_size = doc.fit_size("GS1 UDI LABEL", 2.8, width - 8.0 - spec_w - 3.0);
    doc.text(
        4.0,
        header_bottom / 2.0 - title_size / 2.0 + 0.3,
        "GS1 UDI LABEL",
        title_size,
        WHITE,
        TextAlign::Left,
        true,
    );

    // Left: DataMatrix carrier in a clean white field.
    let dm_x = 4.0;
    let dm_y = 14.0;
    let dm_w = 32.0;
    let dm_h = 32.0;
    let (cw, ch, _) = dm.core_matrix();
    let qz = dm.meta.quiet_zone as f64;
    let module_mm = (dm_w / (cw as f64 + 2.0 * qz)).min(dm_h / (ch as f64 + 2.0 * qz));
    let drawn_w = (cw as f64 + 2.0 * qz) * module_mm;
    let drawn_h = (ch as f64 + 2.0 * qz) * module_mm;
    doc.symbol(
        &dm,
        dm_x + (dm_w - drawn_w) / 2.0,
        dm_y + (dm_h - drawn_h) / 2.0,
        module_mm,
        INK,
    );
    doc.text(
        dm_x + dm_w / 2.0,
        dm_y + dm_h + 1.4,
        "UDI CARRIER: GS1 DATAMATRIX",
        1.55,
        GRAY,
        TextAlign::Center,
        false,
    );

    // Right: product information.
    let x = 42.0;
    let right_w = width - 4.0 - x;
    doc.text_fit(x, 13.8, &device, 2.7, INK, TextAlign::Left, right_w, true);
    doc.text_fit(
        x,
        18.8,
        &manufacturer,
        2.0,
        INK,
        TextAlign::Left,
        right_w,
        false,
    );
    doc.line(x, 22.6, width - 4.0, 22.6, 0.2, [150, 150, 154]);

    doc.text_fit(
        x,
        25.2,
        &format!("DI (01) {gtin}"),
        2.15,
        INK,
        TextAlign::Left,
        right_w,
        false,
    );
    doc.text_fit(
        x,
        29.4,
        &format!("PI (10) {lot}  (17) {expiry}"),
        2.15,
        INK,
        TextAlign::Left,
        right_w,
        false,
    );
    doc.text_fit(
        x,
        33.6,
        &format!("PI (11) {production}  (21) {serial}"),
        2.15,
        INK,
        TextAlign::Left,
        right_w,
        false,
    );
    doc.line(x, 38.6, width - 4.0, 38.6, 0.15, [190, 190, 194]);
    doc.text_fit(
        x,
        41.4,
        "FNC1 element string is encoded in the DataMatrix.",
        1.7,
        GRAY,
        TextAlign::Left,
        right_w,
        false,
    );
    doc.text_fit(
        x,
        44.8,
        &format!("(01){gtin}(10){lot}(17){expiry}(21){serial}"),
        1.55,
        GRAY,
        TextAlign::Left,
        right_w,
        false,
    );
    doc.text(
        width / 2.0,
        height - 4.6,
        "TEST LABEL - NOT A REAL UDI RECORD",
        1.75,
        GRAY,
        TextAlign::Center,
        false,
    );
    Ok(doc.finish(
        "gs1_udi_label",
        json!({"gtin": gtin, "lot": lot, "expiry": expiry, "serial": serial, "hri": hri}),
    ))
}
fn default_aamva_record() -> Value {
    json!({
        "jurisdiction": "CA", "version": "10", "cardType": "DL",
        "lastName": "SAMPLE", "firstName": "JORDAN", "middleName": "A",
        "licenseNumber": "D12345678",
        "birthDate": "19900102", "issueDate": "20200103", "expiryDate": "20300104",
        "sexCode": "F", "eyeColor": "BRO", "hairColor": "BRO",
        "height": "070 in", "weightLbs": "150 lb",
        "street": "1234 SPECIMEN AVE", "city": "SACRAMENTO", "postal": "95814",
        "country": "USA", "vehicleClass": "C", "restrictions": "NONE",
        "endorsements": "NONE", "documentDiscriminator": "DD1234567890123456",
        "complianceType": "F", "cardRevisionDate": "01012020"
    })
}

fn format_date_us(raw: &str) -> String {
    let digits: String = raw.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.len() == 8 {
        let year_first = digits[0..4]
            .parse::<u32>()
            .map(|v| (1900..=2099).contains(&v))
            .unwrap_or(false);
        if year_first {
            return format!("{}/{}/{}", &digits[4..6], &digits[6..8], &digits[0..4]);
        }
        let year_last = digits[4..8]
            .parse::<u32>()
            .map(|v| (1900..=2099).contains(&v))
            .unwrap_or(false);
        if year_last {
            return format!("{}/{}/{}", &digits[0..2], &digits[2..4], &digits[4..8]);
        }
    }
    raw.to_string()
}

const AAMVA_INK: [u8; 3] = [10, 22, 46];
const AAMVA_LABEL: [u8; 3] = [108, 121, 142];
const AAMVA_MUTED: [u8; 3] = [146, 155, 170];
const AAMVA_WAVE: [u8; 3] = [231, 237, 247];
const AAMVA_PINK: [u8; 3] = [244, 206, 210];
const AAMVA_PHOTO_BG: [u8; 3] = [221, 227, 236];
const AAMVA_PHOTO_FG: [u8; 3] = [178, 189, 205];
const AAMVA_PHOTO_BORDER: [u8; 3] = [198, 205, 216];
const AAMVA_STRIPE: [u8; 3] = [43, 47, 54];

/// Fine wavy guilloche lines across the card face, like security-printed card stock.
fn draw_card_guilloche(doc: &mut Doc, width: f64, height: f64) {
    let step = 0.95;
    let mut k = 0usize;
    let mut base = 0.4;
    while base < height + 1.0 {
        let mut prev: Option<(f64, f64)> = None;
        let mut x = -1.0;
        while x <= width + 1.0 {
            let y = base
                + (x * 0.55 + k as f64 * 1.7).sin() * 0.30
                + (x * 0.21 + k as f64 * 0.6).cos() * 0.16;
            if let Some((px, py)) = prev {
                doc.line(px, py, x, y, 0.09, AAMVA_WAVE);
            }
            prev = Some((x, y));
            x += 2.0;
        }
        base += step;
        k += 1;
    }
}

/// Pink two-line security watermark ("SPECIMEN" + "NOT A REAL ID") rotated clockwise.
fn draw_card_watermark(doc: &mut Doc, cx: f64, cy: f64) {
    let angle = -0.50f64;
    doc.rotated_text(cx, cy, "SPECIMEN", 3.9, angle, AAMVA_PINK, true);
    let (ox, oy) = (-3.4, 3.25);
    let cos = angle.cos();
    let sin = angle.sin();
    let sx = cx + ox * cos - oy * sin;
    let sy = cy + ox * sin + oy * cos;
    doc.rotated_text(sx, sy, "NOT A REAL ID", 1.5, angle, AAMVA_PINK, true);
}

fn render_aamva_card(fields: &Value, dpi: f64) -> Result<TemplateOutput, String> {
    let width = 85.6;
    let height = 54.0;
    let side = str_or(fields, "side", "front").to_lowercase();
    let mut record = field(fields, "record")
        .cloned()
        .unwrap_or_else(default_aamva_record);
    if let Some(obj) = record.as_object_mut() {
        obj.entry("cardType".to_string())
            .or_insert_with(|| json!("DL"));
    }
    let state = str_or(&record, "jurisdiction", "CA").to_uppercase();
    let (state_name, iin) = match aamva::find_jurisdiction(&state) {
        Some(row) => (row.1.to_string(), row.2.to_string()),
        None => (state.clone(), String::new()),
    };
    let card_type = str_or(&record, "cardType", "DL").to_ascii_uppercase();
    let card_label = if card_type == "ID" {
        "IDENTIFICATION CARD"
    } else {
        "DRIVER LICENSE"
    };
    let mut meta = json!({"side": side, "jurisdiction": state, "cardType": record["cardType"]});

    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    draw_card_guilloche(&mut doc, width, height);

    if side == "back" {
        // Watermark sits behind the barcode panel and the dark stripe.
        draw_card_watermark(&mut doc, 43.0, 23.2);

        // Header block.
        doc.text(
            2.7,
            3.45,
            &format!("{state_name} \u{2014} {state}"),
            2.05,
            AAMVA_INK,
            TextAlign::Left,
            true,
        );
        let sub = if iin.is_empty() {
            format!("AAMVA PDF417 \u{00B7} {card_type} subfile")
        } else {
            format!("AAMVA PDF417 \u{00B7} IIN {iin} \u{00B7} {card_type} subfile")
        };
        doc.text_tracked(
            2.7,
            6.6,
            &sub,
            1.0,
            AAMVA_MUTED,
            TextAlign::Left,
            false,
            0.02,
        );

        // Compact data block.
        let license = str_or(&record, "licenseNumber", "");
        let dob = format_date_us(&str_or(&record, "birthDate", ""));
        let exp = format_date_us(&str_or(&record, "expiryDate", ""));
        let class = str_or(&record, "vehicleClass", "C");
        let restrictions = str_or(&record, "restrictions", "NONE");
        let endorsements = str_or(&record, "endorsements", "NONE");
        let dcf = str_or(&record, "documentDiscriminator", "");
        let dcf = dcf.strip_prefix("DD").unwrap_or(&dcf).to_string();
        let data_lines = [
            format!("LIC {license}"),
            format!("DOB {dob}  EXP {exp}"),
            format!("CLASS {class}  REST {restrictions}  END {endorsements}"),
            format!("DCF {dcf}"),
        ];
        for (index, line) in data_lines.iter().enumerate() {
            doc.text_tracked(
                2.7,
                10.95 + index as f64 * 3.2,
                line,
                1.22,
                AAMVA_INK,
                TextAlign::Left,
                true,
                0.0,
            );
        }

        // PDF417 panel: white patch so the watermark never shows through the symbol.
        let payload = aamva::build(&record)?;
        let pdf417 = encode_one("pdf417", &payload, None)?;
        let (cw, ch, _) = pdf417.core_matrix();
        let qz = pdf417.meta.quiet_zone as f64;
        let box_x = 2.7;
        let box_y = 22.9;
        let box_w = 65.6;
        let box_h = 24.5;
        doc.rect(box_x, box_y, box_w, box_h, WHITE);
        let area_x = box_x + 0.6;
        let area_y = box_y + 0.45;
        let area_w = box_w - 1.2;
        let area_h = box_h - 0.9;
        let module_mm = area_w / (cw as f64 + 2.0 * qz);
        let row_mm = ((area_h - 2.0 * qz * module_mm) / ch.max(1) as f64).clamp(0.45, 3.0);
        let drawn_h = ch as f64 * row_mm + 2.0 * qz * module_mm;
        doc.symbol_rows(
            &pdf417,
            area_x,
            area_y + ((area_h - drawn_h) / 2.0).max(0.0),
            module_mm,
            row_mm,
            INK,
        );

        // Right-hand dark panel and footer.
        doc.rect(73.85, 2.3, 8.3, 49.3, AAMVA_STRIPE);
        doc.text_tracked(
            width / 2.0,
            50.95,
            "SAMPLE DATA \u{2014} FOR SCANNER TESTING ONLY",
            0.9,
            AAMVA_MUTED,
            TextAlign::Center,
            false,
            0.04,
        );

        meta["aamvaLength"] = json!(payload.len());
        meta["aamvaVersion"] = json!(str_or(&record, "version", "10"));
        meta["payloadPreview"] = json!(payload.chars().take(80).collect::<String>());
    } else {
        // Watermark behind the header band and the field grid.
        draw_card_watermark(&mut doc, 46.8, 25.2);
        doc.header_gradient(0.0, 0.0, width, 8.6, 1.6, HEADER_L, HEADER_R);
        doc.text_tracked(
            3.0,
            2.0,
            card_label,
            1.95,
            WHITE,
            TextAlign::Left,
            true,
            0.0,
        );
        let subtitle = if iin.is_empty() {
            format!("{} \u{00B7} {}", state_name.to_uppercase(), state)
        } else {
            format!(
                "{} \u{00B7} {} \u{00B7} IIN {}",
                state_name.to_uppercase(),
                state,
                iin
            )
        };
        doc.text_tracked(
            3.0,
            5.45,
            &subtitle,
            1.1,
            [228, 237, 251],
            TextAlign::Left,
            false,
            0.02,
        );

        // Portrait placeholder.
        let px = 2.7;
        let py = 10.9;
        let pw = 15.6;
        let ph = 21.0;
        doc.rect(px, py, pw, ph, AAMVA_PHOTO_BG);
        doc.stroke_rect(px, py, pw, ph, 0.16, AAMVA_PHOTO_BORDER);
        doc.fill_circle(px + pw / 2.0, py + 5.55, 3.35, AAMVA_PHOTO_FG);
        doc.fill_ellipse(px + pw / 2.0, py + 16.0, 5.85, 4.55, AAMVA_PHOTO_FG);
        doc.text_tracked(
            px + pw / 2.0,
            py + 19.45,
            "PHOTO",
            0.6,
            [170, 179, 194],
            TextAlign::Center,
            false,
            0.06,
        );

        // Two-column label/value grid.
        let col1 = 21.0;
        let col2 = 50.4;
        let row_top = [12.0, 16.95, 21.9, 26.85, 31.8, 36.75, 41.7];
        let label_size = 0.88;
        let value_size = 1.68;
        let col1_w = col2 - col1 - 2.6;
        let col2_w = width - 2.8 - col2;
        let cell = |doc: &mut Doc, row: usize, x: f64, max_w: f64, label: &str, value: &str| {
            doc.text_tracked(
                x,
                row_top[row],
                label,
                label_size,
                AAMVA_LABEL,
                TextAlign::Left,
                false,
                0.03,
            );
            if !value.is_empty() {
                doc.text_fit(
                    x,
                    row_top[row] + 1.42,
                    value,
                    value_size,
                    AAMVA_INK,
                    TextAlign::Left,
                    max_w,
                    true,
                );
            }
        };

        let license = str_or(&record, "licenseNumber", "D12345678");
        let last = str_or(&record, "lastName", "SAMPLE");
        let first = str_or(&record, "firstName", "JORDAN");
        let middle = str_or(&record, "middleName", "");
        let given = if middle.is_empty() {
            first.clone()
        } else {
            format!("{first} {middle}")
        };
        let street = str_or(&record, "street", "");
        let city = str_or(&record, "city", "");
        let postal = str_or(&record, "postal", "");
        let address = if street.is_empty() {
            String::new()
        } else {
            format!("{street}, {city} {postal}")
        };
        let dob = format_date_us(&str_or(&record, "birthDate", "19900102"));
        let issued = format_date_us(&str_or(&record, "issueDate", "20200103"));
        let expires = format_date_us(&str_or(&record, "expiryDate", "20300104"));
        let sex = str_or(&record, "sexCode", "F");
        let height_text = str_or(&record, "height", "070 in");
        let eyes = str_or(&record, "eyeColor", "BRO");
        let hair = str_or(&record, "hairColor", "BRO");
        let class = str_or(&record, "vehicleClass", "C");
        let restrictions = str_or(&record, "restrictions", "NONE");
        let endorsements = str_or(&record, "endorsements", "NONE");

        cell(&mut doc, 0, col1, col1_w, "LICENSE NO.", &license);
        cell(&mut doc, 0, col2, col2_w, "CLASS", &class);
        cell(&mut doc, 1, col1, col1_w, "LAST NAME", &last);
        cell(&mut doc, 1, col2, col2_w, "RESTRICTIONS", &restrictions);
        cell(&mut doc, 2, col1, col1_w, "FIRST NAME", &given);
        cell(&mut doc, 2, col2, col2_w, "ENDORSEMENTS", &endorsements);
        cell(&mut doc, 3, col1, width - 2.8 - col1, "ADDRESS", &address);
        cell(&mut doc, 4, col1, col1_w, "DATE OF BIRTH", &dob);
        cell(&mut doc, 4, col2, col2_w, "SEX", &sex);
        cell(&mut doc, 5, col1, col1_w, "ISSUED", &issued);
        cell(&mut doc, 5, col2, col2_w, "EXPIRES", &expires);
        cell(&mut doc, 6, col1, col1_w, "HEIGHT", &height_text);
        cell(
            &mut doc,
            6,
            col2,
            col2_w,
            "EYES / HAIR",
            &format!("{eyes} / {hair}"),
        );

        meta["name"] = json!(format!("{first} {last}"));
    }
    doc.round_corners(1.6);
    Ok(doc.finish("aamva_card", meta))
}
impl Doc {
    /// Draws a matrix symbol with an independent vertical row pitch (PDF417 row height).
    pub(crate) fn symbol_rows(
        &mut self,
        symbol: &Symbol,
        x: f64,
        y: f64,
        module_mm: f64,
        row_mm: f64,
        color: [u8; 3],
    ) -> (f64, f64) {
        let (w, h, modules) = symbol.core_matrix();
        let qz = symbol.meta.quiet_zone as f64;
        for row in 0..h {
            for col in 0..w {
                if modules[(row * w + col) as usize] != 0 {
                    self.rect(
                        x + (col as f64 + qz) * module_mm,
                        y + qz * module_mm + row as f64 * row_mm,
                        module_mm,
                        row_mm,
                        color,
                    );
                }
            }
        }
        (
            (w as f64 + 2.0 * qz) * module_mm,
            (h as f64) * row_mm + 2.0 * qz * module_mm,
        )
    }
}

fn draw_route_arrow(doc: &mut Doc, x1: f64, x2: f64, y: f64) {
    if x2 <= x1 + 4.0 {
        return;
    }
    let color = [96, 102, 112];
    doc.line(x1, y, x2 - 1.8, y, 0.42, color);
    let head = 2.6;
    let lift = 1.6;
    doc.line(x2 - head, y - lift, x2, y, 0.42, color);
    doc.line(x2 - head, y + lift, x2, y, 0.42, color);
}

fn render_boarding_pass(fields: &Value, dpi: f64, wallet: bool) -> Result<TemplateOutput, String> {
    let record = field(fields, "record").cloned().unwrap_or_else(|| {
        json!({
            "passengerName": "SPECIMEN/PASSENGER",
            "pnr": "ABC123",
            "version": "6",
            "legs": [{
                "from": "YUL", "to": "FRA", "carrier": "AC", "flightNumber": "875",
                "julianDate": "045", "compartment": "Y", "seat": "18A", "sequence": "0025"
            }]
        })
    });
    let raw = bcbp::encode(&record)?;
    let symbology = str_or(fields, "symbology", "pdf417");
    let symbol = encode_one(&symbology, &raw, fields.get("options"))?;
    let decoded = bcbp::decode(&raw);
    let name = decoded["passengerName"]
        .as_str()
        .unwrap_or("SPECIMEN/PASSENGER")
        .to_string();
    let pnr = decoded["pnr"].as_str().unwrap_or("").to_string();
    let leg = decoded["legs"]
        .as_array()
        .and_then(|a| a.first())
        .cloned()
        .unwrap_or_else(|| json!({}));
    let from = leg["from"].as_str().unwrap_or("YUL").to_string();
    let to = leg["to"].as_str().unwrap_or("FRA").to_string();
    let carrier = leg["carrier"].as_str().unwrap_or("AC").to_string();
    let flight = leg["flightNumber"].as_str().unwrap_or("875").to_string();
    let date = leg["flightDateLabel"]
        .as_str()
        .or_else(|| leg["flightDate"].as_str())
        .or_else(|| leg["julianDate"].as_str())
        .unwrap_or("045")
        .to_string();
    let seat = leg["seat"].as_str().unwrap_or("18A").to_string();
    let seq = leg["sequence"].as_str().unwrap_or("0025").to_string();
    let (cw, ch, _) = symbol.core_matrix();
    let aspect = if ch > 0 { cw as f64 / ch as f64 } else { 1.0 };

    let (width, height) = if wallet { (104.0, 50.0) } else { (80.0, 200.0) };
    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    doc.stroke_rect(1.5, 1.5, width - 3.0, height - 3.0, 0.35, BLACK);
    let header_bottom = if wallet { 11.5 } else { 16.5 };
    doc.header_gradient(
        1.5,
        1.5,
        width - 3.0,
        header_bottom - 1.5,
        1.0,
        HEADER_L,
        HEADER_R,
    );

    let title = if wallet {
        "MOBILE BOARDING PASS"
    } else {
        "BOARDING PASS"
    };
    let spec_text = "SPECIMEN";
    let spec_w = doc.text_width(spec_text, 2.0);
    let preferred = if wallet { 2.9 } else { 3.6 };
    let title_size = doc.fit_size(title, preferred, width - 12.0 - spec_w - 4.0);
    doc.text(
        5.0,
        (1.5 + header_bottom) / 2.0 - title_size / 2.0 + 0.25,
        title,
        title_size,
        WHITE,
        TextAlign::Left,
        true,
    );
    if wallet {
        doc.text(
            width - 5.0,
            2.6,
            spec_text,
            1.85,
            [200, 210, 225],
            TextAlign::Right,
            true,
        );
        doc.text(
            width - 5.0,
            5.7,
            "NOT VALID FOR TRAVEL",
            1.15,
            [180, 195, 215],
            TextAlign::Right,
            false,
        );
    } else {
        doc.text(
            width - 5.0,
            (1.5 + header_bottom) / 2.0 - 1.0 + 0.2,
            spec_text,
            2.1,
            [200, 210, 225],
            TextAlign::Right,
            true,
        );
    }

    if wallet {
        if aspect >= 2.5 {
            // Wide stacked symbol (PDF417): details on top, full-width barcode band below.
            let left = 5.0;
            let full_w = width - 10.0;
            doc.text_fit(left, 13.0, &name, 2.4, INK, TextAlign::Left, full_w, true);
            let route_size = 5.2;
            doc.text(left, 16.8, &from, route_size, INK, TextAlign::Left, true);
            doc.text(
                width - left,
                16.8,
                &to,
                route_size,
                INK,
                TextAlign::Right,
                true,
            );
            let from_w = doc.text_width(&from, route_size);
            let to_w = doc.text_width(&to, route_size);
            draw_route_arrow(
                &mut doc,
                left + from_w + 5.0,
                width - left - to_w - 5.0,
                16.8 + route_size * 0.5,
            );

            doc.text(left, 23.5, "FLIGHT", 1.15, GRAY, TextAlign::Left, false);
            doc.text(30.0, 23.5, "DATE", 1.15, GRAY, TextAlign::Left, false);
            doc.text(70.0, 23.5, "SEAT", 1.15, GRAY, TextAlign::Left, false);
            doc.text_fit(
                left,
                25.3,
                &format!("{carrier} {flight}"),
                2.1,
                INK,
                TextAlign::Left,
                22.0,
                true,
            );
            doc.text_fit(30.0, 25.3, &date, 1.85, INK, TextAlign::Left, 37.0, true);
            doc.text_fit(
                70.0,
                25.3,
                &seat,
                2.1,
                INK,
                TextAlign::Left,
                width - 5.0 - 70.0,
                true,
            );

            doc.text(left, 29.8, "SEQUENCE", 1.15, GRAY, TextAlign::Left, false);
            doc.text(30.0, 29.8, "PNR", 1.15, GRAY, TextAlign::Left, false);
            doc.text_fit(left, 31.6, &seq, 2.0, INK, TextAlign::Left, 22.0, true);
            doc.text_fit(30.0, 31.6, &pnr, 2.0, INK, TextAlign::Left, 30.0, true);

            let bx = 4.0;
            let by = 34.9;
            let bw = width - 8.0;
            let bh = height - by - 2.4;
            draw_symbol_in_box(&mut doc, &symbol, bx, by, bw, bh);
        } else {
            // Square matrix carrier: details on the left, barcode panel on the right.
            let left = 5.0;
            let left_w = 57.0;
            doc.text_fit(left, 13.5, &name, 2.2, INK, TextAlign::Left, left_w, true);
            let route_size = 4.9;
            doc.text(left, 17.5, &from, route_size, INK, TextAlign::Left, true);
            doc.text(
                left + left_w,
                17.5,
                &to,
                route_size,
                INK,
                TextAlign::Right,
                true,
            );
            let from_w = doc.text_width(&from, route_size);
            let to_w = doc.text_width(&to, route_size);
            draw_route_arrow(
                &mut doc,
                left + from_w + 4.0,
                left + left_w - to_w - 4.0,
                17.5 + route_size * 0.5,
            );

            doc.text(left, 25.3, "FLIGHT", 1.15, GRAY, TextAlign::Left, false);
            doc.text(30.0, 25.3, "SEAT", 1.15, GRAY, TextAlign::Left, false);
            doc.text_fit(
                left,
                27.1,
                &format!("{carrier} {flight}"),
                2.0,
                INK,
                TextAlign::Left,
                22.0,
                true,
            );
            doc.text_fit(30.0, 27.1, &seat, 2.0, INK, TextAlign::Left, 28.0, true);

            doc.text(left, 31.1, "DATE", 1.15, GRAY, TextAlign::Left, false);
            doc.text(34.0, 31.1, "SEQUENCE", 1.15, GRAY, TextAlign::Left, false);
            doc.text_fit(left, 32.9, &date, 1.75, INK, TextAlign::Left, 27.0, true);
            doc.text_fit(34.0, 32.9, &seq, 1.9, INK, TextAlign::Left, 22.0, true);

            doc.text(left, 36.9, "PNR", 1.15, GRAY, TextAlign::Left, false);
            doc.text_fit(left, 38.7, &pnr, 1.9, INK, TextAlign::Left, 30.0, true);
            doc.text_fit(
                left,
                43.4,
                "SPECIMEN - NOT VALID FOR TRAVEL",
                1.35,
                GRAY,
                TextAlign::Left,
                left_w,
                false,
            );

            doc.dashed_line(
                66.5,
                3.5,
                66.5,
                height - 3.5,
                0.25,
                1.8,
                1.4,
                [180, 185, 190],
            );
            let bx = 69.0;
            let by = 14.5;
            let bw = width - bx - 4.0;
            let bh = 30.0;
            draw_symbol_in_box(&mut doc, &symbol, bx, by, bw, bh);
            doc.text(
                bx + bw / 2.0,
                45.8,
                "SCAN AT GATE",
                1.4,
                GRAY,
                TextAlign::Center,
                false,
            );
        }
    } else {
        // Paper boarding pass: 80 x 200 mm with a detachable stub at the bottom.
        let m = 6.0;
        let inner_w = width - 2.0 * m;
        doc.text(m, 21.0, "PASSENGER", 1.5, GRAY, TextAlign::Left, true);
        doc.text_fit(m, 23.6, &name, 3.1, INK, TextAlign::Left, inner_w, true);
        doc.text(m, 31.0, "FROM", 1.4, GRAY, TextAlign::Left, false);
        doc.text(width - m, 31.0, "TO", 1.4, GRAY, TextAlign::Right, false);
        let route_size = 6.2;
        doc.text(m, 33.6, &from, route_size, INK, TextAlign::Left, true);
        doc.text(
            width - m,
            33.6,
            &to,
            route_size,
            INK,
            TextAlign::Right,
            true,
        );
        let from_end = m + doc.text_width(&from, route_size);
        let to_start = width - m - doc.text_width(&to, route_size);
        draw_route_arrow(
            &mut doc,
            from_end + 4.0,
            to_start - 4.0,
            33.6 + route_size * 0.5,
        );
        doc.line(m, 44.0, width - m, 44.0, 0.3, BLACK);

        doc.text(m, 48.2, "FLIGHT", 1.5, GRAY, TextAlign::Left, false);
        doc.text(33.0, 48.2, "DATE", 1.5, GRAY, TextAlign::Left, false);
        doc.text_fit(
            m,
            50.6,
            &format!("{carrier} {flight}"),
            2.9,
            INK,
            TextAlign::Left,
            25.0,
            true,
        );
        doc.text_fit(
            33.0,
            50.6,
            &date,
            2.25,
            INK,
            TextAlign::Left,
            width - m - 33.0,
            true,
        );

        doc.text(m, 57.6, "SEAT", 1.5, GRAY, TextAlign::Left, false);
        doc.text(28.0, 57.6, "SEQUENCE", 1.5, GRAY, TextAlign::Left, false);
        doc.text(54.0, 57.6, "PNR", 1.5, GRAY, TextAlign::Left, false);
        doc.text_fit(m, 59.8, &seat, 2.9, INK, TextAlign::Left, 18.0, true);
        doc.text_fit(28.0, 59.8, &seq, 2.9, INK, TextAlign::Left, 23.0, true);
        doc.text_fit(
            54.0,
            59.8,
            &pnr,
            2.9,
            INK,
            TextAlign::Left,
            width - m - 54.0,
            true,
        );
        doc.line(m, 66.5, width - m, 66.5, 0.2, [190, 190, 190]);

        doc.text(
            m,
            70.2,
            "BOARDING PASS BARCODE (IATA BCBP)",
            1.5,
            GRAY,
            TextAlign::Left,
            true,
        );
        draw_symbol_in_box(&mut doc, &symbol, 5.0, 73.8, width - 10.0, 43.0);

        doc.text_fit(
            m,
            121.0,
            "GATE CLOSES 20 MINUTES BEFORE DEPARTURE",
            2.0,
            INK,
            TextAlign::Left,
            inner_w,
            true,
        );
        doc.text_fit(
            m,
            127.0,
            "BAGGAGE: 1 x 23 KG / ZONE 3",
            2.0,
            INK,
            TextAlign::Left,
            inner_w,
            false,
        );
        doc.text_fit(
            width / 2.0,
            134.5,
            "SPECIMEN - NOT VALID FOR TRAVEL",
            1.9,
            GRAY,
            TextAlign::Center,
            inner_w,
            true,
        );

        // Perforation and stub.
        doc.dashed_line(4.0, 146.0, width - 4.0, 146.0, 0.3, 2.0, 1.5, GRAY);
        doc.text(
            m,
            152.0,
            "BOARDING PASS STUB",
            2.3,
            INK,
            TextAlign::Left,
            true,
        );
        doc.text(
            width - m,
            152.5,
            "SPECIMEN",
            1.7,
            GRAY,
            TextAlign::Right,
            true,
        );
        doc.text_fit(
            m,
            158.2,
            &format!("{from} > {to}"),
            4.4,
            INK,
            TextAlign::Left,
            inner_w,
            true,
        );
        doc.text_fit(m, 166.0, &name, 2.5, INK, TextAlign::Left, inner_w, true);
        doc.text_fit(
            m,
            171.4,
            &format!("{carrier} {flight} / {date} / SEAT {seat}"),
            2.0,
            INK,
            TextAlign::Left,
            inner_w,
            false,
        );
        doc.text_fit(
            m,
            176.8,
            &format!("SEQUENCE {seq} / PNR {pnr}"),
            2.0,
            INK,
            TextAlign::Left,
            inner_w,
            false,
        );
        doc.text_fit(
            width / 2.0,
            height - 16.0,
            "SPECIMEN - NOT VALID FOR TRAVEL",
            2.0,
            GRAY,
            TextAlign::Center,
            inner_w,
            true,
        );
        doc.text_fit(
            width / 2.0,
            height - 10.0,
            "SymbolGen test document",
            1.7,
            GRAY,
            TextAlign::Center,
            inner_w,
            false,
        );
    }
    Ok(doc.finish(
        if wallet {
            "boarding_pass_wallet"
        } else {
            "boarding_pass_paper"
        },
        json!({"passengerName": name, "pnr": pnr, "from": from, "to": to, "carrier": carrier, "flightNumber": flight, "seat": seat, "sequence": seq, "barcodeRaw": raw}),
    ))
}
fn default_mrz_record(format: &str) -> Value {
    match format {
        "td1" => json!({
            "format": "td1", "documentType": "I", "issuingState": "UTO", "nationality": "UTO",
            "surname": "ERIKSSON", "givenNames": "ANNA MARIA", "documentNumber": "L898902C3",
            "birthDate": "740812", "sex": "F", "expiryDate": "120415",
            "optionalData1": "ZE184226B", "optionalData2": "00000000000"
        }),
        "mrva" => json!({
            "format": "mrva", "documentType": "V", "issuingState": "UTO", "nationality": "UTO",
            "surname": "ERIKSSON", "givenNames": "ANNA MARIA", "documentNumber": "L898902C3",
            "birthDate": "740812", "sex": "F", "expiryDate": "120415", "optionalData": "ZE184226B"
        }),
        _ => json!({
            "format": "td3", "documentType": "P", "issuingState": "UTO", "nationality": "UTO",
            "surname": "ERIKSSON", "givenNames": "ANNA MARIA", "documentNumber": "L898902C3",
            "birthDate": "740812", "sex": "F", "expiryDate": "120415", "optionalData": "ZE184226B"
        }),
    }
}

fn render_mrz_page(template: &str, fields: &Value, dpi: f64) -> Result<TemplateOutput, String> {
    let (width, height, default_format, title) = match template {
        "mrz_id_card" => (85.6, 54.0, "td1", "IDENTITY CARD"),
        "mrz_visa" => (125.0, 88.0, "mrva", "VISA"),
        _ => (125.0, 88.0, "td3", "PASSPORT"),
    };
    let mut record = field(fields, "record")
        .cloned()
        .unwrap_or_else(|| default_mrz_record(default_format));
    if let Some(obj) = record.as_object_mut() {
        obj.entry("format".to_string())
            .or_insert_with(|| json!(default_format));
        obj.entry("issuingState".to_string())
            .or_insert_with(|| json!("UTO"));
        obj.entry("nationality".to_string())
            .or_insert_with(|| json!("UTO"));
    }
    let built = payload_mrz::build(&record)?;
    let lines: Vec<String> = built["lines"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let format = built["format"].as_str().unwrap_or("TD3").to_string();
    let surname = record["surname"].as_str().unwrap_or("ERIKSSON");
    let given = record["givenNames"].as_str().unwrap_or("ANNA MARIA");
    let doc_number = record["documentNumber"].as_str().unwrap_or("");
    let issuing = record["issuingState"].as_str().unwrap_or("UTO");
    let nationality = record["nationality"].as_str().unwrap_or("UTO");
    let birth = record["birthDate"].as_str().unwrap_or("");
    let sex = record["sex"].as_str().unwrap_or("");
    let expiry = record["expiryDate"].as_str().unwrap_or("");
    let doc_type = record["documentType"].as_str().unwrap_or("P");

    let mut doc = Doc::new(width, height, dpi, [247, 247, 243, 255]);
    let band_h = (lines.len() as f64) * MRZ_LINE_HEIGHT_MM + 4.0;
    let band_y = height - band_h - 3.0;

    if template == "mrz_id_card" {
        doc.stroke_rect(1.0, 1.0, width - 2.0, height - 2.0, 0.25, [170, 170, 166]);
        doc.watermark("SPECIMEN", [233, 235, 238]);
        // Header.
        doc.header_gradient(1.0, 1.0, width - 2.0, 8.4, 1.2, HEADER_L, HEADER_R);
        let spec_w = doc.text_width("SPECIMEN", 1.9);
        let title_size = doc.fit_size(title, 2.8, width - 8.0 - spec_w - 3.0);
        doc.text(
            3.5,
            1.0 + (8.4 - title_size) / 2.0 + 0.15,
            title,
            title_size,
            WHITE,
            TextAlign::Left,
            true,
        );
        doc.text(
            width - 3.5,
            3.7,
            "SPECIMEN",
            1.9,
            [200, 210, 225],
            TextAlign::Right,
            true,
        );

        // Portrait on the right.
        let pw = 17.0;
        let ph = 22.5;
        let px = width - 4.0 - pw;
        let py = 11.4;
        doc.rect(px, py, pw, ph, [224, 226, 230]);
        doc.stroke_rect(px, py, pw, ph, 0.2, GRAY);
        doc.fill_circle(px + pw / 2.0, py + 7.6, 3.6, [150, 158, 170]);
        doc.fill_ellipse(px + pw / 2.0, py + ph - 5.6, 6.4, 5.4, [150, 158, 170]);

        // Text fields on the left.
        let x = 4.0;
        let max_w = px - 3.0 - x;
        doc.text(x, 11.4, "SURNAME / NOM", 1.35, GRAY, TextAlign::Left, false);
        doc.text_fit(x, 13.4, surname, 2.3, INK, TextAlign::Left, max_w, true);
        doc.text(
            x,
            17.0,
            "GIVEN NAMES / PRENOMS",
            1.35,
            GRAY,
            TextAlign::Left,
            false,
        );
        doc.text_fit(x, 19.0, given, 2.3, INK, TextAlign::Left, max_w, true);
        // Inline field rows: small gray labels with the value right after the label
        // (or in a fixed second column), so gaps stay tight and even.
        let label_size = 1.24;
        let value_size = 1.95;
        let col_b = 25.0;
        let vx_b = 38.1;
        let inline = |doc: &mut Doc,
                      y: f64,
                      label: &str,
                      value: &str,
                      lx: f64,
                      vx: f64,
                      gap: f64,
                      max: f64| {
            let cap_px = (label_size * doc.ppm).max(0.5);
            let label_w = Canvas::text_width_tracked(label, cap_px, false, 0.02 * cap_px) / doc.ppm;
            doc.text_tracked(
                lx,
                y + (value_size - label_size) * 0.5,
                label,
                label_size,
                GRAY,
                TextAlign::Left,
                false,
                0.02,
            );
            let start = if vx > 0.0 { vx } else { lx + label_w + gap };
            doc.text_fit(
                start,
                y,
                value,
                value_size,
                INK,
                TextAlign::Left,
                max,
                false,
            );
        };
        let right = px - 3.0;
        inline(
            &mut doc,
            23.2,
            "DOC NO",
            &doc_number,
            x,
            0.0,
            1.7,
            right - x,
        );
        inline(
            &mut doc,
            26.6,
            "STATE",
            issuing,
            x,
            0.0,
            1.7,
            col_b - x - 2.0,
        );
        inline(
            &mut doc,
            26.6,
            "NATIONALITY",
            nationality,
            col_b,
            vx_b,
            1.5,
            right - vx_b,
        );
        inline(&mut doc, 30.0, "BIRTH", birth, x, 0.0, 1.7, col_b - x - 2.0);
        inline(&mut doc, 30.0, "SEX", sex, col_b, vx_b, 1.5, right - vx_b);
        inline(
            &mut doc,
            33.4,
            "EXPIRY",
            expiry,
            x,
            0.0,
            1.7,
            col_b - x - 2.0,
        );
        inline(
            &mut doc,
            33.4,
            "TYPE",
            doc_type,
            col_b,
            vx_b,
            1.5,
            right - vx_b,
        );
    } else {
        // Document page: subtle background watermark and guilloche waves.
        doc.watermark("SPECIMEN", [231, 235, 239]);
        for k in 0..14 {
            let base_y = height * 0.1 + k as f64 * (height * 0.058);
            let mut prev: Option<(f64, f64)> = None;
            let mut x = 0.0;
            while x <= width {
                let y = base_y + (x * 0.35 + k as f64).sin() * 1.0;
                if let Some((px, py)) = prev {
                    doc.line(px, py, x, y, 0.11, [219, 226, 234]);
                }
                prev = Some((x, y));
                x += 2.5;
            }
        }
        doc.header_gradient(0.0, 0.0, width, 10.0, 0.0, HEADER_L, HEADER_R);
        let spec_w = doc.text_width("SPECIMEN", 2.2);
        let title_size = doc.fit_size(title, 3.3, width - 8.0 - spec_w - 4.0);
        doc.text(
            4.5,
            5.0 - title_size / 2.0,
            title,
            title_size,
            WHITE,
            TextAlign::Left,
            true,
        );
        doc.text(
            width - 4.5,
            3.9,
            "SPECIMEN",
            2.2,
            [200, 210, 225],
            TextAlign::Right,
            true,
        );

        // Portrait placeholder.
        let pw = 23.0;
        let ph = 29.0;
        let px = 5.0;
        let py = 14.0;
        doc.rect(px, py, pw, ph, [224, 226, 230]);
        doc.stroke_rect(px, py, pw, ph, 0.2, GRAY);
        doc.fill_circle(px + pw / 2.0, py + 9.4, 4.6, [150, 158, 170]);
        doc.fill_ellipse(px + pw / 2.0, py + ph - 6.8, 8.2, 6.6, [150, 158, 170]);

        let x = 33.0;
        let max_w = width - 4.0 - x;
        doc.text(x, 14.0, "SURNAME / NOM", 1.5, GRAY, TextAlign::Left, false);
        doc.text_fit(x, 16.2, surname, 2.7, INK, TextAlign::Left, max_w, true);
        doc.text(
            x,
            22.4,
            "GIVEN NAMES / PRENOMS",
            1.5,
            GRAY,
            TextAlign::Left,
            false,
        );
        doc.text_fit(x, 24.6, given, 2.5, INK, TextAlign::Left, max_w, true);
        // Inline field rows: small gray labels with the value right after the label
        // (or in a fixed second column), so gaps stay tight and even.
        let label_size = 1.36;
        let value_size = 2.15;
        let col_b = 56.5;
        let vx_b = 71.0;
        let inline = |doc: &mut Doc,
                      y: f64,
                      label: &str,
                      value: &str,
                      lx: f64,
                      vx: f64,
                      gap: f64,
                      max: f64| {
            let cap_px = (label_size * doc.ppm).max(0.5);
            let label_w = Canvas::text_width_tracked(label, cap_px, false, 0.02 * cap_px) / doc.ppm;
            doc.text_tracked(
                lx,
                y + (value_size - label_size) * 0.5,
                label,
                label_size,
                GRAY,
                TextAlign::Left,
                false,
                0.02,
            );
            let start = if vx > 0.0 { vx } else { lx + label_w + gap };
            doc.text_fit(
                start,
                y,
                value,
                value_size,
                INK,
                TextAlign::Left,
                max,
                false,
            );
        };
        let right = width - 4.0;
        inline(
            &mut doc,
            31.6,
            "DOC NO",
            &doc_number,
            x,
            0.0,
            1.9,
            right - x,
        );
        inline(
            &mut doc,
            35.8,
            "STATE",
            issuing,
            x,
            0.0,
            1.9,
            col_b - x - 2.0,
        );
        inline(
            &mut doc,
            35.8,
            "NATIONALITY",
            nationality,
            col_b,
            vx_b,
            1.8,
            right - vx_b,
        );
        inline(&mut doc, 40.0, "BIRTH", birth, x, 0.0, 1.9, col_b - x - 2.0);
        inline(&mut doc, 40.0, "SEX", sex, col_b, vx_b, 1.8, right - vx_b);
        inline(
            &mut doc,
            44.2,
            "EXPIRY",
            expiry,
            x,
            0.0,
            1.9,
            col_b - x - 2.0,
        );
        inline(
            &mut doc,
            44.2,
            "TYPE",
            doc_type,
            col_b,
            vx_b,
            1.8,
            right - vx_b,
        );

        // Authority and signature block above the MRZ band.
        if band_y >= 72.0 {
            doc.text(
                x,
                53.4,
                "AUTHORITY / AUTORITE",
                1.4,
                GRAY,
                TextAlign::Left,
                false,
            );
            doc.text_fit(
                x,
                55.9,
                "SPECIMEN AUTHORITY",
                2.3,
                INK,
                TextAlign::Left,
                max_w,
                false,
            );
            doc.text(
                x,
                62.4,
                "HOLDER SIGNATURE",
                1.4,
                GRAY,
                TextAlign::Left,
                false,
            );
            doc.text_fit(
                x,
                64.9,
                &format!("{given} {surname}"),
                2.1,
                INK,
                TextAlign::Left,
                max_w,
                false,
            );
            doc.line(x, 68.4, width - 5.0, 68.4, 0.2, [150, 150, 150]);
        }
    }

    // MRZ band at the bottom (opaque so no watermark or wave shows through).
    let band_x = if template == "mrz_id_card" { 3.0 } else { 2.0 };
    let band_w = width - 2.0 * band_x;
    doc.rect(band_x, band_y, band_w, band_h, [238, 238, 234]);
    doc.stroke_rect(band_x, band_y, band_w, band_h, 0.15, GRAY);
    let mrz_w =
        lines.iter().map(|l| l.chars().count()).max().unwrap_or(44) as f64 * MRZ_CHAR_PITCH_MM;
    let mrz_x = (width - mrz_w) / 2.0;
    doc.mrz_lines(&lines, Some(&format), mrz_x, band_y + 2.0, INK)?;
    Ok(doc.finish(
        template,
        json!({"format": format, "mrzText": built["text"], "lines": lines, "surname": surname, "givenNames": given}),
    ))
}
fn render_tax_stamp_label(fields: &Value, dpi: f64) -> Result<TemplateOutput, String> {
    let width = num_or(fields, "widthMm", 60.0);
    let height = num_or(fields, "heightMm", 32.0);
    let symbology = str_or(fields, "symbology", "datamatrix");
    let text = str_or(fields, "text", "TS1|ISS=TEST-01|SER=0000000001|CAT=TOBACCO");
    let symbol = encode_one(&symbology, &text, fields.get("options"))?;
    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    doc.stroke_rect(1.0, 1.0, width - 2.0, height - 2.0, 0.3, BLACK);
    let (cw, ch, _) = symbol.core_matrix();
    let qz = symbol.meta.quiet_zone as f64;
    let avail_w = width - 8.0;
    let avail_h = height - 13.0;
    if ch > 1 {
        let module_mm = (avail_w / (cw as f64 + 2.0 * qz)).min(avail_h / (ch as f64 + 2.0 * qz));
        let total_w = (cw as f64 + 2.0 * qz) * module_mm;
        doc.symbol(&symbol, (width - total_w) / 2.0, 2.5, module_mm, INK);
    } else {
        doc.linear_symbol(&symbol, 4.0, 3.0, width - 8.0, 11.0, INK);
    }
    let notice = "TEST ONLY - NOT A VALID TAX STAMP";
    doc.text(
        width / 2.0,
        height - 7.5,
        notice,
        2.0,
        [150, 20, 20],
        TextAlign::Center,
        true,
    );
    doc.text(
        width / 2.0,
        height - 4.3,
        "SPECIMEN",
        1.6,
        GRAY,
        TextAlign::Center,
        false,
    );
    Ok(doc.finish(
        "tax_stamp_scene_label",
        json!({"symbology": symbology, "text": text, "hri": symbol.meta.hri, "notice": notice}),
    ))
}

/// Renders a template from a parsed JSON request (`fields` plus optional `dpi`).
pub fn render_template(name: &str, request: &Value) -> Result<TemplateOutput, String> {
    render_template_with_logo(name, request, None)
}

/// Renders a template from a JSON string.
pub fn render_template_json(name: &str, request_json: &str) -> Result<TemplateOutput, String> {
    let request: Value =
        serde_json::from_str(request_json).map_err(|e| format!("invalid template JSON: {e}"))?;
    render_template(name, &request)
}

/// Renders a template with an optional logo overlay (currently used by `bare_symbol`).
pub fn render_template_with_logo(
    name: &str,
    request: &Value,
    logo: Option<&RgbaImage>,
) -> Result<TemplateOutput, String> {
    let template = name.trim().to_ascii_lowercase();
    let fields = match request.get("fields") {
        Some(v) if v.is_object() => v,
        _ => request,
    };
    let dpi = request
        .get("dpi")
        .and_then(Value::as_f64)
        .or_else(|| fields.get("dpi").and_then(Value::as_f64))
        .unwrap_or(300.0);
    match template.as_str() {
        "bare_symbol" => render_bare_symbol(fields, dpi, logo),
        "product_label" => render_product_label(fields, dpi),
        "gs1_shipping_label" => render_gs1_shipping_label(fields, dpi),
        "gs1_sunrise_2027" => render_gs1_sunrise(fields, dpi),
        "gs1_udi_label" => render_gs1_udi(fields, dpi),
        "aamva_card" => render_aamva_card(fields, dpi),
        "boarding_pass_paper" => render_boarding_pass(fields, dpi, false),
        "boarding_pass_wallet" => render_boarding_pass(fields, dpi, true),
        "mrz_passport_page" | "mrz_id_card" | "mrz_visa" => render_mrz_page(&template, fields, dpi),
        "tax_stamp_scene_label" => render_tax_stamp_label(fields, dpi),
        other => Err(format!(
            "Unknown template: {other} (available: {})",
            TEMPLATE_NAMES.join(", ")
        )),
    }
}

/// Template names with one-line descriptions for discovery APIs.
pub fn template_catalog() -> Value {
    let entries = [
        (
            "bare_symbol",
            "Symbol plus quiet zone; optional logo overlay with ECC budget check",
        ),
        (
            "product_label",
            "Retail product label with barcode, name and price",
        ),
        (
            "gs1_shipping_label",
            "GS1-128 shipping label with SSCC and traceability barcodes",
        ),
        (
            "gs1_sunrise_2027",
            "GS1 DataMatrix with derived EAN-13 and product information",
        ),
        (
            "gs1_udi_label",
            "GS1 UDI label with DataMatrix carrier and human-readable DI/PI",
        ),
        (
            "aamva_card",
            "AAMVA driver license card front (fields) or back (PDF417)",
        ),
        ("boarding_pass_paper", "IATA BCBP paper boarding pass"),
        (
            "boarding_pass_wallet",
            "Compact mobile wallet boarding pass",
        ),
        ("mrz_passport_page", "TD3 passport data page with MRZ band"),
        ("mrz_id_card", "TD1 identity card with three-line MRZ"),
        ("mrz_visa", "MRVA/MRVB visa sticker with two-line MRZ"),
        (
            "tax_stamp_scene_label",
            "Tax-stamp label with mandatory TEST ONLY notice",
        ),
    ];
    Value::Array(
        entries
            .iter()
            .map(|(id, description)| json!({"id": id, "description": description}))
            .collect(),
    )
}

#[allow(dead_code)]
fn _meta_helpers(_: Map<String, Value>) {}
