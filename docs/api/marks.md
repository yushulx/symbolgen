# Non-barcode machine-readable marks

`symbolgen-render::marks` (re-exported by the `symbolgen` facade) renders 14 non-barcode marks used
for payment documents, optical mark recognition, camera calibration and print-quality testing.
Every mark produces an RGBA raster page (PNG via `png()`), a matching vector PDF 1.4 page
(`pdf`) and a metadata JSON object (`meta`) carrying geometry coordinates and ground-truth data.
All text is drawn with the built-in self-authored 5x7 font (raster) and standard PDF Type 1 fonts
(vector) — no third-party font licence is required.

## API matrix

| Operation | Rust (`symbolgen` facade) | C ABI | WebAssembly | CLI |
| --- | --- | --- | --- | --- |
| Catalog | `mark_catalog()` / `mark_catalog_json()` | `symbolgen_mark_catalog()` | `mark_catalog()` | `symbolgen marks` |
| PNG | `mark_png(kind, request_json)` | `symbolgen_mark_png(kind, req, &buf)` | `mark_png(kind, req)` | `symbolgen mark <kind> -f png` |
| PDF | `mark_pdf(kind, request_json)` | `symbolgen_mark_pdf(kind, req, &buf)` | `mark_pdf(kind, req)` | `symbolgen mark <kind> -f pdf` |
| Metadata | `mark_meta(kind, request_json)` | `symbolgen_mark_meta(kind, req)` | `mark_meta(kind, req)` | `symbolgen mark <kind> -f json` |
| Direct Rust | `render_mark(kind, &Value)` / `render_mark_json(kind, json)` | — | — | — |

Android Java: `SymbolGen.markCatalog()`, `markPng()`, `markPdf()`, `markMeta()` (JNI bridge).
Browser high-level wrappers: `SymbolGen.renderMark(kind, request)` (classic global) and
`sg.renderMark(kind, request)` (ESM) returning `{ ...meta, png, pdf }`.

### Request shape

```json
{
  "dpi": 300,
  "fields": { "questions": 12, "options": 4, "seed": "exam-1" }
}
```

- `fields` holds the mark inputs; if omitted, the request object itself is used as fields.
- `dpi` overrides the mark's default resolution (most marks default to 300, `receipt` to 200).
- Metadata from the JSON helpers:
  `{ kind, width, height, widthMm, heightMm, dpi, meta }` (`width`/`height` in pixels).

### CLI examples

```bash
symbolgen marks
symbolgen mark micr --request '{"fields":{"routing":"021000021","account":"1234567890"}}' -f png -o check.png
symbolgen mark omr --request '{"fields":{"questions":20,"options":4,"seed":"exam-1"}}' -f pdf -o sheet.pdf
symbolgen mark quality_card --request @card.json -f json
```

### JavaScript example

```js
const { png, pdf, meta } = SymbolGen.renderMark('omr', {
  fields: { questions: 20, options: 4, seed: 'exam-1' }
});
console.log(meta.answers); // per-question ground truth (status, correctOption, bubbles[])
```

## Mark catalog

