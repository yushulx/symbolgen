//! Minimal pure-Rust PDF 1.4 writer for document templates and marks.
//!
//! Coordinates passed to drawing methods are millimetres with the origin at
//! the top-left corner of the page; they are converted to PDF points with a
//! bottom-left origin. Text uses the standard PDF Type 1 fonts (Helvetica and
//! Courier families), which every PDF reader provides without embedding.

/// Standard PDF Type 1 fonts (no font files are embedded).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfFont {
    Helvetica,
    HelveticaBold,
    Courier,
    CourierBold,
}

impl PdfFont {
    fn resource_name(self) -> &'static str {
        match self {
            PdfFont::Helvetica => "F1",
            PdfFont::HelveticaBold => "F2",
            PdfFont::Courier => "F3",
            PdfFont::CourierBold => "F4",
        }
    }

    fn base_font(self) -> &'static str {
        match self {
            PdfFont::Helvetica => "Helvetica",
            PdfFont::HelveticaBold => "Helvetica-Bold",
            PdfFont::Courier => "Courier",
            PdfFont::CourierBold => "Courier-Bold",
        }
    }

    /// Approximate advance width in em units (Courier is exactly 0.6 em).
    pub fn average_width(self) -> f64 {
        match self {
            PdfFont::Helvetica | PdfFont::HelveticaBold => 0.54,
            PdfFont::Courier | PdfFont::CourierBold => 0.6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PdfAlign {
    Left,
    Center,
    Right,
}

const PT_PER_MM: f64 = 72.0 / 25.4;

fn rgb_parts(color: [u8; 3]) -> (f64, f64, f64) {
    (
        color[0] as f64 / 255.0,
        color[1] as f64 / 255.0,
        color[2] as f64 / 255.0,
    )
}

fn pdf_escape(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars() {
        match ch {
            '(' => out.push_str("\\("),
            ')' => out.push_str("\\)"),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if (c as u32) < 32 => out.push(' '),
            c if (c as u32) > 126 => {
                // PDF standard fonts use WinAnsi; map common accents, otherwise '?'.
                out.push(match c {
                    'é' | 'è' | 'ê' | 'ë' => 'e',
                    'á' | 'à' | 'â' | 'ä' => 'a',
                    'í' | 'ì' | 'î' | 'ï' => 'i',
                    'ó' | 'ò' | 'ô' | 'ö' => 'o',
                    'ú' | 'ù' | 'û' | 'ü' => 'u',
                    'ñ' => 'n',
                    'ç' => 'c',
                    'É' => 'E',
                    '—' | '–' => '-',
                    '…' => '.',
                    '€' => 'E',
                    _ => '?',
                })
            }
            c => out.push(c),
        }
    }
    out
}

#[derive(Debug, Clone)]
struct PdfPage {
    width_pt: f64,
    height_pt: f64,
    ops: Vec<String>,
}

/// Multi-page PDF document builder.
#[derive(Debug, Clone, Default)]
pub struct PdfDocument {
    pages: Vec<PdfPage>,
}

impl PdfDocument {
    pub fn new() -> Self {
        PdfDocument { pages: Vec::new() }
    }

    /// Adds a page with the given physical size in millimetres; returns its index.
    pub fn add_page(&mut self, width_mm: f64, height_mm: f64) -> usize {
        self.pages.push(PdfPage {
            width_pt: width_mm * PT_PER_MM,
            height_pt: height_mm * PT_PER_MM,
            ops: Vec::new(),
        });
        self.pages.len() - 1
    }

    pub fn page_count(&self) -> usize {
        self.pages.len()
    }

    fn page_mut(&mut self, page: usize) -> &mut PdfPage {
        &mut self.pages[page]
    }

    /// Converts mm (top-left origin) to PDF points (bottom-left origin).
    fn point(&self, page: usize, x_mm: f64, y_mm: f64) -> (f64, f64) {
        let p = &self.pages[page];
        (x_mm * PT_PER_MM, p.height_pt - y_mm * PT_PER_MM)
    }

    pub fn fill_rect(
        &mut self,
        page: usize,
        x_mm: f64,
        y_mm: f64,
        w_mm: f64,
        h_mm: f64,
        color: [u8; 3],
    ) {
        let (x, y) = self.point(page, x_mm, y_mm + h_mm);
        let (r, g, b) = rgb_parts(color);
        let op = format!(
            "{r:.4} {g:.4} {b:.4} rg {:.3} {:.3} {:.3} {:.3} re f",
            x,
            y,
            w_mm * PT_PER_MM,
            h_mm * PT_PER_MM
        );
        self.page_mut(page).ops.push(op);
    }

    pub fn stroke_rect(
        &mut self,
        page: usize,
        x_mm: f64,
        y_mm: f64,
        w_mm: f64,
        h_mm: f64,
        thickness_mm: f64,
        color: [u8; 3],
    ) {
        let (x, y) = self.point(page, x_mm, y_mm + h_mm);
        let (r, g, b) = rgb_parts(color);
        let op = format!(
            "{r:.4} {g:.4} {b:.4} RG {:.3} w {:.3} {:.3} {:.3} {:.3} re S",
            thickness_mm * PT_PER_MM,
            x,
            y,
            w_mm * PT_PER_MM,
            h_mm * PT_PER_MM
        );
        self.page_mut(page).ops.push(op);
    }

    pub fn line(
        &mut self,
        page: usize,
        x1_mm: f64,
        y1_mm: f64,
        x2_mm: f64,
        y2_mm: f64,
        thickness_mm: f64,
        color: [u8; 3],
    ) {
        let (x1, y1) = self.point(page, x1_mm, y1_mm);
        let (x2, y2) = self.point(page, x2_mm, y2_mm);
        let (r, g, b) = rgb_parts(color);
        let op = format!(
            "{r:.4} {g:.4} {b:.4} RG {:.3} w {x1:.3} {y1:.3} m {x2:.3} {y2:.3} l S",
            thickness_mm * PT_PER_MM
        );
        self.page_mut(page).ops.push(op);
    }

    pub fn dashed_line(
        &mut self,
        page: usize,
        x1_mm: f64,
        y1_mm: f64,
        x2_mm: f64,
        y2_mm: f64,
        thickness_mm: f64,
        dash_mm: f64,
        gap_mm: f64,
        color: [u8; 3],
    ) {
        let (x1, y1) = self.point(page, x1_mm, y1_mm);
        let (x2, y2) = self.point(page, x2_mm, y2_mm);
        let (r, g, b) = rgb_parts(color);
        let op = format!(
            "{r:.4} {g:.4} {b:.4} RG {:.3} w [{:.2} {:.2}] 0 d {x1:.3} {y1:.3} m {x2:.3} {y2:.3} l S [] 0 d",
            thickness_mm * PT_PER_MM,
            dash_mm * PT_PER_MM,
            gap_mm * PT_PER_MM
        );
        self.page_mut(page).ops.push(op);
    }

    pub fn fill_circle(&mut self, page: usize, cx_mm: f64, cy_mm: f64, r_mm: f64, color: [u8; 3]) {
        self.ellipse_ops(page, cx_mm, cy_mm, r_mm, r_mm, color, true, 0.0);
    }

    pub fn stroke_circle(
        &mut self,
        page: usize,
        cx_mm: f64,
        cy_mm: f64,
        r_mm: f64,
        thickness_mm: f64,
        color: [u8; 3],
    ) {
        self.ellipse_ops(page, cx_mm, cy_mm, r_mm, r_mm, color, false, thickness_mm);
    }

    pub fn stroke_ellipse(
        &mut self,
        page: usize,
        cx_mm: f64,
        cy_mm: f64,
        rx_mm: f64,
        ry_mm: f64,
        thickness_mm: f64,
        color: [u8; 3],
    ) {
        self.ellipse_ops(page, cx_mm, cy_mm, rx_mm, ry_mm, color, false, thickness_mm);
    }

    fn ellipse_ops(
        &mut self,
        page: usize,
        cx_mm: f64,
        cy_mm: f64,
        rx_mm: f64,
        ry_mm: f64,
        color: [u8; 3],
        fill: bool,
        thickness_mm: f64,
    ) {
        // 64-segment polyline is visually smooth at typical page sizes.
        let segments = 64;
        let (r, g, b) = rgb_parts(color);
        let mut path = String::new();
        for i in 0..=segments {
            let angle = i as f64 / segments as f64 * std::f64::consts::TAU;
            let (x, y) = self.point(
                page,
                cx_mm + rx_mm * angle.cos(),
                cy_mm + ry_mm * angle.sin(),
            );
            if i == 0 {
                path.push_str(&format!("{x:.3} {y:.3} m "));
            } else {
                path.push_str(&format!("{x:.3} {y:.3} l "));
            }
        }
        let op = if fill {
            format!("{r:.4} {g:.4} {b:.4} rg {path}f")
        } else {
            format!(
                "{r:.4} {g:.4} {b:.4} RG {:.3} w {path}S",
                thickness_mm * PT_PER_MM
            )
        };
        self.page_mut(page).ops.push(op);
    }

    pub fn fill_polygon(&mut self, page: usize, points_mm: &[(f64, f64)], color: [u8; 3]) {
        if points_mm.len() < 3 {
            return;
        }
        let (r, g, b) = rgb_parts(color);
        let mut path = String::new();
        for (i, (x_mm, y_mm)) in points_mm.iter().enumerate() {
            let (x, y) = self.point(page, *x_mm, *y_mm);
            path.push_str(&format!(
                "{x:.3} {y:.3} {} ",
                if i == 0 { "m" } else { "l" }
            ));
        }
        let op = format!("{r:.4} {g:.4} {b:.4} rg {path}f");
        self.page_mut(page).ops.push(op);
    }

    /// Draws text with its baseline at `y_mm`.
    pub fn text(
        &mut self,
        page: usize,
        x_mm: f64,
        y_mm: f64,
        text: &str,
        font: PdfFont,
        size_pt: f64,
        color: [u8; 3],
        align: PdfAlign,
    ) {
        let width_pt = text.chars().count() as f64 * font.average_width() * size_pt;
        let offset_mm = match align {
            PdfAlign::Left => 0.0,
            PdfAlign::Center => -(width_pt / PT_PER_MM) / 2.0,
            PdfAlign::Right => -(width_pt / PT_PER_MM),
        };
        let (x, y) = self.point(page, x_mm + offset_mm, y_mm);
        let (r, g, b) = rgb_parts(color);
        let escaped = pdf_escape(text);
        let op = format!(
            "BT /{} {size_pt:.2} Tf {r:.4} {g:.4} {b:.4} rg {x:.3} {y:.3} Td ({escaped}) Tj ET",
            font.resource_name()
        );
        self.page_mut(page).ops.push(op);
    }

    /// Draws text with a baseline centred at `(cx_mm, cy_mm)` rotated by `angle_rad` (clockwise).
    pub fn text_rotated(
        &mut self,
        page: usize,
        cx_mm: f64,
        cy_mm: f64,
        text: &str,
        font: PdfFont,
        size_pt: f64,
        color: [u8; 3],
        angle_rad: f64,
    ) {
        let (x, y) = self.point(page, cx_mm, cy_mm);
        let (r, g, b) = rgb_parts(color);
        let escaped = pdf_escape(text);
        // PDF rotation is counter-clockwise in a bottom-left coordinate system;
        // our angle is clockwise in a top-left system, so negate it.
        let cos = (-angle_rad).cos();
        let sin = (-angle_rad).sin();
        let op = format!(
            "BT /{} {size_pt:.2} Tf {r:.4} {g:.4} {b:.4} rg {cos:.4} {sin:.4} {:.4} {cos:.4} {x:.3} {y:.3} Tm ({escaped}) Tj ET",
            font.resource_name(),
            -sin
        );
        self.page_mut(page).ops.push(op);
    }

    /// Serialises the document to PDF bytes.
    pub fn to_bytes(&self) -> Vec<u8> {
        // Object layout:
        // 1 catalog, 2 pages, 3..6 fonts, then (page, content) pairs.
        let font_start = 3usize;
        let font_count = 4usize;
        let page_start = font_start + font_count;
        let mut objects: Vec<Vec<u8>> = Vec::new();
        let mut push = |body: String| {
            objects.push(body.into_bytes());
        };
        let page_ids: Vec<usize> = (0..self.pages.len()).map(|i| page_start + i * 2).collect();
        let kids: Vec<String> = page_ids.iter().map(|id| format!("{id} 0 R")).collect();
        push("<< /Type /Catalog /Pages 2 0 R >>".to_string());
        push(format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            self.pages.len()
        ));
        for font in [
            PdfFont::Helvetica,
            PdfFont::HelveticaBold,
            PdfFont::Courier,
            PdfFont::CourierBold,
        ] {
            push(format!(
                "<< /Type /Font /Subtype /Type1 /BaseFont /{} /Encoding /WinAnsiEncoding >>",
                font.base_font()
            ));
        }
        let font_refs: String = [
            PdfFont::Helvetica,
            PdfFont::HelveticaBold,
            PdfFont::Courier,
            PdfFont::CourierBold,
        ]
        .iter()
        .map(|f| {
            format!(
                "/{} {} 0 R",
                f.resource_name(),
                font_start
                    + match f {
                        PdfFont::Helvetica => 0,
                        PdfFont::HelveticaBold => 1,
                        PdfFont::Courier => 2,
                        PdfFont::CourierBold => 3,
                    }
            )
        })
        .collect::<Vec<_>>()
        .join(" ");

        for (i, page) in self.pages.iter().enumerate() {
            let content_id = page_start + i * 2 + 1;
            let content = page.ops.join("\n");
            push(format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.3} {:.3}] /Resources << /Font << {} >> >> /Contents {content_id} 0 R >>",
                page.width_pt, page.height_pt, font_refs
            ));
            push(format!(
                "<< /Length {} >>\nstream\n{}\nendstream",
                content.len(),
                content
            ));
        }

        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n");
        let mut offsets: Vec<usize> = Vec::new();
        for (i, obj) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            out.extend_from_slice(obj);
            out.extend_from_slice(b"\nendobj\n");
        }
        let xref_pos = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
        out.extend_from_slice(b"0000000000 65535 f \n");
        for off in offsets {
            out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        out
    }
}
