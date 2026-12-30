//! Tax-stamp scene compositor.
//!
//! Places a symbol patch onto a synthetic package photograph with planar or
//! cylindrical wrapping, printing artefacts (label paper, ink coverage,
//! nozzle dropout), and camera effects (glare, uneven light, motion blur,
//! defocus, noise and downsampling). Geometry is reported in output
//! pixels so generated benchmarks can compare a decoded region against the
//! region that was actually printed.

use crate::geom::{bounding_box, inset_points, inset_quad, quad_point, solve_quad, Pt};
use crate::image::{
    blur_rgb, decode_background, decode_png, encode_png, fill_rect, luminance, resize, RgbaImage,
};
use crate::rng::Rng;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

#[derive(Debug, Clone, Copy)]
struct Range {
    min: f64,
    max: f64,
}

impl Range {
    fn draw(&self, rng: &mut Rng) -> f64 {
        if self.max <= self.min {
            self.min
        } else {
            self.min + rng.next_f64() * (self.max - self.min)
        }
    }
}

struct Preset {
    fill_scale: f64,
    skew_deg: Range,
    dropout: Range,
    blur_px: Range,
    motion_px: Range,
    noise: Range,
    glare: Range,
    light: Range,
    scale: Range,
}

const CLEAN: Preset = Preset {
    fill_scale: 1.2,
    skew_deg: Range {
        min: -1.0,
        max: 1.0,
    },
    dropout: Range { min: 0.0, max: 0.0 },
    blur_px: Range { min: 0.0, max: 0.0 },
    motion_px: Range { min: 0.0, max: 0.0 },
    noise: Range { min: 0.0, max: 0.0 },
    glare: Range {
        min: 0.0,
        max: 0.04,
    },
    light: Range {
        min: 0.0,
        max: 0.04,
    },
    scale: Range { min: 1.0, max: 1.0 },
};

const MODERATE: Preset = Preset {
    fill_scale: 1.0,
    skew_deg: Range {
        min: -3.0,
        max: 3.0,
    },
    dropout: Range {
        min: 0.0,
        max: 0.01,
    },
    blur_px: Range { min: 0.0, max: 0.7 },
    motion_px: Range { min: 0.0, max: 3.0 },
    noise: Range { min: 0.0, max: 3.5 },
    glare: Range {
        min: 0.04,
        max: 0.16,
    },
    light: Range {
        min: 0.05,
        max: 0.16,
    },
    scale: Range {
        min: 0.85,
        max: 1.0,
    },
};

const HARD: Preset = Preset {
    fill_scale: 0.62,
    skew_deg: Range {
        min: -8.0,
        max: 8.0,
    },
    dropout: Range {
        min: 0.01,
        max: 0.05,
    },
    blur_px: Range { min: 0.4, max: 1.2 },
    motion_px: Range { min: 1.5, max: 5.0 },
    noise: Range {
        min: 4.0,
        max: 11.0,
    },
    glare: Range {
        min: 0.12,
        max: 0.42,
    },
    light: Range {
        min: 0.15,
        max: 0.38,
    },
    scale: Range {
        min: 0.5,
        max: 0.72,
    },
};

const INK_STRENGTH: f64 = 0.94;

fn preset_for(name: &str) -> &'static Preset {
    match name {
        "clean" => &CLEAN,
        "hard" => &HARD,
        _ => &MODERATE,
    }
}

fn clamp_byte(v: f64) -> u8 {
    if v <= 0.0 {
        0
    } else if v >= 255.0 {
        255
    } else {
        v.round() as u8
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RegionSpec {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "type", default = "default_region_type")]
    pub kind: String,
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
    #[serde(default)]
    pub r#box: Option<[f64; 4]>,
    #[serde(default)]
    pub fill: Option<f64>,
    #[serde(default)]
    pub arc: Option<f64>,
}

fn default_region_type() -> String {
    "planar".into()
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaxStampRequest {
    pub scene_id: String,
    pub region: RegionSpec,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default = "default_difficulty")]
    pub difficulty: String,
    #[serde(default = "default_seed")]
    pub seed: String,
    #[serde(default = "default_symbol_scale")]
    pub symbol_scale: f64,
    #[serde(default)]
    pub quiet_modules: f64,
}

fn default_mode() -> String {
    "label".into()
}
fn default_difficulty() -> String {
    "moderate".into()
}
fn default_seed() -> String {
    "seed".into()
}
fn default_symbol_scale() -> f64 {
    1.0
}

/// Output of a tax-stamp scene render.
#[derive(Debug, Clone)]
pub struct TaxStampResult {
    pub image: RgbaImage,
    pub meta: Value,
}

