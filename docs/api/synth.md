# Synthetic datasets and scene synthesis (0.4.0)

`symbolgen-synth` turns encoded symbols and background artwork into reproducible test images
that carry computed ground truth. It is pure Rust, compiles for the same six platforms as the
core SDK, and is exposed through these surfaces:

| Surface | Entry point |
| --- | --- |
| Rust | `symbolgen-synth` crate (or `symbolgen` with the `synth` feature, re-exported as `symbolgen::synth`) |
| CLI | `symbolgen dataset barcode ...` |
| WebAssembly | `symbolgen_synth_bg.wasm` + `symbolgen-synth-global.js` (`window.SymbolGenSynth`, optional Worker pool) |
| C ABI | `symbolgen_synth_*` functions in `include/symbolgen.h` (session handles, JSON and buffer outputs) |
| JNI / Android | `com.symbolgen.SymbolGenSynth` (barcode/MRZ sessions, tax-stamp render) |

The base WebAssembly bundle does not include the synth engine. Pages load
`symbolgen-synth-global.js` separately and the wrapper requests `symbolgen_synth_glue.js` and
`symbolgen_synth_bg.wasm` on first use, so ordinary encoding pages keep their original footprint.

## Determinism

- Every random draw comes from a seeded FNV-1a + mulberry32 stream (`symbolgen_synth::Rng`)
  identical to the stream used by the browser dataset engines.
- Blur, motion blur, resampling, perspective/cylinder warps and noise are implemented in Rust
  (with pure-Rust `png` and `image-webp` codecs), so the same request produces the same pixels
  and annotations across Windows, Linux, macOS, Android, iOS and WebAssembly.
- Symbol corners, MRZ band quads and scene geometry are transformed with the same matrix that
  moved the pixels; they are computed, never estimated.
- Dataset ZIP archives use the STORE method (no compression, no ZIP64) with fixed timestamps,
  making the bytes deterministic and readable by the minimal ZIP readers on the scanner
  benchmark pages.

## Barcode datasets (`barcode-benchmark/1.0`)

Each image places one or more encoded symbols on background artwork, applies print/camera
degradations, and records the expected decoded value, format, visibility and four corner points
in exported image pixels.

### Request

`BarcodeSpec` / the JSON accepted by `BarcodeDataset::from_json` and the WebAssembly session:

| Field | Default | Meaning |
| --- | --- | --- |
| `seed` | `"codepool"` | Seed string; memorable words work as well as numbers |
| `samples` | `1` | Number of images (1–60) |
| `symbols` | `1` | Symbols per image (1–16) |
| `symbology` | `"mixed"` | Canonical symbology name or `"mixed"` |
| `payload` | `""` | Pinned payload for every symbol; empty generates unique payloads |
| `pool` / `symbologies` | all 13 stress symbologies | Optional narrowed pool (`qrcode`, `pdf417`, `datamatrix`, `azteccode`, `maxicode`, `dotcode`, `ean13`, `code128`, `code39`, `interleaved2of5`, `msi`, `pharmacode`, `rationalizedCodabar`) |
| `difficulty` | `false` | Per-image difficulty factor scaling each range from its undamaged end |
| `degradations` | `{}` | Map of degradation id to `[min, max]`; see the table below |
| `backgroundNames` | built-in list of 36 | Optional background name list; names without supplied bytes fall back to a procedural paper surface |
| `generated` | `null` | Optional timestamp copied into the annotation `generated` field |

Degradation ids (the same names and ranges used by the CodePool stress-test UI):
`module` (px/module, integer), `frame` (cell padding multiplier), `rotate` (degrees, frame),
`tilt` (degrees, per symbol), `persp` (0–0.18), `crop` (frame kept), `blur` (px), `motion`
(px), `contrast` (factor), `noise` (sigma), `light`, `glare`, `occlusion`
(max fraction of one symbol, keeping QR finder patterns clear), `scale` (output resample).
Presets mirror the browser engine: `clean`, `easy`, `medium`, `hard`, `mixed`
(`symbolgen_synth::barcode::preset_degradations`).

