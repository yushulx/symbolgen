# Document templates and PDF export

SymbolGen ships 12 built-in document and label templates in `symbolgen-render` (re-exported by
the `symbolgen` facade). Each template takes one JSON request and produces three outputs from the
same layout:

1. **RGBA raster page** (PNG via `png()`), drawn with a self-authored 5x7 bitmap font so no
   third-party font licence is required.
2. **Vector PDF 1.4 document** (`pdf`), using the standard PDF Type 1 fonts (Helvetica /
   Helvetica-Bold / Courier) for text and vector rectangles for barcodes, frames and bars.
3. **Metadata JSON** (`meta`): physical page size, raster size and template-specific fields
   (barcodes, check digits, sample notices).

Templates never issue live credentials or real IDs: identity, travel and tax-stamp templates carry
`SPECIMEN`, `TEST ONLY` or `NOT VALID` notices by design. `tax_stamp_scene_label` always stamps
`TEST ONLY - NOT A VALID TAX STAMP` and `SPECIMEN`.

## API matrix

| Operation | Rust (`symbolgen` facade) | C ABI | WebAssembly | CLI |
| --- | --- | --- | --- | --- |
| Catalog | `template_catalog()` / `template_catalog_json()` | `symbolgen_template_catalog()` | `template_catalog()` | `symbolgen templates` |
| PNG | `template_png(name, request_json)` | `symbolgen_template_png(tpl, req, &buf)` | `template_png(tpl, req)` | `symbolgen template <name> -f png` |
| PDF | `template_pdf(name, request_json)` | `symbolgen_template_pdf(tpl, req, &buf)` | `template_pdf(tpl, req)` | `symbolgen template <name> -f pdf` |
| Metadata | `template_meta(name, request_json)` | `symbolgen_template_meta(tpl, req)` | `template_meta(tpl, req)` | `symbolgen template <name> -f json` |
| Direct Rust | `render_template(name, &Value)` / `render_template_json(name, json)` | — | — | — |

Android Java: `SymbolGen.templateCatalog()`, `templatePng()`, `templatePdf()`, `templateMeta()`
(JNI bridge). Browser high-level wrappers: `SymbolGen.renderTemplate(template, request)` (classic
global) and `sg.renderTemplate(template, request)` (ESM) returning `{ ...meta, png, pdf }`.

### Request shape

```json
{
  "dpi": 300,
  "fields": {
    "symbology": "qrcode",
    "text": "HELLO"
  }
}
```

- `fields` holds the template inputs; if `fields` is omitted, the whole request object is treated
  as fields.
- `dpi` (default `300`) controls raster resolution only; the vector PDF keeps physical mm sizes.
- Output metadata from the JSON helpers:
  `{ template, width, height, widthMm, heightMm, dpi, meta }` where `width`/`height` are pixels.

### Rust examples

```rust
use symbolgen_render::templates::{render_template, render_template_with_logo};
use symbolgen_render::logo::evaluate_logo_budget;

let out = render_template("gs1_shipping_label", &serde_json::json!({
    "fields": { "sscc": "109506000000000017", "widthMm": 100, "heightMm": 150 }
}))?;
std::fs::write("label.png", out.png()?)?;       // raster page
std::fs::write("label.pdf", &out.pdf)?;        // vector PDF
println!("{}", out.meta);                       // HRI, SSCC, dimensions

// Logos are validated against the symbol's error-correction budget before drawing.
let out = render_template_with_logo(
    "bare_symbol",
    &serde_json::json!({ "fields": { "symbology": "qrcode", "text": "LOGO" } }),
    Some(&logo_rgba),
)?; // returns an error when the logo covers more than the EC budget allows
```

`logo::evaluate_logo_budget(&symbol, rect_modules)` returns
`{ ok, coveredPercent, budgetPercent, recommendation, ecLevel }`; `logo::budget_percent_for_ec`
maps `L`/`M`/`Q`/`H` to the safe coverage percentage. Pass `"allowOverBudget": true` in
`bare_symbol` fields to draw anyway (the metadata still reports `logo.ok = false`).

### CLI examples

```bash
symbolgen templates
symbolgen template gs1_shipping_label \
  --request '{"fields":{"sscc":"109506000000000017"}}' -f pdf -o label.pdf
symbolgen template bare_symbol \
  --request '{"fields":{"symbology":"qrcode","text":"HELLO","moduleMm":0.8}}' -f png -o qr.png
symbolgen template mrz_passport_page --request @record.json -f json   # metadata only
```

`--request` accepts inline JSON, a file path via `@file.json`, or `-`/omitted to read stdin.

### C example

```c
SymbolGenBuffer png = {0}, pdf = {0};
if (symbolgen_template_png("bare_symbol",
        "{\"fields\":{\"symbology\":\"qrcode\",\"text\":\"HELLO\"}}", &png) == 0) {
    fwrite(png.data, 1, png.len, stdout);
    symbolgen_free_buffer(png);
}
if (symbolgen_template_pdf("bare_symbol",
        "{\"fields\":{\"symbology\":\"qrcode\",\"text\":\"HELLO\"}}", &pdf) == 0) {
    /* vector PDF bytes in pdf.data / pdf.len */
    symbolgen_free_buffer(pdf);
}
```