fn corners_of(region: &RegionSpec, width: f64, height: f64) -> [Pt; 4] {
    if region.kind == "cylinder" {
        if let Some(b) = region.r#box {
            return [
                [b[0] * width, b[1] * height],
                [b[2] * width, b[1] * height],
                [b[2] * width, b[3] * height],
                [b[0] * width, b[3] * height],
            ];
        }
    }
    let pts = &region.points;
    let get = |i: usize| -> Pt {
        if i < pts.len() {
            [pts[i][0] * width, pts[i][1] * height]
        } else {
            [0.0, 0.0]
        }
    };
    [get(0), get(1), get(2), get(3)]
}

fn distance(a: Pt, b: Pt) -> f64 {
    ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt()
}

fn point_in_polygon(x: f64, y: f64, poly: &[Pt]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let xi = poly[i][0];
        let yi = poly[i][1];
        let xj = poly[j][0];
        let yj = poly[j][1];
        if ((yi > y) != (yj > y)) && (x < (xj - xi) * (y - yi) / (yj - yi) + xi) {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn in_rounded_rect(px: f64, py: f64, x0: f64, y0: f64, x1: f64, y1: f64, r: f64) -> bool {
    if px < x0 || px > x1 || py < y0 || py > y1 {
        return false;
    }
    let cx = px.clamp(x0 + r, x1 - r);
    let cy = py.clamp(y0 + r, y1 - r);
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy <= r * r + 0.25
}

fn fill_rounded_rect(
    layer: &mut RgbaImage,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radius: f64,
    color: [u8; 3],
) {
    let r = radius.min(w / 2.0).min(h / 2.0);
    let x1 = x + w;
    let y1 = y + h;
    let px0 = x.floor().max(0.0) as i64;
    let py0 = y.floor().max(0.0) as i64;
    let px1 = x1.ceil().min(layer.width as f64) as i64;
    let py1 = y1.ceil().min(layer.height as f64) as i64;
    for py in py0..py1 {
        for px in px0..px1 {
            let cx = px as f64 + 0.5;
            let cy = py as f64 + 0.5;
            if !in_rounded_rect(cx, cy, x, y, x1, y1, r) {
                continue;
            }
            let o = ((py as usize) * (layer.width as usize) + px as usize) * 4;
            // 1 px border darkening: neighbour just outside the rounded shape.
            let border = !in_rounded_rect(cx - 1.0, cy, x, y, x1, y1, r)
                || !in_rounded_rect(cx + 1.0, cy, x, y, x1, y1, r)
                || !in_rounded_rect(cx, cy - 1.0, x, y, x1, y1, r)
                || !in_rounded_rect(cx, cy + 1.0, x, y, x1, y1, r);
            let shade = if border { 0.9 } else { 1.0 };
            layer.data[o] = clamp_byte(color[0] as f64 * shade);
            layer.data[o + 1] = clamp_byte(color[1] as f64 * shade);
            layer.data[o + 2] = clamp_byte(color[2] as f64 * shade);
            layer.data[o + 3] = 255;
        }
    }
}

/// Draws an opaque RGBA source rotated about `(cx, cy)` onto a (possibly
/// transparent) layer using source-over alpha blending.
fn draw_rotated_layer(layer: &mut RgbaImage, src: &RgbaImage, cx: f64, cy: f64, angle: f64) {
    let cos = angle.cos();
    let sin = angle.sin();
    let ew = src.width as f64 * cos.abs() + src.height as f64 * sin.abs();
    let eh = src.width as f64 * sin.abs() + src.height as f64 * cos.abs();
    let half_w = src.width as f64 / 2.0;
    let half_h = src.height as f64 / 2.0;
    let x0 = (cx - ew / 2.0 - 2.0).floor().max(0.0) as i64;
    let y0 = (cy - eh / 2.0 - 2.0).floor().max(0.0) as i64;
    let x1 = (cx + ew / 2.0 + 2.0).ceil().min(layer.width as f64) as i64;
    let y1 = (cy + eh / 2.0 + 2.0).ceil().min(layer.height as f64) as i64;
    for py in y0..y1 {
        for px in x0..x1 {
            let dx = px as f64 + 0.5 - cx;
            let dy = py as f64 + 0.5 - cy;
            let lx = dx * cos + dy * sin + half_w;
            let ly = -dx * sin + dy * cos + half_h;
            if lx < 0.0 || ly < 0.0 || lx >= src.width as f64 || ly >= src.height as f64 {
                continue;
            }
            let p = crate::image::sample_bilinear(src, lx, ly);
            let o = ((py as usize) * (layer.width as usize) + px as usize) * 4;
            if p[3] == 255 {
                layer.data[o..o + 4].copy_from_slice(&p);
            } else if p[3] > 0 {
                let a = p[3] as f64 / 255.0;
                let dst_a = layer.data[o + 3] as f64 / 255.0;
                let out_a = a + dst_a * (1.0 - a);
                if out_a > 0.0 {
                    for c in 0..3 {
                        let v = (p[c] as f64 * a + layer.data[o + c] as f64 * dst_a * (1.0 - a))
                            / out_a;
                        layer.data[o + c] = clamp_byte(v);
                    }
                    layer.data[o + 3] = clamp_byte(out_a * 255.0);
                }
            }
        }
    }
}

/// A small blurred luminance map (64 pixels wide) used to light labels from
/// the scene underneath them without inheriting sensor grain.
fn ambient_map(image: &RgbaImage) -> RgbaImage {
    let w = 64u32;
    let h = ((w as f64 * image.height as f64 / image.width as f64).round() as u32).max(8);
    resize(image, w, h)
}

fn sample_ambient(map: &RgbaImage, u: f64, v: f64) -> f64 {
    let w = map.width as f64;
    let h = map.height as f64;
    let fx = (u * (w - 1.0)).clamp(0.0, w - 1.0);
    let fy = (v * (h - 1.0)).clamp(0.0, h - 1.0);
    let x0 = fx.floor() as u32;
    let y0 = fy.floor() as u32;
    let x1 = (x0 + 1).min(map.width - 1);
    let y1 = (y0 + 1).min(map.height - 1);
    let tx = fx - x0 as f64;
    let ty = fy - y0 as f64;
    let lum_at = |px: u32, py: u32| -> f64 {
        let i = ((py * map.width + px) * 4) as usize;
        luminance(&map.data[i..i + 4])
    };
    (lum_at(x0, y0) * (1.0 - tx) + lum_at(x1, y0) * tx) * (1.0 - ty)
        + (lum_at(x0, y1) * (1.0 - tx) + lum_at(x1, y1) * tx) * ty
}

fn mean_luminance(image: &RgbaImage, points: &[Pt; 4]) -> f64 {
    let b = bounding_box(points);
    let x0 = b.x.round().max(0.0) as i64;
    let y0 = b.y.round().max(0.0) as i64;
    let x1 = (b.x + b.w).round().min(image.width as f64) as i64;
    let y1 = (b.y + b.h).round().min(image.height as f64) as i64;
    if x1 <= x0 || y1 <= y0 {
        return 200.0;
    }
    let mut total = 0.0;
    let mut count = 0usize;
    let mut idx = 0usize;
    for y in y0..y1 {
        for x in x0..x1 {
            if idx % 4 == 0 {
                let o = ((y as usize) * (image.width as usize) + x as usize) * 4;
                total += luminance(&image.data[o..o + 4]);
                count += 1;
            }
            idx += 1;
        }
    }
    if count > 0 {
        total / count as f64
    } else {
        200.0
    }
}

struct WarpOptions<'a> {
    width: u32,
    height: u32,
    layer: &'a RgbaImage,
    mode: &'a str,
    quad: [Pt; 4],
    cylinder: Option<(f64, f64, f64, f64, f64)>, // x0, y0, x1, y1, arc
    dropout: f64,
    flat_shade: f64,
    ambient: &'a RgbaImage,
    ink_strength: f64,
}

struct WarpedLayer {
    image: RgbaImage,
    coverage: f64,
}

fn warp_to_layer(opts: &WarpOptions, rng: &mut Rng) -> WarpedLayer {
    let width = opts.width;
    let height = opts.height;
    let layer = opts.layer;
    let lw = layer.width as i64;
    let lh = layer.height as i64;
    let mut out = vec![0u8; (width as usize) * (height as usize) * 4];
    let mut covered = 0usize;

    let (mut min_x, mut min_y, mut max_x, mut max_y);
    let inverse;
    let cylinder;
    if let Some((x0, y0, x1, y1, arc)) = opts.cylinder {
        min_x = x0;
        min_y = y0;
        max_x = x1;
        max_y = y1;
        inverse = None;
        let half_arc = arc / 2.0;
        let half_width = (x1 - x0) / 2.0;
        cylinder = Some((
            (x0 + x1) / 2.0,
            half_arc.sin(),
            half_width / half_arc.sin(),
            half_arc * 2.0,
            y0,
            y1 - y0,
        ));
    } else {
        let b = bounding_box(&opts.quad);
        min_x = b.x;
        min_y = b.y;
        max_x = b.x + b.w;
        max_y = b.y + b.h;
        cylinder = None;
        let unit: [Pt; 4] = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        inverse = solve_quad(&opts.quad, &unit);
    }
    let _ = (&mut min_x, &mut min_y, &mut max_x, &mut max_y);
    let start_x = min_x.floor().max(0.0) as i64;
    let start_y = min_y.floor().max(0.0) as i64;
    let end_x = (max_x.ceil() as i64).min(width as i64 - 1);
    let end_y = (max_y.ceil() as i64).min(height as i64 - 1);

    for y in start_y..=end_y {
        for x in start_x..=end_x {
            let (u, v, shade);
            if let Some((cx, sin_half, radius, arc, y0, cyl_height)) = cylinder {
                let s = (x as f64 + 0.5 - cx) / radius;
                if s < -sin_half || s > sin_half {
                    continue;
                }
                let theta = s.asin();
                u = 0.5 + theta / arc;
                v = (y as f64 + 0.5 - y0) / cyl_height;
                shade = 0.45 + 0.55 * theta.cos();
            } else {
                let Some(inv) = inverse else { continue };
                let uv = crate::geom::apply_h(&inv, x as f64 + 0.5, y as f64 + 0.5);
                u = uv[0];
                v = uv[1];
                shade = opts.flat_shade;
            }
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                continue;
            }
            let sx = (u * lw as f64).clamp(0.0, (lw - 1) as f64);
            let sy = (v * lh as f64).clamp(0.0, (lh - 1) as f64);
            let x0i = sx.floor() as i64;
            let y0i = sy.floor() as i64;
            let x1i = (x0i + 1).min(lw - 1);
            let y1i = (y0i + 1).min(lh - 1);
            let fx = sx - x0i as f64;
            let fy = sy - y0i as f64;
            let i00 = ((y0i * lw + x0i) * 4) as usize;
            let i10 = ((y0i * lw + x1i) * 4) as usize;
            let i01 = ((y1i * lw + x0i) * 4) as usize;
            let i11 = ((y1i * lw + x1i) * 4) as usize;
            let w00 = (1.0 - fx) * (1.0 - fy);
            let w10 = fx * (1.0 - fy);
            let w01 = (1.0 - fx) * fy;
            let w11 = fx * fy;
            let a00 = layer.data[i00 + 3] as f64 / 255.0;
            let a10 = layer.data[i10 + 3] as f64 / 255.0;
            let a01 = layer.data[i01 + 3] as f64 / 255.0;
            let a11 = layer.data[i11 + 3] as f64 / 255.0;
            let alpha = a00 * w00 + a10 * w10 + a01 * w01 + a11 * w11;
            if alpha <= 0.008 {
                continue;
            }
            let r = (layer.data[i00] as f64 * a00 * w00
                + layer.data[i10] as f64 * a10 * w10
                + layer.data[i01] as f64 * a01 * w01
                + layer.data[i11] as f64 * a11 * w11)
                / alpha;
            let g = (layer.data[i00 + 1] as f64 * a00 * w00
                + layer.data[i10 + 1] as f64 * a10 * w10
                + layer.data[i01 + 1] as f64 * a01 * w01
                + layer.data[i11 + 1] as f64 * a11 * w11)
                / alpha;
            let b = (layer.data[i00 + 2] as f64 * a00 * w00
                + layer.data[i10 + 2] as f64 * a10 * w10
                + layer.data[i01 + 2] as f64 * a01 * w01
                + layer.data[i11 + 2] as f64 * a11 * w11)
                / alpha;
            let (mut rr, mut gg, mut bb, mut aa);
            if opts.mode == "direct" {
                let mut ink = (1.0
                    - luminance(&[clamp_byte(r), clamp_byte(g), clamp_byte(b), 255]) / 255.0)
                    * alpha
                    * opts.ink_strength;
                if opts.dropout > 0.0 && ink > 0.02 && rng.next_f64() < opts.dropout {
                    ink *= 0.15;
                }
                if ink <= 0.004 {
                    continue;
                }
                rr = 24.0;
                gg = 22.0;
                bb = 16.0;
                aa = ink;
            } else {
                if opts.dropout > 0.0
                    && luminance(&[clamp_byte(r), clamp_byte(g), clamp_byte(b), 255]) < 140.0
                    && rng.next_f64() < opts.dropout
                {
                    rr = 250.0;
                    gg = 249.0;
                    bb = 244.0;
                } else {
                    rr = r;
                    gg = g;
                    bb = b;
                }
                let raw = (sample_ambient(
                    opts.ambient,
                    x as f64 / width as f64,
                    y as f64 / height as f64,
                ) / 200.0)
                    .clamp(0.55, 1.08);
                let light = 1.0 - (1.0 - raw) * 0.6;
                let shade_here = if cylinder.is_some() {
                    shade * (0.58 + 0.42 * light)
                } else {
                    light
                };
                rr *= shade_here;
                gg *= shade_here;
                bb *= shade_here;
                aa = alpha;
            }
            let _ = (&mut rr, &mut gg, &mut bb, &mut aa);
            let offset = ((y as usize) * width as usize + x as usize) * 4;
            out[offset] = clamp_byte(rr);
            out[offset + 1] = clamp_byte(gg);
            out[offset + 2] = clamp_byte(bb);
            out[offset + 3] = clamp_byte(aa * 255.0);
            covered += 1;
        }
    }
    WarpedLayer {
        image: RgbaImage {
            width,
            height,
            data: out,
        },
        coverage: covered as f64 / (width as f64 * height as f64),
    }
}