### Output

Each sample metadata object contains `index`, `name`, `width`, `height`, `background`,
`degradations` (applied conditions, strongest first), `applied` (raw per-row values),
`barcodes[]` (`payload`, `text` expected by a decoder, `format`, `symbology`, `visible`,
`points[4]`), `pixelsPerModule`, `moduleSize`, `moduleRequested`, `moduleReduced`,
`frameClamped`, `frameRequested`, `cropRequested`.

The annotation archive (`annotations.json`) has this shape:

```json
{
  "format": "barcode-benchmark/1.0",
  "dataset": "SymbolGen barcode stress test",
  "total_images": 4,
  "total_barcodes": 16,
  "generator": {
    "tool": "symbolgen",
    "seed": "codepool",
    "seed_hash": 1151357546,
    "samples_requested": 4,
    "symbols_per_image": 4,
    "symbology": "mixed",
    "payload": null,
    "difficulty_factor": true
  },
  "images": [
    {
      "file": "barcode-stress-44a0526a-001.png",
      "width": 1280,
      "height": 960,
      "background": "silver-mailer",
      "degradations": { "module": 3, "frame": 1.6, "rotate": 4.2 },
      "barcodes": [
        { "text": "DS-0001-4821", "format": "QR_CODE", "symbology": "qrcode",
          "visible": 1.0, "points": [[10.5, 20.5], [300.5, 20.5], [300.5, 310.5], [10.5, 310.5]] }
      ]
    }
  ]
}
```

### Rust API

```rust
use symbolgen_synth::barcode::{preset_degradations, BarcodeDataset, BarcodeSpec};

let (symbols, difficulty, ranges) = preset_degradations("mixed").unwrap();
let spec = BarcodeSpec {
    seed: "monday".into(),
    samples: 4,
    symbols,
    symbology: "mixed".into(),
    difficulty,
    degradations: ranges,
    ..Default::default()
};
let mut dataset = BarcodeDataset::new(spec);
// Optional: register background artwork by name (compressed PNG or WebP bytes).
// dataset.set_background("concrete", std::fs::read("concrete.webp")?);
let png = dataset.sample_png(0)?;                 // PNG bytes for sample 0
let meta = dataset.sample_meta_json(0)?;          // sample metadata JSON
let annotation = dataset.annotations_value()?;    // barcode-benchmark/1.0 object
let zip = dataset.build_zip()?;                   // STORE-only ZIP (PNG + annotations.json)
```

### CLI

```bash
symbolgen dataset barcode --seed codepool --samples 4 --symbols 4 --preset mixed \
  --backgrounds demos/barcode-qrcode-generator/backgrounds --zip barcode-stress.zip
symbolgen dataset barcode --seed clean --samples 1 --symbology qrcode --preset clean --out out-dir
```

`--preset` chooses `clean`, `easy`, `medium`, `hard` or `mixed`; `--degradations '<json>'`
overrides the preset ranges; `--out` writes the PNG samples and `annotations.json` into a
directory; `--zip` writes the STORE archive.

### WebAssembly

```js
const session = await SymbolGenSynth.openBarcodeSession(spec, {
  backgroundsBaseUrl: new URL('backgrounds/', location.href).href,
  workers: 'auto'                       // optional parallel Worker pool
});
const samples = await session.generateAllAsync((done, total) => console.log(done, '/', total));
const annotation = session.annotations();
const zipBytes = await session.buildZipAsync();
session.dispose();
```

`openBarcodeSession` preloads the 36 background WebPs when `backgroundsBaseUrl` is supplied
(missing files are skipped). Low-level wasm exports are `SynthBarcodeSession` (constructor with
a spec JSON string, `count`, `add_background`, `sample_meta_json`, `sample_png`,
`import_sample(index, meta_json, png)`, `annotations_json`, `build_zip`) and
`barcode_background_names_json`.

