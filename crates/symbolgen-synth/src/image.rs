//! Deterministic raster operations shared by the scene and dataset engines.
//!
//! Every operation works on RGBA8 buffers from `symbolgen-render`, keeps the
//! alpha channel opaque, and avoids platform-dependent behaviour: resampling is
//! an explicit bilinear kernel, blur is three separable box passes, and noise
//! comes from the seeded [`Rng`].

use crate::geom::{apply_h, Mat};
use crate::rng::Rng;
use std::io::Cursor;
pub use symbolgen_render::RgbaImage;

/// Creates a solid-colour image.
pub fn solid(width: u32, height: u32, rgba: [u8; 4]) -> RgbaImage {
    let mut data = vec![0u8; (width as usize) * (height as usize) * 4];
    for px in data.chunks_exact_mut(4) {
        px.copy_from_slice(&rgba);
    }
    RgbaImage {
        width,
        height,
        data,
    }
}

#[inline]
pub fn luminance(px: &[u8]) -> f64 {
    0.2126 * px[0] as f64 + 0.7152 * px[1] as f64 + 0.0722 * px[2] as f64
}

#[inline]
fn clamp_byte(v: f64) -> u8 {
    if v <= 0.0 {
        0
    } else if v >= 255.0 {
        255
    } else {
        v.round() as u8
    }
}

fn clamp_byte_trunc(v: f64) -> u8 {
    if v <= 0.0 {
        0
    } else if v >= 255.0 {
        255
    } else {
        v as u8
    }
}

/// Encodes RGBA pixels as PNG.
pub fn encode_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity((img.width as usize) * (img.height as usize) * 2);
    {
        let mut encoder = png::Encoder::new(&mut out, img.width, img.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG header error: {e}"))?;
        writer
            .write_image_data(&img.data)
            .map_err(|e| format!("PNG encode error: {e}"))?;
    }
    Ok(out)
}

/// Decodes an 8-bit PNG into RGBA pixels.
pub fn decode_png(bytes: &[u8]) -> Result<RgbaImage, String> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("PNG header error: {e}"))?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| "PNG image dimensions are too large".to_string())?;
    let mut buf = vec![0u8; size];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("PNG decode error: {e}"))?;
    let raw = &buf[..info.buffer_size()];
    let w = info.width;
    let h = info.height;
    let count = (w as usize) * (h as usize);
    let mut data = vec![255u8; count * 4];
    match info.color_type {
        png::ColorType::Rgba => {
            if raw.len() >= count * 4 {
                data.copy_from_slice(&raw[..count * 4]);
            }
        }
        png::ColorType::Rgb => {
            for i in 0..count {
                data[i * 4] = raw[i * 3];
                data[i * 4 + 1] = raw[i * 3 + 1];
                data[i * 4 + 2] = raw[i * 3 + 2];
            }
        }
        png::ColorType::Grayscale => {
            for i in 0..count {
                let g = raw[i];
                data[i * 4] = g;
                data[i * 4 + 1] = g;
                data[i * 4 + 2] = g;
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for i in 0..count {
                let g = raw[i * 2];
                data[i * 4] = g;
                data[i * 4 + 1] = g;
                data[i * 4 + 2] = g;
                data[i * 4 + 3] = raw[i * 2 + 1];
            }
        }
        other => {
            return Err(format!("unsupported PNG colour type: {other:?}"));
        }
    }
    Ok(RgbaImage {
        width: w,
        height: h,
        data,
    })
}

/// Decodes a WebP image (lossy, lossless or extended) to RGBA pixels.
fn decode_webp(bytes: &[u8]) -> Result<RgbaImage, String> {
    use image_webp::WebPDecoder;
    let mut decoder =
        WebPDecoder::new(Cursor::new(bytes)).map_err(|e| format!("WebP header error: {e}"))?;
    let (w, h) = decoder.dimensions();
    let size = decoder
        .output_buffer_size()
        .ok_or_else(|| "WebP image dimensions are too large".to_string())?;
    let mut buf = vec![0u8; size];
    decoder
        .read_image(&mut buf)
        .map_err(|e| format!("WebP decode error: {e}"))?;
    let count = (w as usize) * (h as usize);
    let has_alpha = decoder.has_alpha();
    let mut data = vec![255u8; count * 4];
    if has_alpha {
        if buf.len() >= count * 4 {
            data.copy_from_slice(&buf[..count * 4]);
        }
    } else if buf.len() >= count * 3 {
        for i in 0..count {
            data[i * 4] = buf[i * 3];
            data[i * 4 + 1] = buf[i * 3 + 1];
            data[i * 4 + 2] = buf[i * 3 + 2];
        }
    } else {
        return Err("WebP decoder returned an unexpected buffer size".into());
    }
    Ok(RgbaImage {
        width: w,
        height: h,
        data,
    })
}

