# symbolgen

Pure-Rust cross-platform generator for barcodes, 2D codes, MRZ and machine-readable marks.

`symbolgen` is the facade crate that ties the SymbolGen workspace together:

- 50 symbologies (retail/logistics 1D, PATCH Code, QR/Micro QR, Data Matrix, PDF417, MicroPDF417,
  Aztec, MaxiCode, DotCode, GS1 Composite, postal codes)
- Structure-annotated `Symbol` IR (`segments`, `codewords`, Reed-Solomon blocks, module matrix)
- Structured payload profiles: GS1, AAMVA, BCBP, EMV (MPM and CPM), VIN, MRZ, Tax Stamp, vCard
- RGBA, PNG and SVG rendering with built-in HRI glyphs
- Optional `synth` feature: deterministic degraded datasets and scene synthesis
  (`symbolgen-synth`)

The workspace builds for Windows, Linux, macOS, Android, iOS and WebAssembly from the same code
base with no C toolchain dependencies.

## Installation

```toml
[dependencies]
symbolgen = "0.2"
# Optional: deterministic dataset and scene synthesis
# symbolgen = { version = "0.2", features = ["synth"] }
```

## Quick start

```rust
use symbolgen::{encode_with_options, render_png, EncodeOptions, SymbologyId};

let symbol = encode_with_options(
    SymbologyId::QrCode,
    "HELLO",
    &EncodeOptions { ec_level: Some("H".into()), ..Default::default() },
)?;
let png = render_png(&symbol, &Default::default())?;

let payload = symbolgen::payload::build_payload("emv", &serde_json::json!({
    "pointOfInitiation": "12",
    "amount": "12.50",
    "currency": "840",
    "country": "US",
    "merchantName": "DEMO STORE",
    "merchantCity": "NEW YORK",
    "guid": "A0000000031010"
}))?;
```

Flat JSON requests are also accepted (`symbolgen::encode_request_json`) and shared with the CLI,
C ABI and WebAssembly layers.

## Documentation

- [Repository and full documentation](https://github.com/yushulx/symbolgen)
- [Supported symbologies](https://github.com/yushulx/symbolgen/blob/main/docs/api/symbologies.md)
- [Rust API](https://github.com/yushulx/symbolgen/blob/main/docs/api/rust.md)
- [Payload profiles](https://github.com/yushulx/symbolgen/blob/main/docs/api/payload-profiles.md)
- [Synthetic datasets](https://github.com/yushulx/symbolgen/blob/main/docs/api/synth.md)

## License

Licensed under either of MIT or Apache-2.0 at your option. See `LICENSE-MIT`, `LICENSE-APACHE` and
`NOTICE`.
