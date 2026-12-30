//! Stylised ("art") QR code rendering with scannability self-checks.
//!
//! Renders QR data modules as rounded blocks, dots or diamonds, keeps function
//! patterns (finders, separators, timing, alignment, format/version modules)
//! intact, supports foreground gradients, custom eye colours and an optional
//! centred logo whose coverage is validated against the QR error-correction
//! budget before drawing. Every render returns a machine-readable
//! [`ArtQrReport`] with contrast ratio, warnings and logo budget verdicts.

use crate::canvas::Canvas;
use crate::logo::{evaluate_logo_budget, LogoBudgetReport};
use crate::{encode_png_image, parse_color, RgbaImage};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use symbolgen_core::{
    encode_with_options, EcLevelInput, EncodeOptions, SegmentGroup, Symbol, SymbologyId,
};

/// Styling options for [`render_art_qr`]. All fields are optional; JSON keys
/// use camelCase.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ArtQrOptions {
    /// Error correction level `L`, `M`, `Q` or `H` (default `H`, recommended for art QR and logos).
    pub ec_level: Option<String>,
    /// Pixels per module (default 8).
    pub module_size: Option<u32>,
    /// Quiet zone in modules (default 4, the ISO 18004 minimum).
    pub quiet_zone: Option<u32>,
    /// Data module shape: `square`, `rounded`, `dots` or `diamond` (default `rounded`).
    pub shape: Option<String>,
    /// Function pattern style: `square`, `rounded` or `circle` (default `rounded`).
    pub finder_style: Option<String>,
    /// Fraction of each data module left as background gap, `0.0..=0.35`
    /// (default `0.12` for non-square shapes, `0.0` for `square`).
    pub gap: Option<f64>,
    /// Foreground colour (default `#000000`).
    pub fg_color: Option<String>,
    /// Second gradient colour. When set, data and function modules blend from
    /// `fgColor` to `fgColor2`.
    pub fg_color2: Option<String>,
    /// Gradient direction: `none`, `linear` (left to right), `vertical`,
    /// `diagonal` or `radial` (default `none`).
    pub gradient: Option<String>,
    /// Background colour (default `#FFFFFF`).
    pub bg_color: Option<String>,
    /// Optional colour used for function patterns (finders, timing, ...).
    pub finder_color: Option<String>,
    /// Logo width as a percentage of the core symbol width (default 20).
    pub logo_size_percent: Option<f64>,
    /// Allow drawing a logo even when it exceeds the error-correction budget.
    pub allow_over_budget: bool,
}

/// Result of an art QR render.
#[derive(Debug, Clone)]
pub struct ArtQrOutput {
    pub width: u32,
    pub height: u32,
    pub module_size: u32,
    pub modules: u32,
    pub quiet_zone: u32,
    pub ec_level: String,
    pub image: RgbaImage,
    pub report: Value,
}

impl ArtQrOutput {
    /// Encodes the RGBA image as PNG.
    pub fn png(&self) -> Result<Vec<u8>, String> {
        encode_png_image(&self.image).map_err(|e| e.to_string())
    }
}

fn color_or_default(value: Option<&str>, default: &str, name: &str) -> Result<[u8; 4], String> {
    let s = value.unwrap_or(default).trim();
    let lower = s.to_ascii_lowercase();
    let named = [
        "white", "black", "red", "green", "lime", "blue", "yellow", "gray", "grey", "silver",
        "orange",
    ];
    let hex = s.strip_prefix('#').unwrap_or(s);
    let valid_named = named.contains(&lower.as_str());
    let valid_hex = (hex.len() == 3 || hex.len() == 6 || hex.len() == 8)
        && hex.bytes().all(|b| b.is_ascii_hexdigit());
    if !valid_named && !valid_hex {
        return Err(format!(
            "Art QR {name} colour \"{s}\" is not a hex colour or supported CSS name"
        ));
    }
    let mut color = parse_color(s, [0, 0, 0, 255]);
    color[3] = 255;
    Ok(color)
}

fn relative_luminance(c: [u8; 4]) -> f64 {
    let channel = |v: u8| {
        let s = v as f64 / 255.0;
        if s <= 0.039_28 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(c[0]) + 0.7152 * channel(c[1]) + 0.0722 * channel(c[2])
}

/// WCAG contrast ratio between two colours (1.0 .. 21.0).
pub fn contrast_ratio(a: [u8; 4], b: [u8; 4]) -> f64 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn mix(a: [u8; 4], b: [u8; 4], t: f64) -> [u8; 4] {
    let t = t.clamp(0.0, 1.0);
    let blend = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * t).round() as u8;
    [blend(a[0], b[0]), blend(a[1], b[1]), blend(a[2], b[2]), 255]
}