/// Decodes a PNG or WebP background image from its compressed bytes.
pub fn decode_background(bytes: &[u8]) -> Result<RgbaImage, String> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        decode_png(bytes)
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        decode_webp(bytes)
    } else {
        Err("unsupported background image format (expected PNG or WebP)".into())
    }
}

/// Bilinear sample at continuous image coordinates (pixel centres at `i + 0.5`).
pub fn sample_bilinear(img: &RgbaImage, x: f64, y: f64) -> [u8; 4] {
    let w = img.width as i64;
    let h = img.height as i64;
    if w == 0 || h == 0 {
        return [0, 0, 0, 255];
    }
    let fx = x - 0.5;
    let fy = y - 0.5;
    let x0 = fx.floor() as i64;
    let y0 = fy.floor() as i64;
    let tx = (fx - x0 as f64).clamp(0.0, 1.0);
    let ty = (fy - y0 as f64).clamp(0.0, 1.0);
    let cx = |v: i64| v.clamp(0, w - 1) as usize;
    let cy = |v: i64| v.clamp(0, h - 1) as usize;
    let x1 = cx(x0 + 1);
    let x0i = cx(x0);
    let y1 = cy(y0 + 1);
    let y0i = cy(y0);
    let idx = |xi: usize, yi: usize| (yi * w as usize + xi) * 4;
    let i00 = idx(x0i, y0i);
    let i10 = idx(x1, y0i);
    let i01 = idx(x0i, y1);
    let i11 = idx(x1, y1);
    let mut out = [0u8; 4];
    for c in 0..4 {
        let top =
            img.data[i00 + c] as f64 + (img.data[i10 + c] as f64 - img.data[i00 + c] as f64) * tx;
        let bottom =
            img.data[i01 + c] as f64 + (img.data[i11 + c] as f64 - img.data[i01 + c] as f64) * tx;
        out[c] = clamp_byte(top + (bottom - top) * ty);
    }
    out
}

/// Inverse bilinear warp matching the browser pipeline: the source edges are
/// extended into the output frame and the destination is always opaque.
pub fn warp_perspective(src: &RgbaImage, out_w: u32, out_h: u32, inverse: &Mat) -> RgbaImage {
    let mut out = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
    let sw = src.width as i64;
    let sh = src.height as i64;
    for y in 0..out_h {
        let yy = y as f64 + 0.5;
        for x in 0..out_w {
            let p = apply_h(inverse, x as f64 + 0.5, yy);
            let u = (p[0] - 0.5).clamp(0.0, (sw - 1) as f64);
            let v = (p[1] - 0.5).clamp(0.0, (sh - 1) as f64);
            let x0 = u.floor() as i64;
            let y0 = v.floor() as i64;
            let x1 = (x0 + 1).min(sw - 1);
            let y1 = (y0 + 1).min(sh - 1);
            let fx = u - x0 as f64;
            let fy = v - y0 as f64;
            let i00 = ((y0 * sw + x0) * 4) as usize;
            let i10 = ((y0 * sw + x1) * 4) as usize;
            let i01 = ((y1 * sw + x0) * 4) as usize;
            let i11 = ((y1 * sw + x1) * 4) as usize;
            let o = ((y as usize) * (out_w as usize) + x as usize) * 4;
            for c in 0..3 {
                let top = src.data[i00 + c] as f64
                    + (src.data[i10 + c] as f64 - src.data[i00 + c] as f64) * fx;
                let bottom = src.data[i01 + c] as f64
                    + (src.data[i11 + c] as f64 - src.data[i01 + c] as f64) * fx;
                out[o + c] = clamp_byte_trunc(top + (bottom - top) * fy);
            }
            out[o + 3] = 255;
        }
    }
    RgbaImage {
        width: out_w,
        height: out_h,
        data: out,
    }
}

/// Area-ish resampling to an explicit target size (bilinear kernel in both
/// directions with clamped edges). Used for downscaling datasets and for
/// placing symbol bitmaps into scenes.
pub fn resize(src: &RgbaImage, new_w: u32, new_h: u32) -> RgbaImage {
    if new_w == src.width && new_h == src.height {
        return src.clone();
    }
    let mut out = vec![0u8; (new_w as usize) * (new_h as usize) * 4];
    let sx = src.width as f64 / new_w as f64;
    let sy = src.height as f64 / new_h as f64;
    for y in 0..new_h {
        let v = (y as f64 + 0.5) * sy;
        for x in 0..new_w {
            let u = (x as f64 + 0.5) * sx;
            let p = sample_bilinear(src, u, v);
            let o = ((y as usize) * (new_w as usize) + x as usize) * 4;
            out[o..o + 4].copy_from_slice(&p);
        }
    }
    RgbaImage {
        width: new_w,
        height: new_h,
        data: out,
    }
}

