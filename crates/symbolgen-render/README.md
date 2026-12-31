# symbolgen-render

Bitmap, PNG and SVG renderers for [SymbolGen](https://github.com/yushulx/symbolgen) symbols.

## Features

- `render_rgba`: RGBA8 pixel buffer with configurable scale, quiet zone, colours, rotation and
  linear-symbol height.
- `render_png`: pure-Rust PNG encoding (no `libpng`, no C toolchain).
- `render_svg`: merged module paths plus built-in 5x7 bitmap HRI glyphs for linear symbologies.
- Embedded vector text face for templates and marks: Lato Regular/Bold subsets (SIL OFL 1.1)
  rasterised with `ab_glyph` (`font.rs`, `canvas.rs`), plus the built-in 5x7 bitmap glyphs used
  for HRI rectangle output; colour parsing (`parse_color`) shared by all output formats.
- 12 document/label templates rendered to RGBA/PNG (`templates`), MRZ ICAO 9303
  layout (`mrz_layout`) and logo budget checks (`logo`).
- 14 non-barcode marks: MICR E-13B/CMC-7, OMR answer sheets, calibration/quality charts, OCR
  receipts, text blocks, stamps, signatures and microtext (`marks`).
- Art QR rendering with shapes, gradients, logo overlay and scannability reports (`art_qr`).

## Usage

```rust
use symbolgen_core::{encode, SymbologyId};
use symbolgen_render::{render_png, render_svg, RenderOptions};

let symbol = encode(SymbologyId::QrCode, "HELLO")?;
let options = RenderOptions::default();
let png = render_png(&symbol, &options)?;
let svg = render_svg(&symbol, &options)?;
```

## Documentation

- [Repository](https://github.com/yushulx/symbolgen)
- [Rust API](https://github.com/yushulx/symbolgen/blob/main/docs/api/rust.md)
- [Templates](https://github.com/yushulx/symbolgen/blob/main/docs/api/templates.md)
- [Non-barcode marks](https://github.com/yushulx/symbolgen/blob/main/docs/api/marks.md)

## License

Licensed under either of MIT or Apache-2.0 at your option. See `LICENSE-MIT`, `LICENSE-APACHE` and
`NOTICE`.
