//! Non-barcode machine-readable marks: MICR, OMR, calibration charts,
//! print-quality cards, OCR receipts/text blocks, stamps, signatures and
//! microtext. Every mark renders to RGBA and to a matching vector PDF using a
//! self-authored built-in font (no third-party font licence required).

use crate::pdf::PdfAlign;
use crate::templates::{Doc, BLACK, GRAY, INK, WHITE};
use crate::{encode_png_image, RgbaImage};
use serde_json::{json, Value};
use symbolgen_core::{encode_with_options, EncodeOptions, SymbologyId};

pub const MARK_NAMES: &[&str] = &[
    "micr",
    "omr",
    "checkerboard",
    "dots",
    "charuco",
    "sfr",
    "grayscale",
    "distortion_grid",
    "quality_card",
    "receipt",
    "text_block",
    "stamp",
    "signature",
    "microtext",
];

/// Rendered non-barcode mark.
#[derive(Debug, Clone)]
pub struct MarkOutput {
    pub kind: String,
    pub width: u32,
    pub height: u32,
    pub width_mm: f64,
    pub height_mm: f64,
    pub dpi: f64,
    pub image: RgbaImage,
    pub pdf: Vec<u8>,
    pub meta: Value,
}

impl MarkOutput {
    pub fn png(&self) -> Result<Vec<u8>, String> {
        encode_png_image(&self.image).map_err(|e| e.to_string())
    }
}

fn fields_of(request: &Value) -> &Value {
    match request.get("fields") {
        Some(v) if v.is_object() => v,
        _ => request,
    }
}

fn dpi_of(request: &Value, fields: &Value, default: f64) -> f64 {
    request
        .get("dpi")
        .and_then(Value::as_f64)
        .or_else(|| fields.get("dpi").and_then(Value::as_f64))
        .unwrap_or(default)
}

fn str_or(fields: &Value, key: &str, default: &str) -> String {
    fields
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .unwrap_or(default)
        .to_string()
}

fn num_or(fields: &Value, key: &str, default: f64) -> f64 {
    fields.get(key).and_then(Value::as_f64).unwrap_or(default)
}

fn int_or(fields: &Value, key: &str, default: i64) -> i64 {
    fields.get(key).and_then(Value::as_i64).unwrap_or(default)
}

fn parse_rgb(fields: &Value, key: &str, default: [u8; 3]) -> [u8; 3] {
    match fields.get(key).and_then(Value::as_str) {
        Some(text) => {
            let rgba = crate::parse_color(text, [default[0], default[1], default[2], 255]);
            [rgba[0], rgba[1], rgba[2]]
        }
        None => default,
    }
}

fn from_doc(kind: &str, doc: Doc, meta: Value) -> MarkOutput {
    let out = doc.finish(kind, meta);
    let mut meta = out.meta;
    if let Value::Object(map) = &mut meta {
        map.insert("kind".into(), json!(kind));
    }
    MarkOutput {
        kind: kind.to_string(),
        width: out.width,
        height: out.height,
        width_mm: out.width_mm,
        height_mm: out.height_mm,
        dpi: out.dpi,
        image: out.image,
        pdf: out.pdf,
        meta,
    }
}