### Parallel Worker pool

The classic-script wrapper can spread barcode sample rendering across Web Workers
(`navigator.hardwareConcurrency - 1`, clamped to 4, when `workers: 'auto'` or omitted for the
async methods; pass `workers: 0` to stay on the main thread). `session.generateAllAsync(onProgress)`
creates a pool of blob Workers, each loading its own `symbolgen_synth_glue.js` +
`symbolgen_synth_bg.wasm` session, hands out sample indices dynamically and imports every
returned sample back into the main session with `import_sample`. Annotations and ZIP export then
reuse the imported samples without re-rendering. When Workers or blob URLs are blocked (for
example by a strict CSP) the wrapper logs a warning and falls back to the main-thread loop.

`session.workers` reports the resolved pool size (0 when the main-thread path is used). MRZ
datasets keep the two-phase flow on the main thread because the document face is rendered by the
host page before `render_sample` is called.

## MRZ datasets (`mrz-benchmark/1.0`)

MRZ identity generation, MRZ text construction (through the `mrz` payload profile), capture
degradations, crop geometry and annotations are pure Rust. Rendering the document *face* is a
host/presentation concern, so the session works in two phases:

1. `plan(index)` returns a generated identity, its MRZ text, page size (`900×640` for passports,
   `900×580` for ID cards and visas) and the record fields the page's renderer expects
   (`docType`, `countryCode`, `surname`, `givenNames`, `docNumber`, `birthDate`, `expiryDate`,
   `sex`, `nationality`, `mrzText`).
2. The host renders that record onto a `pageW × pageH` RGBA page and calls
   `render_sample(index, rgba, width, height, mrzRect)` with the MRZ band rectangle
   (`{ textX, textY, textW, textH }` or `{ x, y, w, h }`). Rust then applies inversion, lighting,
   glare, contrast, perspective/rotation, a crop that never cuts the MRZ band (plus an 8 px
   margin), blur, motion blur, noise and the final resample, and records the MRZ/document
   quads in the exported image.

Request fields: `seed`, `samples` (1–100), `docType` (`mixed`, `passport`, `idcard`, `visa`),
`difficulty`, `degradations` (ids: `rotate`, `persp`, `crop`, `blur`, `motion`, `contrast`,
`noise`, `light`, `glare`, `invert` (rate), `scale`), optional `year` (four-digit year
used for birth/expiry date ranges, default 2026) and `generated`.

Ground truth per image: `file`, `width`, `height`, `degradations`, `mrz` (`format` TD1/TD2/TD3/
MRVA/MRVB, `issuingState`, `text`, `fields` with `documentNumber`, `surname`, `givenNames`,
`nationality`, `birthDate`, `sex`, `expiryDate`, `checkDigits` with `documentNumber`,
`birthDate`, `expiryDate` and `composite`, `points`), and `document.points`.

### Rust API

```rust
use symbolgen_synth::mrz::MrzDataset;

let mut ds = MrzDataset::from_json(r#"{"seed":"monday","samples":2,"docType":"mixed"}"#)?;
let plan: serde_json::Value = serde_json::from_str(&ds.plan_json(0)?)?;
// Render the identity onto an RGBA page in the host, then:
let meta = ds.render_sample(0, &rgba_bytes, 900, 640, r#"{"textX":100,"textY":500,"textW":700,"textH":100}"#)?;
let annotation = ds.annotations_value()?;
let zip = ds.build_zip()?;
```

### WebAssembly

```js
const session = await SymbolGenSynth.openMrzSession({ seed: 'monday', samples: 4, docType: 'mixed' });
for (let i = 0; i < session.count(); i++) {
  const plan = session.plan(i);                       // draw plan.record with your document renderer
  const meta = session.renderSample(i, rgba, 900, 640, mrzLayout); // mrzLayout = { textX, textY, textW, textH }
  const png = session.samplePng(i);
}
const annotation = session.annotations();
const zipBytes = session.buildZip();
session.dispose();
```