fn composite_over(dst: &mut RgbaImage, src: &RgbaImage) {
    for i in (0..dst.data.len()).step_by(4) {
        let a = src.data[i + 3] as f64 / 255.0;
        if a <= 0.0 {
            continue;
        }
        for c in 0..3 {
            let v = src.data[i + c] as f64 * a + dst.data[i + c] as f64 * (1.0 - a);
            dst.data[i + c] = clamp_byte(v);
        }
        dst.data[i + 3] = 255;
    }
}

/// Composites a warped layer with a soft drop shadow underneath (label mode).
fn composite_with_shadow(dst: &mut RgbaImage, src: &RgbaImage, span_w: f64, span_h: f64) {
    let w = dst.width as i64;
    let h = dst.height as i64;
    let offset_x = (span_w * 0.008).max(1.0);
    let offset_y = (span_h * 0.02).max(2.0);
    let blur_r = ((span_w.max(span_h) * 0.035).max(4.0) * 0.5)
        .round()
        .max(1.0) as i64;
    // Build shadow alpha mask from shifted layer alpha.
    let mut mask = vec![0u8; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let sx = x as f64 - offset_x;
            let sy = y as f64 - offset_y;
            let sx_i = sx.round() as i64;
            let sy_i = sy.round() as i64;
            if sx_i >= 0 && sx_i < w && sy_i >= 0 && sy_i < h {
                let a = src.data[((sy_i * w + sx_i) * 4 + 3) as usize] as f64 / 255.0;
                mask[(y * w + x) as usize] = clamp_byte(a * 0.42 * 255.0);
            }
        }
    }
    // Blur the mask with two separable sliding-window box passes.
    let blur_mask = |mask: &mut Vec<u8>, r: i64| {
        let copy = mask.clone();
        for y in 0..h {
            let row = (y * w) as usize;
            let mut sum = 0i64;
            for k in -r..=r {
                let sx = k.clamp(0, w - 1) as usize;
                sum += copy[row + sx] as i64;
            }
            for x in 0..w {
                mask[row + x as usize] = (sum / (2 * r + 1)) as u8;
                let add = (x + r + 1).min(w - 1) as usize;
                let sub = (x - r).max(0) as usize;
                sum += copy[row + add] as i64 - copy[row + sub] as i64;
            }
        }
        let copy = mask.clone();
        for x in 0..w {
            let mut sum = 0i64;
            for k in -r..=r {
                let sy = k.clamp(0, h - 1) as usize;
                sum += copy[sy * w as usize + x as usize] as i64;
            }
            for y in 0..h {
                mask[(y * w + x) as usize] = (sum / (2 * r + 1)) as u8;
                let add = (y + r + 1).min(h - 1) as usize;
                let sub = (y - r).max(0) as usize;
                sum += copy[add * w as usize + x as usize] as i64
                    - copy[sub * w as usize + x as usize] as i64;
            }
        }
    };
    for _ in 0..2 {
        blur_mask(&mut mask, blur_r);
    }
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) as usize) * 4;
            let a = mask[(y * w + x) as usize] as f64 / 255.0;
            if a > 0.0 {
                for c in 0..3 {
                    // Shadow is black: multiply by (1 - a) where the layer has
                    // not covered it yet; the layer is composited afterwards.
                    dst.data[i + c] = clamp_byte(dst.data[i + c] as f64 * (1.0 - a));
                }
            }
        }
    }
    composite_over(dst, src);
}

