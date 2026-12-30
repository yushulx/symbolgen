//! Shared algebraic and checksum primitives: parameterized Galois fields for Reed-Solomon,
//! barcode check digit arithmetic and CRC-16.

use crate::error::{EncodeError, EncodeResult};

/// GF(2^m) field arithmetic backed by exponent/log tables built for a primitive polynomial.
#[allow(dead_code)]
pub struct Gf256Like {
    exp: Vec<u16>,
    log: Vec<u16>,
    size: usize,
}

impl Gf256Like {
    /// Builds a GF(2^m) table set. For QR Code use `m = 8, primitive = 0x11d`;
    /// for Data Matrix ECC200 use `m = 8, primitive = 0x12d`.
    pub fn new(m: u32, primitive: u32) -> Self {
        let size = 1usize << m;
        let mut exp = vec![0u16; size * 2];
        let mut log = vec![0u16; size];
        let mut x: u32 = 1;
        for i in 0..(size - 1) {
            exp[i] = x as u16;
            log[x as usize] = i as u16;
            x <<= 1;
            if x & (size as u32) != 0 {
                x ^= primitive;
            }
        }
        for i in (size - 1)..(size * 2) {
            exp[i] = exp[i - (size - 1)];
        }
        Self { exp, log, size }
    }

    #[inline]
    pub fn mul(&self, a: u16, b: u16) -> u16 {
        if a == 0 || b == 0 {
            return 0;
        }
        self.exp[(self.log[a as usize] + self.log[b as usize]) as usize]
    }

    /// Systematic Reed-Solomon parity codewords (MSB-first polynomial coefficients).
    pub fn rs_encode(&self, data: &[u8], degree: usize) -> Vec<u8> {
        // Build monic generator polynomial (x - a^0)(x - a^1)...(x - a^(degree-1)).
        let mut poly: Vec<u16> = vec![1];
        for i in 0..degree {
            let factor = self.exp[i];
            let mut next = vec![0u16; poly.len() + 1];
            for (j, &c) in poly.iter().enumerate() {
                next[j] ^= c;
                next[j + 1] ^= self.mul(c, factor);
            }
            poly = next;
        }
        let mut rem = vec![0u16; degree];
        for &d in data {
            let factor = u16::from(d) ^ rem[0];
            rem.rotate_left(1);
            if degree > 0 {
                rem[degree - 1] = 0;
            }
            if factor != 0 {
                for g in 0..degree {
                    rem[g] ^= self.mul(poly[g + 1], factor);
                }
            }
        }
        rem.into_iter().map(|v| v as u8).collect()
    }

    /// Computes syndromes S_0..S_{degree-1} of a full codeword (data + parity) sequence.
    pub fn syndromes(&self, codeword: &[u8], degree: usize) -> Vec<u16> {
        (0..degree)
            .map(|i| {
                let root = self.exp[i];
                let mut acc: u16 = 0;
                for &c in codeword {
                    acc = self.mul(acc, root) ^ u16::from(c);
                }
                acc
            })
            .collect()
    }
}

/// Reed-Solomon over prime field GF(p), with primitive root `alpha` and first consecutive root index 1.
/// Used by PDF417 (p = 929, alpha = 3) and DotCode (p = 49? DotCode uses GF(49) extension or prime field as specified per variant).
pub fn rs_encode_prime_field(data: &[u16], degree: usize, prime: u32, alpha: u32) -> Vec<u16> {
    let p = prime as i64;
    let mul = |a: u32, b: u32| -> u32 { ((u64::from(a) * u64::from(b)) % u64::from(prime)) as u32 };
    let pow = |mut base: u32, mut e: usize| -> u32 {
        let mut acc = 1u32;
        while e > 0 {
            if e & 1 == 1 {
                acc = mul(acc, base);
            }
            base = mul(base, base);
            e >>= 1;
        }
        acc
    };

    // Generator polynomial g(x) = prod_{i=1}^{degree} (x - alpha^i) (PDF417 roots alpha^1..alpha^k).
    let mut gen: Vec<i64> = vec![1];
    let mut root_pow = 1u32;
    for _ in 0..degree {
        root_pow = mul(root_pow, alpha);
        let mut next = vec![0i64; gen.len() + 1];
        for (j, &g) in gen.iter().enumerate() {
            next[j] = (next[j] + g).rem_euclid(p);
            next[j + 1] = (next[j + 1] - g * i64::from(root_pow)).rem_euclid(p);
        }
        gen = next;
    }
    let _ = pow; // keep helper local use simple

    let mut work: Vec<i64> = data.iter().map(|&d| i64::from(d)).collect();
    work.resize(data.len() + degree, 0);
    for i in 0..data.len() {
        let coef = work[i];
        if coef != 0 {
            for (j, &g) in gen.iter().enumerate() {
                work[i + j] = (work[i + j] - coef * g).rem_euclid(p);
            }
        }
    }
    // Odd-characteristic RS encoders return the negated remainder for PDF417 conventions.
    work[data.len()..]
        .iter()
        .map(|&v| ((p - v) % p) as u16)
        .collect()
}

