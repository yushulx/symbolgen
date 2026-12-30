# symbolgen-synth

Pure-Rust deterministic synthesis of degraded symbol datasets and scene renders for
[SymbolGen](https://github.com/yushulx/symbolgen).

## Features

- **Barcode datasets** (`barcode-benchmark/1.0`): places one or more encoded symbols on background
  artwork, applies print/camera degradations (blur, motion blur, noise, lighting, glare, perspective,
  rotation, crop, occlusion, resolution scale) and records ground truth (payloads, formats, visibility,
  transformed corner quads).
- **MRZ datasets** (`mrz-benchmark/1.0`): generates MRZ identities (TD1/TD2/TD3/MRVA/MRVB), renders
  the capture pipeline over a host-rendered RGBA page and records MRZ/doc quads and fields.
- **Tax-stamp scenes**: planar or cylindrical label scenes rendered from a request JSON, background
  image bytes and a symbol PNG.
- Deterministic seeded RNG (FNV-1a + mulberry32); identical requests produce identical pixels,
  annotations and STORE-only ZIP archives with fixed timestamps.

## Usage

```rust
use symbolgen_synth::barcode::BarcodeDataset;

let mut dataset = BarcodeDataset::from_json(r#"{
    "seed": "monday", "samples": 4, "symbols": 2, "symbology": "mixed", "difficulty": true
}"#)?;
let png = dataset.sample_png(0)?;
let meta = dataset.sample_meta_json(0)?;
let annotations = dataset.annotations_json()?;
let zip = dataset.build_zip()?;
```

## Documentation

- [Repository](https://github.com/yushulx/symbolgen)
- [Synthetic datasets](https://github.com/yushulx/symbolgen/blob/main/docs/api/synth.md)

## License

Licensed under either of MIT or Apache-2.0 at your option. See `LICENSE-MIT`, `LICENSE-APACHE` and
`NOTICE`.
