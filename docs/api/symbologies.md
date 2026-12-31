# Supported symbols and payload generators

SymbolGen generates two related kinds of things:

1. **Barcode / symbol symbols** — the 61 symbologies listed below, identified by a canonical
   name such as `qrcode`, `gs1-128` or `patch`. The same name is used in Rust
   (`SymbologyId`), JSON requests (`"symbology"`), the CLI (`--symbology`) and WebAssembly.
2. **Structured documents and payloads** — the 12 payload profiles such as `mrz`, `aamva`,
   `bcbp` or `gs1`. These build validated text payloads (for example the lines of an ICAO 9303
   MRZ) which can be printed as a document zone or carried inside any suitable symbol.

## Symbology constants

| Where | Constant / definition |
| --- | --- |
| Rust | `symbolgen::SymbologyId` (re-exported from `symbolgen-core`), variants in the table below |
| C ABI | `SYMBOLGEN_SYMBOLOGY_*` macros in `crates/symbolgen-ffi/include/symbolgen.h`, plus `SYMBOLGEN_SYMBOLOGY_COUNT` (61) and `symbolgen_list_symbologies()` |
| WebAssembly | `list_symbologies()` / `listSymbologies()` returns the canonical-name array |
| JSON / CLI | the canonical-name string, for example `{"symbology":"qrcode"}` or `--symbology patch` |

`SymbologyId::from_name()` is case-insensitive and accepts a few common aliases (for example
`qr`, `gs1qr`, `dm`, `codabar`, `nw7`, `itf`). Emit the canonical names in generated code so tools
and logs stay unambiguous. The C header publishes one macro per canonical name:

```c
#include "symbolgen.h"
char *png_json = symbolgen_encode_json(
    "{\"symbology\":\"" SYMBOLGEN_SYMBOLOGY_QRCODE "\",\"text\":\"HELLO\",\"scale\":8}");
```

### The 61 symbologies