fn draw_glare(image: &mut RgbaImage, cylinder: bool, quad: &[Pt; 4], amount: f64, rng: &mut Rng) {
    if amount <= 0.002 {
        return;
    }
    let b = bounding_box(quad);
    let cx = b.x + b.w * (0.35 + 0.4 * rng.next_f64());
    let cy = b.y + b.h * (0.25 + 0.5 * rng.next_f64());
    let radius = b.w.max(b.h) * (0.7 + 0.35 * rng.next_f64());
    let x0 = b.x.floor().max(0.0) as i64;
    let y0 = b.y.floor().max(0.0) as i64;
    let x1 = (b.x + b.w).ceil().min(image.width as f64) as i64;
    let y1 = (b.y + b.h).ceil().min(image.height as f64) as i64;
    for y in y0..y1 {
        for x in x0..x1 {
            let px = x as f64 + 0.5;
            let py = y as f64 + 0.5;
            if !cylinder && !point_in_polygon(px, py, quad) {
                continue;
            }
            let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() / radius;
            if d >= 1.0 {
                continue;
            }
            let a = if d <= 0.45 {
                0.55 * amount + (0.26 * amount - 0.55 * amount) * (d / 0.45)
            } else {
                0.26 * amount * (1.0 - (d - 0.45) / 0.55)
            };
            let o = ((y as usize) * (image.width as usize) + x as usize) * 4;
            for c in 0..3 {
                let base = image.data[o + c] as f64;
                image.data[o + c] = clamp_byte(base + (255.0 - base) * a);
            }
        }
    }
}