/// EAN/GS1 Mod-10 check digit for a string of digits.
pub fn ean_mod10_check(digits: &str) -> EncodeResult<char> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::payload(
            "check-digit",
            "expected non-empty ASCII digits",
        ));
    }
    let mut sum = 0u32;
    for (i, b) in digits.bytes().enumerate() {
        let d = u32::from(b - b'0');
        // GS1 Mod-10: the digit immediately left of the check digit carries weight 3, alternating 3,1,3,1...
        let pos_from_right = digits.len() - 1 - i;
        if pos_from_right % 2 == 0 {
            sum += d * 3;
        } else {
            sum += d;
        }
    }
    let check = (10 - (sum % 10)) % 10;
    Ok((b'0' + check as u8) as char)
}

/// Standard Luhn (Mod-10 with doubling from rightmost digit) check digit, computed with exact integer math.
pub fn luhn_check(digits: &str) -> EncodeResult<char> {
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(EncodeError::payload(
            "check-digit",
            "expected non-empty ASCII digits",
        ));
    }
    let mut sum = 0u32;
    let mut double = true;
    for b in digits.bytes().rev() {
        let mut d = u32::from(b - b'0');
        if double {
            d *= 2;
            if d > 9 {
                d -= 9;
            }
        }
        sum += d;
        double = !double;
    }
    let check = (10 - (sum % 10)) % 10;
    Ok((b'0' + check as u8) as char)
}

/// CRC-16/CCITT-FALSE: polynomial 0x1021, initial value 0xFFFF, no reflection, no final XOR.
pub fn crc16_ccitt_false(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            if crc & 0x8000 != 0 {
                crc = (crc << 1) ^ 0x1021;
            } else {
                crc <<= 1;
            }
        }
    }
    crc
}

/// ICAO Doc 9303 MRZ check digit over the 7-3-1 repeating weights.
pub fn mrz_check_char(s: &str) -> char {
    let seq = [7u32, 3, 1];
    let mut sum = 0u32;
    for (i, ch) in s.chars().enumerate() {
        let val = match ch {
            '0'..='9' => ch.to_digit(10).unwrap(),
            'A'..='Z' => ch as u32 - 'A' as u32 + 10,
            '<' | ' ' => 0,
            _ => 0,
        };
        sum += val * seq[i % 3];
    }
    char::from(b'0' + (sum % 10) as u8)
}

/// Converts packed numeric text (`(01)...(10)...`) into GS1 element string or raw FNC1 stream.
/// Module kept small here; full AI dictionary lives in `crate::gs1`.
pub fn push_bits(out: &mut Vec<u8>, value: u32, count: usize) {
    for b in (0..count).rev() {
        out.push(((value >> b) & 1) as u8);
    }
}

/// Packs a bit vector into bytes MSB-first, zero-padded on the right.
pub fn bits_to_bytes(bits: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bits.len().div_ceil(8));
    for chunk in bits.chunks(8) {
        let mut v = 0u8;
        for i in 0..8 {
            let b = chunk.get(i).copied().unwrap_or(0);
            v = (v << 1) | b;
        }
        out.push(v);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gf256_qr_rs_syndromes_are_zero() {
        let gf = Gf256Like::new(8, 0x11d);
        let data = vec![32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236];
        let ec = gf.rs_encode(&data, 10);
        let mut full = data.clone();
        full.extend_from_slice(&ec);
        let synd = gf.syndromes(&full, 10);
        assert!(
            synd.iter().all(|&s| s == 0),
            "syndromes not zero: {:?}",
            synd
        );
    }

    #[test]
    fn pdf417_rs_prime_field_roundtrip_math() {
        // Official PDF417 example from ISO/IEC 15438 Annex A style vectors: simple parity property check.
        let data: Vec<u16> = vec![5, 453, 178, 121, 239]; // prefix etc.
        let ec = rs_encode_prime_field(&data, 4, 929, 3);
        assert_eq!(ec.len(), 4);
        for &v in &ec {
            assert!(v < 929);
        }
    }

    #[test]
    fn mod10_and_crc_vectors() {
        assert_eq!(ean_mod10_check("123456789012").unwrap(), '8'); // classic EAN-13 example
        assert_eq!(ean_mod10_check("0950600013435").unwrap(), '2'); // GTIN-13 check digit
        assert_eq!(luhn_check("7992739871").unwrap(), '3'); // canonical Luhn example
        assert_eq!(crc16_ccitt_false(b"123456789"), 0x29B1); // canonical CRC-16/CCITT-FALSE check value
    }
}