| Canonical name | Rust `SymbologyId` | C macro | Category | Notes |
| --- | --- | --- | --- | --- |
| `qrcode` | `QrCode` | `SYMBOLGEN_SYMBOLOGY_QRCODE` | 2D matrix | QR Code Model 2, versions 1–40; option `ecLevel` (`L`/`M`/`Q`/`H`), `version`, `mask`, and `bytes` (raw byte payload encoded verbatim in byte mode; `text` may then be omitted) |
| `gs1qrcode` | `Gs1QrCode` | `SYMBOLGEN_SYMBOLOGY_GS1QRCODE` | 2D GS1 | GS1 QR Code (FNC1 in first position) |
| `gs1dlqrcode` | `Gs1QrDigitalLink` | `SYMBOLGEN_SYMBOLOGY_GS1DLQRCODE` | 2D GS1 | GS1 Digital Link URI in QR Code |
| `microqrcode` | `MicroQrCode` | `SYMBOLGEN_SYMBOLOGY_MICROQRCODE` | 2D matrix | Micro QR Code M1–M4 |
| `datamatrix` | `DataMatrix` | `SYMBOLGEN_SYMBOLOGY_DATAMATRIX` | 2D matrix | Data Matrix ECC200 (ISO/IEC 16022) |
| `gs1datamatrix` | `Gs1DataMatrix` | `SYMBOLGEN_SYMBOLOGY_GS1DATAMATRIX` | 2D GS1 | GS1 Data Matrix |
| `gs1dldatamatrix` | `Gs1DmDigitalLink` | `SYMBOLGEN_SYMBOLOGY_GS1DLDATAMATRIX` | 2D GS1 | GS1 Digital Link URI in Data Matrix |
| `datamatrixrectangular` | `DataMatrixRectangular` | `SYMBOLGEN_SYMBOLOGY_DATAMATRIXRECTANGULAR` | 2D matrix | Rectangular Data Matrix / DMRE sizes |
| `pdf417` | `Pdf417` | `SYMBOLGEN_SYMBOLOGY_PDF417` | 2D stacked | PDF417; `ecLevel` 0–8, `columns`, `rows`, `rowMult` |
| `micropdf417` | `MicroPdf417` | `SYMBOLGEN_SYMBOLOGY_MICROPDF417` | 2D stacked | MicroPDF417 (ISO/IEC 24728) |
| `azteccode` | `Aztec` | `SYMBOLGEN_SYMBOLOGY_AZTECCODE` | 2D matrix | Aztec Code full, compact and Aztec Rune; `ecLevel` percentage, `layers`, `format` |
| `maxicode` | `MaxiCode` | `SYMBOLGEN_SYMBOLOGY_MAXICODE` | 2D hex grid | MaxiCode modes 2–6 (`mode`) |
| `dotcode` | `DotCode` | `SYMBOLGEN_SYMBOLOGY_DOTCODE` | 2D dot grid | DotCode |
| `gs1dotcode` | `Gs1DotCode` | `SYMBOLGEN_SYMBOLOGY_GS1DOTCODE` | 2D GS1 | GS1 DotCode |
| `ean13` | `Ean13` | `SYMBOLGEN_SYMBOLOGY_EAN13` | Retail 1D | EAN-13; check digit appended or validated |
| `ean8` | `Ean8` | `SYMBOLGEN_SYMBOLOGY_EAN8` | Retail 1D | EAN-8 |
| `upca` | `UpcA` | `SYMBOLGEN_SYMBOLOGY_UPCA` | Retail 1D | UPC-A |
| `upce` | `UpcE` | `SYMBOLGEN_SYMBOLOGY_UPCE` | Retail 1D | UPC-E |
| `code128` | `Code128` | `SYMBOLGEN_SYMBOLOGY_CODE128` | Logistics 1D | Code 128 auto subset selection |
| `code128a` | `Code128A` | `SYMBOLGEN_SYMBOLOGY_CODE128A` | Logistics 1D | Code 128 subset A |
| `code128b` | `Code128B` | `SYMBOLGEN_SYMBOLOGY_CODE128B` | Logistics 1D | Code 128 subset B |
| `code128c` | `Code128C` | `SYMBOLGEN_SYMBOLOGY_CODE128C` | Logistics 1D | Code 128 subset C |
| `gs1-128` | `Gs1_128` | `SYMBOLGEN_SYMBOLOGY_GS1_128` | GS1 1D | GS1-128 (UCC/EAN-128), AIM identifier `]C1` |
| `gs1-128composite` | `Gs1_128Composite` | `SYMBOLGEN_SYMBOLOGY_GS1_128COMPOSITE` | GS1 composite | GS1-128 linear component plus CC-A/CC-B/CC-C (`ccVersion`, `ccColumns`); input `linear|composite` |
| `gs1composite` | `Gs1Composite` | `SYMBOLGEN_SYMBOLOGY_GS1COMPOSITE` | GS1 composite | Generic GS1 Composite: linear component `gs1-128`, `ean13`, `upca`, `ean8`, `upce`, `databaromni` or `databartruncated` plus CC-A/CC-B (CC-C for GS1-128 only); input `linear-symbology|linear|composite` or `linear|composite` (GS1-128) |
| `code39` | `Code39` | `SYMBOLGEN_SYMBOLOGY_CODE39` | General 1D | Code 39 |
| `code93` | `Code93` | `SYMBOLGEN_SYMBOLOGY_CODE93` | General 1D | Code 93 |
| `rationalizedCodabar` | `Codabar` | `SYMBOLGEN_SYMBOLOGY_RATIONALIZEDCODABAR` | General 1D | Codabar / NW-7 (aliases `codabar`, `nw7`) |
| `interleaved2of5` | `Interleaved2Of5` | `SYMBOLGEN_SYMBOLOGY_INTERLEAVED2OF5` | General 1D | Interleaved 2 of 5 (alias `itf`) |
| `itf14` | `Itf14` | `SYMBOLGEN_SYMBOLOGY_ITF14` | Logistics 1D | ITF-14 (GS1 GTIN) |
| `msi` | `Msi` | `SYMBOLGEN_SYMBOLOGY_MSI` | General 1D | MSI Plessey; `includeCheck`, `checkType` |
| `pharmacode` | `Pharmacode` | `SYMBOLGEN_SYMBOLOGY_PHARMACODE` | Specialized 1D | Single-track Pharmacode, values 3–131070 |
| `databaromni` | `DataBarOmni` | `SYMBOLGEN_SYMBOLOGY_DATABAROMNI` | GS1 DataBar | GS1 DataBar Omnidirectional (RSS-14) |
| `databartruncated` | `DataBarTruncated` | `SYMBOLGEN_SYMBOLOGY_DATABARTRUNCATED` | GS1 DataBar | GS1 DataBar Truncated |
| `databarstacked` | `DataBarStacked` | `SYMBOLGEN_SYMBOLOGY_DATABARSTACKED` | GS1 DataBar | GS1 DataBar Stacked |
| `databarstackedomni` | `DataBarStackedOmni` | `SYMBOLGEN_SYMBOLOGY_DATABARSTACKEDOMNI` | GS1 DataBar | GS1 DataBar Stacked Omnidirectional |
| `databarlimited` | `DataBarLimited` | `SYMBOLGEN_SYMBOLOGY_DATABARLIMITED` | GS1 DataBar | GS1 DataBar Limited |
| `databarexpanded` | `DataBarExpanded` | `SYMBOLGEN_SYMBOLOGY_DATABAREXPANDED` | GS1 DataBar | GS1 DataBar Expanded |
| `databarexpandedstacked` | `DataBarExpandedStacked` | `SYMBOLGEN_SYMBOLOGY_DATABAREXPANDEDSTACKED` | GS1 DataBar | GS1 DataBar Expanded Stacked |
| `royalmail` | `RoyalMail` | `SYMBOLGEN_SYMBOLOGY_ROYALMAIL` | Postal 4-state | Royal Mail RM4SCC |
| `code11` | `Code11` | `SYMBOLGEN_SYMBOLOGY_CODE11` | Specialized 1D | Code 11 (USD-8) |
| `industrial2of5` | `Industrial2Of5` | `SYMBOLGEN_SYMBOLOGY_INDUSTRIAL2OF5` | General 1D | Industrial (Standard) 2 of 5 |
| `matrix2of5` | `Matrix2Of5` | `SYMBOLGEN_SYMBOLOGY_MATRIX2OF5` | General 1D | Matrix 2 of 5 |
| `iata2of5` | `Iata2Of5` | `SYMBOLGEN_SYMBOLOGY_IATA2OF5` | General 1D | IATA 2 of 5 (alias `iata`); Industrial 2 of 5 digit patterns with IATA start `(1111)` and stop `(311)` patterns, digits only |
| `code32` | `Code32` | `SYMBOLGEN_SYMBOLOGY_CODE32` | Specialized 1D | Italian Code 32 pharmacode |
| `postnet` | `Postnet` | `SYMBOLGEN_SYMBOLOGY_POSTNET` | Postal 4-state | USPS POSTNET |
| `planet` | `Planet` | `SYMBOLGEN_SYMBOLOGY_PLANET` | Postal 4-state | USPS PLANET |
| `onecode` | `OneCode` | `SYMBOLGEN_SYMBOLOGY_ONECODE` | Postal 4-state | USPS Intelligent Mail barcode (OneCode) |
| `kix` | `Kix` | `SYMBOLGEN_SYMBOLOGY_KIX` | Postal 4-state | Royal Mail KIX customer barcode |
| `auspost` | `AusPost` | `SYMBOLGEN_SYMBOLOGY_AUSPOST` | Postal 4-state | Australia Post 4-State barcode |
| `patch` | `Patch` | `SYMBOLGEN_SYMBOLOGY_PATCH` | Document scanning | TWAIN / Kodak PATCH Code (Patch 1, 2, 3, 4, 6 and T) |
| `rmqr` | `Rmqr` | `SYMBOLGEN_SYMBOLOGY_RMQR` | 2D matrix | Rectangular Micro QR Code (ISO/IEC 23941), 32 sizes `R7x43`–`R17x139`; `version` (size name or 1–32), `ecLevel` (`M`/`H`) |
| `hanxin` | `HanXin` | `SYMBOLGEN_SYMBOLOGY_HANXIN` | 2D matrix | Han Xin Code (GB/T 21049); versions 1–84, `ecLevel` `L1`–`L4` (default `L2`), `mask` 0–3 |
| `gridmatrix` | `GridMatrix` | `SYMBOLGEN_SYMBOLOGY_GRIDMATRIX` | 2D matrix | Grid Matrix (GB/T 27766); layers 1–13, `ecLevel` 1–5, `readerinit` |
| `mailmark` | `Mailmark` | `SYMBOLGEN_SYMBOLOGY_MAILMARK` | Postal 2D | Royal Mail Mailmark 2D (CMDM, Data Matrix based); `version` `7`/`9`/`29` or `24x24`/`32x32`/`16x48` (auto by length) |
| `japanpost` | `JapanPost` | `SYMBOLGEN_SYMBOLOGY_JAPANPOST` | Postal 4-state | Japan Post 4-state customer barcode (Kasutama) |
| `fim` | `Fim` | `SYMBOLGEN_SYMBOLOGY_FIM` | Postal 1D | USPS Facing Identification Mark A–E |
| `telepen` | `Telepen` | `SYMBOLGEN_SYMBOLOGY_TELEPEN` | Specialized 1D | Telepen full ASCII; `mode: "compressed"` / `"numeric"` for compressed numeric pairs |
| `pharmacode2` | `PharmacodeTwoTrack` | `SYMBOLGEN_SYMBOLOGY_PHARMACODE2` | Specialized 2-row | Pharmacode Two-Track (values 4–64570080) |
| `ean2` | `Ean2` | `SYMBOLGEN_SYMBOLOGY_EAN2` | Retail add-on | EAN-2 supplemental add-on (standalone or via `addon` on EAN-13 / UPC-A / EAN-8 / UPC-E) |
| `ean5` | `Ean5` | `SYMBOLGEN_SYMBOLOGY_EAN5` | Retail add-on | EAN-5 supplemental add-on (standalone or via `addon`) |

