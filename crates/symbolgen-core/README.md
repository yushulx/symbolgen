# symbolgen-core

Symbology encoders and the structure-annotated `Symbol` intermediate representation behind
[SymbolGen](https://github.com/yushulx/symbolgen).

## Features

- 50 symbologies: EAN-13/8, UPC-A/E, Code 128 (auto A/B/C), Code 39, Code 93, Codabar, ITF, MSI,
  Pharmacode, Code 11, Industrial/Matrix 2 of 5, Code 32, GS1-128, GS1 Composite (`gs1-128composite`
  and `gs1composite` with EAN/UPC/DataBar linear components), PATCH Code, QR, Micro QR, GS1 QR,
  GS1 Digital Link QR, Data Matrix (square and rectangular/DMRE), GS1 Data Matrix, PDF417,
  MicroPDF417, Aztec (full/compact/rune), MaxiCode, DotCode, GS1 DotCode, RM4SCC, KIX, POSTNET,
  PLANET, OneCode and Australia Post.
- Every encoder returns the same `Symbol` IR: the module matrix, named `segments` (roles, groups,
  run/cell indices, optional text), codeword values, Reed-Solomon block layout, compactness and
  capacity information, and symbology metadata.
- Pure Rust, no C dependencies, `no_std`-friendly data tables (the crate currently uses `std` for
  error types).

## Usage

```rust
use symbolgen_core::{encode, SymbologyId};

let symbol = encode(SymbologyId::QrCode, "HELLO")?;
println!("{}x{} modules", symbol.matrix.width, symbol.matrix.height);
```

Symbologies can also be resolved from their canonical names (`SymbologyId::from_name("gs1-128")`).

## Documentation

- [Repository](https://github.com/yushulx/symbolgen)
- [Supported symbologies and constants](https://github.com/yushulx/symbolgen/blob/main/docs/api/symbologies.md)
- [Architecture](https://github.com/yushulx/symbolgen/blob/main/docs/ARCHITECTURE.md)

## License

Licensed under either of MIT or Apache-2.0 at your option. See `LICENSE-MIT`, `LICENSE-APACHE` and
`NOTICE`.