fn draw_uneven_light(image: &mut RgbaImage, amount: f64, rng: &mut Rng) {
    if amount <= 0.002 {
        return;
    }
    let w = image.width as f64;
    let h = image.height as f64;
    let cx = w * (0.2 + 0.6 * rng.next_f64());
    let cy = h * (0.2 + 0.6 * rng.next_f64());
    let radius = w.max(h) * (0.55 + 0.3 * rng.next_f64());
    let dark_x = w - cx;
    let dark_y = h - cy;
    for py in 0..image.height {
        for px in 0..image.width {
            let x = px as f64 + 0.5;
            let y = py as f64 + 0.5;
            let o = ((py as usize) * (image.width as usize) + px as usize) * 4;
            // Bright radial (screen white).
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / radius;
            if d < 1.0 {
                let a = 0.16 * amount * (1.0 - d);
                for c in 0..3 {
                    let base = image.data[o + c] as f64;
                    image.data[o + c] = clamp_byte(base + (255.0 - base) * a);
                }
            }
            // Dark radial (source-over black).
            let d2 = ((x - dark_x).powi(2) + (y - dark_y).powi(2)).sqrt() / radius;
            if d2 < 1.0 {
                let a = 0.2 * amount * (1.0 - d2);
                for c in 0..3 {
                    image.data[o + c] = clamp_byte(image.data[o + c] as f64 * (1.0 - a));
                }
            }
        }
    }
}