/// Scales an image by a factor, matching `canvas.width * factor` rounding.
pub fn scale(img: &RgbaImage, factor: f64) -> RgbaImage {
    if factor >= 0.999 {
        return img.clone();
    }
    let w = ((img.width as f64) * factor).max(1.0).round() as u32;
    let h = ((img.height as f64) * factor).max(1.0).round() as u32;
    resize(img, w, h)
}

fn box_blur_rgb(img: &mut RgbaImage, r: i64) {
    if r < 1 {
        return;
    }
    let w = img.width as i64;
    let h = img.height as i64;
    if w == 0 || h == 0 {
        return;
    }
    let window = (r * 2 + 1) as f64;
    let copy = img.data.clone();
    // Horizontal pass.
    for y in 0..h {
        let row = (y * w) as usize * 4;
        let mut sum = [0.0f64; 3];
        for k in -r..=r {
            let sx = k.clamp(0, w - 1) as usize;
            for c in 0..3 {
                sum[c] += copy[row + sx * 4 + c] as f64;
            }
        }
        for x in 0..w {
            let o = row + x as usize * 4;
            for c in 0..3 {
                img.data[o + c] = clamp_byte_trunc(sum[c] / window);
            }
            let add = (x + r + 1).min(w - 1) as usize;
            let sub = (x - r).max(0) as usize;
            for c in 0..3 {
                sum[c] += copy[row + add * 4 + c] as f64 - copy[row + sub * 4 + c] as f64;
            }
        }
    }
    let copy = img.data.clone();
    // Vertical pass.
    for x in 0..w {
        let col = x as usize * 4;
        let mut sum = [0.0f64; 3];
        for k in -r..=r {
            let sy = k.clamp(0, h - 1) as usize;
            for c in 0..3 {
                sum[c] += copy[(sy * w as usize) * 4 + col + c] as f64;
            }
        }
        for y in 0..h {
            let o = (y as usize * w as usize) * 4 + col;
            for c in 0..3 {
                img.data[o + c] = clamp_byte_trunc(sum[c] / window);
            }
            let add = (y + r + 1).min(h - 1) as usize;
            let sub = (y - r).max(0) as usize;
            for c in 0..3 {
                sum[c] += copy[(add * w as usize) * 4 + col + c] as f64
                    - copy[(sub * w as usize) * 4 + col + c] as f64;
            }
        }
    }
}

/// Applies three separable box passes when the radius is at least 0.4 px.
pub fn blur_rgb(img: &mut RgbaImage, radius: f64) {
    if radius < 0.4 {
        return;
    }
    let r = radius.round().max(1.0) as i64;
    for _ in 0..3 {
        box_blur_rgb(img, r);
    }
}

/// Average of `length` one-pixel shifts along `angle` (black outside the frame).
pub fn motion_blur(img: &RgbaImage, length: f64, angle: f64) -> RgbaImage {
    if length < 1.0 {
        return img.clone();
    }
    let steps = (length.round() as i64).min(40).max(1);
    let dx = angle.cos();
    let dy = angle.sin();
    let w = img.width as i64;
    let h = img.height as i64;
    let mut out = vec![0u8; img.data.len()];
    let denom = (steps + 1) as f64;
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0.0f64; 3];
            for i in 0..=steps {
                let sx = (x as f64 - dx * i as f64).round() as i64;
                let sy = (y as f64 - dy * i as f64).round() as i64;
                if sx >= 0 && sx < w && sy >= 0 && sy < h {
                    let si = ((sy * w + sx) * 4) as usize;
                    for c in 0..3 {
                        acc[c] += img.data[si + c] as f64;
                    }
                }
            }
            let o = ((y * w + x) * 4) as usize;
            for c in 0..3 {
                out[o + c] = clamp_byte_trunc(acc[c] / denom);
            }
            out[o + 3] = 255;
        }
    }
    RgbaImage {
        width: img.width,
        height: img.height,
        data: out,
    }
}