## Tax-stamp scenes

`render_scene` composites an encoded symbol patch onto a background photograph (PNG or WebP),
with planar homography or cylindrical wrapping, label paper with a soft shadow (label mode) or
ink coverage with nozzle dropout (direct print), ambient lighting from the background, glare,
uneven lighting, motion blur, defocus, noise and resolution resampling.

Request JSON (`TaxStampRequest`):

```json
{
  "sceneId": "tobacco-pack",
  "region": {
    "id": "front",
    "type": "planar",
    "points": [[0.272, 0.556], [0.93, 0.437], [0.918, 0.833], [0.262, 0.898]],
    "fill": 0.82
  },
  "mode": "label",
  "difficulty": "moderate",
  "seed": "TS-2026-0001",
  "symbolScale": 12,
  "quietModules": 4
}
```

For cylinder regions supply `"type":"cylinder"`, `"box":[x0,y0,x1,y1]` (normalized) and
`"arc"` instead of `points`. `mode` is `label` or `direct`; `difficulty` is `clean`, `moderate`
or `hard`. `symbolScale` is the pixels-per-module factor used to encode the symbol bitmap and
`quietModules` its quiet zone width in modules.

Output metadata: `sceneId`, `regionId`, `surfaceType`, `printMode`, `difficulty`, `seed`,
`modulePx`, `modulePxAfterResample`, `symbolModules`, `quietZoneModules`, `symbolPx`, `printPx`,
`coverage`, `geometry` (`corners`, `symbolCorners`, `regionCorners`, `distortion`,
`arcRadians`) and `degradations` (`skewDeg`, `dropout`, `blurPx`, `motionPx`, `noiseSigma`,
`glare`, `unevenLight`, `resolutionScale`).

### Rust API

```rust
use symbolgen_synth::taxstamp::{render_scene, TaxStampRequest};

let request: TaxStampRequest = serde_json::from_str(request_json)?;
let result = render_scene(&request, &background_rgba, &symbol_rgba)?;
let meta = result.meta;                           // serde_json::Value
let png = symbolgen_synth::encode_png(&result.image)?;
```

`taxstamp::render_scene_from_bytes(request_json, background_bytes, symbol_png)` accepts
compressed background bytes (PNG/WebP) and the symbol PNG directly.

### WebAssembly

```js
const { png, meta } = await SymbolGenSynth.taxStampRender(request, backgroundBytes, symbolPngBytes);
```

The low-level wasm export is `taxstamp_render(request_json, background_bytes, symbol_png)`,
returning a `SynthRenderResult` with `get_png()` and `get_meta_json()`.

## Native bindings (C ABI and JNI)

Every dataset session is an opaque handle (`SymbolGenSynthSession *`) released with its
`*_close` function; text outputs use `char *` + `symbolgen_free_string`, binary outputs use
`SymbolGenBuffer` + `symbolgen_free_buffer`.