fn gradient_t(kind: &str, col: usize, row: usize, width: usize, height: usize) -> f64 {
    let w = width.max(1) as f64;
    let h = height.max(1) as f64;
    let cx = col as f64 + 0.5;
    let cy = row as f64 + 0.5;
    match kind {
        "linear" | "horizontal" => (cx / w).clamp(0.0, 1.0),
        "vertical" => (cy / h).clamp(0.0, 1.0),
        "diagonal" => ((cx / w + cy / h) / 2.0).clamp(0.0, 1.0),
        "radial" => {
            let dx = (cx - w / 2.0) / (w / 2.0);
            let dy = (cy - h / 2.0) / (h / 2.0);
            ((dx * dx + dy * dy).sqrt() / std::f64::consts::SQRT_2).clamp(0.0, 1.0)
        }
        _ => 0.0,
    }
}

fn module_color(
    fg: [u8; 4],
    fg2: Option<[u8; 4]>,
    finder_color: Option<[u8; 4]>,
    gradient: &str,
    is_function: bool,
    col: usize,
    row: usize,
    width: usize,
    height: usize,
) -> [u8; 4] {
    if is_function {
        if let Some(c) = finder_color {
            return c;
        }
    }
    match fg2 {
        Some(second) if gradient != "none" => {
            mix(fg, second, gradient_t(gradient, col, row, width, height))
        }
        _ => fg,
    }
}

fn render_cell(
    canvas: &mut Canvas,
    px: f64,
    py: f64,
    module_px: f64,
    shape: &str,
    gap: f64,
    color: [u8; 4],
) {
    let span = module_px * (1.0 - 2.0 * gap);
    let x = px + module_px * gap;
    let y = py + module_px * gap;
    match shape {
        "square" => canvas.fill_rect(x, y, span, span, color),
        "rounded" => canvas.fill_rounded_rect(x, y, span, span, span * 0.28, color),
        "dots" => canvas.fill_circle(
            px + module_px / 2.0,
            py + module_px / 2.0,
            span / 2.0,
            color,
        ),
        "diamond" => {
            let cx = px + module_px / 2.0;
            let cy = py + module_px / 2.0;
            let r = span / 2.0;
            canvas.fill_polygon(
                &[(cx, cy - r), (cx + r, cy), (cx, cy + r), (cx - r, cy)],
                color,
            );
        }
        _ => canvas.fill_rect(x, y, span, span, color),
    }
}