/// Per-pixel contrast around mid grey.
pub fn contrast(img: &mut RgbaImage, factor: f64) {
    if factor >= 0.999 {
        return;
    }
    for i in (0..img.data.len()).step_by(4) {
        for c in 0..3 {
            let v = 128.0 + (img.data[i + c] as f64 - 128.0) * factor;
            img.data[i + c] = clamp_byte_trunc(v);
        }
    }
}

/// Linear illumination falloff multiplied over the frame.
pub fn lighting(img: &mut RgbaImage, strength: f64, rng: &mut Rng) {
    if strength <= 0.0 {
        return;
    }
    let angle = rng.next_f64() * std::f64::consts::TAU;
    let w = img.width as f64;
    let h = img.height as f64;
    let cx = w / 2.0;
    let cy = h / 2.0;
    let reach = (w * angle.cos()).abs() / 2.0 + (h * angle.sin()).abs() / 2.0;
    let dx = angle.cos() * reach;
    let dy = angle.sin() * reach;
    let x0 = cx - dx;
    let y0 = cy - dy;
    let x1 = cx + dx;
    let y1 = cy + dy;
    let vx = x1 - x0;
    let vy = y1 - y0;
    let len2 = vx * vx + vy * vy;
    let floor = (255.0 * (1.0 - strength)).round();
    for y in 0..img.height as i64 {
        for x in 0..img.width as i64 {
            let px = x as f64 + 0.5;
            let py = y as f64 + 0.5;
            let t = if len2 > 0.0 {
                (((px - x0) * vx + (py - y0) * vy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let m = 255.0 + (floor - 255.0) * t;
            let o = ((y as usize) * (w as usize) + x as usize) * 4;
            for c in 0..3 {
                img.data[o + c] = clamp_byte_trunc(img.data[o + c] as f64 * m / 255.0);
            }
        }
    }
}

/// Adds a soft specular highlight over a random spot (`lighter` composition).
pub fn glare(img: &mut RgbaImage, strength: f64, rng: &mut Rng) {
    if strength <= 0.0 {
        return;
    }
    let w = img.width as f64;
    let h = img.height as f64;
    let cx = rng.next_f64() * w;
    let cy = rng.next_f64() * h;
    let radius = (0.25 + rng.next_f64() * 0.35) * w.max(h);
    for y in 0..img.height as i64 {
        for x in 0..img.width as i64 {
            let px = x as f64 + 0.5;
            let py = y as f64 + 0.5;
            let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() / radius;
            if d >= 1.0 {
                continue;
            }
            // Piecewise linear stops: alpha = strength at 0, 0.45*strength at
            // 0.55, 0 at 1 (matching the radial gradient in the browser engine).
            let alpha = if d <= 0.55 {
                strength + (strength * 0.45 - strength) * (d / 0.55)
            } else {
                strength * 0.45 * (1.0 - (d - 0.55) / 0.45)
            };
            let o = ((y as usize) * (w as usize) + x as usize) * 4;
            for c in 0..3 {
                let v = img.data[o + c] as f64 + 255.0 * alpha;
                img.data[o + c] = clamp_byte_trunc(v);
            }
        }
    }
}

/// Adds uniform per-channel noise in `[-sigma, sigma]`.
pub fn add_noise(img: &mut RgbaImage, sigma: f64, rng: &mut Rng) {
    if sigma <= 0.0 {
        return;
    }
    for i in (0..img.data.len()).step_by(4) {
        let n = (rng.next_f64() * 2.0 - 1.0) * sigma;
        for c in 0..3 {
            img.data[i + c] = clamp_byte(img.data[i + c] as f64 + n);
        }
    }
}

/// Inverts RGB channels, leaving alpha untouched.
pub fn invert(img: &mut RgbaImage) {
    for i in (0..img.data.len()).step_by(4) {
        for c in 0..3 {
            img.data[i + c] = 255 - img.data[i + c];
        }
    }
}

/// Draws an image over `dst` with a scale and optional horizontal mirror,
/// matching `ctx.translate(canvas.width, 0); ctx.scale(-1, 1); drawImage(...)`.
pub fn blit_transformed(
    dst: &mut RgbaImage,
    src: &RgbaImage,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    flip_h: bool,
) {
    if width <= 0.0 || height <= 0.0 || src.width == 0 || src.height == 0 {
        return;
    }
    let dw = dst.width as i64;
    let dh = dst.height as i64;
    for py in 0..dh {
        for px in 0..dw {
            let cx = px as f64 + 0.5;
            let cy = py as f64 + 0.5;
            let effective_x = if flip_h { dst.width as f64 - cx } else { cx };
            let u = (effective_x - x) * src.width as f64 / width;
            let v = (cy - y) * src.height as f64 / height;
            if u < 0.0 || v < 0.0 || u >= src.width as f64 || v >= src.height as f64 {
                continue;
            }
            let p = sample_bilinear(src, u, v);
            let o = ((py * dw + px) * 4) as usize;
            if p[3] == 255 {
                dst.data[o..o + 4].copy_from_slice(&p);
            } else if p[3] > 0 {
                let a = p[3] as f64 / 255.0;
                for c in 0..3 {
                    let v = p[c] as f64 * a + dst.data[o + c] as f64 * (1.0 - a);
                    dst.data[o + c] = clamp_byte(v);
                }
                dst.data[o + 3] = 255;
            }
        }
    }
}

/// Alpha-blends a solid rectangle into an image.
pub fn fill_rect(img: &mut RgbaImage, x: f64, y: f64, w: f64, h: f64, color: [u8; 4]) {
    let x0 = x.floor().max(0.0) as i64;
    let y0 = y.floor().max(0.0) as i64;
    let x1 = (x + w).ceil().min(img.width as f64) as i64;
    let y1 = (y + h).ceil().min(img.height as f64) as i64;
    let a = color[3] as f64 / 255.0;
    for py in y0..y1 {
        for px in x0..x1 {
            // Coverage of the rectangle within this pixel.
            let cov_x = ((x + w).min(px as f64 + 1.0) - x.max(px as f64)).clamp(0.0, 1.0);
            let cov_y = ((y + h).min(py as f64 + 1.0) - y.max(py as f64)).clamp(0.0, 1.0);
            let cov = cov_x * cov_y * a;
            if cov <= 0.0 {
                continue;
            }
            let o = ((py as usize) * (img.width as usize) + px as usize) * 4;
            for c in 0..3 {
                let v = color[c] as f64 * cov + img.data[o + c] as f64 * (1.0 - cov);
                img.data[o + c] = clamp_byte(v);
            }
            img.data[o + 3] = 255;
        }
    }
}

/// Draws a symbol bitmap rotated about `(cx, cy)` into a scene. The source is
/// opaque (symbols are rendered on a paper colour), so pixels replace the scene.
pub fn draw_rotated(dst: &mut RgbaImage, src: &RgbaImage, cx: f64, cy: f64, angle_rad: f64) {
    let cos = angle_rad.cos();
    let sin = angle_rad.sin();
    let (ew, eh) = {
        let c = cos.abs();
        let s = sin.abs();
        (
            src.width as f64 * c + src.height as f64 * s,
            src.width as f64 * s + src.height as f64 * c,
        )
    };
    let half_w = src.width as f64 / 2.0;
    let half_h = src.height as f64 / 2.0;
    let x0 = (cx - ew / 2.0 - 2.0).floor().max(0.0) as i64;
    let y0 = (cy - eh / 2.0 - 2.0).floor().max(0.0) as i64;
    let x1 = (cx + ew / 2.0 + 2.0).ceil().min(dst.width as f64) as i64;
    let y1 = (cy + eh / 2.0 + 2.0).ceil().min(dst.height as f64) as i64;
    for py in y0..y1 {
        for px in x0..x1 {
            let dx = px as f64 + 0.5 - cx;
            let dy = py as f64 + 0.5 - cy;
            // Inverse rotation (screen coordinates, positive angle = clockwise).
            let lx = dx * cos + dy * sin + half_w;
            let ly = -dx * sin + dy * cos + half_h;
            if lx < 0.0 || ly < 0.0 || lx >= src.width as f64 || ly >= src.height as f64 {
                continue;
            }
            let p = sample_bilinear(src, lx, ly);
            let o = ((py as usize) * (dst.width as usize) + px as usize) * 4;
            if p[3] == 255 {
                dst.data[o..o + 4].copy_from_slice(&p);
            } else if p[3] > 0 {
                let a = p[3] as f64 / 255.0;
                for c in 0..3 {
                    let v = p[c] as f64 * a + dst.data[o + c] as f64 * (1.0 - a);
                    dst.data[o + c] = clamp_byte(v);
                }
            }
        }
    }
}

/// Bounding box of all dark (luminance < 128) pixels in an image.
pub fn dark_bounds(img: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let w = img.width as i64;
    let h = img.height as i64;
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = -1i64;
    let mut max_y = -1i64;
    for y in 0..h {
        for x in 0..w {
            let o = ((y * w + x) * 4) as usize;
            if img.data[o] < 128 {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if max_x < 0 {
        None
    } else {
        Some((
            min_x as u32,
            min_y as u32,
            (max_x + 1) as u32,
            (max_y + 1) as u32,
        ))
    }
}
