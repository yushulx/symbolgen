//! Projective geometry helpers shared by the scene compositors.
//!
//! A 3x3 row-major matrix maps homogeneous points. Degradations that move pixels
//! (perspective, rotation, crop, downscale) are composed into one matrix, and
//! the same matrix transforms the ground-truth quads so annotations are computed
//! rather than estimated.

use serde::{Deserialize, Serialize};

pub type Pt = [f64; 2];
pub type Mat = [f64; 9];

/// Axis-aligned bounding box.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub fn mat_identity() -> Mat {
    [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]
}

pub fn multiply_h(m1: &Mat, m2: &Mat) -> Mat {
    let mut out = [0.0; 9];
    for r in 0..3 {
        for c in 0..3 {
            out[r * 3 + c] =
                m1[r * 3] * m2[c] + m1[r * 3 + 1] * m2[3 + c] + m1[r * 3 + 2] * m2[6 + c];
        }
    }
    out
}

pub fn apply_h(h: &Mat, x: f64, y: f64) -> Pt {
    let mut d = h[6] * x + h[7] * y + h[8];
    if d.abs() < 1e-12 {
        d = 1e-12;
    }
    [
        (h[0] * x + h[1] * y + h[2]) / d,
        (h[3] * x + h[4] * y + h[5]) / d,
    ]
}

/// Solves an n x n linear system with partial pivoting (Gauss-Jordan).
fn solve_linear(matrix: &[Vec<f64>], vector: &[f64]) -> Option<Vec<f64>> {
    let n = vector.len();
    let mut a: Vec<Vec<f64>> = matrix
        .iter()
        .enumerate()
        .map(|(i, row)| {
            let mut r = row.clone();
            r.push(vector[i]);
            r
        })
        .collect();
    for col in 0..n {
        let mut pivot = col;
        for row in (col + 1)..n {
            if a[row][col].abs() > a[pivot][col].abs() {
                pivot = row;
            }
        }
        if a[pivot][col].abs() < 1e-12 {
            return None;
        }
        a.swap(col, pivot);
        let divisor = a[col][col];
        for k in col..=n {
            a[col][k] /= divisor;
        }
        for r in 0..n {
            if r == col {
                continue;
            }
            let factor = a[r][col];
            if factor == 0.0 {
                continue;
            }
            for c in col..=n {
                a[r][c] -= factor * a[col][c];
            }
        }
    }
    Some(a.iter().map(|row| row[n]).collect())
}

/// Homography mapping the four `src` points onto the four `dst` points (h33 = 1).
pub fn solve_quad(src: &[Pt; 4], dst: &[Pt; 4]) -> Option<Mat> {
    let mut a: Vec<Vec<f64>> = Vec::with_capacity(8);
    let mut b: Vec<f64> = Vec::with_capacity(8);
    for i in 0..4 {
        let (x, y) = (src[i][0], src[i][1]);
        let (u, v) = (dst[i][0], dst[i][1]);
        a.push(vec![x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y]);
        b.push(u);
        a.push(vec![0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y]);
        b.push(v);
    }
    let h = solve_linear(&a, &b)?;
    Some([h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7], 1.0])
}

/// Rotates `radians` about `(cx, cy)` and then moves that point to `(tx, ty)`.
pub fn rotation_about(radians: f64, cx: f64, cy: f64, tx: f64, ty: f64) -> Mat {
    let c = radians.cos();
    let s = radians.sin();
    [
        c,
        -s,
        tx - (c * cx - s * cy),
        s,
        c,
        ty - (s * cx + c * cy),
        0.0,
        0.0,
        1.0,
    ]
}

/// Inverse of an affine matrix (projective rows are preserved).
pub fn affine_inverse(h: &Mat) -> Mat {
    let (a, b, c, d, e, f) = (h[0], h[1], h[2], h[3], h[4], h[5]);
    let det = a * e - b * d;
    if det.abs() < 1e-12 {
        return mat_identity();
    }
    [
        e / det,
        -b / det,
        (b * f - e * c) / det,
        -d / det,
        a / det,
        (d * c - a * f) / det,
        0.0,
        0.0,
        1.0,
    ]
}