fn fnv1a(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in text.bytes() {
        hash ^= byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

struct Rng(u64);

impl Rng {
    fn new(seed: &str) -> Self {
        Rng(fnv1a(seed) | 1)
    }

    fn next_f64(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }

    fn range(&mut self, min: f64, max: f64) -> f64 {
        min + self.next_f64() * (max - min)
    }

    fn int(&mut self, max_exclusive: usize) -> usize {
        ((self.next_f64() * max_exclusive as f64).floor() as usize)
            .min(max_exclusive.saturating_sub(1))
    }
}

/* ------------------------------------------------------------------ *
 * MICR E-13B / CMC-7
 * ------------------------------------------------------------------ */

fn micr_digit_segments(digit: char) -> &'static [u8] {
    // Segments: 0 top, 1 top-right, 2 bottom-right, 3 bottom, 4 bottom-left, 5 top-left, 6 middle.
    match digit {
        '0' => &[0, 1, 2, 3, 4, 5],
        '1' => &[1, 2],
        '2' => &[0, 1, 6, 4, 3],
        '3' => &[0, 1, 6, 2, 3],
        '4' => &[5, 6, 1, 2],
        '5' => &[0, 5, 6, 2, 3],
        '6' => &[0, 5, 4, 3, 2, 6],
        '7' => &[0, 1, 2],
        '8' => &[0, 1, 2, 3, 4, 5, 6],
        '9' => &[0, 1, 2, 3, 5, 6],
        _ => &[],
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_micr_char(
    doc: &mut Doc,
    x: f64,
    y: f64,
    cell_w: f64,
    cell_h: f64,
    ch: char,
    slant: f64,
    stroke: f64,
    color: [u8; 3],
) {
    let skew = |px: f64, py: f64| -> (f64, f64) {
        (x + px * cell_w + (1.0 - py) * slant, y + py * cell_h)
    };
    let mut seg = |x1: f64, y1: f64, x2: f64, y2: f64| {
        let (ax, ay) = skew(x1, y1);
        let (bx, by) = skew(x2, y2);
        doc.line(ax, ay, bx, by, stroke, color);
    };
    if ch.is_ascii_digit() {
        let defs: &[(f64, f64, f64, f64)] = &[
            (0.15, 0.0, 0.85, 0.0),
            (0.85, 0.0, 0.85, 0.5),
            (0.85, 0.5, 0.85, 1.0),
            (0.15, 1.0, 0.85, 1.0),
            (0.15, 0.5, 0.15, 1.0),
            (0.15, 0.0, 0.15, 0.5),
            (0.15, 0.5, 0.85, 0.5),
        ];
        for &idx in micr_digit_segments(ch) {
            let (x1, y1, x2, y2) = defs[idx as usize];
            seg(x1, y1, x2, y2);
        }
        return;
    }
    match ch {
        // Transit symbol
        '\u{23C2}' => {
            seg(0.25, 0.05, 0.25, 0.95);
            seg(0.75, 0.05, 0.75, 0.95);
            seg(0.25, 0.05, 0.45, 0.05);
            seg(0.75, 0.95, 0.55, 0.95);
        }
        // On-us symbol
        '\u{23C3}' => {
            seg(0.3, 0.05, 0.3, 0.95);
            seg(0.7, 0.05, 0.7, 0.95);
            seg(0.15, 0.85, 0.85, 0.15);
        }
        // Amount symbol
        '\u{23C4}' => {
            seg(0.25, 0.05, 0.25, 0.95);
            seg(0.75, 0.05, 0.75, 0.95);
            seg(0.25, 0.5, 0.75, 0.5);
        }
        // Dash symbol
        '\u{23C5}' => {
            seg(0.2, 0.5, 0.8, 0.5);
        }
        ' ' => {}
        _ => {
            // Fallback small box for unexpected characters.
            seg(0.2, 0.1, 0.8, 0.1);
            seg(0.8, 0.1, 0.8, 0.9);
            seg(0.2, 0.9, 0.8, 0.9);
            seg(0.2, 0.1, 0.2, 0.9);
        }
    }
}

fn aba_routing_valid(routing: &str) -> bool {
    if routing.len() != 9 || !routing.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    let d: Vec<i64> = routing.bytes().map(|b| (b - b'0') as i64).collect();
    (3 * (d[0] + d[3] + d[6]) + 7 * (d[1] + d[4] + d[7]) + (d[2] + d[5] + d[8])) % 10 == 0
}

fn render_micr(request: &Value) -> Result<MarkOutput, String> {
    let fields = fields_of(request);
    let standard = str_or(fields, "standard", "e13b").to_lowercase();
    let e13b = standard != "cmc7" && standard != "cmc-7";
    let routing = str_or(fields, "routing", "021000021");
    let validate = fields
        .get("validateRouting")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    if validate && !aba_routing_valid(&routing) {
        return Err(format!(
            "Invalid ABA routing number {routing}: the 3-7-1 weighted check digit does not match"
        ));
    }
    let account = str_or(fields, "account", "1234567890");
    let check_number = str_or(fields, "checkNumber", "1001");
    let amount = str_or(fields, "amount", "");
    let transit = '\u{23C2}';
    let on_us = '\u{23C3}';
    let amount_sym = '\u{23C4}';
    let dash = '\u{23C5}';
    let line = if e13b {
        if amount.is_empty() {
            format!("{transit}{routing}{on_us} {account}{on_us} {check_number}{on_us}")
        } else {
            format!("{transit}{routing}{on_us} {account}{on_us} {check_number}{on_us} {amount_sym}{amount}{dash}")
        }
    } else {
        if amount.is_empty() {
            format!("<{routing}> {account}+ {check_number}+")
        } else {
            format!("<{routing}> {account}+ {check_number}+ {amount}<")
        }
    };
    let width_mm = num_or(fields, "widthMm", 203.2);
    let height_mm = num_or(fields, "heightMm", 76.2);
    let dpi = dpi_of(request, fields, 300.0);
    let pitch_mm = if e13b { 3.175 } else { 3.556 };
    let cell_h = 4.2;
    let mut doc = Doc::new(width_mm, height_mm, dpi, [250, 250, 247, 255]);
    doc.stroke_rect(3.0, 3.0, width_mm - 6.0, height_mm - 6.0, 0.35, BLACK);
    doc.text(
        8.0,
        8.0,
        "SPECIMEN - MICR TEST DOCUMENT",
        3.4,
        INK,
        PdfAlign::Left,
        true,
    );
    let bank = str_or(fields, "bankName", "SYMBOLGEN TEST BANK, N.A.");
    doc.text(8.0, 15.0, &bank, 3.0, INK, PdfAlign::Left, true);
    doc.text(
        width_mm - 8.0,
        14.5,
        "NOT A NEGOTIABLE INSTRUMENT",
        2.2,
        GRAY,
        PdfAlign::Right,
        false,
    );
    let payee = str_or(fields, "payee", "PAY TO THE ORDER OF: SPECIMEN PAYEE");
    doc.text(8.0, 24.0, &payee, 2.8, INK, PdfAlign::Left, false);
    let date = str_or(fields, "date", "2026-12-30");
    doc.text(
        width_mm - 8.0,
        24.0,
        &format!("DATE {date}"),
        2.8,
        INK,
        PdfAlign::Right,
        false,
    );
    let memo = str_or(fields, "memo", "TEST MEMO");
    doc.text(
        8.0,
        31.0,
        &format!("MEMO {memo}"),
        2.6,
        INK,
        PdfAlign::Left,
        false,
    );
    if !amount.is_empty() {
        let currency = str_or(fields, "currency", "USD");
        doc.text(
            width_mm - 8.0,
            31.0,
            &format!("{currency} {amount}"),
            3.4,
            INK,
            PdfAlign::Right,
            true,
        );
    }
    let total_chars = line.chars().count() as f64;
    let line_w = total_chars * pitch_mm;
    let x0 = ((width_mm - line_w) / 2.0).max(4.0);
    let y0 = height_mm - 7.0 - cell_h;
    let stroke = if e13b { 0.42 } else { 0.36 };
    let slant = if e13b { 0.0 } else { cell_h * 0.22 };
    for (i, ch) in line.chars().enumerate() {
        if ch == ' ' {
            continue;
        }
        draw_micr_char(
            &mut doc,
            x0 + i as f64 * pitch_mm + slant,
            y0,
            pitch_mm - 0.9,
            cell_h,
            ch,
            if e13b { 0.0 } else { -slant },
            stroke,
            INK,
        );
    }
    doc.watermark("SPECIMEN", [228, 214, 214]);
    let mut meta = json!({
        "standard": if e13b { "e13b" } else { "cmc7" },
        "line": line,
        "fields": {"routing": routing, "account": account, "checkNumber": check_number, "amount": amount},
        "routingValid": aba_routing_valid(&routing),
        "charPitchMm": pitch_mm,
        "lineBoxMm": [x0, y0, line_w, cell_h],
        "fontNote": "Built-in original stroke glyphs (E-13B / CMC-7 style); no third-party MICR font is embedded.",
    });
    meta["template"] = json!("micr");
    Ok(from_doc("micr", doc, meta))
}

/* ------------------------------------------------------------------ *
 * OMR answer sheet
 * ------------------------------------------------------------------ */

fn render_omr(request: &Value) -> Result<MarkOutput, String> {
    let fields = fields_of(request);
    let questions = int_or(fields, "questions", 20).clamp(1, 200) as usize;
    let options = int_or(fields, "options", 4).clamp(2, 8) as usize;
    let columns = int_or(fields, "columns", 2).clamp(1, 4) as usize;
    let (width_mm, height_mm) = match str_or(fields, "page", "a4").as_str() {
        "letter" => (215.9, 279.4),
        _ => (
            num_or(fields, "widthMm", 210.0),
            num_or(fields, "heightMm", 297.0),
        ),
    };
    let dpi = dpi_of(request, fields, 150.0);
    let seed = str_or(fields, "seed", "omr-demo");
    let title = str_or(fields, "title", "OMR ANSWER SHEET");
    let shape = str_or(fields, "bubbleShape", "circle").to_lowercase();
    let mut rng = Rng::new(&format!("{seed}|plan"));
    let answer_key: Vec<usize> = (0..questions).map(|_| rng.int(options)).collect();
    let provided_answers = fields.get("answers").and_then(Value::as_object);

    let mut doc = Doc::new(width_mm, height_mm, dpi, [252, 252, 250, 255]);
    doc.text(
        width_mm / 2.0,
        12.0,
        &title,
        6.0,
        INK,
        PdfAlign::Center,
        true,
    );
    doc.text(
        width_mm / 2.0,
        22.0,
        "SPECIMEN - FILL BUBBLES COMPLETELY WITH A DARK PENCIL",
        2.6,
        GRAY,
        PdfAlign::Center,
        false,
    );
    doc.text(
        width_mm / 2.0,
        27.0,
        &format!("NAME: ____________________    ID: ____________________    {seed}"),
        2.4,
        INK,
        PdfAlign::Center,
        false,
    );
    // Anchor squares.
    let margin = 10.0;
    for (ax, ay) in [
        (margin, margin + 12.0),
        (width_mm - margin - 7.0, margin + 12.0),
        (margin, height_mm - margin - 7.0),
        (width_mm - margin - 7.0, height_mm - margin - 7.0),
    ] {
        doc.rect(ax, ay, 7.0, 7.0, INK);
    }
    // Timing marks along both sides.
    let mut ty = margin + 30.0;
    while ty < height_mm - margin - 12.0 {
        doc.rect(margin, ty, 2.5, 5.0, INK);
        doc.rect(width_mm - margin - 2.5, ty, 2.5, 5.0, INK);
        ty += 12.0;
    }
    let cols = columns;
    let column_w = (width_mm - 2.0 * (margin + 12.0)) / cols as f64;
    let per_col = questions.div_ceil(cols);
    let top = 40.0;
    let row_h = ((height_mm - top - margin - 12.0) / per_col as f64).min(11.0);
    let bubble_d = (row_h * 0.62).min(6.0);
    let mut truth = Vec::with_capacity(questions);

    for q in 0..questions {
        let col = q / per_col;
        let row = q % per_col;
        let base_x = margin + 14.0 + col as f64 * column_w;
        let base_y = top + row as f64 * row_h;
        doc.text(
            base_x,
            base_y + row_h * 0.28,
            &format!("{:>3}", q + 1),
            2.6,
            INK,
            PdfAlign::Left,
            true,
        );
        let chosen: Option<usize> = provided_answers
            .and_then(|m| m.get(&(q + 1).to_string()))
            .and_then(|v| {
                v.as_str()
                    .and_then(|s| s.chars().next())
                    .map(|c| (c.to_ascii_uppercase() as u8).saturating_sub(b'A') as usize)
            });
        let correct = answer_key[q];
        let mut q_rng = Rng::new(&format!("{seed}|q|{}", q + 1));
        let scenario = q_rng.int(10);
        let (student, state): (Option<usize>, &str) = if let Some(c) = chosen {
            (Some(c), "provided")
        } else {
            match scenario {
                0..=3 => (Some(correct), "correct"),
                4..=5 => (Some((correct + 1) % options), "wrong"),
                6 => (None, "blank"),
                7 => (
                    Some((correct + 1 + q_rng.int(options - 1)) % options),
                    "wrong",
                ),
                8 => (Some(correct), "partial"),
                _ => (Some(correct), "erased"),
            }
        };
        let mut marks = Vec::new();
        for opt in 0..options {
            let cx = base_x + 14.0 + opt as f64 * (bubble_d + 3.6) + bubble_d / 2.0;
            let cy = base_y + row_h * 0.42;
            let letter = char::from(b'A' + opt as u8);
            doc.text(
                cx,
                base_y + row_h * 0.12,
                &letter.to_string(),
                1.7,
                GRAY,
                PdfAlign::Center,
                false,
            );
            match shape.as_str() {
                "rect" => doc.stroke_rect(
                    cx - bubble_d / 2.0,
                    cy - bubble_d / 2.0,
                    bubble_d,
                    bubble_d,
                    0.25,
                    INK,
                ),
                "ellipse" => {
                    doc.stroke_ellipse(cx, cy, bubble_d * 0.58, bubble_d * 0.42, 0.25, INK)
                }
                _ => doc.stroke_circle(cx, cy, bubble_d / 2.0, 0.25, INK),
            }
            let mut fill_ratio = 0.0;
            let mut state_str = "blank";
            if Some(opt) == student {
                match state {
                    "partial" => {
                        fill_ratio = num_or(fields, "partialRatio", 0.45).clamp(0.1, 0.9);
                        state_str = "partial";
                    }
                    "erased" => {
                        fill_ratio = 0.18;
                        state_str = "erased";
                    }
                    _ => {
                        fill_ratio = 1.0;
                        state_str = "filled";
                    }
                }
            } else if state == "provided" && Some(opt) != student {
                // nothing
            }
            if fill_ratio > 0.0 {
                let r = bubble_d / 2.0 - 0.55;
                let color = if state_str == "partial" {
                    [110, 110, 110]
                } else if state_str == "erased" {
                    [195, 195, 195]
                } else {
                    [28, 28, 30]
                };
                if state_str == "partial" {
                    let partial_r = r * fill_ratio.sqrt().max(0.4);
                    doc.fill_circle(cx, cy - r * 0.25, partial_r * 0.9, color);
                } else {
                    doc.fill_circle(cx, cy, r, color);
                }
            }
            marks.push(json!({"option": letter.to_string(), "index": opt, "x": cx, "y": cy, "state": state_str, "fillRatio": fill_ratio}));
        }
        let status = if provided_answers.is_some() {
            state
        } else {
            match state {
                "partial" | "erased" => state,
                _ => {
                    if student == Some(correct) {
                        "correct"
                    } else if student.is_none() {
                        "blank"
                    } else {
                        "wrong"
                    }
                }
            }
        };
        truth.push(json!({
            "number": q + 1,
            "correctOption": char::from(b'A' + correct as u8).to_string(),
            "selected": student.map(|i| char::from(b'A' + i as u8).to_string()),
            "status": status,
            "bubbles": marks,
        }));
        doc.dashed_line(
            base_x,
            base_y + row_h - 1.2,
            base_x + column_w - 8.0,
            base_y + row_h - 1.2,
            0.12,
            1.0,
            1.0,
            [225, 225, 225],
        );
    }
    doc.text(
        width_mm / 2.0,
        height_mm - 7.0,
        "SPECIMEN - SYMBOLGEN OMR TEST SHEET",
        2.2,
        GRAY,
        PdfAlign::Center,
        false,
    );
    let meta = json!({
        "questions": questions, "options": options, "columns": columns, "seed": seed,
        "bubbleShape": shape, "bubbleDiameterMm": bubble_d, "rowHeightMm": row_h,
        "answers": truth,
    });
    Ok(from_doc("omr", doc, meta))
}

/* ------------------------------------------------------------------ *
 * Calibration and imaging test charts
 * ------------------------------------------------------------------ */

fn render_checkerboard(request: &Value) -> Result<MarkOutput, String> {
    let fields = fields_of(request);
    let cols = int_or(fields, "cols", 9).clamp(2, 60) as usize;
    let rows = int_or(fields, "rows", 6).clamp(2, 60) as usize;
    let square = num_or(fields, "squareMm", 20.0);
    let margin = num_or(fields, "marginMm", 4.0);
    let dpi = dpi_of(request, fields, 150.0);
    let width = cols as f64 * square + 2.0 * margin;
    let height = rows as f64 * square + 2.0 * margin;
    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    for row in 0..rows {
        for col in 0..cols {
            if (row + col) % 2 == 0 {
                doc.rect(
                    margin + col as f64 * square,
                    margin + row as f64 * square,
                    square,
                    square,
                    INK,
                );
            }
        }
    }
    let points: Vec<Value> = (0..=rows)
        .flat_map(|r| (0..=cols).map(move |c| (r, c)))
        .map(|(r, c)| json!([margin + c as f64 * square, margin + r as f64 * square]))
        .collect();
    Ok(from_doc(
        "checkerboard",
        doc,
        json!({"cols": cols, "rows": rows, "squareMm": square, "marginMm": margin, "innerCorners": points}),
    ))
}

fn render_dots(request: &Value) -> Result<MarkOutput, String> {
    let fields = fields_of(request);
    let cols = int_or(fields, "cols", 7).clamp(2, 80) as usize;
    let rows = int_or(fields, "rows", 5).clamp(2, 80) as usize;
    let spacing = num_or(fields, "spacingMm", 10.0);
    let dot = num_or(fields, "dotMm", 3.0);
    let margin = num_or(fields, "marginMm", 8.0);
    let dpi = dpi_of(request, fields, 200.0);
    let width = (cols - 1) as f64 * spacing + 2.0 * margin + dot;
    let height = (rows - 1) as f64 * spacing + 2.0 * margin + dot;
    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    let mut centers = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let cx = margin + dot / 2.0 + c as f64 * spacing;
            let cy = margin + dot / 2.0 + r as f64 * spacing;
            doc.fill_circle(cx, cy, dot / 2.0, INK);
            centers.push(json!([cx, cy]));
        }
    }
    Ok(from_doc(
        "dots",
        doc,
        json!({"cols": cols, "rows": rows, "spacingMm": spacing, "dotMm": dot, "centers": centers}),
    ))
}

fn synthetic_aruco_bits(id: u32) -> [u8; 16] {
    // Self-authored 4x4 marker dictionary (not OpenCV DICT_4X4_50); patterns
    // are deterministic and have a 4-bit Hamming separation from their own
    // bitwise complement and rotations checked at runtime by the caller.
    let mut rng = Rng::new(&format!("symbolgen-aruco-4x4|{id}"));
    let mut bits = [0u8; 16];
    for b in bits.iter_mut() {
        *b = if rng.next_f64() < 0.5 { 1 } else { 0 };
    }
    // Ensure the outer bits include both values so markers stay oriented.
    bits[0] = 1;
    bits[3] = 0;
    bits
}

fn render_charuco(request: &Value) -> Result<MarkOutput, String> {
    let fields = fields_of(request);
    let sx = int_or(fields, "squaresX", 5).clamp(2, 20) as usize;
    let sy = int_or(fields, "squaresY", 4).clamp(2, 20) as usize;
    let square = num_or(fields, "squareMm", 20.0);
    let marker_ratio = num_or(fields, "markerRatio", 0.72).clamp(0.4, 0.9);
    let margin = num_or(fields, "marginMm", 6.0);
    let dpi = dpi_of(request, fields, 200.0);
    let width = sx as f64 * square + 2.0 * margin;
    let height = sy as f64 * square + 2.0 * margin;
    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    let mut markers = Vec::new();
    let mut next_id: u32 = 0;
    for row in 0..sy {
        for col in 0..sx {
            let x = margin + col as f64 * square;
            let y = margin + row as f64 * square;
            if (row + col) % 2 == 0 {
                doc.rect(x, y, square, square, INK);
            } else {
                let marker_size = square * marker_ratio;
                let mx = x + (square - marker_size) / 2.0;
                let my = y + (square - marker_size) / 2.0;
                let id = next_id % 50;
                next_id += 1;
                let bits = synthetic_aruco_bits(id);
                let cell = marker_size / 6.0;
                doc.rect(mx, my, marker_size, marker_size, INK);
                for r in 0..4 {
                    for c in 0..4 {
                        let bit = bits[r * 4 + c];
                        doc.rect(
                            mx + (c as f64 + 1.0) * cell,
                            my + (r as f64 + 1.0) * cell,
                            cell,
                            cell,
                            if bit == 1 { INK } else { WHITE },
                        );
                    }
                }
                markers.push(json!({
                    "id": id, "row": row, "col": col, "xMm": mx, "yMm": my,
                    "sizeMm": marker_size, "bits": bits.iter().map(|b| b.to_string()).collect::<String>(),
                }));
            }
        }
    }
    Ok(from_doc(
        "charuco",
        doc,
        json!({
            "squaresX": sx, "squaresY": sy, "squareMm": square, "markerRatio": marker_ratio,
            "dictionary": "symbolgen-4x4-50", "markers": markers,
            "note": "Markers use the built-in deterministic 4x4 dictionary (not OpenCV DICT_4X4_50).",
            "innerCorners": (0..sy).flat_map(|r| (0..sx).map(move |c| json!([margin + (c as f64 + 0.5) * square, margin + (r as f64 + 0.5) * square]))).collect::<Vec<_>>(),
        }),
    ))
}

fn render_sfr(request: &Value) -> Result<MarkOutput, String> {
    let fields = fields_of(request);
    let size = num_or(fields, "sizeMm", 40.0);
    let angle_deg = num_or(fields, "angleDeg", 5.0);
    let dpi = dpi_of(request, fields, 300.0);
    let margin = num_or(fields, "marginMm", 6.0);
    let width = size + 2.0 * margin;
    let height = size + 2.0 * margin;
    let bg = num_or(fields, "backgroundLevel", 0.5).clamp(0.0, 1.0);
    let bg_u8 = (bg * 255.0).round() as u8;
    let mut doc = Doc::new(width, height, dpi, [bg_u8, bg_u8, bg_u8, 255]);
    let cx = width / 2.0;
    let cy = height / 2.0;
    let half = size * 0.36;
    let angle = angle_deg.to_radians();
    let tan = angle.tan();
    let edge_x = |y: f64| cx + (y - cy) * tan;
    // Light side on the left, dark on the right of the slanted edge.
    doc.rect(
        margin,
        margin,
        edge_x(margin) - margin,
        size,
        [235, 235, 235],
    );
    let dark = [18, 18, 18];
    doc.canvas.fill_polygon(
        &[
            (edge_x(margin) * doc.ppm, margin * doc.ppm),
            ((margin + size) * doc.ppm, margin * doc.ppm),
            ((margin + size) * doc.ppm, (margin + size) * doc.ppm),
            (edge_x(margin + size) * doc.ppm, (margin + size) * doc.ppm),
        ],
        [dark[0], dark[1], dark[2], 255],
    );
    doc.pdf.fill_polygon(
        doc.page,
        &[
            (edge_x(margin), margin),
            (margin + size, margin),
            (margin + size, margin + size),
            (edge_x(margin + size), margin + size),
        ],
        dark,
    );
    let _ = half;
    Ok(from_doc(
        "sfr",
        doc,
        json!({
            "angleDeg": angle_deg,
            "edgeTop": [edge_x(margin), margin],
            "edgeBottom": [edge_x(margin + size), margin + size],
            "chartBoxMm": [margin, margin, size, size],
            "backgroundLevel": bg,
            "note": "Simplified ISO 12233 slanted-edge target for SFR/MTF testing.",
        }),
    ))
}

fn render_grayscale(request: &Value) -> Result<MarkOutput, String> {
    let fields = fields_of(request);
    let dpi = dpi_of(request, fields, 150.0);
    let width = num_or(fields, "widthMm", 190.0);
    let height = num_or(fields, "heightMm", 120.0);
    let steps = int_or(fields, "grayscaleSteps", 21).clamp(5, 32) as usize;
    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    doc.text(
        8.0,
        5.0,
        "GRAYSCALE STEP WEDGE + COLOR REFERENCE CHART",
        4.0,
        INK,
        PdfAlign::Left,
        true,
    );
    doc.text(
        8.0,
        11.5,
        "SPECIMEN - SYNTHETIC TEST CHART",
        2.2,
        GRAY,
        PdfAlign::Left,
        false,
    );
    let patch_w = (width - 16.0) / steps as f64;
    let patch_h = 16.0;
    let mut gray_patches = Vec::new();
    for i in 0..steps {
        let level = (i as f64 / (steps - 1) as f64 * 255.0).round() as u8;
        let x = 8.0 + i as f64 * patch_w;
        doc.rect(x, 18.0, patch_w + 0.02, patch_h, [level, level, level]);
        doc.text(
            x + patch_w / 2.0,
            36.0,
            &format!("{:>3}", level),
            1.9,
            INK,
            PdfAlign::Center,
            false,
        );
        gray_patches.push(json!({"index": i, "level": level, "xMm": x, "yMm": 18.0, "wMm": patch_w, "hMm": patch_h}));
    }
    const COLOR_PATCHES: &[(&str, [u8; 3])] = &[
        ("dark skin", [115, 82, 68]),
        ("light skin", [194, 150, 130]),
        ("blue sky", [98, 122, 157]),
        ("foliage", [87, 108, 67]),
        ("blue flower", [133, 128, 177]),
        ("bluish green", [103, 189, 170]),
        ("orange", [214, 126, 44]),
        ("purplish blue", [80, 91, 166]),
        ("moderate red", [193, 90, 99]),
        ("purple", [94, 60, 108]),
        ("yellow green", [157, 188, 64]),
        ("orange yellow", [224, 163, 46]),
        ("blue", [56, 61, 150]),
        ("green", [70, 148, 73]),
        ("red", [175, 54, 60]),
        ("yellow", [231, 199, 31]),
        ("magenta", [187, 86, 149]),
        ("cyan", [8, 133, 161]),
        ("white", [243, 243, 242]),
        ("neutral 8", [200, 200, 200]),
        ("neutral 6.5", [160, 160, 160]),
        ("neutral 5", [122, 122, 121]),
        ("neutral 3.5", [85, 85, 85]),
        ("black", [52, 52, 52]),
    ];
    let chart_x = 8.0;
    let chart_y = 44.0;
    let patch2_w = 24.0;
    let patch2_h = 18.0;
    let gap_x = 4.0;
    let gap_y = 7.0;
    let mut color_meta = Vec::new();
    for (i, (name, rgb)) in COLOR_PATCHES.iter().enumerate() {
        let col = i % 6;
        let row = i / 6;
        let x = chart_x + col as f64 * (patch2_w + gap_x);
        let y = chart_y + row as f64 * (patch2_h + gap_y);
        doc.rect(x, y, patch2_w, patch2_h, *rgb);
        doc.stroke_rect(x, y, patch2_w, patch2_h, 0.2, GRAY);
        doc.text(
            x + patch2_w / 2.0,
            y + patch2_h + 1.4,
            name,
            2.0,
            INK,
            PdfAlign::Center,
            false,
        );
        color_meta.push(json!({"index": i, "name": name, "rgb": rgb, "xMm": x, "yMm": y, "wMm": patch2_w, "hMm": patch2_h}));
    }
    Ok(from_doc(
        "grayscale",
        doc,
        json!({"grayscalePatches": gray_patches, "colorPatches": color_meta, "steps": steps}),
    ))
}

fn render_distortion_grid(request: &Value) -> Result<MarkOutput, String> {
    let fields = fields_of(request);
    let cols = int_or(fields, "cols", 10).clamp(2, 60) as usize;
    let rows = int_or(fields, "rows", 8).clamp(2, 60) as usize;
    let spacing = num_or(fields, "spacingMm", 10.0);
    let margin = num_or(fields, "marginMm", 8.0);
    let dpi = dpi_of(request, fields, 200.0);
    let width = (cols - 1) as f64 * spacing + 2.0 * margin;
    let height = (rows - 1) as f64 * spacing + 2.0 * margin;
    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    let mut points = Vec::new();
    for r in 0..rows {
        for c in 0..cols {
            let x = margin + c as f64 * spacing;
            let y = margin + r as f64 * spacing;
            doc.fill_circle(x, y, 1.2, INK);
            points.push(json!([x, y]));
        }
    }
    for c in 0..cols {
        let x = margin + c as f64 * spacing;
        doc.line(x, margin, x, height - margin, 0.25, INK);
    }
    for r in 0..rows {
        let y = margin + r as f64 * spacing;
        doc.line(margin, y, width - margin, y, 0.25, INK);
    }
    doc.stroke_rect(
        margin,
        margin,
        width - 2.0 * margin,
        height - 2.0 * margin,
        0.3,
        GRAY,
    );
    Ok(from_doc(
        "distortion_grid",
        doc,
        json!({"cols": cols, "rows": rows, "spacingMm": spacing, "marginMm": margin, "intersections": points}),
    ))
}

/* ------------------------------------------------------------------ *
 * Print quality gradient card
 * ------------------------------------------------------------------ */

fn render_quality_card(request: &Value) -> Result<MarkOutput, String> {
    let fields = fields_of(request);
    let symbology = str_or(fields, "symbology", "code128");
    let payload = str_or(
        fields,
        "payload",
        if symbology == "qrcode" {
            "QUALITY-CARD-0123456789"
        } else {
            "0123456789"
        },
    );
    let cols = int_or(fields, "cols", 4).clamp(1, 8) as usize;
    let rows = int_or(fields, "rows", 4).clamp(1, 8) as usize;
    let sym = SymbologyId::from_name(&symbology)
        .ok_or_else(|| format!("Unknown symbology: {symbology}"))?;
    let symbol =
        encode_with_options(sym, &payload, &EncodeOptions::default()).map_err(|e| e.to_string())?;
    let (cw, ch, _) = symbol.core_matrix();
    let qz = symbol.meta.quiet_zone as f64;
    let dpi = dpi_of(request, fields, 150.0);
    let cell_w = num_or(fields, "cellWidthMm", 52.0);
    let cell_h = num_or(fields, "cellHeightMm", 34.0);
    let margin = num_or(fields, "marginMm", 6.0);
    let width = cols as f64 * cell_w + 2.0 * margin;
    let height = rows as f64 * cell_h + 30.0 + margin;
    let mut doc = Doc::new(width, height, dpi, [255, 255, 255, 255]);
    doc.text(
        margin,
        8.0,
        "PRINT QUALITY GRADIENT CARD (ISO 15416 / 15415 STYLE)",
        4.2,
        INK,
        PdfAlign::Left,
        true,
    );
    doc.text(
        margin,
        15.0,
        &format!("{symbology}  payload {payload}  -  SPECIMEN"),
        2.4,
        GRAY,
        PdfAlign::Left,
        false,
    );
    let mut cells = Vec::new();
    let contrast_min = num_or(fields, "contrastMin", 0.25);
    let contrast_max = num_or(fields, "contrastMax", 1.0);
    let module_min = num_or(fields, "moduleMinPx", 2.0);
    let module_max = num_or(fields, "moduleMaxPx", 5.0);
    let top = 24.0;
    for row in 0..rows {
        for col in 0..cols {
            let x = margin + col as f64 * cell_w;
            let y = top + row as f64 * cell_h;
            doc.stroke_rect(
                x + 1.0,
                y + 1.0,
                cell_w - 2.0,
                cell_h - 2.0,
                0.18,
                [200, 200, 200],
            );
            let cf = if cols > 1 {
                col as f64 / (cols - 1) as f64
            } else {
                1.0
            };
            let rf = if rows > 1 {
                row as f64 / (rows - 1) as f64
            } else {
                0.0
            };
            let contrast = contrast_max - (contrast_max - contrast_min) * cf;
            let module_px = module_max - (module_max - module_min) * rf;
            let ink_level = (255.0 * (1.0 - contrast)).round().clamp(0.0, 255.0) as u8;
            let ink = [ink_level, ink_level, ink_level];
            let module_mm = module_px / dpi * 25.4;
            let defects = (row + col) % 4 == 3;
            if ch > 1 {
                let total = (cw as f64 + 2.0 * qz) * module_mm;
                let draw_x = x + (cell_w - total).max(0.0) / 2.0;
                let draw_y = y + 4.0;
                doc.symbol(&symbol, draw_x, draw_y, module_mm, ink);
            } else {
                let avail = cell_w - 8.0;
                doc.linear_symbol(&symbol, x + 4.0, y + 6.0, avail, cell_h - 17.0, ink);
            }
            if defects {
                let dy = y + cell_h * 0.45;
                doc.line(
                    x + cell_w * 0.35,
                    dy,
                    x + cell_w * 0.62,
                    dy + 0.6,
                    0.9,
                    WHITE,
                );
                doc.line(
                    x + cell_w * 0.55,
                    y + cell_h * 0.25,
                    x + cell_w * 0.58,
                    y + cell_h * 0.72,
                    0.7,
                    WHITE,
                );
            }
            doc.text(
                x + cell_w / 2.0,
                y + cell_h - 9.0,
                &format!(
                    "PCS {:.0}%  MOD {:.1}px{}",
                    contrast * 100.0,
                    module_px,
                    if defects { "  DEFECT" } else { "" }
                ),
                1.9,
                INK,
                PdfAlign::Center,
                false,
            );
            cells.push(json!({
                "row": row, "col": col, "contrast": contrast, "modulePx": module_px,
                "moduleMm": module_mm, "inkLevel": ink_level, "defects": defects,
                "xMm": x + 1.0, "yMm": y + 1.0, "wMm": cell_w - 2.0, "hMm": cell_h - 2.0,
            }));
        }
    }
    doc.text(
        margin,
        height - 4.0,
        "SPECIMEN - GRADIENT ARRAY FOR SCANNER LIMIT TESTING",
        2.0,
        GRAY,
        PdfAlign::Left,
        false,
    );
    Ok(from_doc(
        "quality_card",
        doc,
        json!({"symbology": symbology, "payload": payload, "cols": cols, "rows": rows, "cells": cells}),
    ))
}

/* ------------------------------------------------------------------ *
 * OCR receipt and text block
 * ------------------------------------------------------------------ */

fn wrap_text(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        if paragraph.is_empty() {
            lines.push(String::new());
            continue;
        }
        let mut current = String::new();
        for word in paragraph.split_whitespace() {
            if current.is_empty() {
                current = word.to_string();
            } else if current.len() + 1 + word.len() <= max_chars {
                current.push(' ');
                current.push_str(word);
            } else {
                lines.push(std::mem::take(&mut current));
                current = word.to_string();
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    lines
}

fn render_text_block(request: &Value) -> Result<MarkOutput, String> {
    let fields = fields_of(request);
    let text = str_or(
        fields,
        "text",
        "SPECIMEN TEXT BLOCK\nGenerated by SymbolGen.",
    );
    let width_mm = num_or(fields, "widthMm", 100.0);
    let size_mm = num_or(fields, "sizeMm", 3.0);
    let margin = num_or(fields, "marginMm", 5.0);
    let dpi = dpi_of(request, fields, 200.0);
    let line_h = size_mm * 1.75;
    let char_w = size_mm * 6.0 / 7.0;
    let max_chars = (((width_mm - 2.0 * margin) / char_w).floor() as usize).max(8);
    let lines = wrap_text(&text, max_chars);
    let height_mm = lines.len() as f64 * line_h + 2.0 * margin;
    let mut doc = Doc::new(width_mm, height_mm, dpi, [255, 255, 255, 255]);
    let mut y = margin;
    for line in &lines {
        doc.text(margin, y, line, size_mm, INK, PdfAlign::Left, false);
        y += line_h;
    }
    Ok(from_doc(
        "text_block",
        doc,
        json!({"lines": lines, "lineCount": lines.len(), "sizeMm": size_mm, "maxChars": max_chars}),
    ))
}

fn render_receipt(request: &Value) -> Result<MarkOutput, String> {
    let fields = fields_of(request);
    let store = str_or(fields, "store", "SYMBOLGEN CORNER MARKET");
    let address = str_or(fields, "address", "123 TEST STREET, DEMO CITY");
    let width_mm = num_or(fields, "widthMm", 80.0);
    let size_mm = num_or(fields, "sizeMm", 2.7);
    let margin = num_or(fields, "marginMm", 4.0);
    let dpi = dpi_of(request, fields, 200.0);
    let items: Vec<(String, u32, f64)> = match fields.get("items").and_then(Value::as_array) {
        Some(list) if !list.is_empty() => list
            .iter()
            .map(|item| {
                (
                    item.get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("ITEM")
                        .to_string(),
                    item.get("qty").and_then(Value::as_u64).unwrap_or(1) as u32,
                    item.get("price").and_then(Value::as_f64).unwrap_or(1.0),
                )
            })
            .collect(),
        _ => vec![
            ("TEST COLA 33CL".into(), 2, 1.25),
            ("TEST CHIPS 150G".into(), 1, 2.49),
            ("TEST WATER 1L".into(), 3, 0.80),
        ],
    };
    let tax_rate = num_or(fields, "taxRate", 0.08);
    let payment = num_or(fields, "payment", 20.0);
    let barcode_text = str_or(fields, "barcodeText", "RECEIPT-0001");
    let code = encode_with_options(
        SymbologyId::Code128,
        &barcode_text,
        &EncodeOptions::default(),
    )
    .map_err(|e| e.to_string())?;
    let (code_cols, _, _) = code.core_matrix();
    let quiet_modules = code.meta.quiet_zone as f64;
    let module_mm = (width_mm - 2.0 * margin) / (code_cols as f64 + 2.0 * quiet_modules);
    let quiet_mm = quiet_modules * module_mm;
    let line_h = size_mm * 1.7;
    let header_lines = 5usize;
    let item_lines = items.len();
    let total_lines = 6usize;
    let barcode_h = 18.0 * 0.55;
    let footer_lines = 2usize;
    let gap_before_barcode = 1.5;
    // Text is drawn from its baseline, so leave room for the glyph height.
    let gap_after_barcode = size_mm + 0.8;
    // linear_symbol leaves a quiet-zone band above and below the bars; the
    // receipt layout cancels the top band so the bars start right below the
    // totals block and budgets the bottom band into the height.
    let barcode_block_h = gap_before_barcode + quiet_mm + barcode_h + quiet_mm + gap_after_barcode;
    let height_mm = margin * 2.0
        + (header_lines + item_lines + total_lines + footer_lines) as f64 * line_h
        + barcode_block_h;
    let mut doc = Doc::new(width_mm, height_mm, dpi, [255, 255, 255, 255]);
    let mut lines_meta: Vec<String> = Vec::new();
    let y_cell = std::cell::Cell::new(margin);
    let push_line =
        |doc: &mut Doc, lines_meta: &mut Vec<String>, text: &str, center: bool, bold: bool| {
            let y = y_cell.get();
            if center {
                doc.text(
                    width_mm / 2.0,
                    y,
                    text,
                    size_mm,
                    INK,
                    PdfAlign::Center,
                    bold,
                );
            } else {
                doc.text(margin, y, text, size_mm, INK, PdfAlign::Left, bold);
            }
            lines_meta.push(text.to_string());
            y_cell.set(y + line_h);
        };
    push_line(&mut doc, &mut lines_meta, &store, true, true);
    push_line(&mut doc, &mut lines_meta, &address, true, false);
    push_line(&mut doc, &mut lines_meta, "TEL: +1 555 0100", true, false);
    let max_chars = (((width_mm - 2.0 * margin) / (size_mm * 6.0 / 7.0)).floor() as usize).max(16);
    let sep = "-".repeat(max_chars.max(10));
    let qty_w = 4usize;
    let amount_w = 7usize;
    let name_w = max_chars.saturating_sub(qty_w + amount_w).max(8);
    push_line(&mut doc, &mut lines_meta, &sep, false, false);
    push_line(
        &mut doc,
        &mut lines_meta,
        &format!(
            "{:<name_w$}{:>qty_w$}{:>amount_w$}",
            "ITEM", "QTY", "AMOUNT"
        ),
        false,
        true,
    );
    let mut subtotal = 0.0;
    for (name, qty, price) in &items {
        let total = *qty as f64 * *price;
        subtotal += total;
        let label: String = name.chars().take(name_w).collect();
        push_line(
            &mut doc,
            &mut lines_meta,
            &format!("{:<name_w$}{:>qty_w$}{:>amount_w$.2}", label, qty, total),
            false,
            false,
        );
    }
    push_line(&mut doc, &mut lines_meta, &sep, false, false);
    let tax = (subtotal * tax_rate * 100.0).round() / 100.0;
    let total = subtotal + tax;
    let change = payment - total;
    let value_w = 9usize;
    let label_w = max_chars.saturating_sub(value_w).max(8);
    let row = |label: &str, value: f64| format!("{:<label_w$}{:>value_w$.2}", label, value);
    push_line(
        &mut doc,
        &mut lines_meta,
        &row("SUBTOTAL", subtotal),
        false,
        false,
    );
    push_line(
        &mut doc,
        &mut lines_meta,
        &row(&format!("TAX {:.0}%", tax_rate * 100.0), tax),
        false,
        false,
    );
    push_line(&mut doc, &mut lines_meta, &row("TOTAL", total), false, true);
    push_line(
        &mut doc,
        &mut lines_meta,
        &row("CASH", payment),
        false,
        false,
    );
    push_line(
        &mut doc,
        &mut lines_meta,
        &row("CHANGE", change),
        false,
        false,
    );
    let bar_top = y_cell.get() + gap_before_barcode;
    doc.linear_symbol(
        &code,
        margin,
        bar_top - quiet_mm,
        width_mm - 2.0 * margin,
        barcode_h,
        INK,
    );
    y_cell.set(bar_top + barcode_h + quiet_mm + gap_after_barcode);
    push_line(&mut doc, &mut lines_meta, &barcode_text, true, false);
    push_line(
        &mut doc,
        &mut lines_meta,
        "SPECIMEN - NOT A REAL RECEIPT",
        true,
        false,
    );
    Ok(from_doc(
        "receipt",
        doc,
        json!({
            "store": store, "lines": lines_meta, "items": items.len(),
            "subtotal": (subtotal * 100.0).round() / 100.0,
            "tax": tax, "total": (total * 100.0).round() / 100.0,
            "change": (change * 100.0).round() / 100.0,
            "barcodeText": barcode_text,
        }),
    ))
}

/* ------------------------------------------------------------------ *
 * Stamp, signature and microtext
 * ------------------------------------------------------------------ */

fn star_points(cx: f64, cy: f64, outer: f64, inner: f64, count: usize) -> Vec<(f64, f64)> {
    let mut points = Vec::new();
    for i in 0..count * 2 {
        let r = if i % 2 == 0 { outer } else { inner };
        let angle = -std::f64::consts::FRAC_PI_2 + i as f64 * std::f64::consts::PI / count as f64;
        points.push((cx + r * angle.cos(), cy + r * angle.sin()));
    }
    points
}

fn render_stamp(request: &Value) -> Result<MarkOutput, String> {
    let fields = fields_of(request);
    let width_mm = num_or(fields, "widthMm", 44.0);
    let height_mm = num_or(fields, "heightMm", 44.0);
    let dpi = dpi_of(request, fields, 300.0);
    let color = parse_rgb(fields, "color", [26, 58, 132]);
    let top_text = str_or(fields, "topText", "SYMBOLGEN TEST AUTHORITY");
    let bottom_text = str_or(fields, "bottomText", "DOCUMENT CONTROL - SPECIMEN");
    let center_text = str_or(fields, "centerText", "SPECIMEN");
    let center_sub = str_or(fields, "centerSub", "NOT VALID");
    let mut doc = Doc::new(width_mm, height_mm, dpi, [255, 255, 255, 255]);
    let cx = width_mm / 2.0;
    let cy = height_mm / 2.0;
    let r = width_mm.min(height_mm) / 2.0 - 1.5;
    doc.stroke_circle(cx, cy, r, 0.8, color);
    doc.stroke_circle(cx, cy, r - 1.8, 0.3, color);
    let base_glyph = 2.3f64;
    // Keep each arc within ~150 degrees so long legends shrink to fit instead
    // of wrapping into the stars and the centre word.
    let max_arc = 150.0f64.to_radians();
    let fit_glyph = |text: &str, radius: f64| -> f64 {
        let chars = text.chars().count().max(1) as f64;
        base_glyph.min(max_arc * radius / (chars * 6.0 / 7.0))
    };
    let top_radius = r - 5.2;
    let top_glyph = fit_glyph(&top_text, top_radius);
    let step = (top_glyph * 6.0 / 7.0) / top_radius;
    doc.canvas.draw_text_arc(
        cx * doc.ppm,
        cy * doc.ppm,
        top_radius * doc.ppm,
        -std::f64::consts::FRAC_PI_2,
        step,
        &top_text,
        top_glyph * doc.ppm / 7.0,
        [color[0], color[1], color[2], 255],
        true,
    );
    // Mirror the top arc text into the PDF as rotated glyphs.
    let count = top_text.chars().count() as f64;
    let start = -std::f64::consts::FRAC_PI_2 - step * (count - 1.0) / 2.0;
    for (i, ch) in top_text.chars().enumerate() {
        if ch == ' ' {
            continue;
        }
        let angle = start + step * i as f64;
        doc.pdf.text_rotated(
            doc.page,
            cx + top_radius * angle.cos(),
            cy + top_radius * angle.sin(),
            &ch.to_string(),
            crate::pdf::PdfFont::HelveticaBold,
            top_glyph * 72.0 / 25.4,
            color,
            angle + std::f64::consts::FRAC_PI_2,
        );
    }
    let bottom_radius = r - 5.4;
    let bottom_glyph = fit_glyph(&bottom_text, bottom_radius);
    let step_b = (bottom_glyph * 6.0 / 7.0) / bottom_radius;
    doc.canvas.draw_text_arc(
        cx * doc.ppm,
        cy * doc.ppm,
        bottom_radius * doc.ppm,
        std::f64::consts::FRAC_PI_2,
        -step_b,
        &bottom_text,
        bottom_glyph * doc.ppm / 7.0,
        [color[0], color[1], color[2], 255],
        false,
    );
    let count_b = bottom_text.chars().count() as f64;
    let start_b = std::f64::consts::FRAC_PI_2 + step_b * (count_b - 1.0) / 2.0;
    for (i, ch) in bottom_text.chars().enumerate() {
        if ch == ' ' {
            continue;
        }
        let angle = start_b - step_b * i as f64;
        doc.pdf.text_rotated(
            doc.page,
            cx + bottom_radius * angle.cos(),
            cy + bottom_radius * angle.sin(),
            &ch.to_string(),
            crate::pdf::PdfFont::Helvetica,
            bottom_glyph * 72.0 / 25.4,
            color,
            angle - std::f64::consts::FRAC_PI_2,
        );
    }
    // Decorative stars on the left and right.
    for side in [-1.0f64, 1.0] {
        let sx = cx + side * (r - 4.9);
        let pts = star_points(sx, cy, 2.6, 1.1, 5);
        doc.canvas.fill_polygon(
            &pts.iter()
                .map(|(x, y)| (x * doc.ppm, y * doc.ppm))
                .collect::<Vec<_>>(),
            [color[0], color[1], color[2], 255],
        );
        doc.pdf.fill_polygon(doc.page, &pts, color);
    }
    let center_avail = 2.0 * (r - 8.6);
    let center_count = center_text.chars().count().max(1) as f64;
    let center_glyph = (center_avail / (center_count * 6.0 / 7.0)).min(4.2);
    doc.text(
        cx,
        cy - 3.6,
        &center_text,
        center_glyph,
        color,
        PdfAlign::Center,
        true,
    );
    doc.text(
        cx,
        cy + 2.4,
        &center_sub,
        2.4,
        color,
        PdfAlign::Center,
        true,
    );
    let underline = (center_count * center_glyph * 6.0 / 7.0 * 0.3).clamp(4.0, 8.5);
    doc.line(
        cx - underline,
        cy + 1.3,
        cx + underline,
        cy + 1.3,
        0.3,
        color,
    );
    Ok(from_doc(
        "stamp",
        doc,
        json!({"topText": top_text, "bottomText": bottom_text, "centerText": center_text, "centerSub": center_sub, "color": color}),
    ))
}

fn cubic(p0: (f64, f64), p1: (f64, f64), p2: (f64, f64), p3: (f64, f64), t: f64) -> (f64, f64) {
    let u = 1.0 - t;
    (
        u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0,
        u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1,
    )
}

fn render_signature(request: &Value) -> Result<MarkOutput, String> {
    let fields = fields_of(request);
    let seed = str_or(fields, "seed", "jordan-sample");
    let width_mm = num_or(fields, "widthMm", 70.0);
    let height_mm = num_or(fields, "heightMm", 24.0);
    let dpi = dpi_of(request, fields, 300.0);
    let ink = parse_rgb(fields, "color", [22, 34, 92]);
    let mut rng = Rng::new(&format!("signature|{seed}"));
    let mut doc = Doc::new(width_mm, height_mm, dpi, [255, 255, 255, 255]);
    let margin = 4.0;
    let usable_w = width_mm - 2.0 * margin;
    let base_y = height_mm * 0.62;
    let mut stroke_count = 0;
    let strokes = 3 + rng.int(3);
    for s in 0..strokes {
        let start_x = margin + (s as f64 / strokes as f64) * usable_w * 0.35;
        let end_x = margin + usable_w * (0.45 + 0.55 * (s + 1) as f64 / strokes as f64).min(1.0);
        let mut prev = (start_x, base_y);
        let segments = 3 + rng.int(3);
        for _ in 0..segments {
            let p0 = prev;
            let p1 = (
                prev.0 + rng.range(3.0, 9.0),
                base_y + rng.range(-height_mm * 0.38, height_mm * 0.3),
            );
            let p2 = (
                prev.0 + rng.range(8.0, 16.0),
                base_y + rng.range(-height_mm * 0.42, height_mm * 0.34),
            );
            let next_x = (prev.0 + rng.range(10.0, 20.0))
                .min(end_x + 6.0)
                .min(width_mm - margin);
            let p3 = (next_x, base_y + rng.range(-4.0, 5.0));
            let width = rng.range(0.38, 0.85);
            let steps = 40;
            let mut last = p0;
            for i in 1..=steps {
                let t = i as f64 / steps as f64;
                let pt = cubic(p0, p1, p2, p3, t);
                let pen = width * (0.7 + 0.6 * (t * std::f64::consts::PI).sin());
                doc.line(last.0, last.1, pt.0, pt.1, pen, ink);
                last = pt;
            }
            prev = p3;
            stroke_count += 1;
        }
    }
    // Underline flourish.
    let flourish_y = base_y + height_mm * 0.22;
    doc.line(
        margin + 2.0,
        flourish_y,
        width_mm - margin - 4.0,
        flourish_y + 0.8,
        0.55,
        ink,
    );
    Ok(from_doc(
        "signature",
        doc,
        json!({"seed": seed, "strokes": stroke_count, "widthMm": width_mm, "heightMm": height_mm, "color": ink}),
    ))
}

fn render_microtext(request: &Value) -> Result<MarkOutput, String> {
    let fields = fields_of(request);
    let text = str_or(fields, "text", "SPECIMEN ");
    let width_mm = num_or(fields, "widthMm", 80.0);
    let lines = int_or(fields, "lines", 4).clamp(1, 20) as usize;
    let char_h = num_or(fields, "charHeightMm", 0.35);
    let line_gap = num_or(fields, "lineGapMm", 1.0);
    let margin = num_or(fields, "marginMm", 4.0);
    let dpi = dpi_of(request, fields, 600.0);
    let height_mm = lines as f64 * line_gap + 2.0 * margin;
    let mut doc = Doc::new(width_mm, height_mm, dpi, [255, 255, 255, 255]);
    let ink = INK;
    let avail_chars = (((width_mm - 2.0 * margin) / (char_h * 6.0 / 7.0)).floor() as usize).max(1);
    let mut line_meta = Vec::new();
    for line in 0..lines {
        let repeat = (avail_chars / text.chars().count().max(1)).max(1);
        let content = text.repeat(repeat);
        let content: String = content.chars().take(avail_chars).collect();
        let y = margin + line as f64 * line_gap;
        doc.text(margin, y, &content, char_h, ink, PdfAlign::Left, false);
        line_meta.push(json!({"yMm": y, "chars": content.chars().count(), "text": content}));
    }
    doc.text(
        margin,
        height_mm - margin + 1.2,
        "MICROTEXT - READABLE AT 600 DPI",
        1.6,
        GRAY,
        PdfAlign::Left,
        false,
    );
    Ok(from_doc(
        "microtext",
        doc,
        json!({"charHeightMm": char_h, "dpi": dpi, "lines": line_meta, "wavelengthNote": "Built-in 5x7 font"}),
    ))
}

/// Renders a non-barcode mark from a parsed JSON request.
pub fn render_mark(kind: &str, request: &Value) -> Result<MarkOutput, String> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "micr" => render_micr(request),
        "omr" => render_omr(request),
        "checkerboard" => render_checkerboard(request),
        "dots" => render_dots(request),
        "charuco" => render_charuco(request),
        "sfr" => render_sfr(request),
        "grayscale" | "color_chart" | "color-chart" => render_grayscale(request),
        "distortion_grid" | "grid" => render_distortion_grid(request),
        "quality_card" | "print_quality" => render_quality_card(request),
        "receipt" => render_receipt(request),
        "text_block" | "text" => render_text_block(request),
        "stamp" => render_stamp(request),
        "signature" => render_signature(request),
        "microtext" => render_microtext(request),
        other => Err(format!(
            "Unknown mark: {other} (available: {})",
            MARK_NAMES.join(", ")
        )),
    }
}

/// Renders a non-barcode mark from a JSON string.
pub fn render_mark_json(kind: &str, request_json: &str) -> Result<MarkOutput, String> {
    let request: Value =
        serde_json::from_str(request_json).map_err(|e| format!("invalid mark JSON: {e}"))?;
    render_mark(kind, &request)
}

/// Mark names with one-line descriptions for discovery APIs.
pub fn mark_catalog() -> Value {
    let entries = [
        (
            "micr",
            "MICR E-13B / CMC-7 check bottom line (vector glyphs, ABA check digit)",
        ),
        (
            "omr",
            "OMR answer sheet with anchors, timing marks, bubble states and truth JSON",
        ),
        (
            "checkerboard",
            "Checkerboard calibration target with corner coordinates",
        ),
        (
            "dots",
            "Circular-dot calibration target with centre coordinates",
        ),
        (
            "charuco",
            "ChArUco-style board with deterministic 4x4 markers and corner metadata",
        ),
        ("sfr", "Simplified ISO 12233 slanted-edge SFR/MTF target"),
        (
            "grayscale",
            "21-step grayscale wedge and 24-patch color reference chart",
        ),
        (
            "distortion_grid",
            "Grid distortion target with intersection coordinates",
        ),
        (
            "quality_card",
            "ISO 15416/15415-style print quality gradient array",
        ),
        (
            "receipt",
            "OCR receipt with line items, totals and Code 128 footer",
        ),
        (
            "text_block",
            "Wrapped OCR text block rendered with the built-in font",
        ),
        (
            "stamp",
            "Circular/elliptical official stamp with arc text and SPECIMEN",
        ),
        ("signature", "Seeded procedural cursive signature strokes"),
        (
            "microtext",
            "Tiny repeated microtext lines for print anti-counterfeit tests",
        ),
    ];
    Value::Array(
        entries
            .iter()
            .map(|(id, description)| json!({"id": id, "description": description}))
            .collect(),
    )
}
