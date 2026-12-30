//! `symbolgen-synth` — deterministic synthesis of degraded symbol datasets.
//!
//! The crate turns encoded symbols and background artwork into reproducible
//! test images that carry computed ground truth: perspective/rotation/crop
//! geometry, printing artifacts, camera effects,
//! benchmark-ready ZIP archives. Every random draw comes from a seeded
//! mulberry32 stream, and every geometry transform is applied to the
//! annotation quads with the same matrix that moved the pixels.

pub mod barcode;
pub mod geom;
pub mod image;
pub mod mrz;
pub mod rng;
pub mod taxstamp;
pub mod zip;

pub use image::{decode_background, decode_png, encode_png};
pub use rng::{hash_seed, sample_seed, Rng};
pub use symbolgen_render::RgbaImage;
pub use zip::{build_zip, ZipEntry};