### JavaScript example

```js
const { png, pdf, width, height, meta } = SymbolGen.renderTemplate('boarding_pass_paper', {
  fields: { record: { passengerName: 'SPECIMEN/PASSENGER', pnr: 'ABC123' } }
});
// Raw wasm-bindgen exports are also available:
// template_png / template_pdf / template_meta / template_catalog
```

## Template catalog

| Template id | Default page (mm) | Request fields (defaults in parentheses) | Notes |
| --- | --- | --- | --- |
| `bare_symbol` | symbol size + margins | `symbology` (`qrcode`), `text` (`HELLO`), `options` (encoder options object), `marginMm` (`3`), `moduleMm` (matrix `0.8`, linear `0.33`), `heightMm` (`15`, linear bar height), `allowOverBudget` (`false`) | Single symbol with optional logo overlay (`render_template_with_logo`); PDF uses vector modules/bars |
| `product_label` | 60 × 40 | `widthMm`, `heightMm`, `name` (`Demo Product 500 g`), `price` (`4.99`), `currency` (`USD`), `symbology` (`ean13`), `text` (`5901234123457`), `options` | Retail shelf label with HRI and price |
| `gs1_shipping_label` | 100 × 150 | `widthMm`, `heightMm`, `sscc` (`109506000000000017`), `top` HRIs (default `(00)<sscc>(420)12345`), `bottom` HRIs (default `(10)L2601A(17)281130(21)S00000001`), `recipient`, `destination` | Two GS1-128 barcodes, HRI groups, `SPECIMEN` watermark and `TEST LABEL - NOT FOR SHIPMENT` footer |
| `gs1_sunrise_2027` | 70 × 45 | `widthMm`, `heightMm`, `gtin` (`09506000134352`), `lot` (`L2601A`), `expiry` (`281130`), `serial` (`S00000001`), `name`, `price` | GS1 DataMatrix plus derived EAN-13 and product text |
| `gs1_udi_label` | 100 × 60 | `widthMm`, `heightMm`, `gtin`, `lot`, `expiry`, `productionDate` (`260307`), `serial`, `manufacturer`, `deviceName` | UDI label: GS1 DataMatrix carrier with human-readable DI/PI fields |
| `aamva_card` | 85.6 × 54 | `side` (`front` or `back`), `record` (AAMVA fields; defaults to a specimen record) | Front: card layout; back: PDF417 AAMVA v10 payload, `aamvaLength`/`aamvaVersion`/`payloadPreview` in metadata; always `SPECIMEN` |
| `boarding_pass_paper` | 80 × 200 | `record` (BCBP fields; default specimen leg YUL→FRA), `symbology` (`pdf417`), `options` | IATA BCBP barcode, passenger/route grid, `SPECIMEN` |
| `boarding_pass_wallet` | 104 × 50 | same as `boarding_pass_paper` | Compact mobile-wallet layout |
| `mrz_passport_page` | 125 × 88 | `record` (MRZ fields, format forced to `td3` unless specified) | Passport data page placeholder with OCR-B style MRZ band at ICAO pitch (2.54 mm) / line height (3.20 mm) |
| `mrz_id_card` | 85.6 × 54 | `record` (format forced to `td1` unless specified) | ID card front with three-line MRZ |
| `mrz_visa` | 125 × 88 | `record` (format forced to `mrva` unless specified) | Visa sticker with two-line MRZ |
| `tax_stamp_scene_label` | 60 × 32 | `widthMm`, `heightMm`, `symbology` (`datamatrix`), `text` (`TS1\|ISS=TEST-01\|SER=0000000001\|CAT=TOBACCO`), `options` | Mandatory `TEST ONLY - NOT A VALID TAX STAMP` and `SPECIMEN` notices |

### MRZ layout helpers

`symbolgen_render::mrz_layout` exposes the ICAO 9303 geometry constants and helpers used by the
MRZ templates:

- `MRZ_CHAR_PITCH_MM = 2.54`, `MRZ_LINE_HEIGHT_MM = 3.20`, `MRZ_CHAR_HEIGHT_MM = 2.0`.
- `detect_format(lines) -> Option<&'static str>` (`TD1`, `TD2`, `TD3`, `MRVA`, `MRVB`).
- `format_line_lengths(format) -> Option<&'static [usize]>`.
- `render_mrz_lines(...) -> MrzBlockResult` renders OCR-B-like text onto a `Canvas` at fixed pitch.
- `mrz_band_rect(format, page_width_mm, page_height_mm, margin_mm) -> Option<[f64; 4]>` returns the
  MRZ zone rectangle for a given page size.

### PDF engine

`symbolgen_render::pdf` is a small pure-Rust PDF 1.4 writer (`PdfDocument`, `PdfFont`,
`PdfAlign`) supporting multi-page documents, vector rectangles/lines, 90°-rotated text and the
fourteen standard Type 1 fonts. Template and mark outputs already contain a ready-to-save PDF
document (`%PDF-1.4` … `%%EOF`); no external PDF library is required.
