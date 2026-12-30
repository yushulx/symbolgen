//! Data-driven document and label templates rendered to RGBA and vector PDF.
//!
//! Every template accepts a JSON request (`fields` plus optional `dpi`) and
//! produces a raster page plus a matching PDF page. Text is drawn with the
//! built-in 5x7 bitmap font on the raster path and with standard PDF Type 1
//! fonts on the vector path; barcodes are drawn as vector rectangles in PDF.

use crate::canvas::Canvas;
use crate::logo::evaluate_logo_budget;
use crate::mrz_layout::{self, MRZ_CHAR_PITCH_MM, MRZ_LINE_HEIGHT_MM};
use crate::pdf::{PdfAlign, PdfDocument, PdfFont};
use crate::{encode_png_image, RgbaImage};
use serde_json::{json, Map, Value};
use symbolgen_core::{encode_with_options, EncodeOptions, Symbol, SymbologyId};
use symbolgen_payload::{aamva, bcbp, gs1, mrz as payload_mrz};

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

/// Rendered template page (RGBA pixels + matching PDF document + metadata).
#[derive(Debug, Clone)]
pub struct TemplateOutput {
    pub template: String,
    pub width: u32,
    pub height: u32,
    pub width_mm: f64,
    pub height_mm: f64,
    pub dpi: f64,
    pub image: RgbaImage,
    pub pdf: Vec<u8>,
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
    pub(crate) pdf: PdfDocument,
    pub(crate) page: usize,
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
        let mut pdf = PdfDocument::new();
        let page = pdf.add_page(width_mm, height_mm);
        Doc {
            dpi,
            ppm,
            width_mm,
            height_mm,
            canvas,
            pdf,
            page,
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
        self.pdf.fill_rect(self.page, x, y, w, h, color);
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
        self.pdf.stroke_rect(self.page, x, y, w, h, t, color);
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
        self.pdf.line(self.page, x1, y1, x2, y2, t, color);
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
        self.pdf
            .dashed_line(self.page, x1, y1, x2, y2, t, dash, gap, color);
    }

    pub(crate) fn fill_circle(&mut self, cx: f64, cy: f64, r: f64, color: [u8; 3]) {
        self.canvas.fill_circle(
            cx * self.ppm,
            cy * self.ppm,
            r * self.ppm,
            [color[0], color[1], color[2], 255],
        );
        self.pdf.fill_circle(self.page, cx, cy, r, color);
    }

    pub(crate) fn stroke_circle(&mut self, cx: f64, cy: f64, r: f64, t: f64, color: [u8; 3]) {
        self.canvas.stroke_circle(
            cx * self.ppm,
            cy * self.ppm,
            r * self.ppm,
            t * self.ppm,
            [color[0], color[1], color[2], 255],
        );
        self.pdf.stroke_circle(self.page, cx, cy, r, t, color);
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
        let segments = 64;
        for i in 0..segments {
            let a1 = i as f64 / segments as f64 * std::f64::consts::TAU;
            let a2 = (i + 1) as f64 / segments as f64 * std::f64::consts::TAU;
            self.pdf.line(
                self.page,
                cx + rx * a1.cos(),
                cy + ry * a1.sin(),
                cx + rx * a2.cos(),
                cy + ry * a2.sin(),
                t,
                color,
            );
        }
    }