pub fn polygon_area(poly: &[Pt]) -> f64 {
    if poly.len() < 3 {
        return 0.0;
    }
    let mut sum = 0.0;
    for i in 0..poly.len() {
        let a = poly[i];
        let b = poly[(i + 1) % poly.len()];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    sum.abs() / 2.0
}

/// Sutherland-Hodgman clip of a polygon against the axis-aligned box `[0, w] x [0, h]`.
pub fn clip_to_rect(points: &[Pt], w: f64, h: f64) -> Vec<Pt> {
    fn along(a: Pt, b: Pt, t: f64) -> Pt {
        let t = if t.is_finite() {
            t.clamp(0.0, 1.0)
        } else {
            0.0
        };
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }
    // Each edge: (inside test, cut point between an outside and an inside point).
    let sides: [(&dyn Fn(Pt) -> bool, &dyn Fn(Pt, Pt) -> Pt); 4] = [
        (&|p: Pt| p[0] >= 0.0, &|a: Pt, b: Pt| {
            along(a, b, a[0] / (a[0] - b[0]))
        }),
        (&|p: Pt| p[0] <= w, &|a: Pt, b: Pt| {
            along(a, b, (a[0] - w) / (a[0] - b[0]))
        }),
        (&|p: Pt| p[1] >= 0.0, &|a: Pt, b: Pt| {
            along(a, b, a[1] / (a[1] - b[1]))
        }),
        (&|p: Pt| p[1] <= h, &|a: Pt, b: Pt| {
            along(a, b, (a[1] - h) / (a[1] - b[1]))
        }),
    ];
    let mut poly = points.to_vec();
    for (inside, cut) in sides {
        let input = poly;
        poly = Vec::new();
        if input.is_empty() {
            continue;
        }
        for i in 0..input.len() {
            let cur = input[i];
            let prev = input[(i + input.len() - 1) % input.len()];
            let cur_in = inside(cur);
            let prev_in = inside(prev);
            if cur_in {
                if !prev_in {
                    poly.push(cut(prev, cur));
                }
                poly.push(cur);
            } else if prev_in {
                poly.push(cut(prev, cur));
            }
        }
    }
    poly
}

pub fn bounding_box(points: &[Pt]) -> Rect {
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for p in points {
        if p[0] < min_x {
            min_x = p[0];
        }
        if p[1] < min_y {
            min_y = p[1];
        }
        if p[0] > max_x {
            max_x = p[0];
        }
        if p[1] > max_y {
            max_y = p[1];
        }
    }
    if points.is_empty() {
        return Rect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        };
    }
    Rect {
        x: min_x,
        y: min_y,
        w: max_x - min_x,
        h: max_y - min_y,
    }
}

pub fn rectangle(x: f64, y: f64, w: f64, h: f64) -> [Pt; 4] {
    [[x, y], [x + w, y], [x + w, y + h], [x, y + h]]
}

/// Axis-aligned box a rectangle occupies once rotated by `degrees`.
pub fn rotated_extent(w: f64, h: f64, degrees: f64) -> (f64, f64) {
    if degrees == 0.0 {
        return (w, h);
    }
    let rad = degrees.to_radians();
    let c = rad.cos().abs();
    let s = rad.sin().abs();
    (w * c + h * s, w * s + h * c)
}

/// Checks that a quadrilateral remains convex and not excessively skewed.
pub fn preserves_shape(quad: &[Pt; 4]) -> bool {
    let mut edges = [[0.0; 2]; 4];
    let mut lengths = [0.0; 4];
    for i in 0..4 {
        let next = quad[(i + 1) % 4];
        edges[i] = [next[0] - quad[i][0], next[1] - quad[i][1]];
        lengths[i] = (edges[i][0] * edges[i][0] + edges[i][1] * edges[i][1]).sqrt();
    }
    if lengths.iter().any(|&l| l < 1e-9) {
        return false;
    }
    for i in 0..4 {
        let next = (i + 1) % 4;
        let sine = (edges[i][0] * edges[next][1] - edges[i][1] * edges[next][0])
            / (lengths[i] * lengths[next]);
        let ratio = lengths[i] / lengths[(i + 2) % 4];
        if !(sine >= 0.6 && (0.5..=2.0).contains(&ratio)) {
            return false;
        }
    }
    true
}

/// Point at normalized `(u, v)` inside a convex quad (bilinear).
pub fn quad_point(corners: &[Pt; 4], u: f64, v: f64) -> Pt {
    let top = [
        corners[0][0] + (corners[1][0] - corners[0][0]) * u,
        corners[0][1] + (corners[1][1] - corners[0][1]) * u,
    ];
    let bottom = [
        corners[3][0] + (corners[2][0] - corners[3][0]) * u,
        corners[3][1] + (corners[2][1] - corners[3][1]) * u,
    ];
    [
        top[0] + (bottom[0] - top[0]) * v,
        top[1] + (bottom[1] - top[1]) * v,
    ]
}

/// Insets a quad by total fractions `fx`, `fy` of its width/height (bilinear).
pub fn inset_quad(corners: &[Pt; 4], fx: f64, fy: f64) -> [Pt; 4] {
    let fx = fx.clamp(0.0, 1.0);
    let fy = fy.clamp(0.0, 1.0);
    let u0 = (1.0 - fx) / 2.0;
    let u1 = 1.0 - u0;
    let v0 = (1.0 - fy) / 2.0;
    let v1 = 1.0 - v0;
    [
        quad_point(corners, u0, v0),
        quad_point(corners, u1, v0),
        quad_point(corners, u1, v1),
        quad_point(corners, u0, v1),
    ]
}

/// Insets a quad uniformly by `factor` (0 = original, 1 = collapsed).
pub fn inset_points(corners: &[Pt; 4], factor: f64) -> [Pt; 4] {
    inset_quad(corners, factor, factor)
}
