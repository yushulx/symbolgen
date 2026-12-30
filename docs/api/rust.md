# Rust API reference

The `symbolgen` crate is the facade that combines the encoding core (`symbolgen-core`), the
renderers (`symbolgen-render`) and the payload profiles (`symbolgen-payload`).

```toml
[dependencies]
symbolgen = { path = "../rust-generator/crates/symbolgen" }
# or, once published:
# symbolgen = "0.1"
```

## Quick start

```rust
use symbolgen::{
    encode_with_options, module_matrix, render_png, render_svg, EncodeOptions, RenderOptions,
    SymbologyId,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Default options.
    let symbol = symbolgen::encode(SymbologyId::QrCode, "HELLO")?;

    // Explicit options (Rust fields are snake_case; JSON option names are camelCase).
    let symbol = encode_with_options(
        SymbologyId::QrCode,
        "HELLO",
        &EncodeOptions { ec_level: Some("H".into()), ..Default::default() },
    )?;

    let render = RenderOptions { scale: Some(8.0), ..Default::default() };
    let png: Vec<u8> = render_png(&symbol, &render)?;
    let svg: String = render_svg(&symbol, &render);
    let matrix = module_matrix(&symbol); // { width, height, modules } core module matrix
    std::fs::write("hello.png", &png)?;
    println!(
        "{}x{} modules, {} PNG bytes, {} SVG bytes",
        matrix.width,
        matrix.height,
        png.len(),
        svg.len()
    );
    Ok(())
}
```

## Symbology identifiers

`SymbologyId` is a Serde enum with lowercase names for the 60 supported symbologies:
`QrCode`, `Gs1QrCode`, `Gs1QrDigitalLink`, `MicroQrCode`, `DataMatrix`, `Gs1DataMatrix`,
`Gs1DmDigitalLink`, `DataMatrixRectangular`, `Pdf417`, `MicroPdf417`, `Aztec`, `MaxiCode`,
`DotCode`, `Gs1DotCode`, `Ean13`, `Ean8`, `UpcA`, `UpcE`, `Code128`, `Code128A`, `Code128B`,
`Code128C`, `Gs1_128`, `Gs1_128Composite`, `Code39`, `Code93`, `Codabar`, `Interleaved2Of5`,
`Itf14`, `Msi`, `Pharmacode`, `DataBarOmni`, `DataBarTruncated`, `DataBarStacked`,
`DataBarStackedOmni`, `DataBarLimited`, `DataBarExpanded`, `DataBarExpandedStacked`, `RoyalMail`,
`Code11`, `Industrial2Of5`, `Matrix2Of5`, `Code32`, `Postnet`, `Planet`, `OneCode`, `Kix`,
`AusPost`, `Patch`, `Rmqr`, `HanXin`, `GridMatrix`, `Mailmark`, `JapanPost`, `Fim`, `Telepen`,
`PharmacodeTwoTrack`, `Ean2`, `Ean5`. `SYMBOLOGY_NAMES` (also re-exported by the facade) lists
all 60 canonical names in catalog order.