    pub(crate) fn fill_ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, color: [u8; 3]) {
        self.canvas.fill_ellipse(
            cx * self.ppm,
            cy * self.ppm,
            rx * self.ppm,
            ry * self.ppm,
            [color[0], color[1], color[2], 255],
        );
        self.pdf.fill_circle(self.page, cx, cy, rx.min(ry), color);
    }

    /// Draws text with its cap-height box starting at `y_top_mm`.
    pub(crate) fn text(
        &mut self,
        x: f64,
        y_top: f64,
        text: &str,
        size_mm: f64,
        color: [u8; 3],
        align: PdfAlign,
        bold: bool,
    ) {
        let scale = (size_mm * self.ppm / 7.0).max(0.5);
        let px = x * self.ppm;
        let py = y_top * self.ppm;
        let rgba = [color[0], color[1], color[2], 255];
        match align {
            PdfAlign::Left => self.canvas.draw_text(px, py, text, scale, rgba),
            PdfAlign::Center => self.canvas.draw_text_centered(px, py, text, scale, rgba),
            PdfAlign::Right => self.canvas.draw_text_right(px, py, text, scale, rgba),
        }
        let font = if bold {
            PdfFont::HelveticaBold
        } else {
            PdfFont::Helvetica
        };
        let size_pt = size_mm * 72.0 / 25.4;
        self.pdf.text(
            self.page,
            x,
            y_top + size_mm * 0.82,
            text,
            font,
            size_pt,
            color,
            align,
        );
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
        let scale = (size_mm * self.ppm / 7.0).max(0.5);
        self.canvas.draw_text_rotated(
            cx * self.ppm,
            cy * self.ppm,
            text,
            scale,
            angle,
            [color[0], color[1], color[2], 255],
        );
        let font = if bold {
            PdfFont::HelveticaBold
        } else {
            PdfFont::Helvetica
        };
        self.pdf.text_rotated(
            self.page,
            cx,
            cy + size_mm * 0.3,
            text,
            font,
            size_mm * 72.0 / 25.4,
            color,
            angle,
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

    /// Draws a linear symbol stretched to `height_mm` with a module width that fits `max_width_mm`.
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
                    y + qz * module_mm,
                    module_mm,
                    height_mm,
                    color,
                );
            }
        }
        (max_width_mm, height_mm + 2.0 * qz * module_mm)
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
        // Blit only dark pixels so the band background shows through.
        let src = &block.image;
        for py in 0..src.height {
            for px in 0..src.width {
                let idx = ((py * src.width + px) * 4) as usize;
                if src.data[idx + 3] > 0 {
                    let tx = x * self.ppm + px as f64;
                    let ty = y * self.ppm + py as f64;
                    self.canvas.blend(
                        tx.floor() as i32,
                        ty.floor() as i32,
                        [color[0], color[1], color[2], 255],
                        1.0,
                    );
                }
            }
        }
        for (i, line) in lines.iter().enumerate() {
            self.pdf.text(
                self.page,
                x,
                y + i as f64 * MRZ_LINE_HEIGHT_MM + 2.55,
                line,
                PdfFont::Courier,
                12.0,
                color,
                PdfAlign::Left,
            );
        }
        Ok(())
    }

    pub(crate) fn watermark(&mut self, text: &str, color: [u8; 3]) {
        let step_x = self.width_mm * 0.42;
        let step_y = self.height_mm * 0.32;
        let mut y = self.height_mm * 0.16;
        while y < self.height_mm + step_y * 0.5 {
            let mut x = self.width_mm * 0.18;
            while x < self.width_mm + step_x * 0.5 {
                self.rotated_text(x, y, text, 4.2, -0.35, color, true);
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
            map.insert("pdfPages".into(), json!(self.pdf.page_count()));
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
            pdf: self.pdf.to_bytes(),
            meta,
        }
    }
}