| Kind | Default page (mm) | Request fields (defaults in parentheses) | Metadata highlights |
| --- | --- | --- | --- |
| `micr` | 203.2 × 76.2 | `standard` (`e13b` or `cmc7`), `routing` (`021000021`), `account` (`1234567890`), `checkNumber` (`1001`), `amount`, `validateRouting` (`true`), `bankName`, `payee`, `date`, `memo`, `currency` (`USD`), `widthMm`, `heightMm` | `standard`, `line`, `fields[]`, `routingValid` (E-13B routing number is checked with the ABA 3-7-1 weighted checksum; invalid routing numbers fail the call), `amount` |
| `omr` | A4 210 × 297 (`page`: `a4` \| `letter` \| `custom`, or `widthMm`/`heightMm`) | `questions` (`20`, 1–200), `options` (`4`, 2–8), `columns` (`2`, 1–4), `seed` (`omr-demo`), `title`, `bubbleShape` (`circle` \| `rect` \| `ellipse`), `partialRatio` (`0.45`), `answers` (`{"1":"A",...}` explicit student answers) | `answers[]` with `question`, `correctOption`, `selectedOption`, `status` (`correct`/`wrong`/`blank`/`partial`/`erased`/`provided`), `bubbles[]`; anchors/timing marks geometry |
| `checkerboard` | derived | `cols` (`9`, 2–60), `rows` (`6`, 2–60), `squareMm` (`20`), `marginMm` (`4`) | `cols`, `rows`, `squareMm`, `marginMm`, `innerCorners[]` (`x`,`y` mm coordinates) |
| `dots` | derived | `cols` (`7`), `rows` (`5`), `spacingMm` (`10`), `dotMm` (`3`), `marginMm` (`8`) | `cols`, `rows`, `spacingMm`, `dotMm`, `marginMm`, `centers[]` |
| `charuco` | derived | `squaresX` (`5`), `squaresY` (`4`), `squareMm` (`20`), `markerRatio` (`0.72`), `marginMm` (`6`) | `dictionary` (`symbolgen-4x4-50`), `markers[]` with corner coordinates |
| `sfr` | derived | `sizeMm` (`40`), `angleDeg` (`5`), `marginMm` (`6`), `backgroundLevel` (`0.5`, 0–1) | Slanted-edge target geometry; ISO 12233-style SFR/MTF analysis input |
| `grayscale` | 190 × 120 | `widthMm`, `heightMm`, `grayscaleSteps` (`21`, 5–32) | 21-step grayscale wedge plus 24-patch colour reference chart |
| `distortion_grid` | derived | `cols` (`10`), `rows` (`8`), `spacingMm` (`10`), `marginMm` (`8`) | `cols`, `rows`, `spacingMm`, `marginMm`, `intersections[]` |
| `quality_card` | derived | `symbology` (`code128`), `payload` (`0123456789`; `QUALITY-CARD-0123456789` for `qrcode`), `cols` (`4`), `rows` (`4`), `cellWidthMm` (`52`), `cellHeightMm` (`34`), `marginMm` (`6`), `contrastMin` (`0.25`), `contrastMax` (`1.0`), `moduleMinPx` (`2`), `moduleMaxPx` (`5`) | ISO 15416/15415-style gradient array: `symbology`, `payload`, `cols`, `rows`, `cells[]` with contrast/size/grade parameters |
| `receipt` | 80 × dynamic | `store`, `address`, `widthMm` (`80`), `sizeMm` (`2.7`), `marginMm` (`4`), `items` (`[{"name","qty","price"}]`), `taxRate` (`0.08`), `payment` (`20.0`), `barcodeText` (`RECEIPT-0001`) | `lines[]`, `totals`, `barcodeText`; footer barcode is Code 128 |
| `text_block` | 100 × dynamic | `text` (`SPECIMEN TEXT BLOCK...`), `widthMm` (`100`), `sizeMm` (`3`), `marginMm` (`5`) | Wrapped OCR text block lines |
| `stamp` | 44 × 44 | `widthMm`, `heightMm`, `topText` (`SYMBOLGEN TEST AUTHORITY`), `bottomText` (`DOCUMENT CONTROL - SPECIMEN`), `centerText` (`SPECIMEN`), `centerSub` (`NOT VALID`) | Circular/elliptical official stamp with arc text and `SPECIMEN` notice |
| `signature` | 70 × 24 | `seed` (`jordan-sample`), `widthMm`, `heightMm` | Seeded procedural cursive strokes (`seed`, `strokes[]`) |
| `microtext` | 80 × derived | `text` (`SPECIMEN `), `widthMm` (`80`), `lines` (`4`), `charHeightMm` (`0.35`), `lineGapMm` (`1.0`), `marginMm` (`4`) | Repeated microtext lines (`lines[]`, `charHeightMm`, `dpi` note) |

### Alias kinds

`render_mark` also accepts a few aliases: `color_chart` / `color-chart` → `grayscale`,
`grid` → `distortion_grid`, `print_quality` → `quality_card`, `text` → `text_block`.

### Metadata details

- `micr` rejects routing numbers whose ABA check digit is wrong (for `standard: "e13b"`,
  `validateRouting` defaults to `true` and invalid numbers raise an error rather than silently
  rendering).
- `omr` without explicit `answers` generates a deterministic simulated answer sheet from `seed`
  with a mix of `correct`, `wrong`, `blank`, `partial` and `erased` states; the truth JSON in
  `meta.answers` is the ground truth for optical mark recognition benchmarks. With `answers`,
  marked bubbles are reported with `status: "provided"`.
- Calibration marks (`checkerboard`, `dots`, `charuco`, `sfr`, `grayscale`, `distortion_grid`,
  `quality_card`) expose their physical geometry in `meta` so detectors can be scored
  programmatically.
- All marks render both raster and PDF from the same layout function, so their dimensions match
  between PNG and PDF.
