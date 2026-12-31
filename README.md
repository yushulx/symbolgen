![SymbolGen — pure-Rust generator for barcodes, 2D codes, MRZ and machine-readable mark](docs/banner.svg)

# SymbolGen

SymbolGen is a pure-Rust, cross-platform generator for machine-readable marks and structured
payloads. It encodes barcodes (1D, stacked and 2D), builds and validates structured payloads
(GS1, AAMVA, BCBP, EMV, VIN, MRZ, Tax Stamp, vCard, NDEF, HIBCC, ISBT 128, UIC 918.3), renders
symbols to RGBA, PNG, SVG and raw module matrices, lays out 12 document/label templates and 14
non-barcode marks (MICR, OMR, calibration cards, receipts, stamps) and Art QR scannability
reports, and synthesizes reproducible degraded test datasets with benchmark
ground truth.

The workspace builds for Windows, Linux, macOS, Android, iOS and WebAssembly
(`wasm32-unknown-unknown`) from the same code base with no C toolchain dependencies.

**Live browser demo:** <https://yushulx.me/tools/symbolgen/> — 102 live samples rendered in the
browser by the WebAssembly build: barcodes and Dense QR, structured payloads, MRZ pages and other
document templates, receipts, stamps, calibration marks and Art QR.

## Downloads and documentation