fn apply_motion(image: &mut RgbaImage, px: f64, rng: &mut Rng) {
    if px <= 0.3 {
        return;
    }
    let angle = rng.next_f64() * std::f64::consts::TAU;
    let dx = angle.cos() * px;
    let dy = angle.sin() * px;
    let w = image.width as i64;
    let h = image.height as i64;
    let steps = 9usize;
    let src = image.data.clone();
    let mut out = vec![0u8; src.len()];
    let mut acc = vec![0.0f64; src.len()];
    let mut count = vec![0u32; (w * h) as usize];
    for i in 0..steps {
        let t = i as f64 / (steps - 1) as f64 - 0.5;
        let ox = (dx * t).round() as i64;
        let oy = (dy * t).round() as i64;
        for y in 0..h {
            let sy = y - oy;
            if sy < 0 || sy >= h {
                continue;
            }
            for x in 0..w {
                let sx = x - ox;
                if sx < 0 || sx >= w {
                    continue;
                }
                let si = ((sy * w + sx) * 4) as usize;
                let oi = ((y * w + x) * 4) as usize;
                for c in 0..4 {
                    acc[oi + c] += src[si + c] as f64;
                }
                count[(y * w + x) as usize] += 1;
            }
        }
    }
    for y in 0..h {
        for x in 0..w {
            let oi = ((y * w + x) * 4) as usize;
            let n = count[(y * w + x) as usize] as f64;
            if n > 0.0 {
                // Canvas draws each copy with alpha 1/9, so an opaque centre
                // pixel is the average of the 9 samples.
                for c in 0..3 {
                    out[oi + c] = clamp_byte(acc[oi + c] / n);
                }
                out[oi + 3] = 255;
            } else {
                out[oi + 3] = 255;
            }
        }
    }
    image.data = out;
}

fn apply_noise(image: &mut RgbaImage, sigma: f64, rng: &mut Rng) {
    if sigma <= 0.4 {
        return;
    }
    for i in (0..image.data.len()).step_by(4) {
        let n = (rng.next_f64() + rng.next_f64() + rng.next_f64() - 1.5) * sigma * 1.4;
        for c in 0..3 {
            image.data[i + c] = clamp_byte(image.data[i + c] as f64 + n);
        }
    }
}

