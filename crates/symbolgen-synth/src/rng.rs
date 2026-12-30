//! Deterministic pseudo-random number generation.
//!
//! The generator is a direct port of the FNV-1a seeded mulberry32 stream used by
//! the browser dataset engines, so a memorable seed string (such as `"monday"`)
//! produces the same sequence on every platform. All arithmetic is wrapping
//! 32-bit integer math, making the stream independent of the host architecture
//! and of floating-point rounding.

/// FNV-1a hash over UTF-16 code units (matching JavaScript `charCodeAt` semantics).
pub fn hash_seed(text: &str) -> u32 {
    let mut hash: u32 = 0x811c_9dc5;
    for unit in text.encode_utf16() {
        hash ^= unit as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// One stream per sample, derived from the base seed and the sample index, so
/// changing the sample count never changes sample 0.
pub fn sample_seed(base_seed: u32, index: u32) -> u32 {
    base_seed.wrapping_add((index.wrapping_add(1)).wrapping_mul(0x9e37_79b1))
}

/// Deterministic mulberry32 generator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rng {
    state: u32,
}

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self { state: seed }
    }

    pub fn from_text(text: &str) -> Self {
        Self::new(hash_seed(text))
    }

    /// Uniform float in `[0, 1)`.
    pub fn next_f64(&mut self) -> f64 {
        self.state = self.state.wrapping_add(0x6d2b_79f5);
        let mut t = self.state;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        (t ^ (t >> 14)) as f64 / 4_294_967_296.0
    }

    /// Uniform float in `[min, max]` (`min` when the range is empty).
    pub fn range(&mut self, min: f64, max: f64) -> f64 {
        if max <= min {
            return min;
        }
        min + self.next_f64() * (max - min)
    }

    /// Rounded integer in `[min, max]` (matching `Math.round`).
    pub fn int(&mut self, min: i32, max: i32) -> i32 {
        self.range(min as f64, max as f64).round() as i32
    }

    /// Index in `[0, len)` (0 when `len` is zero).
    pub fn pick_index(&mut self, len: usize) -> usize {
        if len == 0 {
            0
        } else {
            (self.next_f64() * len as f64).floor() as usize
        }
    }

    /// Picks one element from a slice.
    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.pick_index(items.len())]
    }

    /// Draws a string of `n` decimal digits.
    pub fn digits(&mut self, n: usize) -> String {
        let mut out = String::with_capacity(n);
        for _ in 0..n {
            out.push(char::from(
                b'0' + (self.next_f64() * 10.0).floor() as u8 % 10,
            ));
        }
        out
    }
}

/// Zero-pads a number to `width` digits.
pub fn pad_number(value: u32, width: usize) -> String {
    let s = value.to_string();
    if s.len() >= width {
        s
    } else {
        format!("{}{}", "0".repeat(width - s.len()), s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_is_stable_and_fnv_based() {
        assert_eq!(hash_seed("codepool"), 0x44a0_526a_u32);
        assert_eq!(hash_seed("monday"), hash_seed("monday"));
        assert_ne!(hash_seed("monday"), hash_seed("tuesday"));
    }

    #[test]
    fn mulberry32_matches_reference_sequence() {
        // Reference values produced by the JavaScript mulberry32 stream.
        let mut rng = Rng::new(0x1234_5678);
        let first: Vec<f64> = (0..4).map(|_| rng.next_f64()).collect();
        assert!((first[0] - 0.106_152_008_753_269_91).abs() < 1e-12);
        assert!((first[1] - 0.941_276_284_167_543).abs() < 1e-12);
        assert!((first[2] - 0.939_870_615_256_950_3).abs() < 1e-12);
        assert!((first[3] - 0.233_884_801_855_310_8).abs() < 1e-12);
        assert_eq!(rng.digits(6).len(), 6);
        assert!(rng.digits(6).bytes().all(|b| b.is_ascii_digit()));
    }

    #[test]
    fn sample_seed_changes_with_index() {
        let base = hash_seed("seed");
        assert_ne!(sample_seed(base, 0), sample_seed(base, 1));
        assert_eq!(sample_seed(base, 0), base.wrapping_add(0x9e37_79b1));
    }
}
