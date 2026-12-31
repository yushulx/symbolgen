//! Small raster drawing canvas used by document templates and non-barcode marks.
//!
//! Coordinates are in pixels (origin top-left). Shapes are anti-aliased with a
//! one-pixel coverage ramp; rectangles used for barcodes stay crisp because
//! their coordinates are integer module boundaries.

use crate::font::{TextEngine, TextMask};
use crate::RgbaImage;

/// RGBA8 canvas with alpha blending.
#[derive(Debug, Clone)]
pub struct Canvas {
    pub image: RgbaImage,
}

fn blend_pixel(data: &mut [u8], width: u32, x: i32, y: i32, color: [u8; 4], coverage: f64) {
    if x < 0 || y < 0 || x >= width as i32 {
        return;
    }
    let height = (data.len() / 4) as u32 / width.max(1);
    if y >= height as i32 {
        return;
    }
    let idx = ((y as u32 * width + x as u32) * 4) as usize;
    let sa = (color[3] as f64 / 255.0) * coverage.clamp(0.0, 1.0);
    if sa <= 0.0 {
        return;
    }
    let da = data[idx + 3] as f64 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.0 {
        return;
    }
    for c in 0..3 {
        let src = color[c] as f64;
        let dst = data[idx + c] as f64;
        let out = (src * sa + dst * da * (1.0 - sa)) / out_a;
        data[idx + c] = out.round().clamp(0.0, 255.0) as u8;
    }
    data[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

fn sdf_rect(px: f64, py: f64, x: f64, y: f64, w: f64, h: f64) -> f64 {
    let cx = x + w / 2.0;
    let cy = y + h / 2.0;
    let dx = (px - cx).abs() - w / 2.0;
    let dy = (py - cy).abs() - h / 2.0;
    let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt();
    outside + dx.max(dy).min(0.0)
}

fn coverage_from_sdf(sdf: f64) -> f64 {
    (0.5 - sdf).clamp(0.0, 1.0)
}

impl Canvas {
    /// Creates a canvas filled with `background`.
    pub fn new(width: u32, height: u32, background: [u8; 4]) -> Self {
        let mut data = vec![0u8; (width as usize) * (height as usize) * 4];
        for px in data.chunks_exact_mut(4) {
            px.copy_from_slice(&background);
        }
        Canvas {
            image: RgbaImage {
                width,
                height,
                data,
            },
        }
    }

    pub fn width(&self) -> u32 {
        self.image.width
    }

    pub fn height(&self) -> u32 {
        self.image.height
    }

    pub fn fill(&mut self, color: [u8; 4]) {
        for px in self.image.data.chunks_exact_mut(4) {
            px.copy_from_slice(&color);
        }
    }

    pub fn blend(&mut self, x: i32, y: i32, color: [u8; 4], coverage: f64) {
        blend_pixel(
            &mut self.image.data,
            self.image.width,
            x,
            y,
            color,
            coverage,
        );
    }

    /// Fills an axis-aligned rectangle.
    pub fn fill_rect(&mut self, x: f64, y: f64, w: f64, h: f64, color: [u8; 4]) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let x0 = x.floor() as i32;
        let y0 = y.floor() as i32;
        let x1 = (x + w).ceil() as i32;
        let y1 = (y + h).ceil() as i32;
        for py in y0..y1 {
            for px in x0..x1 {
                let cov = coverage_from_sdf(sdf_rect(px as f64 + 0.5, py as f64 + 0.5, x, y, w, h));
                if cov > 0.0 {
                    self.blend(px, py, color, cov);
                }
            }
        }
    }

    /// Draws a stroked rectangle with the stroke centred on the outline.
    pub fn stroke_rect(&mut self, x: f64, y: f64, w: f64, h: f64, thickness: f64, color: [u8; 4]) {
        let t = thickness.max(0.0);
        if t <= 0.0 {
            return;
        }
        self.fill_rect(x - t / 2.0, y - t / 2.0, w + t, t, color);
        self.fill_rect(x - t / 2.0, y + h - t / 2.0, w + t, t, color);
        self.fill_rect(x - t / 2.0, y + t / 2.0, t, (h - t).max(0.0), color);
        self.fill_rect(x + w - t / 2.0, y + t / 2.0, t, (h - t).max(0.0), color);
    }

    /// Fills a rounded rectangle.
    pub fn fill_rounded_rect(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        radius: f64,
        color: [u8; 4],
    ) {
        let r = radius.clamp(0.0, w.min(h) / 2.0);
        let x0 = x.floor() as i32;
        let y0 = y.floor() as i32;
        let x1 = (x + w).ceil() as i32;
        let y1 = (y + h).ceil() as i32;
        for py in y0..y1 {
            for px in x0..x1 {
                let qx = (px as f64 + 0.5 - (x + r)).abs() - (w / 2.0 - r);
                let qy = (py as f64 + 0.5 - (y + r)).abs() - (h / 2.0 - r);
                let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
                let sdf = outside + qx.max(qy).min(0.0) - r;
                let cov = coverage_from_sdf(sdf);
                if cov > 0.0 {
                    self.blend(px, py, color, cov);
                }
            }
        }
    }

    pub fn fill_circle(&mut self, cx: f64, cy: f64, r: f64, color: [u8; 4]) {
        if r <= 0.0 {
            return;
        }
        let x0 = (cx - r - 1.0).floor() as i32;
        let x1 = (cx + r + 1.0).ceil() as i32;
        let y0 = (cy - r - 1.0).floor() as i32;
        let y1 = (cy + r + 1.0).ceil() as i32;
        for py in y0..y1 {
            for px in x0..x1 {
                let d = ((px as f64 + 0.5 - cx).powi(2) + (py as f64 + 0.5 - cy).powi(2)).sqrt();
                let cov = (r - d + 0.5).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(px, py, color, cov);
                }
            }
        }
    }

    pub fn fill_ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, color: [u8; 4]) {
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        let x0 = (cx - rx - 1.0).floor() as i32;
        let x1 = (cx + rx + 1.0).ceil() as i32;
        let y0 = (cy - ry - 1.0).floor() as i32;
        let y1 = (cy + ry + 1.0).ceil() as i32;
        for py in y0..y1 {
            for px in x0..x1 {
                let nx = (px as f64 + 0.5 - cx) / rx;
                let ny = (py as f64 + 0.5 - cy) / ry;
                let d = (nx * nx + ny * ny).sqrt();
                let cov = ((1.0 - d) * rx.min(ry) + 0.5).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(px, py, color, cov);
                }
            }
        }
    }

    pub fn stroke_circle(&mut self, cx: f64, cy: f64, r: f64, thickness: f64, color: [u8; 4]) {
        if r <= 0.0 || thickness <= 0.0 {
            return;
        }
        let half = thickness / 2.0;
        let outer = r + half + 1.0;
        let x0 = (cx - outer).floor() as i32;
        let x1 = (cx + outer).ceil() as i32;
        let y0 = (cy - outer).floor() as i32;
        let y1 = (cy + outer).ceil() as i32;
        for py in y0..y1 {
            for px in x0..x1 {
                let d = ((px as f64 + 0.5 - cx).powi(2) + (py as f64 + 0.5 - cy).powi(2)).sqrt();
                let edge = (d - r).abs() - half;
                let cov = coverage_from_sdf(edge);
                if cov > 0.0 {
                    self.blend(px, py, color, cov);
                }
            }
        }
    }

    pub fn stroke_ellipse(
        &mut self,
        cx: f64,
        cy: f64,
        rx: f64,
        ry: f64,
        thickness: f64,
        color: [u8; 4],
    ) {
        if rx <= 0.0 || ry <= 0.0 || thickness <= 0.0 {
            return;
        }
        let half = thickness / 2.0;
        let x0 = (cx - rx - half - 1.0).floor() as i32;
        let x1 = (cx + rx + half + 1.0).ceil() as i32;
        let y0 = (cy - ry - half - 1.0).floor() as i32;
        let y1 = (cy + ry + half + 1.0).ceil() as i32;
        for py in y0..y1 {
            for px in x0..x1 {
                let dx = px as f64 + 0.5 - cx;
                let dy = py as f64 + 0.5 - cy;
                let nx = dx / rx;
                let ny = dy / ry;
                let norm = (nx * nx + ny * ny).sqrt().max(1e-9);
                // Approximate signed distance to the ellipse outline.
                let grad = ((nx / rx).powi(2) + (ny / ry).powi(2)).sqrt() / norm;
                let sdf = (norm - 1.0) / grad.max(1e-9);
                let cov = coverage_from_sdf(sdf.abs() - half);
                if cov > 0.0 {
                    self.blend(px, py, color, cov);
                }
            }
        }
    }

    pub fn draw_line(
        &mut self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        thickness: f64,
        color: [u8; 4],
    ) {
        let half = (thickness / 2.0).max(0.25);
        let x0 = (x1.min(x2) - half - 1.0).floor() as i32;
        let xa = (x1.max(x2) + half + 1.0).ceil() as i32;
        let y0 = (y1.min(y2) - half - 1.0).floor() as i32;
        let ya = (y1.max(y2) + half + 1.0).ceil() as i32;
        let dx = x2 - x1;
        let dy = y2 - y1;
        let len2 = dx * dx + dy * dy;
        for py in y0..ya {
            for px in x0..xa {
                let fx = px as f64 + 0.5;
                let fy = py as f64 + 0.5;
                let t = if len2 > 0.0 {
                    (((fx - x1) * dx + (fy - y1) * dy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let cx = x1 + t * dx;
                let cy = y1 + t * dy;
                let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
                let cov = (half - d + 0.5).clamp(0.0, 1.0);
                if cov > 0.0 {
                    self.blend(px, py, color, cov);
                }
            }
        }
    }

    pub fn draw_polyline(&mut self, points: &[(f64, f64)], thickness: f64, color: [u8; 4]) {
        for pair in points.windows(2) {
            self.draw_line(pair[0].0, pair[0].1, pair[1].0, pair[1].1, thickness, color);
        }
    }

    pub fn draw_dashed_line(
        &mut self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        thickness: f64,
        dash: f64,
        gap: f64,
        color: [u8; 4],
    ) {
        let total = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt();
        if total <= 0.0 {
            return;
        }
        let ux = (x2 - x1) / total;
        let uy = (y2 - y1) / total;
        let mut pos = 0.0;
        while pos < total {
            let end = (pos + dash).min(total);
            self.draw_line(
                x1 + ux * pos,
                y1 + uy * pos,
                x1 + ux * end,
                y1 + uy * end,
                thickness,
                color,
            );
            pos = end + gap;
        }
    }

    /// Fills a polygon (even-odd rule) without anti-aliasing.
    pub fn fill_polygon(&mut self, points: &[(f64, f64)], color: [u8; 4]) {
        if points.len() < 3 {
            return;
        }
        let min_y = points
            .iter()
            .map(|p| p.1)
            .fold(f64::INFINITY, f64::min)
            .floor() as i32;
        let max_y = points
            .iter()
            .map(|p| p.1)
            .fold(f64::NEG_INFINITY, f64::max)
            .ceil() as i32;
        let min_x = points
            .iter()
            .map(|p| p.0)
            .fold(f64::INFINITY, f64::min)
            .floor() as i32;
        let max_x = points
            .iter()
            .map(|p| p.0)
            .fold(f64::NEG_INFINITY, f64::max)
            .ceil() as i32;
        for py in min_y..=max_y {
            let fy = py as f64 + 0.5;
            let mut crossings: Vec<f64> = Vec::new();
            for i in 0..points.len() {
                let (x1, y1) = points[i];
                let (x2, y2) = points[(i + 1) % points.len()];
                if (y1 <= fy && y2 > fy) || (y2 <= fy && y1 > fy) {
                    let t = (fy - y1) / (y2 - y1);
                    crossings.push(x1 + t * (x2 - x1));
                }
            }
            crossings.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let mut k = 0;
            while k + 1 < crossings.len() {
                let x_start = crossings[k].max(min_x as f64);
                let x_end = crossings[k + 1].min(max_x as f64 + 1.0);
                let mut px = x_start.floor() as i32;
                while (px as f64) < x_end {
                    let cov =
                        ((px as f64 + 1.0).min(x_end) - (px as f64).max(x_start)).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        self.blend(px, py, color, cov);
                    }
                    px += 1;
                }
                k += 2;
            }
        }
    }

    /// Draws an RGBA image scaled (nearest neighbour) into the target rectangle.
    pub fn draw_image(&mut self, x: f64, y: f64, w: f64, h: f64, img: &RgbaImage) {
        if w <= 0.0 || h <= 0.0 || img.width == 0 || img.height == 0 {
            return;
        }
        let x0 = x.floor() as i32;
        let y0 = y.floor() as i32;
        let x1 = (x + w).ceil() as i32;
        let y1 = (y + h).ceil() as i32;
        for py in y0..y1 {
            for px in x0..x1 {
                let u = (px as f64 + 0.5 - x) / w;
                let v = (py as f64 + 0.5 - y) / h;
                if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                    continue;
                }
                let sx = (u * img.width as f64).floor() as u32;
                let sy = (v * img.height as f64).floor() as u32;
                let idx =
                    ((sy.min(img.height - 1) * img.width + sx.min(img.width - 1)) * 4) as usize;
                let color = [
                    img.data[idx],
                    img.data[idx + 1],
                    img.data[idx + 2],
                    img.data[idx + 3],
                ];
                self.blend(px, py, color, 1.0);
            }
        }
    }

    /// Advance width of `text` in pixels for a cap height of `cap_px` pixels.
    pub fn text_width(text: &str, cap_px: f64, bold: bool) -> f64 {
        TextEngine::shared().width(text, cap_px, bold, 0.0)
    }

    fn blit_mask(&mut self, mask: &TextMask, origin_x: i32, origin_y: i32, color: [u8; 4]) {
        let ox = origin_x + mask.left() as i32;
        let oy = origin_y + mask.top() as i32;
        for row in 0..mask.height {
            for col in 0..mask.width {
                let cov = mask.coverage(col, row);
                if cov > 0.0 {
                    self.blend(ox + col as i32, oy + row as i32, color, cov.min(1.0) as f64);
                }
            }
        }
    }

    /// Draws proportionally spaced vector text: pen starts at `x`, baseline at `baseline_y`.
    /// `cap_px` is the capital-letter height in pixels; `bold` selects the Bold weight.
    pub fn draw_text(
        &mut self,
        x: f64,
        baseline_y: f64,
        text: &str,
        cap_px: f64,
        bold: bool,
        color: [u8; 4],
    ) {
        let xi = x.floor();
        let yi = baseline_y.floor();
        let engine = TextEngine::shared();
        if let Some(mask) = engine.mask(text, cap_px, bold, x - xi, baseline_y - yi, 0.0) {
            self.blit_mask(&mask, xi as i32, yi as i32, color);
        }
    }

    pub fn draw_text_centered(
        &mut self,
        cx: f64,
        baseline_y: f64,
        text: &str,
        cap_px: f64,
        bold: bool,
        color: [u8; 4],
    ) {
        let width = Self::text_width(text, cap_px, bold);
        self.draw_text(cx - width / 2.0, baseline_y, text, cap_px, bold, color);
    }

    pub fn draw_text_right(
        &mut self,
        x_right: f64,
        baseline_y: f64,
        text: &str,
        cap_px: f64,
        bold: bool,
        color: [u8; 4],
    ) {
        let width = Self::text_width(text, cap_px, bold);
        self.draw_text(x_right - width, baseline_y, text, cap_px, bold, color);
    }

    /// Advance width with extra letter spacing of `tracking_px` pixels between characters.
    pub fn text_width_tracked(text: &str, cap_px: f64, bold: bool, tracking_px: f64) -> f64 {
        TextEngine::shared().width(text, cap_px, bold, tracking_px)
    }

    /// Draws vector text with extra letter spacing; pen starts at `x`, baseline at `baseline_y`.
    pub fn draw_text_tracked(
        &mut self,
        x: f64,
        baseline_y: f64,
        text: &str,
        cap_px: f64,
        bold: bool,
        tracking_px: f64,
        color: [u8; 4],
    ) {
        let xi = x.floor();
        let yi = baseline_y.floor();
        let engine = TextEngine::shared();
        if let Some(mask) = engine.mask(text, cap_px, bold, x - xi, baseline_y - yi, tracking_px) {
            self.blit_mask(&mask, xi as i32, yi as i32, color);
        }
    }

    /// Fills a rectangle with only the two top corners rounded and a horizontal gradient.
    pub fn fill_header_gradient(
        &mut self,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        radius: f64,
        left: [u8; 4],
        right: [u8; 4],
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = radius.clamp(0.0, w.min(h) / 2.0);
        let x0 = x.floor() as i32;
        let y0 = y.floor() as i32;
        let x1 = (x + w).ceil() as i32;
        let y1 = (y + h).ceil() as i32;
        for py in y0..y1 {
            for px in x0..x1 {
                let fx = px as f64 + 0.5;
                let fy = py as f64 + 0.5;
                let mut cov = coverage_from_sdf(sdf_rect(fx, fy, x, y, w, h));
                if cov > 0.0 && fy < y + r {
                    if fx < x + r {
                        let d = ((fx - (x + r)).powi(2) + (fy - (y + r)).powi(2)).sqrt();
                        cov = cov.min((r - d + 0.5).clamp(0.0, 1.0));
                    } else if fx > x + w - r {
                        let d = ((fx - (x + w - r)).powi(2) + (fy - (y + r)).powi(2)).sqrt();
                        cov = cov.min((r - d + 0.5).clamp(0.0, 1.0));
                    }
                }
                if cov > 0.0 {
                    let t = ((fx - x) / w).clamp(0.0, 1.0);
                    let mut color = [0u8; 4];
                    for c in 0..4 {
                        color[c] = (left[c] as f64 * (1.0 - t) + right[c] as f64 * t).round() as u8;
                    }
                    self.blend(px, py, color, cov);
                }
            }
        }
    }

    /// Multiplies alpha by a rounded-rectangle mask covering the whole canvas so the
    /// four corners become transparent.
    pub fn round_corners(&mut self, radius: f64) {
        let w = self.image.width as f64;
        let h = self.image.height as f64;
        let r = radius.clamp(0.0, w.min(h) / 2.0);
        if r <= 0.0 {
            return;
        }
        for py in 0..self.image.height {
            for px in 0..self.image.width {
                let qx = (px as f64 + 0.5 - w / 2.0).abs() - (w / 2.0 - r);
                let qy = (py as f64 + 0.5 - h / 2.0).abs() - (h / 2.0 - r);
                let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
                let sdf = outside + qx.max(qy).min(0.0) - r;
                let cov = coverage_from_sdf(sdf);
                if cov < 1.0 {
                    let idx = ((py * self.image.width + px) * 4) as usize;
                    self.image.data[idx + 3] =
                        (self.image.data[idx + 3] as f64 * cov).round() as u8;
                }
            }
        }
    }

    /// Blends a coverage mask rotated clockwise by `angle`; local point `center_local`
    /// is mapped onto canvas point `(cx, cy)`.
    fn blit_mask_rotated(
        &mut self,
        mask: &TextMask,
        center_local: (f64, f64),
        cx: f64,
        cy: f64,
        angle: f64,
        color: [u8; 4],
    ) {
        let cos = angle.cos();
        let sin = angle.sin();
        let left = mask.left();
        let top = mask.top();
        let right = left + mask.width as f64;
        let bottom = top + mask.height as f64;
        let radius = [(left, top), (right, top), (left, bottom), (right, bottom)]
            .iter()
            .map(|(px, py)| ((px - center_local.0).powi(2) + (py - center_local.1).powi(2)).sqrt())
            .fold(0.0, f64::max)
            + 1.0;
        let x0 = (cx - radius).floor() as i32;
        let x1 = (cx + radius).ceil() as i32;
        let y0 = (cy - radius).floor() as i32;
        let y1 = (cy + radius).ceil() as i32;
        for py in y0..y1 {
            for px in x0..x1 {
                let dx = px as f64 + 0.5 - cx;
                let dy = py as f64 + 0.5 - cy;
                // Inverse rotation into the run's local coordinates.
                let ux = dx * cos + dy * sin;
                let uy = -dx * sin + dy * cos;
                let cov = mask.sample(center_local.0 + ux, center_local.1 + uy);
                if cov > 0.0 {
                    self.blend(px, py, color, cov.min(1.0) as f64);
                }
            }
        }
    }

    /// Draws one glyph rotated by `angle` radians (clockwise, 0 = upright) around its centre.
    pub fn draw_char_rotated(
        &mut self,
        cx: f64,
        cy: f64,
        ch: char,
        cap_px: f64,
        angle: f64,
        bold: bool,
        color: [u8; 4],
    ) {
        let mut buffer = [0u8; 4];
        let text: &str = ch.encode_utf8(&mut buffer);
        let engine = TextEngine::shared();
        if let Some(mask) = engine.mask(text, cap_px, bold, 0.5, 0.5, 0.0) {
            let advance = engine.width(text, cap_px, bold, 0.0);
            self.blit_mask_rotated(&mask, (advance / 2.0, -cap_px / 2.0), cx, cy, angle, color);
        }
    }

    /// Draws text along a circular arc (top of stamp when `center_angle = -PI/2`).
    pub fn draw_text_arc(
        &mut self,
        cx: f64,
        cy: f64,
        radius: f64,
        center_angle: f64,
        step_angle: f64,
        text: &str,
        cap_px: f64,
        color: [u8; 4],
        upright_outward: bool,
    ) {
        let count = text.chars().count();
        if count == 0 {
            return;
        }
        let start = center_angle - step_angle * (count as f64 - 1.0) / 2.0;
        for (i, ch) in text.chars().enumerate() {
            if ch == ' ' {
                continue;
            }
            let angle = start + step_angle * i as f64;
            let x = cx + radius * angle.cos();
            let y = cy + radius * angle.sin();
            let rotation = if upright_outward {
                angle + std::f64::consts::FRAC_PI_2
            } else {
                angle - std::f64::consts::FRAC_PI_2
            };
            self.draw_char_rotated(x, y, ch, cap_px, rotation, false, color);
        }
    }

    /// Samples the canvas at normalised `(u, v)` coordinates in `[0, 1]`.
    pub fn sample(&self, u: f64, v: f64) -> [u8; 4] {
        let x = ((u * self.image.width as f64).floor() as i64).clamp(0, self.image.width as i64 - 1)
            as u32;
        let y = ((v * self.image.height as f64).floor() as i64)
            .clamp(0, self.image.height as i64 - 1) as u32;
        let idx = ((y * self.image.width + x) * 4) as usize;
        [
            self.image.data[idx],
            self.image.data[idx + 1],
            self.image.data[idx + 2],
            self.image.data[idx + 3],
        ]
    }

    /// Draws rotated text centred at `(cx, cy)`; `angle` is clockwise in radians.
    /// The cap-height box is centred on `(cx, cy)`.
    pub fn draw_text_rotated(
        &mut self,
        cx: f64,
        cy: f64,
        text: &str,
        cap_px: f64,
        angle: f64,
        bold: bool,
        color: [u8; 4],
    ) {
        let engine = TextEngine::shared();
        if let Some(mask) = engine.mask(text, cap_px, bold, 0.5, 0.5, 0.0) {
            let advance = engine.width(text, cap_px, bold, 0.0);
            self.blit_mask_rotated(&mask, (advance / 2.0, -cap_px / 2.0), cx, cy, angle, color);
        }
    }

    /// Draws a symbol module matrix with its top-left corner at `(x, y)`.
    /// Returns the drawn extent `(width, height)` in pixels.
    pub fn draw_symbol(
        &mut self,
        symbol: &symbolgen_core::Symbol,
        x: f64,
        y: f64,
        module_w: f64,
        module_h: f64,
        color: [u8; 4],
    ) -> (f64, f64) {
        let (w, h, modules) = symbol.core_matrix();
        for row in 0..h {
            for col in 0..w {
                if modules[(row * w + col) as usize] != 0 {
                    self.fill_rect(
                        x + col as f64 * module_w,
                        y + row as f64 * module_h,
                        module_w + 0.02,
                        module_h + 0.02,
                        color,
                    );
                }
            }
        }
        (w as f64 * module_w, h as f64 * module_h)
    }

    pub fn into_image(self) -> RgbaImage {
        self.image
    }
}