`symbolgen symbologies` output and `symbolgen_list_symbologies()` return exactly this canonical set, in
the same order as the table.

Batch C encoder extras: `addon` appends an EAN-2/EAN-5 add-on to `ean13`, `ean8`, `upca` and
`upce`; `truncated`, `macroSegmentIndex`, `macroFileId`, `macroLast` and `macroSegmentCount`
control PDF417 compact symbols and Macro PDF417 segments; `structuredAppend`
(`{ "index", "total", "parity" }`) adds the QR Structured Append header and `mode: "kanji"`
selects QR Kanji (Shift JIS) encodation.

## Payload profiles and documents

Payload profiles are the other half of the SDK. They are **not** symbologies: a profile builds a
validated payload from structured fields, and a symbology (or a document renderer) decides how
that payload is displayed.

| Profile id | Generates | Recommended carriers / use | Full field reference |
| --- | --- | --- | --- |
| `gs1` | GS1 AI element strings and Digital Link URIs | `gs1-128`, `gs1datamatrix`, `gs1qrcode`, `gs1dotcode`, `gs1-128composite`, `gs1composite` | [payload-profiles.md#gs1](payload-profiles.md#gs1) |
| `aamva` | AAMVA DL/ID payloads (v8/v9/v10, 71 jurisdictions) | `pdf417` | [payload-profiles.md#aamva](payload-profiles.md#aamva) |
| `bcbp` | IATA Resolution 792 boarding pass payloads (optional ECDSA P-256 signing) | `pdf417`, `azteccode`, `qrcode`, `datamatrix` | [payload-profiles.md#bcbp](payload-profiles.md#bcbp) |
| `emv` | EMVCo Merchant-Presented Mode TLV payloads with CRC-16 | `qrcode` | [payload-profiles.md#emv](payload-profiles.md#emv) |
| `vin` | ISO 3779 / FMVSS 115 vehicle identification numbers | `code39`, `code128`, `qrcode`, `datamatrix` | [payload-profiles.md#vin](payload-profiles.md#vin) |
| `mrz` | ICAO Doc 9303 Machine Readable Zone text (TD1, TD2, TD3, MRVA, MRVB) and MRZ document datasets | printed OCR-B document band; `pdf417`, `azteccode`, `qrcode`, `datamatrix` when carrying the text in a symbol | [payload-profiles.md#mrz](payload-profiles.md#mrz) |
| `taxstamp` | Synthetic excise tax-stamp payloads (TS1, GS1, GS1 Digital Link, EU 2018/574 unit/aggregated, raw) | `datamatrix`, `qrcode`, `dotcode`, `code128`, `gs1datamatrix` | [payload-profiles.md#taxstamp](payload-profiles.md#taxstamp) |
| `vcard` | vCard 2.1 / 3.0 / 4.0 contact payloads | `qrcode` | [payload-profiles.md#vcard](payload-profiles.md#vcard) |
| `ndef` | NFC Forum NDEF messages (URI, Text, MIME, Smart Poster, AAR, external, raw) encoded as Base64 (default) or hex text | `qrcode`, `datamatrix`, `azteccode` | [payload-profiles.md#ndef](payload-profiles.md#ndef) |
| `hibcc` | HIBCC primary data string `+LIC+PCN+check` with mod-43 check character | `code128`, `code39` | [payload-profiles.md#hibcc](payload-profiles.md#hibcc) |
| `isbt128` | ISBT 128-style donation / product / expiry / collection / ABO data content with `\|NNN` mod-1023 check | `code128`, `datamatrix` | [payload-profiles.md#isbt128](payload-profiles.md#isbt128) |
| `uic9183` | UIC 918.3 / TAP TSI rail ticket records (`U_HEAD`, `U_TLAY` RCT2 layout, extra records) with optional detached ECDSA P-256 signature | `azteccode`, `pdf417`, `qrcode`, `datamatrix` | [payload-profiles.md#uic9183](payload-profiles.md#uic9183) |

Use `listProfiles()` (`payload_profiles` in WASM, `symbolgen_payload_profiles` in C,
`symbolgen profiles` in the CLI) to discover these identifiers at runtime. `gs1dl` is accepted
by `build_payload` as a convenience alias that builds a GS1 Digital Link URI.
`parse_payload("auto", raw)` sniffs NDEF (Base64), HIBCC, ISBT 128 and UIC 918.3 payloads in
addition to the original profiles.

### How to generate MRZ

MRZ is a **payload profile**, not a symbology: there is no `SymbologyId::Mrz`. The `mrz` profile
builds the exactly-sized ICAO 9303 text lines (including 7-3-1 and composite check digits), and
then either a document layout renders those lines as OCR-B text or a barcode encoder carries the
text in a 2D symbol.

Rust:

```rust
use symbolgen::payload::build_payload;

let mrz = build_payload(
    "mrz",
    &serde_json::json!({
        "format": "td3",              // td1 | td2 | td3 | mrva | mrvb
        "issuingState": "UTO",
        "surname": "ERIKSSON",
        "givenNames": "ANNA MARIA",
        "documentNumber": "L898902C3",
        "nationality": "UTO",
        "birthDate": "740812",
        "sex": "F",
        "expiryDate": "120415",
        "optionalData": "ZE184226B"
    }),
)?;
assert_eq!(mrz.lines().count(), 2);   // "P<UTOERIKSSON<<ANNA<MARIA..." + second line
```

`build_payload("mrz", fields)` returns the lines joined with `\n`. For the ground-truth fields
and check digits use `validate_payload("mrz", fields)` (returns `checkDigits`, `normalizedFields`
and `canonicalPayload`), `parse_payload("mrz", raw)` and `expected_fields("mrz", fields)`.
Set `"format"` for TD1 (`td1`, 3×30), TD2 (`td2`, 2×36), TD3 (`td3`, 2×44), MRVA or MRVB.

CLI:

```bash
symbolgen payload build -p mrz --fields '{"format":"td3","issuingState":"UTO","surname":"ERIKSSON","givenNames":"ANNA MARIA","documentNumber":"L898902C3","nationality":"UTO","birthDate":"740812","sex":"F","expiryDate":"120415","optionalData":"ZE184226B"}'
```

WebAssembly / JavaScript:

```js
const mrz = SymbolGen.buildPayload('mrz', {
  format: 'td3', issuingState: 'UTO', surname: 'ERIKSSON', givenNames: 'ANNA MARIA',
  documentNumber: 'L898902C3', nationality: 'UTO', birthDate: '740812',
  sex: 'F', expiryDate: '120415', optionalData: 'ZE184226B'
});
```

C:

```c
char *mrz = symbolgen_payload_build("mrz",
    "{\"format\":\"td3\",\"issuingState\":\"UTO\",\"surname\":\"ERIKSSON\","
    "\"givenNames\":\"ANNA MARIA\",\"documentNumber\":\"L898902C3\","
    "\"nationality\":\"UTO\",\"birthDate\":\"740812\",\"sex\":\"F\","
    "\"expiryDate\":\"120415\",\"optionalData\":\"ZE184226B\"}");
printf("%s\n", mrz);
symbolgen_free_string(mrz);
```

To produce **degraded MRZ document test images** with `mrz-benchmark/1.0` ground truth, use
`symbolgen-synth` (Rust, CLI-compatible, or the dedicated WebAssembly module); see
[synth.md](synth.md#mrz-datasets). To carry MRZ text inside a barcode instead of printing it as
OCR-B, pass the returned string to any 2D symbology, for example
`symbolgen encode -s qrcode -t "$MRZ_TEXT" -f png -o mrz-qr.png`.

## What else can SymbolGen generate?

- **SVG, PNG, RGBA and core module matrices** for every symbology: see
  [rust.md](rust.md), [c-abi.md](c-abi.md), [cli.md](cli.md) and the platform guides under
  `docs/platforms/`.
- **Document templates** (labels, cards, boarding passes, MRZ pages,
  tax-stamp labels, logo budget checks): see [templates.md](templates.md).
- **Non-barcode marks** (MICR, OMR, calibration charts, quality cards, receipts, stamps,
  signatures, microtext): see [marks.md](marks.md).
- **Art QR rendering** with scannability reports: see [templates.md](templates.md) and the
  `render_art_qr*` helpers documented in [rust.md](rust.md) and [web.md](../platforms/web.md).
- **Reproducible synthetic datasets** (`barcode-benchmark/1.0`, `mrz-benchmark/1.0`, tax-stamp
  scene renders): see [synth.md](synth.md).