/// Renders a stylised QR code for `text` with optional logo overlay.
pub fn render_art_qr_with_logo(
    text: &str,
    opts: &ArtQrOptions,
    logo: Option<&RgbaImage>,
) -> Result<ArtQrOutput, String> {
    let ec_level = opts
        .ec_level
        .as_deref()
        .unwrap_or("H")
        .trim()
        .to_ascii_uppercase();
    if !matches!(ec_level.as_str(), "L" | "M" | "Q" | "H") {
        return Err(format!(
            "Art QR ecLevel must be L, M, Q or H, got \"{}\"",
            opts.ec_level.as_deref().unwrap_or("")
        ));
    }
    let shape = opts
        .shape
        .as_deref()
        .unwrap_or("rounded")
        .trim()
        .to_ascii_lowercase();
    if !matches!(shape.as_str(), "square" | "rounded" | "dots" | "diamond") {
        return Err(format!(
            "Art QR shape must be square, rounded, dots or diamond, got \"{}\"",
            opts.shape.as_deref().unwrap_or("")
        ));
    }
    let finder_style = opts
        .finder_style
        .as_deref()
        .unwrap_or("rounded")
        .trim()
        .to_ascii_lowercase();
    if !matches!(finder_style.as_str(), "square" | "rounded" | "circle") {
        return Err(format!(
            "Art QR finderStyle must be square, rounded or circle, got \"{}\"",
            opts.finder_style.as_deref().unwrap_or("")
        ));
    }
    let gradient = opts
        .gradient
        .as_deref()
        .unwrap_or("none")
        .trim()
        .to_ascii_lowercase();
    if !matches!(
        gradient.as_str(),
        "none" | "linear" | "horizontal" | "vertical" | "diagonal" | "radial"
    ) {
        return Err(format!(
            "Art QR gradient must be none, linear, vertical, diagonal or radial, got \"{}\"",
            opts.gradient.as_deref().unwrap_or("")
        ));
    }
    let module_size = opts.module_size.unwrap_or(8);
    if module_size == 0 {
        return Err("Art QR moduleSize must be at least 1 pixel".into());
    }
    let quiet_zone = opts.quiet_zone.unwrap_or(4);
    let default_gap = if shape == "square" { 0.0 } else { 0.12 };
    let gap = opts.gap.unwrap_or(default_gap);
    if !(0.0..=0.35).contains(&gap) {
        return Err(format!(
            "Art QR gap must be between 0.0 and 0.35 (module fraction), got {gap}"
        ));
    }
    let fg = color_or_default(opts.fg_color.as_deref(), "#000000", "fgColor")?;
    let fg2 = match opts.fg_color2.as_deref() {
        Some(s) if !s.trim().is_empty() => Some(color_or_default(Some(s), "#000000", "fgColor2")?),
        _ => None,
    };
    if fg2.is_some() && gradient == "none" {
        return Err(
            "Art QR fgColor2 requires gradient to be linear, vertical, diagonal or radial".into(),
        );
    }
    let bg = color_or_default(opts.bg_color.as_deref(), "#FFFFFF", "bgColor")?;
    let finder_color = match opts.finder_color.as_deref() {
        Some(s) if !s.trim().is_empty() => {
            Some(color_or_default(Some(s), "#000000", "finderColor")?)
        }
        _ => None,
    };

    let encode_opts = EncodeOptions {
        ec_level: Some(EcLevelInput::Letter(ec_level.clone())),
        ..Default::default()
    };
    let symbol: Symbol = encode_with_options(SymbologyId::QrCode, text, &encode_opts)
        .map_err(|e| format!("Art QR encoding failed: {e}"))?;
    let (width, height, dark) = symbol.core_matrix();
    if width == 0 || height == 0 || width != height {
        return Err("Art QR requires a square QR module matrix".into());
    }
    let modules = width;
    let (mw, mh) = (width as usize, height as usize);

    // Protected function modules from the encoder's structure segments.
    let mut protected = vec![false; mw * mh];
    for seg in &symbol.segments {
        if matches!(seg.group, SegmentGroup::Function | SegmentGroup::Header) {
            for cell in &seg.cells {
                let (r, c) = (cell[0], cell[1]);
                if r < mh && c < mw {
                    protected[r * mw + c] = true;
                }
            }
        }
    }
    // Geometric safety net: finder/separator corners, timing lines, dark module.
    for row in 0..mh {
        for col in 0..mw {
            let in_corner =
                (row < 8 && col < 8) || (row < 8 && col + 8 >= mw) || (row + 8 >= mh && col < 8);
            if in_corner || row == 6 || col == 6 {
                protected[row * mw + col] = true;
            }
        }
    }
    if let Some(version) = symbol.meta.version.as_deref() {
        let digits: String = version.chars().filter(|c| c.is_ascii_digit()).collect();
        if let Ok(v) = digits.parse::<usize>() {
            let dark_row = 4 * v + 9;
            if dark_row < mh && 8 < mw {
                protected[dark_row * mw + 8] = true;
            }
        }
    }

    let ms = module_size as f64;
    let side = (modules + quiet_zone * 2) * module_size;
    let mut canvas = Canvas::new(side, side, bg);
    for row in 0..mh {
        for col in 0..mw {
            if dark[row * mw + col] == 0 {
                continue;
            }
            let is_function = protected[row * mw + col];
            let color = module_color(
                fg,
                fg2,
                finder_color,
                &gradient,
                is_function,
                col,
                row,
                mw,
                mh,
            );
            let cell_shape = if is_function {
                finder_style.as_str()
            } else {
                shape.as_str()
            };
            let cell_gap = if is_function { 0.0 } else { gap };
            let px = ((col + quiet_zone as usize) as f64) * ms;
            let py = ((row + quiet_zone as usize) as f64) * ms;
            render_cell(&mut canvas, px, py, ms, cell_shape, cell_gap, color);
        }
    }

    // Optional centred logo with budget validation.
    let mut logo_report: Option<LogoBudgetReport> = None;
    if let Some(logo_img) = logo {
        if logo_img.width == 0 || logo_img.height == 0 {
            return Err("Art QR logo image is empty".into());
        }
        let pct = opts.logo_size_percent.unwrap_or(20.0);
        if !(5.0..=40.0).contains(&pct) {
            return Err(format!(
                "Art QR logoSizePercent must be between 5 and 40, got {pct}"
            ));
        }
        let side_mod = modules as f64 * pct / 100.0;
        let x_mod = (modules as f64 - side_mod) / 2.0;
        let y_mod = (modules as f64 - side_mod) / 2.0;
        let report = evaluate_logo_budget(&symbol, (x_mod, y_mod, side_mod, side_mod))?;
        if !report.ok && !opts.allow_over_budget {
            return Err(format!(
                "Art QR logo exceeds the QR safety budget: {}",
                report.recommendation
            ));
        }
        let ox = (quiet_zone as f64 + x_mod) * ms;
        let oy = (quiet_zone as f64 + y_mod) * ms;
        let oside = side_mod * ms;
        let pad = ms * 0.45;
        canvas.fill_rounded_rect(
            ox - pad,
            oy - pad,
            oside + pad * 2.0,
            oside + pad * 2.0,
            ms * 0.35,
            bg,
        );
        let lw = logo_img.width as f64;
        let lh = logo_img.height as f64;
        let fit = (oside / lw).min(oside / lh);
        let dw = lw * fit;
        let dh = lh * fit;
        canvas.draw_image(
            ox + (oside - dw) / 2.0,
            oy + (oside - dh) / 2.0,
            dw,
            dh,
            logo_img,
        );
        logo_report = Some(report);
    }

    // Scannability self-check.
    let mut warnings: Vec<String> = Vec::new();
    if quiet_zone < 4 {
        warnings.push(format!(
            "Quiet zone is {quiet_zone} modules; ISO/IEC 18004 requires at least 4."
        ));
    }
    if module_size < 2 {
        warnings.push(format!(
            "Module size is {module_size} px; use at least 2 px per module for reliable sampling."
        ));
    }
    let contrast_fg = contrast_ratio(fg, bg);
    let contrast = match (fg2, gradient != "none") {
        (Some(second), true) => contrast_fg.min(contrast_ratio(second, bg)),
        _ => contrast_fg,
    };
    if contrast < 3.0 {
        warnings.push(format!(
            "Foreground/background contrast ratio is {contrast:.2}:1; use at least 3:1 (4.5:1 recommended)."
        ));
    }
    if gap > 0.2 {
        warnings.push(format!(
            "Module gap {gap:.2} shrinks data modules by more than 40 %; keep gap <= 0.20 for print robustness."
        ));
    }
    if shape == "dots" && module_size < 4 {
        warnings.push(
            "Dot modules below 4 px per module lose sampled area; increase moduleSize.".to_string(),
        );
    }
    let logo_ok = logo_report.as_ref().map(|r| r.ok).unwrap_or(true);
    let scannable = warnings.is_empty() && logo_ok;
    let report = json!({
        "ok": true,
        "scannable": scannable,
        "warnings": warnings,
        "ecLevel": ec_level,
        "modules": modules,
        "moduleSize": module_size,
        "quietZone": quiet_zone,
        "shape": shape,
        "finderStyle": finder_style,
        "gap": gap,
        "gradient": gradient,
        "fgColor": format!("#{:02X}{:02X}{:02X}", fg[0], fg[1], fg[2]),
        "bgColor": format!("#{:02X}{:02X}{:02X}", bg[0], bg[1], bg[2]),
        "contrastRatio": (contrast * 100.0).round() / 100.0,
        "symbolPx": modules * module_size,
        "sizePx": side,
        "logo": logo_report,
    });
    Ok(ArtQrOutput {
        width: side,
        height: side,
        module_size,
        modules,
        quiet_zone,
        ec_level,
        image: canvas.into_image(),
        report,
    })
}

/// Renders a stylised QR code without a logo.
pub fn render_art_qr(text: &str, opts: &ArtQrOptions) -> Result<ArtQrOutput, String> {
    render_art_qr_with_logo(text, opts, None)
}

/// Renders an art QR from a JSON request (`{"text": "...", ...ArtQrOptions}`).
pub fn render_art_qr_json(request: &Value) -> Result<ArtQrOutput, String> {
    let text = request
        .get("text")
        .or_else(|| request.get("data"))
        .and_then(Value::as_str)
        .ok_or("Art QR request requires `text`")?;
    let opts: ArtQrOptions = serde_json::from_value(request.clone())
        .map_err(|e| format!("Invalid art QR options: {e}"))?;
    render_art_qr(text, &opts)
}