pub(crate) const BLACK: [u8; 3] = [20, 20, 20];
pub(crate) const INK: [u8; 3] = [16, 16, 16];
pub(crate) const WHITE: [u8; 3] = [255, 255, 255];
pub(crate) const GRAY: [u8; 3] = [110, 110, 110];
pub(crate) const SPECIMEN: [u8; 3] = [205, 190, 190];
pub(crate) const HEADER: [u8; 3] = [32, 54, 82];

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
    doc.stroke_rect(1.5, 1.5, width - 3.0, height - 3.0, 0.3, BLACK);
    doc.text(4.0, 4.0, &name, 2.6, INK, PdfAlign::Left, true);
    doc.text(
        width - 4.0,
        3.4,
        &format!("{currency} {price}"),
        4.4,
        INK,
        PdfAlign::Right,
        true,
    );
    doc.line(4.0, 10.5, width - 4.0, 10.5, 0.2, BLACK);
    let (cw, ch, _) = symbol.core_matrix();
    let qz = symbol.meta.quiet_zone as f64;
    let avail_w = width - 10.0;
    let avail_h = height - 20.0;
    if ch > 1 {
        let total = (cw as f64 + 2.0 * qz).max(ch as f64 + 2.0 * qz);
        let module_mm = (avail_w.min(avail_h) / total).min(1.0);
        let total_w = (cw as f64 + 2.0 * qz) * module_mm;
        let x = (width - total_w) / 2.0;
        doc.symbol(&symbol, x, 12.0, module_mm, INK);
    } else {
        doc.linear_symbol(&symbol, 5.0, 13.0, avail_w, 15.0, INK);
        doc.text(
            width / 2.0,
            height - 8.0,
            &symbol.meta.hri,
            2.4,
            INK,
            PdfAlign::Center,
            false,
        );
    }
    doc.text(
        4.0,
        height - 5.5,
        "SPECIMEN",
        1.8,
        GRAY,
        PdfAlign::Left,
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

    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    doc.stroke_rect(2.0, 2.0, width - 4.0, height - 4.0, 0.5, BLACK);
    doc.rect(2.0, 2.0, width - 4.0, 18.0, HEADER);
    doc.text(
        6.0,
        6.0,
        "GS1-128 SHIPPING LABEL",
        5.0,
        WHITE,
        PdfAlign::Left,
        true,
    );
    doc.text(
        width - 6.0,
        7.0,
        "SPECIMEN",
        3.2,
        [200, 210, 225],
        PdfAlign::Right,
        true,
    );
    doc.text(6.0, 23.0, "TO:", 2.6, GRAY, PdfAlign::Left, true);
    let mut ry = 27.0;
    for line in recipient.lines() {
        doc.text(6.0, ry, line, 3.0, INK, PdfAlign::Left, true);
        ry += 5.2;
    }
    doc.line(4.0, 46.0, width - 4.0, 46.0, 0.3, BLACK);
    doc.text(
        6.0,
        49.0,
        "SSCC / ROUTING",
        2.2,
        GRAY,
        PdfAlign::Left,
        false,
    );
    doc.linear_symbol(&top_symbol, 5.0, 53.0, width - 10.0, 22.0, INK);
    let mut hy = 78.0;
    for line in top_hri.replace(")(", ")\n(").lines() {
        let parts = split_hri_groups(line);
        doc.text(6.0, hy, &parts, 2.8, INK, PdfAlign::Left, false);
        hy += 4.0;
    }
    doc.dashed_line(4.0, 92.0, width - 4.0, 92.0, 0.3, 2.0, 1.5, GRAY);
    doc.text(
        6.0,
        96.0,
        "CONTENTS / TRACEABILITY",
        2.2,
        GRAY,
        PdfAlign::Left,
        false,
    );
    doc.linear_symbol(&bottom_symbol, 5.0, 100.0, width - 10.0, 18.0, INK);
    let mut by = 121.0;
    let bottom_groups = split_hri_groups(&bottom_hri);
    for part in bottom_groups.split("  ") {
        doc.text(6.0, by, part, 2.8, INK, PdfAlign::Left, false);
        by += 3.8;
    }
    doc.text(
        6.0,
        height - 12.0,
        &destination.replace('\n', " / "),
        2.6,
        INK,
        PdfAlign::Left,
        true,
    );
    doc.text(
        width / 2.0,
        height - 6.0,
        "TEST LABEL - NOT FOR SHIPMENT",
        1.9,
        GRAY,
        PdfAlign::Center,
        false,
    );
    doc.watermark("SPECIMEN", SPECIMEN);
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
        .join("  ")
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
    doc.stroke_rect(1.5, 1.5, width - 3.0, height - 3.0, 0.3, BLACK);
    doc.rect(1.5, 1.5, width - 3.0, 6.5, HEADER);
    doc.text(
        3.5,
        2.7,
        "GS1 SUNRISE 2027",
        2.4,
        WHITE,
        PdfAlign::Left,
        true,
    );
    doc.text(
        width - 3.5,
        2.7,
        "SPECIMEN",
        2.0,
        [200, 210, 225],
        PdfAlign::Right,
        true,
    );
    doc.text(4.0, 10.0, &name, 2.4, INK, PdfAlign::Left, true);
    doc.text(
        width - 4.0,
        10.0,
        &format!("USD {price}"),
        2.8,
        INK,
        PdfAlign::Right,
        true,
    );
    let (cw, _ch, _) = dm.core_matrix();
    let qz = dm.meta.quiet_zone as f64;
    let avail = 22.0;
    let module_mm = (avail / (cw as f64 + 2.0 * qz)).min(0.6);
    doc.symbol(&dm, 4.0, 15.0, module_mm, INK);
    if let Some(ean_sym) = &ean {
        doc.linear_symbol(ean_sym, 36.0, 16.0, width - 40.0, 12.0, INK);
        doc.text(
            36.0 + (width - 40.0) / 2.0,
            30.0,
            &ean_sym.meta.hri,
            2.2,
            INK,
            PdfAlign::Center,
            false,
        );
    }
    doc.text(
        36.0,
        35.0,
        &format!("LOT {lot}"),
        2.0,
        INK,
        PdfAlign::Left,
        false,
    );
    doc.text(
        36.0,
        38.5,
        &format!(
            "EXP 20{}-{}-{}",
            &expiry[0..2],
            &expiry[2..4],
            &expiry[4..6]
        ),
        2.0,
        INK,
        PdfAlign::Left,
        false,
    );
    doc.text(
        4.0,
        height - 5.0,
        &format!("(01){gtin}"),
        1.7,
        GRAY,
        PdfAlign::Left,
        false,
    );
    doc.watermark("SPECIMEN", SPECIMEN);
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
    doc.stroke_rect(1.5, 1.5, width - 3.0, height - 3.0, 0.3, BLACK);
    doc.rect(1.5, 1.5, width - 3.0, 8.0, HEADER);
    doc.text(4.0, 3.0, "GS1 UDI LABEL", 2.8, WHITE, PdfAlign::Left, true);
    doc.text(
        width - 4.0,
        3.2,
        "SPECIMEN",
        2.2,
        [200, 210, 225],
        PdfAlign::Right,
        true,
    );
    let (cw, _, _) = dm.core_matrix();
    let qz = dm.meta.quiet_zone as f64;
    let module_mm = (32.0 / (cw as f64 + 2.0 * qz)).min(0.6);
    let (sym_w, _) = doc.symbol(&dm, 4.0, 13.0, module_mm, INK);
    doc.text(
        4.0 + sym_w / 2.0,
        47.0,
        "UDI CARRIER: GS1 DataMatrix",
        1.9,
        GRAY,
        PdfAlign::Center,
        false,
    );
    let x = 42.0;
    doc.text(x, 13.0, &device, 3.0, INK, PdfAlign::Left, true);
    doc.text(x, 18.0, &manufacturer, 2.2, INK, PdfAlign::Left, false);
    doc.line(x, 22.5, width - 4.0, 22.5, 0.2, BLACK);
    doc.text(
        x,
        25.0,
        &format!("DI (01) {gtin}"),
        2.3,
        INK,
        PdfAlign::Left,
        false,
    );
    doc.text(
        x,
        30.0,
        &format!("PI (10) {lot}   (17) {expiry}"),
        2.3,
        INK,
        PdfAlign::Left,
        false,
    );
    doc.text(
        x,
        35.0,
        &format!("PI (11) {production}   (21) {serial}"),
        2.3,
        INK,
        PdfAlign::Left,
        false,
    );
    doc.text(
        x,
        42.0,
        "Human readable; the DataMatrix carries the FNC1 element string.",
        1.8,
        GRAY,
        PdfAlign::Left,
        false,
    );
    doc.text(
        x,
        47.0,
        &format!("(01){gtin}(10){lot}(17){expiry}"),
        1.8,
        GRAY,
        PdfAlign::Left,
        false,
    );
    doc.text(
        width / 2.0,
        height - 5.0,
        "TEST LABEL - NOT A REAL UDI RECORD",
        1.8,
        GRAY,
        PdfAlign::Center,
        false,
    );
    doc.watermark("SPECIMEN", SPECIMEN);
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
    let mut doc = Doc::new(width, height, dpi, [246, 244, 238, 255]);
    doc.rect(0.0, 0.0, width, 7.0, HEADER);
    let state = str_or(&record, "jurisdiction", "CA");
    let state_name = aamva::find_jurisdiction(&state)
        .map(|r| r.1.to_string())
        .unwrap_or_else(|| state.clone());
    doc.text(
        3.0,
        1.6,
        &format!("{state_name} - DRIVER LICENSE"),
        2.6,
        WHITE,
        PdfAlign::Left,
        true,
    );
    doc.text(
        width - 3.0,
        1.9,
        "SPECIMEN",
        2.2,
        [200, 210, 225],
        PdfAlign::Right,
        true,
    );
    let mut meta = json!({"side": side, "jurisdiction": state, "cardType": record["cardType"]});
    if side == "back" {
        doc.rect(0.0, 9.0, width, 8.0, [38, 38, 38]);
        doc.text(
            3.0,
            11.5,
            "SPECIMEN MAGNETIC STRIPE (DECORATIVE)",
            1.9,
            [190, 190, 190],
            PdfAlign::Left,
            false,
        );
        let payload = aamva::build(&record)?;
        let pdf417 = encode_one("pdf417", &payload, None)?;
        let (cw, ch, _) = pdf417.core_matrix();
        let qz = pdf417.meta.quiet_zone as f64;
        let module_mm = ((width - 12.0) / (cw as f64 + 2.0 * qz)).min(0.35);
        let total_w = (cw as f64 + 2.0 * qz) * module_mm;
        let row_h = ((height - 28.0) / ch.max(1) as f64).min(2.2);
        doc.symbol_rows(
            &pdf417,
            (width - total_w) / 2.0,
            19.0,
            module_mm,
            row_h,
            INK,
        );
        doc.text(
            width / 2.0,
            44.0,
            "PDF417 - AAMVA v10 DATA BODY (TEST DATA)",
            1.8,
            GRAY,
            PdfAlign::Center,
            false,
        );
        doc.text(
            3.0,
            48.0,
            "NOT A REAL IDENTITY DOCUMENT - SPECIMEN ONLY",
            1.8,
            GRAY,
            PdfAlign::Left,
            false,
        );
        meta["aamvaLength"] = json!(payload.len());
        meta["aamvaVersion"] = json!("10");
        meta["payloadPreview"] = json!(payload.chars().take(80).collect::<String>());
    } else {
        // Portrait placeholder box.
        let px = 4.0;
        let py = 10.0;
        let pw = 22.0;
        let ph = 27.0;
        doc.rect(px, py, pw, ph, [222, 226, 232]);
        doc.stroke_rect(px, py, pw, ph, 0.25, GRAY);
        doc.fill_circle(px + pw / 2.0, py + 10.0, 5.0, [150, 158, 170]);
        doc.fill_ellipse(px + pw / 2.0, py + 26.0, 9.0, 7.5, [150, 158, 170]);
        let mut y = 10.5;
        let fields_list = [
            ("LN", str_or(&record, "lastName", "SAMPLE")),
            ("FN", str_or(&record, "firstName", "JORDAN")),
            ("DOB", str_or(&record, "birthDate", "19900102")),
            ("EXP", str_or(&record, "expiryDate", "20300104")),
            ("DL", str_or(&record, "licenseNumber", "D12345678")),
            ("CLASS", str_or(&record, "vehicleClass", "C")),
            ("SEX", str_or(&record, "sexCode", "F")),
            ("EYES", str_or(&record, "eyeColor", "BRO")),
            ("HGT", str_or(&record, "height", "070 in")),
            (
                "ADDR",
                format!(
                    "{}, {} {}",
                    str_or(&record, "street", ""),
                    str_or(&record, "city", ""),
                    str_or(&record, "postal", "")
                ),
            ),
        ];
        for (label, value) in fields_list {
            doc.text(
                29.0,
                y,
                &format!("{label}: {value}"),
                if label == "ADDR" { 1.9 } else { 2.3 },
                INK,
                PdfAlign::Left,
                label == "LN" || label == "FN",
            );
            y += if label == "ADDR" { 4.5 } else { 4.2 };
        }
        doc.text(
            4.0,
            40.0,
            "Signature: /s/ JORDAN SAMPLE",
            2.0,
            INK,
            PdfAlign::Left,
            false,
        );
        doc.line(4.0, 44.5, 42.0, 44.5, 0.2, GRAY);
        doc.text(
            4.0,
            47.5,
            "NOT A REAL IDENTITY DOCUMENT - SPECIMEN",
            1.7,
            GRAY,
            PdfAlign::Left,
            false,
        );
        meta["name"] = json!(format!(
            "{} {}",
            str_or(&record, "firstName", ""),
            str_or(&record, "lastName", "")
        ));
    }
    doc.watermark("SPECIMEN", SPECIMEN);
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
                        y + (row as f64 + qz) * module_mm,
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
        .or_else(|| leg["julianDate"].as_str())
        .unwrap_or("045")
        .to_string();
    let seat = leg["seat"].as_str().unwrap_or("18A").to_string();
    let seq = leg["sequence"].as_str().unwrap_or("0025").to_string();

    let (width, height) = if wallet { (104.0, 50.0) } else { (80.0, 200.0) };
    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    doc.stroke_rect(1.5, 1.5, width - 3.0, height - 3.0, 0.35, BLACK);
    doc.rect(1.5, 1.5, width - 3.0, 12.0, HEADER);
    doc.text(
        5.0,
        4.0,
        if wallet {
            "MOBILE BOARDING PASS"
        } else {
            "BOARDING PASS"
        },
        4.0,
        WHITE,
        PdfAlign::Left,
        true,
    );
    doc.text(
        width - 5.0,
        4.5,
        "SPECIMEN",
        2.6,
        [200, 210, 225],
        PdfAlign::Right,
        true,
    );
    if wallet {
        doc.text(5.0, 17.0, &name, 3.4, INK, PdfAlign::Left, true);
        doc.text(
            5.0,
            23.0,
            &format!("{from}  ->  {to}"),
            6.5,
            INK,
            PdfAlign::Left,
            true,
        );
        doc.text(
            5.0,
            33.0,
            &format!("{carrier} {flight}  |  {date}"),
            2.8,
            INK,
            PdfAlign::Left,
            false,
        );
        doc.text(
            5.0,
            38.0,
            &format!("SEAT {seat}  SEQ {seq}  PNR {pnr}"),
            2.8,
            INK,
            PdfAlign::Left,
            false,
        );
        let (cw, ch, _) = symbol.core_matrix();
        let qz = symbol.meta.quiet_zone as f64;
        let max_w = 40.0;
        let max_h = 30.0;
        if ch > 1 {
            let module_mm = (max_w / (cw as f64 + 2.0 * qz)).min(max_h / (ch as f64 + 2.0 * qz));
            let total_w = (cw as f64 + 2.0 * qz) * module_mm;
            doc.symbol(&symbol, width - total_w - 3.0, 15.0, module_mm, INK);
        } else {
            doc.linear_symbol(&symbol, 4.0, 43.0, width - 8.0, 4.0, INK);
        }
    } else {
        doc.text(6.0, 19.0, &name, 4.4, INK, PdfAlign::Left, true);
        doc.text(
            width / 2.0,
            32.0,
            &format!("{from}  ->  {to}"),
            9.0,
            INK,
            PdfAlign::Center,
            true,
        );
        doc.line(5.0, 47.0, width - 5.0, 47.0, 0.3, BLACK);
        let rows = [
            ("FLIGHT", format!("{carrier} {flight}")),
            ("DATE", date.clone()),
            ("SEAT", seat.clone()),
            ("SEQUENCE", seq.clone()),
            ("PNR", pnr.clone()),
        ];
        let mut y = 52.0;
        for (label, value) in rows {
            doc.text(6.0, y, label, 2.2, GRAY, PdfAlign::Left, false);
            doc.text(26.0, y - 0.6, &value, 3.8, INK, PdfAlign::Left, true);
            y += 8.5;
        }
        doc.line(5.0, 98.0, width - 5.0, 98.0, 0.3, BLACK);
        let (cw, ch, _) = symbol.core_matrix();
        let qz = symbol.meta.quiet_zone as f64;
        if ch > 1 {
            let module_mm =
                ((width - 14.0) / (cw as f64 + 2.0 * qz)).min(18.0 / (ch as f64 + 2.0 * qz));
            let total_w = (cw as f64 + 2.0 * qz) * module_mm;
            doc.symbol(&symbol, (width - total_w) / 2.0, 104.0, module_mm, INK);
        } else {
            doc.linear_symbol(&symbol, 5.0, 104.0, width - 10.0, 10.0, INK);
        }
        doc.text(
            width / 2.0,
            140.0,
            &format!("BCBP: {raw}"),
            1.9,
            GRAY,
            PdfAlign::Center,
            false,
        );
        doc.text(
            6.0,
            152.0,
            "GATE CLOSES 20 MINUTES BEFORE DEPARTURE",
            2.1,
            INK,
            PdfAlign::Left,
            true,
        );
        doc.text(
            6.0,
            158.0,
            "BAGGAGE: 1 x 23 kg  |  ZONE 3",
            2.1,
            INK,
            PdfAlign::Left,
            false,
        );
        doc.text(
            width / 2.0,
            height - 22.0,
            "SPECIMEN - NOT VALID FOR TRAVEL",
            2.4,
            GRAY,
            PdfAlign::Center,
            true,
        );
        doc.text(
            width / 2.0,
            height - 14.0,
            "SymbolGen test document",
            1.9,
            GRAY,
            PdfAlign::Center,
            false,
        );
    }
    doc.watermark("SPECIMEN", SPECIMEN);
    Ok(doc.finish(
        if wallet { "boarding_pass_wallet" } else { "boarding_pass_paper" },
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
        "mrz_visa" => (125.0, 88.0, "mrva", "VISA / SPECIMEN"),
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
    let mut doc = Doc::new(width, height, dpi, [247, 247, 243, 255]);
    // Guilloche-style background waves.
    for k in 0..14 {
        let base_y = height * 0.08 + k as f64 * (height * 0.055);
        let mut prev: Option<(f64, f64)> = None;
        let mut x = 0.0;
        while x <= width {
            let y = base_y + (x * 0.35 + k as f64).sin() * 1.1;
            if let Some((px, py)) = prev {
                doc.line(px, py, x, y, 0.12, [214, 222, 232]);
            }
            prev = Some((x, y));
            x += 2.5;
        }
    }
    doc.rect(0.0, 0.0, width, 9.0, HEADER);
    doc.text(4.0, 2.5, title, 3.4, WHITE, PdfAlign::Left, true);
    doc.text(
        width - 4.0,
        2.8,
        "SPECIMEN",
        2.4,
        [200, 210, 225],
        PdfAlign::Right,
        true,
    );
    // Portrait placeholder.
    let photo_w = if template == "mrz_id_card" {
        18.0
    } else {
        22.0
    };
    let photo_h = photo_w * 1.25;
    let px = if template == "mrz_id_card" {
        width - photo_w - 4.0
    } else {
        5.0
    };
    let py = 13.0;
    doc.rect(px, py, photo_w, photo_h, [224, 226, 230]);
    doc.stroke_rect(px, py, photo_w, photo_h, 0.2, GRAY);
    doc.fill_circle(
        px + photo_w / 2.0,
        py + photo_h * 0.36,
        photo_w * 0.2,
        [150, 158, 170],
    );
    doc.fill_ellipse(
        px + photo_w / 2.0,
        py + photo_h * 0.92,
        photo_w * 0.34,
        photo_h * 0.26,
        [150, 158, 170],
    );
    let text_x = if template == "mrz_id_card" {
        4.0
    } else {
        photo_w + 10.0
    };
    let surname = record["surname"].as_str().unwrap_or("ERIKSSON");
    let given = record["givenNames"].as_str().unwrap_or("ANNA MARIA");
    doc.text(
        text_x,
        14.0,
        "SURNAME / NOM",
        1.7,
        GRAY,
        PdfAlign::Left,
        false,
    );
    doc.text(text_x, 17.0, surname, 3.0, INK, PdfAlign::Left, true);
    doc.text(
        text_x,
        22.0,
        "GIVEN NAMES / PRENOMS",
        1.7,
        GRAY,
        PdfAlign::Left,
        false,
    );
    doc.text(text_x, 25.0, given, 2.8, INK, PdfAlign::Left, true);
    doc.text(
        text_x,
        31.0,
        &format!(
            "DOC NO  {}",
            record["documentNumber"].as_str().unwrap_or("")
        ),
        2.2,
        INK,
        PdfAlign::Left,
        false,
    );
    doc.text(
        text_x,
        35.0,
        &format!(
            "STATE   {}   NATIONALITY {}",
            record["issuingState"].as_str().unwrap_or("UTO"),
            record["nationality"].as_str().unwrap_or("UTO")
        ),
        2.2,
        INK,
        PdfAlign::Left,
        false,
    );
    doc.text(
        text_x,
        39.0,
        &format!(
            "BIRTH   {}   SEX {}",
            record["birthDate"].as_str().unwrap_or(""),
            record["sex"].as_str().unwrap_or("")
        ),
        2.2,
        INK,
        PdfAlign::Left,
        false,
    );
    doc.text(
        text_x,
        43.0,
        &format!(
            "EXPIRY  {}   TYPE {}",
            record["expiryDate"].as_str().unwrap_or(""),
            record["documentType"].as_str().unwrap_or("P")
        ),
        2.2,
        INK,
        PdfAlign::Left,
        false,
    );
    // MRZ band at the bottom.
    let band_h = (lines.len() as f64) * MRZ_LINE_HEIGHT_MM + 4.0;
    let band_y = height - band_h - 3.0;
    doc.rect(2.0, band_y, width - 4.0, band_h, [238, 238, 234]);
    doc.stroke_rect(2.0, band_y, width - 4.0, band_h, 0.15, GRAY);
    let band_w =
        lines.iter().map(|l| l.chars().count()).max().unwrap_or(44) as f64 * MRZ_CHAR_PITCH_MM;
    let mrz_x = (width - band_w) / 2.0;
    doc.mrz_lines(&lines, Some(&format), mrz_x, band_y + 2.0, INK)?;
    doc.watermark("SPECIMEN", SPECIMEN);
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
        PdfAlign::Center,
        true,
    );
    doc.text(
        width / 2.0,
        height - 4.3,
        "SPECIMEN",
        1.6,
        GRAY,
        PdfAlign::Center,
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
