# symbolgen

Pure-Rust cross-platform generator for barcodes, 2D codes, MRZ and machine-readable marks.

`symbolgen` is the facade crate that ties the SymbolGen workspace together:

- 60 symbologies (retail/logistics 1D, PATCH Code, QR/Micro QR, Data Matrix, PDF417, MicroPDF417,
  Aztec, MaxiCode, DotCode, GS1 Composite, rMQR, Han Xin, Grid Matrix, Mailmark, Japan Post, FIM,
  Telepen, Pharmacode Two-Track, EAN/UPC add-ons, postal codes)
- Structure-annotated `Symbol` IR (`segments`, `codewords`, Reed-Solomon blocks, module matrix)
- Structured payload profiles: GS1, AAMVA, BCBP, EMV (MPM and CPM), VIN, MRZ, Tax Stamp, vCard,
  NDEF, HIBCC, ISBT 128, UIC 918.3
- RGBA, PNG, SVG and vector PDF rendering, 12 document templates, 14 non-barcode marks, Art QR
  with scannability reports and logo budget checks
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
- [Templates and PDF](https://github.com/yushulx/symbolgen/blob/main/docs/api/templates.md)
- [Non-barcode marks](https://github.com/yushulx/symbolgen/blob/main/docs/api/marks.md)
- [Rust API](https://github.com/yushulx/symbolgen/blob/main/docs/api/rust.md)
- [Payload profiles](https://github.com/yushulx/symbolgen/blob/main/docs/api/payload-profiles.md)
- [Synthetic datasets](https://github.com/yushulx/symbolgen/blob/main/docs/api/synth.md)

## License

Licensed under either of MIT or Apache-2.0 at your option. See `LICENSE-MIT`, `LICENSE-APACHE` and
`NOTICE`.