fn apply_resolution(image: &mut RgbaImage, factor: f64) {
    if factor >= 0.999 {
        return;
    }
    let w = ((image.width as f64 * factor).max(1.0)).round() as u32;
    let h = ((image.height as f64 * factor).max(1.0)).round() as u32;
    let small = resize(image, w, h);
    *image = resize(&small, image.width, image.height);
}

fn round_point(p: Pt) -> [f64; 2] {
    [p[0].round(), p[1].round()]
}

fn fixed(v: f64, digits: i32) -> f64 {
    let m = 10f64.powi(digits);
    (v * m).round() / m
}

/// Renders one tax-stamp scene.
///
/// `background` is the decoded scene photograph (WebP/PNG), `symbol` is the
/// opaque RGBA bitmap of the encoded symbol (grid-aligned, as produced by
/// `symbolgen-render`).
pub fn render_scene(
    request: &TaxStampRequest,
    background: &RgbaImage,
    symbol: &RgbaImage,
) -> Result<TaxStampResult, String> {
    let preset = preset_for(&request.difficulty);
    let mode = if request.mode == "direct" {
        "direct"
    } else {
        "label"
    };
    let mut rng = Rng::from_text(&format!(
        "{}|{}|{}|{}|{}",
        request.scene_id, request.region.id, mode, request.difficulty, request.seed
    ));
    let width = background.width;
    let height = background.height;

    let mut scene = background.clone();
    let corners = corners_of(&request.region, width as f64, height as f64);
    let region_w = (distance(corners[0], corners[1]) + distance(corners[3], corners[2])) / 2.0;
    let region_h = (distance(corners[0], corners[3]) + distance(corners[1], corners[2])) / 2.0;

    let fill_ratio = request.region.fill.unwrap_or(0.72);
    let skew = preset.skew_deg.draw(&mut rng);
    let fill_ratio_layer = 0.84f64.clamp(0.35, 0.9);
    let layer_w = ((symbol.width as f64) / fill_ratio_layer).round().max(1.0) as u32;
    let layer_h = ((symbol.height as f64) / fill_ratio_layer).round().max(1.0) as u32;
    let mut layer = RgbaImage {
        width: layer_w,
        height: layer_h,
        data: vec![0u8; (layer_w as usize) * (layer_h as usize) * 4],
    };
    let inset = ((layer_w.min(layer_h) as f64) * 0.03).round();
    if mode == "label" {
        let radius = ((layer_w.min(layer_h) as f64 * 0.05).round()).max(4.0);
        fill_rounded_rect(
            &mut layer,
            inset,
            inset,
            layer_w as f64 - inset * 2.0,
            layer_h as f64 - inset * 2.0,
            radius,
            [0xfb, 0xfa, 0xf5],
        );
    }
    let skew_rad = skew.to_radians();
    draw_rotated_layer(
        &mut layer,
        symbol,
        layer_w as f64 / 2.0,
        layer_h as f64 / 2.0,
        skew_rad,
    );

    let layer_aspect = layer_w as f64 / layer_h as f64;
    let fit_w = region_w.min(region_h * layer_aspect) * 0.94;
    let mut span_w = fit_w.min(fit_w * fill_ratio * preset.fill_scale);
    let mut span_h = span_w / layer_aspect;
    if span_h > region_h * 0.94 {
        span_h = region_h * 0.94;
        span_w = span_h * layer_aspect;
    }
    let (dest_quad, cylinder_box) = if request.region.kind == "cylinder" {
        let cx = (corners[0][0] + corners[2][0]) / 2.0;
        let cy = (corners[0][1] + corners[2][1]) / 2.0;
        let x0 = cx - span_w / 2.0;
        let x1 = cx + span_w / 2.0;
        let y0 = cy - span_h / 2.0;
        let y1 = cy + span_h / 2.0;
        (
            [[x0, y0], [x1, y0], [x1, y1], [x0, y1]],
            Some((x0, y0, x1, y1, request.region.arc.unwrap_or(1.9))),
        )
    } else {
        (
            inset_quad(&corners, span_w / region_w, span_h / region_h),
            None,
        )
    };

    let flat_shade = if mode == "label" && cylinder_box.is_none() {
        let lum = mean_luminance(background, &dest_quad);
        (lum / 205.0).clamp(0.72, 1.06)
    } else {
        1.0
    };
    let ambient = ambient_map(background);
    let dropout = preset.dropout.draw(&mut rng);
    let warped = warp_to_layer(
        &WarpOptions {
            width,
            height,
            layer: &layer,
            mode,
            quad: dest_quad,
            cylinder: cylinder_box,
            dropout,
            flat_shade,
            ambient: &ambient,
            ink_strength: INK_STRENGTH,
        },
        &mut rng,
    );

    if mode == "label" {
        composite_with_shadow(&mut scene, &warped.image, span_w, span_h);
    } else {
        composite_over(&mut scene, &warped.image);
    }

    let glare = preset.glare.draw(&mut rng);
    draw_glare(
        &mut scene,
        cylinder_box.is_some(),
        &dest_quad,
        glare,
        &mut rng,
    );
    let light = preset.light.draw(&mut rng);
    draw_uneven_light(&mut scene, light, &mut rng);

    let blur = preset.blur_px.draw(&mut rng);
    let motion = preset.motion_px.draw(&mut rng);
    let noise = preset.noise.draw(&mut rng);
    let scale = preset.scale.draw(&mut rng);

    apply_motion(&mut scene, motion, &mut rng);
    if blur > 0.05 {
        blur_rgb(&mut scene, blur);
    }
    apply_noise(&mut scene, noise, &mut rng);
    apply_resolution(&mut scene, scale);

    let printed_width =
        (distance(dest_quad[0], dest_quad[1]) + distance(dest_quad[3], dest_quad[2])) / 2.0;
    let symbol_on_screen = printed_width * (symbol.width as f64 / layer_w as f64);
    let symbol_scale = if request.symbol_scale > 0.0 {
        request.symbol_scale
    } else {
        1.0
    };
    let module_count = (symbol.width as f64 / symbol_scale).max(1.0);
    let quiet = request.quiet_modules.max(0.0);
    let module_px = symbol_on_screen / module_count;

    let mut degradations = Map::new();
    degradations.insert("skewDeg".into(), json!(fixed(skew, 2)));
    degradations.insert("dropout".into(), json!(fixed(dropout, 3)));
    degradations.insert("blurPx".into(), json!(fixed(blur, 2)));
    degradations.insert("motionPx".into(), json!(fixed(motion, 2)));
    degradations.insert("noiseSigma".into(), json!(fixed(noise, 2)));
    degradations.insert("glare".into(), json!(fixed(glare, 3)));
    degradations.insert("unevenLight".into(), json!(fixed(light, 3)));
    degradations.insert("resolutionScale".into(), json!(fixed(scale, 2)));

    let meta = json!({
        "sceneId": request.scene_id,
        "regionId": request.region.id,
        "surfaceType": request.region.kind,
        "printMode": mode,
        "difficulty": request.difficulty,
        "seed": request.seed,
        "modulePx": fixed(module_px, 2),
        "modulePxAfterResample": fixed(module_px * scale, 2),
        "symbolModules": (module_count - quiet * 2.0).max(1.0).round() as i64,
        "quietZoneModules": quiet,
        "symbolPx": [symbol.width, symbol.height],
        "printPx": [layer_w, layer_h],
        "coverage": fixed(warped.coverage, 4),
        "geometry": {
            "corners": dest_quad.iter().map(|&p| round_point(p)).collect::<Vec<_>>(),
            "symbolCorners": inset_points(&dest_quad, 0.84).iter().map(|&p| round_point(p)).collect::<Vec<_>>(),
            "regionCorners": corners.iter().map(|&p| round_point(p)).collect::<Vec<_>>(),
            "distortion": if request.region.kind == "cylinder" { "cylinder" } else { "planar" },
            "arcRadians": if request.region.kind == "cylinder" { json!(request.region.arc.unwrap_or(1.9)) } else { Value::Null },
        },
        "degradations": degradations,
    });

    Ok(TaxStampResult { image: scene, meta })
}

/// Decodes the background bytes (PNG or WebP) and symbol PNG, then renders.
pub fn render_scene_from_bytes(
    request_json: &str,
    background_bytes: &[u8],
    symbol_png: &[u8],
) -> Result<(Vec<u8>, String), String> {
    let request: TaxStampRequest =
        serde_json::from_str(request_json).map_err(|e| format!("invalid taxstamp request: {e}"))?;
    let background = decode_background(background_bytes)?;
    let symbol = decode_png(symbol_png)?;
    let result = render_scene(&request, &background, &symbol)?;
    let png = encode_png(&result.image)?;
    let meta = serde_json::to_string(&result.meta).map_err(|e| e.to_string())?;
    Ok((png, meta))
}

/// Helper used by tests: `fill_rect` wrapper kept public for callers that
/// draw their own annotation overlays.
pub fn draw_marker(image: &mut RgbaImage, x: f64, y: f64, w: f64, h: f64, color: [u8; 4]) {
    fill_rect(image, x, y, w, h, color);
}

// Re-export geometry helpers used by host code.
pub fn unit_square() -> [Pt; 4] {
    [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]
}

pub fn quad_center(corners: &[Pt; 4]) -> Pt {
    quad_point(corners, 0.5, 0.5)
}