Resolve a string name with `symbolgen::resolve_symbology("gs1-128composite")` or
`SymbologyId::from_name("datamatrixrectangular")`. The canonical name, Rust variant, C
macro and category for every symbology are listed together in
[symbologies.md](symbologies.md#symbology-constants). MRZ is a payload profile (`mrz`), not a
symbology; see [How to generate MRZ](symbologies.md#how-to-generate-mrz).

### Synthetic datasets

Enable the `synth` feature to access the deterministic dataset engine through the facade
(`symbolgen::synth`), or depend on the `symbolgen-synth` crate directly:

```toml
symbolgen = { path = "crates/symbolgen", features = ["synth"] }
```

```rust
use symbolgen::synth::barcode::{preset_degradations, BarcodeDataset, BarcodeSpec};

let (symbols, difficulty, ranges) = preset_degradations("mixed").unwrap();
let mut ds = BarcodeDataset::new(BarcodeSpec {
    seed: "monday".into(), samples: 2, symbols, difficulty,
    degradations: ranges, ..Default::default()
});
let png = ds.sample_png(0)?;
let annotation = ds.annotations_value()?;
let zip = ds.build_zip()?;
```

MRZ datasets (`symbolgen_synth::mrz::MrzDataset`) and tax-stamp scenes
(`symbolgen_synth::taxstamp::render_scene`) follow the same determinism contract; see
[synth.md](synth.md).

## Encoding and rendering functions

| Function | Description |
| --- | --- |
| `encode(symbology, text) -> EncodeResult<Symbol>` | Encode with default options. |
| `encode_with_options(symbology, text, &EncodeOptions) -> EncodeResult<Symbol>` | Encode with explicit options. |
| `render_rgba(&Symbol, &RenderOptions) -> RgbaImage` | Render to `{ width, height, data: Vec<u8> }` (RGBA8). |
| `render_png(&Symbol, &RenderOptions) -> EncodeResult<Vec<u8>>` | Render to PNG bytes (RGB/RGBA, opaque white background by default). |
| `render_svg(&Symbol, &RenderOptions) -> String` | Render to an SVG document (merged module paths, built-in HRI glyphs). |
| `module_matrix(&Symbol) -> ModuleMatrix` | Core module matrix `{ width, height, modules }`; linear symbols produce a single-row matrix. |
| `resolve_symbology(name) -> Result<SymbologyId, String>` | Resolve a symbology name. |
| `parse_encode_request(&Value) -> Result<(SymbologyId, String, EncodeOptions), String>` | Split a flat JSON request into symbology, text and options. |
| `encode_request_value / encode_request_json` | Encode from a JSON `Value` or string. |
| `render_request_rgba / render_request_png / render_request_svg` | Encode and render from a flat JSON request string. |
| `module_matrix_json(&str) -> Result<ModuleMatrix, String>` | Core module matrix from a flat JSON request. |
| `template_png / template_pdf / template_meta` | Render a document template from a JSON request string (see [templates.md](templates.md)). |
| `template_catalog / template_catalog_json` | Template ids and descriptions. |
| `mark_png / mark_pdf / mark_meta` | Render a non-barcode mark from a JSON request string (see [marks.md](marks.md)). |
| `mark_catalog / mark_catalog_json` | Mark ids and descriptions. |
| `art_qr_png / art_qr_meta` | Render a stylised art QR and return its scannability report JSON (`render_art_qr`, `render_art_qr_json`, `render_art_qr_with_logo` and `ArtQrOptions` are re-exported as well). |
| `render_template / render_mark` | Direct Rust entry points returning `TemplateOutput` / `MarkOutput` (RGBA image, `pdf` bytes, `meta` JSON, `png()` helper). |

`EncodeResult<T>` is `Result<T, EncodeError>`. `EncodeError` implements `Display` and
`std::error::Error` and distinguishes empty input, invalid length, invalid character, invalid
parameter and unsupported options.

## `EncodeOptions`

`EncodeOptions` implements `Default`, `Serialize` and `Deserialize` with camelCase JSON names.
Unknown JSON fields are ignored. The most used fields:

| Field | JSON key(s) | Purpose |
| --- | --- | --- |
| `ec_level` | `ecLevel` | QR/Micro QR letter (`L`/`M`/`Q`/`H`), PDF417/MicroPDF417 numeric level `0..8`, Aztec percentage `5..95`. Accepts string or number. |
| `version` | `version` | QR version `1..40`; Data Matrix size (`"16x16"`); rMQR size name (`"R11x27"`) or index `1..32`; Han Xin `1..84`; Grid Matrix `1..13`; Mailmark `7`/`9`/`29` or `24x24`/`32x32`/`16x48`. |
| `mask` | `mask` | QR mask `0..7`; Han Xin mask `0..3`. |
| `format` | `format` | Data Matrix `square`/`rectangle`; Aztec `full`/`compact`/`rune`. |
| `mode` | `mode` | QR mode (`auto`, `numeric`, `alphanumeric`, `byte`, `kanji`) or MaxiCode mode `2..6`; Telepen `compressed`/`numeric`. |
| `addon` | `addon` | EAN-2 or EAN-5 supplemental add-on appended to `ean13`, `ean8`, `upca` or `upce` (the `addon` segment is added to the symbol and HRI as `base+addon`). |
| `truncated` | `truncated` | PDF417 compact (truncated) symbol without right row indicators and with single-module stops. |
| `macro_segment_index`, `macro_file_id`, `macro_last`, `macro_segment_count` | `macroSegmentIndex`, `macroFileId`, `macroLast`, `macroSegmentCount` | Macro PDF417 control block (928/923/922 codewords); `macroSegmentCount` is only valid with `macroLast`. |
| `structured_append` | `structuredAppend` | QR Structured Append header `{ "index": 0, "total": 2, "parity": 90 }`; use `structured_append_parity(&[&str])` to compute XOR parity. Cannot be combined with GS1/FNC1 mode. |
| `max_auto_byte_version` | `maxAutoByteVersion` | Upper bound for automatic QR version selection. |
| `columns`, `rows` | `columns`, `rows` | Fixed dimensions for PDF417, DotCode, Data Matrix, stacked variants. |
| `row_mult` | `rowMult` | PDF417 row height multiplier. |
| `include_check`, `validate_check`, `check_type` | `includeCheck`, `validateCheck`, `checkType` | Optional check digits for MSI, Code 39, Codabar, ITF and friends. |
| `segments_per_row` | `segmentsPerRow` | DataBar Expanded Stacked segment count. |
| `mode_maxi`, `sam`, `legacyencoder` | `modeMaxi`, `sam`, `legacyencoder` | MaxiCode mode and structured append. |
| `ratio`, `fast`, `dotty` | `ratio`, `fast`, `dotty` | DotCode aspect ratio, mask search and dot rendering. |
| `parse`, `parsefnc` | `parse`, `parsefnc` | Enable `^` escapes / `^FNC1` parsing in the input text. |
| `ecaddchars`, `readerinit`, `layers` | same | Aztec additional error correction codewords, reader initialisation and layer count. |
| `dmre` | `dmre` | Enable Data Matrix DMRE rectangular sizes. |
| `cc_version`, `cc_columns` | `ccVersion`, `ccColumns` | GS1-128 Composite component version (`a`/`b`/`c`) and columns. |
| `height` | `height` | Linear bar height in millimetres (also the linear row of GS1-128 Composite). |

## `RenderOptions`

| Field | JSON key(s) | Default / notes |
| --- | --- | --- |
| `scale` | `scale` | `2.0` module multiplier. |
| `scale_x`, `scale_y` | `scaleX`, `scaleY` | Optional axis overrides. |
| `height` | `height` | Bar height in millimetres for linear symbols. |
| `width` | `width` | Maximum width in millimetres; shrinks the module scale to fit. |
| `includetext`, `textsize`, `textxalign`, `textyoffset`, `alttext` | same (`includeText` accepted) | HRI text below the symbol. |
| `padding`, `paddingwidth`, `paddingheight`, `paddingtop`, `paddingbottom`, `paddingleft`, `paddingright` | same | Extra padding in module units before scaling. |
| `barcolor`, `backgroundcolor` | same | Hex or CSS colour names. Default foreground black, background opaque white. |
| `rotate` | `rotate` | `N` (0°), `R` (90° clockwise), `L` (90° counter-clockwise), `I` (180°). |
| `row_mult` | `rowMult` | PDF417 row height multiplier. |
| `quiet_zone` | `quietZone` | Override the symbology default quiet zone in modules. |

## `Symbol` intermediate representation

Every encoder returns a `Symbol`:

```rust
pub struct Symbol {
    pub symbology: SymbologyId,
    pub geometry: Geometry,
    pub segments: Vec<Segment>,
    pub codewords: Option<CodewordInfo>,
    pub meta: SymbolMeta,
}
```

- `Geometry`: `Linear { runs, bar_heights }`, `LinearVariable { widths, bar_heights_in, bar_baselines_in, height_in }`,
  `Matrix { width, height, dark }` or `HexGrid { cells, rings, cols, rows }`.
- `Segment`: `id`, `label`, `role` (`SegmentRole`: `quiet_zone`, `start`, `stop`, `guard`, `data`,
  `check_digit`, `finder`, `separator`, `timing`, `alignment`, `dark_module`, `format_info`,
  `version_info`, `row_indicator`, `payload_codeword`, `pad_codeword`, `ec_codeword`, `custom`),
  `group` (`function`, `header`, `data`, `error_correction`), `runs` and `cells`.
- `CodewordInfo`: interleaved `codewords`, `data_codewords`, `payload_codewords`,
  `pad_codewords`, `ec_codewords`, `parity_start`, `num_blocks`, per-block `blocks`
  (`index`, `data_len`, `ec_len`, `data_start`, `ec_start`), `placement` and `repair_budget`
  (`floor(k / 2)`).
- `SymbolMeta`: `symbology`, optional `version`, `ec_level`, `mask`, `rows`, `columns`, `eci`,
  `symbology_identifier` (AIM identifier such as `]Q1` or `]C1`), `hri`, `quiet_zone`.
- `Symbol::core_matrix()` returns `(width, height, Vec<u8>)` without quiet zone. Linear symbols
  rasterise to a one-row matrix; hex grids rasterise onto lattice cells.

## Payload API

The payload profiles are re-exported as `symbolgen::payload`:

```rust
use symbolgen::payload;
use serde_json::json;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let fields = json!({ "wmi": "1HG", "vds": "CM826", "year": "2003", "plant": "A", "serial": "004352" });
    let vin = payload::build_payload("vin", &fields)?;              // "1HGCM82633A004352"
    let report = payload::validate_payload("vin", &json!({ "vin": "1HGCM82643A004352" }));
    let parsed = payload::parse_payload("auto", &vin);
    let expected = payload::expected_fields("vin", &json!({ "vin": vin }));
    let profiles = payload::list_profiles();
    println!("{vin} {report} {parsed} {expected} {profiles}");
    Ok(())
}
```

| Function | Returns |
| --- | --- |
| `build_payload(profile, &fields) -> Result<String, String>` | Canonical payload text (profile accepted: `gs1`, `gs1dl`, `aamva`, `bcbp`, `emv`, `vin`, `mrz`, `taxstamp`, `vcard`, `ndef`, `hibcc`, `isbt128`, `uic9183`). |
| `validate_payload(profile, &fields) -> Value` | `{ ok, issues[], normalizedFields, canonicalPayload }` plus profile-specific extras such as `analysis` (VIN) or `checkDigits` (MRZ). |
| `parse_payload(profile, raw) -> Value` | Parsed fields and checksum verdicts. `profile` may be `"auto"`. |
| `apply_fix(&fields, &fix) -> Value` | Updated fields after a `replaceValue`, `setVin` or `setField` fix descriptor. |
| `expected_fields(profile, &fields) -> Value` | Independent ground truth for scanner test tables. |
| `list_profiles() -> Value` | Profile metadata with descriptions and suggested symbologies. |

Field names and examples for every profile are documented in
[Payload profiles](payload-profiles.md). Batch C adds `ndef` (NFC NDEF messages), `hibcc`,
`isbt128` and `uic9183` (UIC 918.3 rail tickets), plus advanced GS1 Digital Link decomposition
(`gs1::parse_digital_link_uri`, the `digitalLink` object of `gs1::parse`) and `Art QR`
(`symbolgen_render::art_qr`).

## Templates, marks, PDF and art QR

```rust
use symbolgen_render::templates::render_template;
use symbolgen_render::marks::render_mark;
use symbolgen_render::art_qr::{render_art_qr, ArtQrOptions};

let label = render_template("gs1_shipping_label", &serde_json::json!({
    "fields": { "sscc": "109506000000000017" }
}))?;
std::fs::write("label.png", label.png()?)?;
std::fs::write("label.pdf", &label.pdf)?;             // vector PDF 1.4

let sheet = render_mark("omr", &serde_json::json!({ "fields": { "questions": 12 } }))?;
let art = render_art_qr("https://example.com", &ArtQrOptions::default())?;
assert_eq!(art.report["scannable"], true);             // contrast / quiet-zone / logo verdicts

// Or use the facade JSON helpers shared with C, WASM and CLI:
let png = symbolgen::template_png("bare_symbol", r#"{"fields":{"symbology":"qrcode","text":"HELLO"}}"#)?;
let meta = symbolgen::art_qr_meta(r#"{"text":"https://example.com"}"#)?;
```

- `template_catalog()` / `mark_catalog()` return `Value::Array` entries
  `{ id, description }`; `TEMPLATE_NAMES` / `MARK_NAMES` hold the same ids.
- `render_template_with_logo(name, request, Some(&RgbaImage))` overlays a logo on `bare_symbol`
  after checking the QR/Data Matrix error-correction budget (`logo::evaluate_logo_budget`), and
  `render_art_qr_with_logo(text, &ArtQrOptions, Some(&logo))` does the same for art QR.
- `mrz_layout` exposes the ICAO 9303 pitch/line-height constants and MRZ band helpers;
  `canvas::Canvas` and `pdf::PdfDocument` are the underlying drawing primitives.
- See [templates.md](templates.md) and [marks.md](marks.md) for the full catalogs.