Prebuilt SDK archives are published on [GitHub Releases](https://github.com/yushulx/symbolgen/releases)
for every `vX.Y.Z` tag. The links below always resolve to the newest release:

| Platform | SDK archive | Developer guide |
| --- | --- | --- |
| Windows x64 | [symbolgen-windows-x64.zip](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-windows-x64.zip) | [docs/platforms/windows.md](docs/platforms/windows.md) |
| Linux x86_64 | [symbolgen-linux-x64.tar.gz](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-linux-x64.tar.gz) | [docs/platforms/linux.md](docs/platforms/linux.md) |
| macOS arm64 | [symbolgen-macos-arm64.tar.gz](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-macos-arm64.tar.gz) | [docs/platforms/macos.md](docs/platforms/macos.md) |
| Android | [symbolgen-android.tar.gz](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-android.tar.gz) | [docs/platforms/android.md](docs/platforms/android.md) |
| iOS | [symbolgen-ios.tar.gz](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-ios.tar.gz) | [docs/platforms/ios.md](docs/platforms/ios.md) |
| Web / WASM | [symbolgen-web.tar.gz](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-web.tar.gz) | [docs/platforms/web.md](docs/platforms/web.md) |
| Checksums | [SHA256SUMS.txt](https://github.com/yushulx/symbolgen/releases/latest/download/SHA256SUMS.txt) | [Verification](docs/README.md#sdk-downloads) |

Documentation: [docs/README.md](docs/README.md) ·
[Supported symbols & constants](docs/api/symbologies.md) · [C ABI](docs/api/c-abi.md) ·
[Rust API](docs/api/rust.md) · [CLI](docs/api/cli.md) ·
[Payload profiles](docs/api/payload-profiles.md) · [Templates](docs/api/templates.md) ·
[Marks](docs/api/marks.md) · [Synthetic datasets](docs/api/synth.md) ·
[Architecture](docs/ARCHITECTURE.md).

## Workspace layout

| Crate | Purpose |
| --- | --- |
| `symbolgen-core` | Symbology encoders and the structure-annotated `Symbol` IR |
| `symbolgen-render` | RGBA/PNG/SVG renderers, 12 document templates, 14 non-barcode marks, Art QR, MRZ layout, logo budget, embedded vector text face (Lato, OFL) and bitmap HRI glyphs |
| `symbolgen-payload` | Structured payload profiles: GS1, AAMVA, BCBP, EMV, VIN, MRZ, Tax Stamp, vCard, NDEF, HIBCC, ISBT 128, UIC 918.3 |
| `symbolgen-synth` | Deterministic scene synthesis, degradations and benchmark datasets (`barcode-benchmark/1.0`, `mrz-benchmark/1.0`, tax-stamp scenes) |
| `symbolgen` | Facade tying core, render and payload together; `synth` feature re-exports `symbolgen-synth` |
| `symbolgen-ffi` | Stable C ABI (`symbolgen.h` with `SYMBOLGEN_SYMBOLOGY_*` constants), cdylib/staticlib |
| `symbolgen-wasm` | `wasm-bindgen` bindings (`=0.2.130`) and the browser/Node.js API in `sdks/web` |
| `symbolgen-synth-wasm` | Dedicated WebAssembly bindings for the synthetic dataset engine |
| `symbolgen-cli` | Command line tool (`encode`, `payload`, `dataset`, `template`, `mark`, `art-qr`, `symbologies`, `profiles`, `templates`, `marks`) |

## Supported symbologies

**Retail / logistics 1D**: EAN-13, EAN-8, UPC-A, UPC-E (with EAN-2/EAN-5 supplemental add-ons),
Code 128 (auto A/B/C), Code 39, Code 93, Codabar, Interleaved 2 of 5, ITF-14, MSI, Pharmacode,
Pharmacode Two-Track, Code 11, Industrial 2 of 5, Matrix 2 of 5, IATA 2 of 5, Code 32, Telepen, GS1-128,
GS1-128 Composite (CC-A, CC-B, CC-C).

**Document scanning**: TWAIN / Kodak PATCH Code (Patch 1, 2, 3, 4, 6 and T).

**Stacked / matrix 2D**: QR Code (Kanji mode and Structured Append), Micro QR Code (M1-M4),
GS1 QR Code, GS1 Digital Link QR, rMQR (ISO/IEC 23941), Data Matrix ECC200 (square and
rectangular/DMRE), GS1 Data Matrix, GS1 Digital Link Data Matrix, Han Xin Code, Grid Matrix,
PDF417 (including compact/truncated and Macro PDF417), MicroPDF417, Aztec Code (full, compact,
rune), MaxiCode, DotCode, GS1 DotCode, Royal Mail Mailmark 2D.

**Postal 4-state / customer codes**: Royal Mail RM4SCC, KIX, USPS POSTNET, PLANET, Intelligent
Mail (OneCode), Australia Post 4-State, Japan Post 4-state (Kasutama), USPS FIM A-E.

All matrix encoders implement Reed-Solomon error correction, placement and masking in Rust and are
verified against golden module matrices.

The exact identifiers for all 61 symbologies (canonical JSON/CLI names, Rust `SymbologyId`
variants and `SYMBOLGEN_SYMBOLOGY_*` C macros) are listed in
[docs/api/symbologies.md](docs/api/symbologies.md). MRZ is a structured payload profile rather than
a symbology: `build_payload("mrz", fields)` (Rust), `payload_build` (WASM), `symbolgen payload
build -p mrz` (CLI) and `symbolgen_payload_build` (C) produce ICAO 9303 TD1/TD2/TD3/MRVA/MRVB
lines; see [How to generate MRZ](docs/api/symbologies.md#how-to-generate-mrz).

## Live demos

These interactive demos on [Dynamsoft CodePool](https://www.dynamsoft.com/codepool/) run SymbolGen
locally in the browser (WebAssembly) to generate every barcode, QR code and payload:

| Demo | What it shows |
| --- | --- |
| [Barcode & QR Code Generator](https://www.dynamsoft.com/codepool/demos/barcode-qrcode-generator/) | 13 symbologies, multi-symbol grids, random payloads and Rust-synthesized stress-test datasets |
| [GS1 Barcode Generator](https://www.dynamsoft.com/codepool/demos/gs1-barcode-generator/) | GS1 DataBar, GS1-128, GS1 DataMatrix/QR, AI validation and Digital Link |
| [MRZ Generator](https://www.dynamsoft.com/codepool/demos/mrz-generator/) | ICAO 9303 TD1/TD2/TD3/MRVA/MRVB documents, check digits and `mrz-benchmark/1.0` datasets |
| [Driver License Generator](https://www.dynamsoft.com/codepool/demos/driver-license-generator/) | AAMVA v8/v9/v10 PDF417 cards across 71 jurisdictions |
| [Boarding Pass Generator](https://www.dynamsoft.com/codepool/demos/boarding-pass-generator/) | IATA BCBP barcodes on PDF417, Aztec, QR and Data Matrix |
| [EMV QR Code Generator](https://www.dynamsoft.com/codepool/demos/emv-qr-generator/) | EMVCo MPM payment payloads with CRC-16 |
| [VIN Barcode Generator](https://www.dynamsoft.com/codepool/demos/vin-barcode-generator/) | VIN validation and Code 39 / Code 128 / QR / Data Matrix labels |
| [Tax Stamp Generator](https://www.dynamsoft.com/codepool/demos/tax-stamp-generator/) | TS1, GS1, GS1 Digital Link and EU 2018/574 tax-stamp profiles plus the Rust-rendered Scene Lab |
| [vCard QR Code](https://www.dynamsoft.com/codepool/demos/vcard-qr-code/) | vCard contact QR codes with byte-capacity meter |
| [GS1 2D POS Test Lab](https://www.dynamsoft.com/codepool/demos/gs1-2d-pos-test-lab/) | EAN-13 and GS1 Digital Link QR on packaging labels |
| [Barcode Physics Lab](https://www.dynamsoft.com/codepool/demos/barcode-physics-lab/) | Three.js and Rapier scenes textured with live-generated labels |
| [Warehouse Drone Barcode Simulator](https://www.dynamsoft.com/codepool/demos/warehouse-drone-barcode-simulator/) | Shelf labels rendered onto simulated drone camera views |
| [Barcode Repair Studio](https://www.dynamsoft.com/codepool/demos/barcode-repair-studio/) | Module-level damage experiments on exact symbol matrices |
| [ADF Mailroom Sorting Simulator](https://www.dynamsoft.com/codepool/demos/adf-mailroom-sorting-simulator/) | Mailroom pages with barcodes for scanner sorting workflows |
| [Freight Dock Waybill Simulator](https://www.dynamsoft.com/codepool/demos/freight-dock-waybill-simulator/) | GS1-128 bills of lading and patch separator sheets |
| [Clinical Intake Scanner 3D](https://www.dynamsoft.com/codepool/demos/clinical-intake-scanner-3d/) | Intake forms, wristbands and specimen labels |
| [Bank Teller KYC Workbench](https://www.dynamsoft.com/codepool/demos/bank-teller-kyc-workbench/) | ID cards, checks and account documents for KYC scanning |

## Encoding

```rust
use symbolgen::{encode_with_options, render_png, EncodeOptions, SymbologyId};

let symbol = encode_with_options(
    SymbologyId::QrCode,
    "HELLO",
    &EncodeOptions { ec_level: Some("H".into()), ..Default::default() },
)?;
let png = render_png(&symbol, &Default::default())?;
```

Flat JSON requests are accepted by the facade, CLI, C ABI and WASM layers. A request carries
`symbology`, `text` and camelCase option names such as `scale`, `height`, `ecLevel`,
`paddingwidth` and `backgroundcolor`:

```json
{ "symbology": "qrcode", "text": "HELLO", "scale": 8, "paddingwidth": 4 }
```

## Templates and marks

`symbolgen-render` adds document layout on top of the encoders:

```rust
use symbolgen_render::templates::render_template;

let label = render_template("gs1_shipping_label", &serde_json::json!({
    "fields": { "sscc": "109506000000000017", "widthMm": 100, "heightMm": 150 }
}))?;
std::fs::write("label.png", label.png()?)?;   // RGBA raster page
```

- 12 templates: `bare_symbol`, `product_label`, `gs1_shipping_label`, `gs1_sunrise_2027`,
  `gs1_udi_label`, `aamva_card`, `boarding_pass_paper`, `boarding_pass_wallet`,
  `mrz_passport_page`, `mrz_id_card`, `mrz_visa`, `tax_stamp_scene_label` — see
  [docs/api/templates.md](docs/api/templates.md).
- 14 non-barcode marks: `micr`, `omr`, `checkerboard`, `dots`, `charuco`, `sfr`, `grayscale`,
  `distortion_grid`, `quality_card`, `receipt`, `text_block`, `stamp`, `signature`, `microtext` —
  see [docs/api/marks.md](docs/api/marks.md).
- Art QR rendering with shape/gradient/colour styling, logo budget validation and scannability
  reports (`symbolgen_render::art_qr`, `symbolgen::art_qr_png`, `symbolgen::art_qr_meta`).
- Logo budget checks against QR/Data Matrix error correction (`symbolgen_render::logo`) and MRZ
  ICAO 9303 layout helpers (`symbolgen_render::mrz_layout`).

## WebAssembly and JavaScript API

`crates/symbolgen-wasm` exports `encode_json`, `render_png`, `render_svg`, `render_rgba`,
`module_matrix`, the payload functions (`payload_validate`, `payload_build`, `payload_parse`,
`payload_apply_fix`, `payload_expected`, `payload_profiles`) and the batch B/C surfaces
(`template_catalog`, `template_png`, `template_meta`, `mark_catalog`, `mark_png`, `mark_meta`,
`art_qr_png`, `art_qr_meta`).

The JavaScript API recommended for new code is the native ESM wrapper in `sdks/web/`, published to
npm as the `@yushulx/symbolgen` package. It works in browsers and Node.js from the same wasm binaries:

```js
import { SymbolGen } from '@yushulx/symbolgen';

const sg = await SymbolGen.init(); // Browser: fetches symbolgen_bg.wasm; Node.js: reads it from disk
const png = sg.toPng({ symbology: 'qrcode', text: 'HELLO', scale: 8 }); // Uint8Array
const svg = sg.toSvg({ symbology: 'gs1-128', text: '(01)09501101530003(10)L0001', includetext: true });
```

Without a bundler, import `symbolgen.mjs` directly and pass `wasmUrl` to `SymbolGen.init(...)`:

```js
import { SymbolGen } from './vendor/symbolgen/symbolgen.mjs';
const sg = await SymbolGen.init({ wasmUrl: './vendor/symbolgen/symbolgen_bg.wasm' });
```

`sdks/web/` contains:

- `symbolgen.mjs` / `symbolgen.node.mjs`: **recommended** high-level ESM API for browsers and
  Node.js (`SymbolGen.init()`, `sg.encode(...)`, `sg.toPng(...)`, `sg.toSvg(...)`, `sg.toRgba(...)`,
  `sg.matrix(...)`, payload helpers, `sg.renderTemplate(...)`, `sg.renderMark(...)`,
  `sg.renderArtQr(...)`), plus `symbolgen.d.mts` TypeScript declarations.
- `symbolgen.js` + `symbolgen_bg.wasm` (+ `.d.ts` files): `wasm-bindgen --target web` ES module build
  with the low-level exports.
- `symbolgen-global.js` + `symbolgen_glue.js`: classic-script API exposing the synchronous global
  `SymbolGen` object for pages without a module loader.
- `symbolgen-synth.mjs` / `symbolgen-synth.node.mjs`: ESM dataset API (`SymbolGenSynth`) for
  browsers and Node.js; `symbolgen-synth-global.js` + `symbolgen_synth_glue.js` +
  `symbolgen_synth_bg.wasm` provide the classic `window.SymbolGenSynth` API
  (`openBarcodeSession`, `openMrzSession`, `taxStampRender`). The heavy synth module is loaded on
  demand so encoding pages keep the smaller base bundle.
- `package.json` / `README.md`: npm manifest (`browser`/`node` export conditions, `files` list,
  high-level type declarations) and package readme.

See [docs/platforms/web.md](docs/platforms/web.md) for the full API, hosting, CSP and npm publishing
notes.

Build the WebAssembly bindings and assemble the publishable npm package in `dist/npm`:

```bash
python tools/build_npm.py            # cargo build + wasm-bindgen (web + no-modules) + assemble
node tools/npm_smoke.mjs dist/npm    # optional: pack, temp-install and run the Node smoke test
cd dist/npm && npm publish --access public   # after npm login
```

`python tools/build_npm.py --skip-build` reassembles `dist/npm` from the existing `sdks/web`
artifacts. The `--target web` and `--target no-modules` bindings must use the same `--out-name` so
their import module name (`./symbolgen_bg.js` / `./symbolgen_synth_bg.js`) matches the shared wasm
binaries.

## Structured payloads

`symbolgen-payload` exposes a uniform contract for every profile:

- `build_payload(profile, fields)` -> canonical payload string.
- `validate_payload(profile, fields)` -> `{ ok, issues, normalizedFields, canonicalPayload }` where
  issues carry machine-readable codes and optional `fix` descriptors.
- `parse_payload(profile, raw)` -> structured fields plus checksum verdicts (`auto` sniffing supported).
- `apply_fix(fields, fix)` -> updated fields.
- `expected_fields(profile, fields)` -> independent ground truth for scanner test tables.

Profiles: `gs1` (element strings, AI validation, check digits, Digital Link conversion), `aamva`
(v8/v9/v10, 71 jurisdictions), `bcbp` (IATA BCBP encode/decode plus ECDSA P-256 signing and
verification), `emv` (EMVCo MPM TLV + CRC-16/CCITT-FALSE), `vin` (ISO 3779 / FMVSS 115 check digit
and analysis), `mrz` (TD1/TD2/TD3/MRVA/MRVB with check digits, composite digits, transliteration
and error injection), `taxstamp` (TS1, GS1, GS1 Digital Link, EU unit/aggregated, raw), `vcard`
(2.1/3.0/4.0 with escaping, folding and parsing), `ndef` (NFC NDEF messages), `hibcc`,
`isbt128` and `uic9183` (UIC 918.3 rail tickets). GS1 Digital Link parsing additionally
decomposes qualifiers, query elements and non-GS1 attributes.

```rust
use symbolgen::payload::build_payload;
let mrz = build_payload("mrz", &serde_json::json!({
    "format": "td3", "issuingState": "UTO", "surname": "ERIKSSON",
    "givenNames": "ANNA MARIA", "documentNumber": "L898902C3",
    "nationality": "UTO", "birthDate": "740812", "sex": "F",
    "expiryDate": "120415", "optionalData": "ZE184226B"
}))?;
```

See [docs/api/payload-profiles.md](docs/api/payload-profiles.md) for every field, and
[How to generate MRZ](docs/api/symbologies.md#how-to-generate-mrz) for Rust, CLI, JS and C
examples.

## Synthetic datasets

`symbolgen-synth` produces deterministic degraded test images with computed ground truth and
benchmark-ready archives:

```rust
use symbolgen_synth::barcode::{preset_degradations, BarcodeDataset, BarcodeSpec};

let (symbols, difficulty, ranges) = preset_degradations("mixed").unwrap();
let mut dataset = BarcodeDataset::new(BarcodeSpec {
    seed: "monday".into(),
    samples: 4,
    symbols,
    difficulty,
    degradations: ranges,
    ..Default::default()
});
let annotation = dataset.annotations_value()?; // barcode-benchmark/1.0 schema
let zip = dataset.build_zip()?;                // STORE archive: PNGs + annotations.json
```

```bash
symbolgen dataset barcode --seed monday --samples 4 --preset mixed --zip barcode-stress.zip
```

The same engine is exposed through `window.SymbolGenSynth` in WebAssembly (barcode datasets,
two-phase MRZ datasets in the `mrz-benchmark/1.0` schema, and tax-stamp scene renders). See
[docs/api/synth.md](docs/api/synth.md) for the request fields, schemas, presets and APIs.

## CLI

```bash
cargo run -p symbolgen-cli -- encode -s qrcode -t HELLO -f svg
cargo run -p symbolgen-cli -- encode -s code128 -t ABC123 --options '{"height":12}' -f png -o out.png
cargo run -p symbolgen-cli -- payload build -p vin --fields '{"wmi":"1HG","vds":"CM826","year":"2003","plant":"A","serial":"004352"}'
cargo run -p symbolgen-cli -- payload validate -p gs1 --fields '{"gtin":"09506000134352","lot":"L2601A"}'
cargo run -p symbolgen-cli -- dataset barcode --seed monday --samples 4 --preset mixed --zip barcode-stress.zip
cargo run -p symbolgen-cli -- template gs1_shipping_label --request '{"fields":{"sscc":"109506000000000017"}}' -f png -o label.png
cargo run -p symbolgen-cli -- mark omr --request '{"fields":{"questions":20}}' -f png -o omr.png
cargo run -p symbolgen-cli -- art-qr --request '{"text":"https://example.com"}' -f png -o art.png
```

## C ABI

`symbolgen-ffi` builds `symbolgen.dll` / `libsymbolgen.so` / `libsymbolgen.dylib` and a static
library. `crates/symbolgen-ffi/include/symbolgen.h` is generated by `build.rs` via cbindgen and
declares the JSON-in/C-string-out API, `SymbolGenBuffer`/`SymbolGenRgba` binary outputs and the
matching free functions. Every entry point catches panics and reports errors through
`symbolgen_last_error()`.

## Testing

```bash
cargo test --workspace
```

Golden fixtures compare encoders pixel-for-pixel against reference module matrices for Data Matrix,
Data Matrix rectangular, Aztec, Micro QR, MicroPDF417, GS1-128 Composite, DotCode, MaxiCode,
DataBar and extra 1D symbologies, plus rMQR, Han Xin, Grid Matrix, Mailmark, PDF417
truncated/macro and QR Kanji/Structured Append vectors. Payload profiles have unit and
round-trip tests, templates/marks/art QR have render and metadata tests, and `symbolgen-synth`
has determinism and schema tests for barcode, MRZ and tax-stamp scenes.

## Licence and acknowledgements

SymbolGen is dual-licensed under MIT OR Apache-2.0. Encoder behaviour and tables were developed
with reference to the MIT-licensed Barcode Writer in Pure PostScript / bwip-js project; see
`NOTICE` and `LICENSES/BWIPP-MIT.txt`.