| C function | Result |
| --- | --- |
| `char *symbolgen_synth_version(void)` | Synth module version string. |
| `char *symbolgen_synth_barcode_backgrounds(void)` | JSON array of the 36 built-in background names. |
| `SymbolGenSynthSession *symbolgen_synth_barcode_open(const char *spec_json)` | Opens a barcode dataset session (`NULL` + `symbolgen_last_error()` on failure). |
| `uint32_t symbolgen_synth_barcode_count(SymbolGenSynthSession *session)` | Sample count. |
| `int32_t symbolgen_synth_barcode_add_background(session, const char *name, const uint8_t *data, size_t len)` | Registers PNG/WebP background bytes. |
| `char *symbolgen_synth_barcode_seed_json(session)` | `{ "seedHash", "spec" }`. |
| `char *symbolgen_synth_barcode_sample_meta(session, uint32_t index)` | Sample metadata JSON. |
| `int32_t symbolgen_synth_barcode_sample_png(session, uint32_t index, SymbolGenBuffer *out)` | PNG bytes. |
| `int32_t symbolgen_synth_barcode_import_sample(session, uint32_t index, const char *meta_json, const uint8_t *png, size_t png_len)` | Imports a sample rendered elsewhere (Worker/thread). |
| `char *symbolgen_synth_barcode_annotations(session)` | `barcode-benchmark/1.0` JSON. |
| `int32_t symbolgen_synth_barcode_zip(session, SymbolGenBuffer *out)` | STORE-only ZIP archive. |
| `void symbolgen_synth_barcode_close(session)` | Releases the session. |
| `SymbolGenSynthSession *symbolgen_synth_mrz_open(const char *spec_json)` | Opens an MRZ dataset session. |
| `uint32_t symbolgen_synth_mrz_count(session)` | Sample count. |
| `char *symbolgen_synth_mrz_seed_json(session)` | `{ "seedHash" }`. |
| `char *symbolgen_synth_mrz_plan(session, uint32_t index)` | Identity/MRZ/page plan JSON. |
| `char *symbolgen_synth_mrz_render_sample(session, uint32_t index, const uint8_t *rgba, size_t rgba_len, uint32_t width, uint32_t height, const char *mrz_rect_json)` | Applies the degradation pipeline and returns sample JSON. |
| `int32_t symbolgen_synth_mrz_sample_png(session, uint32_t index, SymbolGenBuffer *out)` | PNG bytes. |
| `char *symbolgen_synth_mrz_annotations(session)` | `mrz-benchmark/1.0` JSON. |
| `int32_t symbolgen_synth_mrz_zip(session, SymbolGenBuffer *out)` | STORE-only ZIP archive. |
| `void symbolgen_synth_mrz_close(session)` | Releases the session. |
| `char *symbolgen_synth_taxstamp_render(const char *request_json, const uint8_t *background, size_t background_len, const uint8_t *symbol_png, size_t symbol_len, SymbolGenBuffer *out_png)` | Renders a tax-stamp scene, writes PNG bytes to `out_png` and returns metadata JSON. |

The synth C ABI is compiled in by default (`synth` feature of `symbolgen-ffi`; disable with
`--no-default-features` for a core-only library). On Android the same library exports the JNI
entries behind `com.symbolgen.SymbolGenSynth` (`openBarcodeSession`, `openMrzSession`,
`renderTaxstamp`, with `AutoCloseable` `BarcodeSession` / `MrzSession` wrappers).

## Building the synth WebAssembly bundle

The synth module is built together with the base module by `python tools/build_npm.py`, which runs:

```bash
cargo build -p symbolgen-synth-wasm --target wasm32-unknown-unknown --profile wasm
wasm-bindgen --target web --out-dir sdks/web --out-name symbolgen_synth \
  target/wasm32-unknown-unknown/wasm/symbolgen_synth_wasm.wasm
wasm-bindgen --target no-modules --out-dir /tmp/nm-synth --out-name symbolgen_synth \
  target/wasm32-unknown-unknown/wasm/symbolgen_synth_wasm.wasm
cp /tmp/nm-synth/symbolgen_synth.js sdks/web/symbolgen_synth_glue.js
cp /tmp/nm-synth/symbolgen_synth_bg.wasm sdks/web/symbolgen_synth_bg.wasm
```

`--target web` produces the ESM glue `symbolgen_synth.js` used by `symbolgen-synth.mjs` (browser)
and `symbolgen-synth.node.mjs` (Node.js); `--target no-modules` produces
`symbolgen_synth_glue.js` for the classic `symbolgen-synth-global.js` wrapper and the browser
Worker pool. The shipped files also include `symbolgen_synth_bg.wasm` and the TypeScript
declarations `symbolgen_synth.d.ts` / `symbolgen_synth_bg.wasm.d.ts`. The CI size budget is
1.8 MB raw / 700 KB gzip.
