# Web / WebAssembly guide

## Download

[`symbolgen-web.tar.gz`](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-web.tar.gz)
(wasm32, built with `wasm-bindgen 0.2.130`).

```bash
curl -LO https://github.com/yushulx/symbolgen/releases/latest/download/SHA256SUMS.txt
curl -LO https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-web.tar.gz
sha256sum -c SHA256SUMS.txt --ignore-missing
mkdir -p vendor/symbolgen && tar -xzf symbolgen-web.tar.gz -C vendor/symbolgen
```

Archive layout:

| File | Purpose |
| --- | --- |
| `symbolgen.mjs` | **Recommended** high-level ESM API for browsers (`SymbolGen` class, promise-based init). |
| `symbolgen.node.mjs` | High-level ESM API for Node.js (same API; `SymbolGen.init()` reads the packaged wasm with `node:fs`). |
| `symbolgen.js` | `wasm-bindgen --target web` ES module glue (default export `init`, named exports below). |
| `symbolgen_bg.wasm` | Base WebAssembly binary, about 1.49 MB raw / 606 KB gzip. |
| `symbolgen.d.ts`, `symbolgen.d.mts`, `symbolgen_bg.wasm.d.ts` | TypeScript declarations (low-level wasm-bindgen exports and high-level ESM API). |
| `symbolgen-global.js` | Classic-script API exposing the synchronous global `SymbolGen` object. |
| `symbolgen_glue.js` | `wasm-bindgen --target no-modules` glue loaded by `symbolgen-global.js`. |
| `symbolgen-synth.mjs` | High-level ESM dataset API for browsers (`SymbolGenSynth`). |
| `symbolgen-synth.node.mjs` | High-level ESM dataset API for Node.js (same API, main-thread generation). |
| `symbolgen_synth.js` | `wasm-bindgen --target web` ES module glue loaded by the synth ESM wrappers. |
| `symbolgen-synth-global.js` | Classic-script dataset engine API (`window.SymbolGenSynth`, asynchronous, loaded on demand). |
| `symbolgen_synth_bg.wasm` | Dedicated synth WebAssembly binary, about 1.21 MB raw / 514 KB gzip. |
| `symbolgen_synth_glue.js`, `symbolgen_synth.d.ts`, `symbolgen_synth_bg.wasm.d.ts` | no-modules glue and TypeScript declarations for the synth module. |
| `package.json` | npm manifest (`@yushulx/symbolgen` package, browser and Node.js export conditions). |

The engine is single-threaded; no `SharedArrayBuffer`, COOP or COEP headers are required. For
parallel batch generation run several independent instances in Web Workers.

## JavaScript API

### High-level ESM wrapper (`symbolgen.mjs`, recommended)

Works directly with `<script type="module">` and without a bundler:

```html
<script type="module">
  import { SymbolGen } from './vendor/symbolgen/symbolgen.mjs';

  const sg = await SymbolGen.init({ wasmUrl: './vendor/symbolgen/symbolgen_bg.wasm' });

  // One-shot helpers accept a flat request: symbology, text, encode + render options.
  const request = { symbology: 'qrcode', text: 'HELLO', scale: 8, ecLevel: 'H' };
  const png = sg.toPng(request);        // Uint8Array (PNG)
  const svg = sg.toSvg(request);        // string
  const rgba = sg.toRgba(request);      // { width, height, data: Uint8Array } (RGBA8)

  const blob = new Blob([png], { type: 'image/png' });
  document.querySelector('#out').src = URL.createObjectURL(blob);

  // Handle form: encode once logically, render or inspect multiple times.
  const symbol = sg.encode({ symbology: 'pdf417', text: 'HELLO', columns: 4 });
  const structure = symbol.structure();                 // Symbol JSON object
  const matrix = symbol.matrix();                       // { width, height, modules: Uint8Array }
  const preview = symbol.toSvg({ scale: 4, includetext: true });
  console.log(structure.meta, matrix.width, matrix.height, preview.length);
  symbol.free();                                        // invalidates the handle

  // Payload profiles.
  const report = sg.validatePayload('gs1', { gtin: '0950600013435', lot: 'L2601A' });
  const hri = sg.buildPayload('gs1', { gtin: '0950600013435', lot: 'L2601A' });
  const parsed = sg.parsePayload('auto', hri);
  console.log(sg.version, sg.listSymbologies().length, report.ok, parsed);

  // Document templates, non-barcode marks and art QR.
  const label = sg.renderTemplate('gs1_shipping_label', { fields: { sscc: '109506000000000017' } });
  console.log(label.widthMm, label.png.length);
  const sheet = sg.renderMark('omr', { fields: { questions: 12 } });
  console.log(sheet.meta.answers.length);
  const art = sg.renderArtQr({ text: 'https://example.com', shape: 'rounded' });
  console.log(art.report.scannable, art.report.contrastRatio);
</script>
```

`SymbolGen` methods:

| Method | Returns | Notes |
| --- | --- | --- |
| `SymbolGen.init({ wasmUrl? })` | `Promise<SymbolGen>` | Browser: `wasmUrl` defaults to `new URL('symbolgen_bg.wasm', import.meta.url)`. Node.js: `wasmUrl`/`wasmPath` accept a path, URL, bytes or `WebAssembly.Module`; defaults to the packaged `symbolgen_bg.wasm`. |
| `version` (property) | string | Library version. |
| `listSymbologies()` | string array | The 61 supported symbology names. |
| `templateCatalog()` | array | Document template metadata (`{ id, description }`). |
| `markCatalog()` | array | Non-barcode mark metadata (`{ id, description }`). |
| `renderTemplate(template, request)` | object | `{ ...templateMeta, png: Uint8Array }`. |
| `renderMark(kind, request)` | object | `{ ...markMeta, png: Uint8Array }`. |
| `renderArtQr(request)` | object | `{ ...artQrMeta, png: Uint8Array }` with the scannability report. |
| `encode(request)` | `SymbolGenSymbol` | `request` carries `symbology`, `text` and options. |
| `toPng(request)`, `toSvg(request)`, `toRgba(request)`, `matrix(request)` | `Uint8Array`, string, `{width,height,data}`, `{width,height,modules}` | One-shot encode and render. |
| `payloadProfiles()` | array | Profile metadata. |
| `buildPayload(profile, fields)` | string | Canonical payload. |
| `validatePayload(profile, fields)` | object | ValidationResult. |
| `parsePayload(profile, rawText)` | object | ParseResult (`profile` may be `"auto"`). |
| `applyFix(fields, fix)` | object | Updated fields. |
| `expectedFields(profile, fields)` | object | Independent ground-truth fields. |

`SymbolGenSymbol` methods: `structure()`, `renderRgba(renderOptions)`, `toPng(renderOptions)`,
`toSvg(renderOptions)`, `matrix(renderOptions)`, `free()`. Render options are merged over the
original request. `free()` marks the handle unusable so use-after-free fails fast.

`matrix(request)` returns `{ width, height, modules }` where `modules` is a row-major `Uint8Array`
of `0`/`1` values for the core symbol without quiet zone. Linear symbols produce a single-row
matrix; PDF417 and all 2D symbols return their module grid.

Errors are thrown as standard `Error` objects whose message comes from the native engine.

### Node.js (`@yushulx/symbolgen` package)

The npm package manifest maps the `node` export condition to `symbolgen.node.mjs`, a Node.js entry
with the same API as `symbolgen.mjs`. `SymbolGen.init()` reads the packaged `symbolgen_bg.wasm` from
disk with `node:fs` instead of fetching a URL, so no extra setup is required:

```js
import { SymbolGen } from '@yushulx/symbolgen';
import { writeFileSync } from 'node:fs';

const sg = await SymbolGen.init();
writeFileSync('qr.png', sg.toPng({ symbology: 'qrcode', text: 'HELLO', scale: 8 }));
```

`wasmUrl` / `wasmPath` accept a filesystem path, a `file:` or `http(s)` URL, raw wasm bytes (for
example `readFileSync(...)`) or a compiled `WebAssembly.Module`. The synth module follows the same
pattern: `import { SymbolGenSynth } from '@yushulx/symbolgen/synth'` resolves to `symbolgen-synth.node.mjs`
and generates on the main thread (the browser Worker pool is not used). Node.js 18+ supports the
ESM entries; CommonJS `require('@yushulx/symbolgen')` works on Node.js 22.12+ (the ESM graph has no
top-level await). The low-level `@yushulx/symbolgen/wasm` subpath exposes the raw wasm-bindgen exports and
expects an explicit `init({ module_or_path })` in Node.js (see the package `README.md`).

### Low-level wasm-bindgen exports (`symbolgen.js`)

If you prefer the raw wasm-bindgen surface (typed in `symbolgen.d.ts`):

```js
import init, {
  version, list_symbologies, encode_json, render_png, render_svg, render_rgba,
  module_matrix, payload_validate, template_png, mark_png, art_qr_meta
} from './symbolgen.js';

await init({ module_or_path: './symbolgen_bg.wasm' });
const svg = render_svg(JSON.stringify({ symbology: 'qrcode', text: 'HELLO', scale: 8 }));
```

| Export | Input | Output |
| --- | --- | --- |
| `version()` | — | version string |
| `list_symbologies()` | — | JSON array string |
| `encode_json(request_json)` | JSON string | Symbol JSON string |
| `render_png(request_json)` | JSON string | `Uint8Array` |
| `render_svg(request_json)` | JSON string | string |
| `render_rgba(request_json)` | JSON string | `{ width, height, data: Uint8Array }` |
| `module_matrix(request_json)` | JSON string | `ModuleMatrix` (`width`, `height`, `modules`, `free()`) |
| `payload_build(profile, fields_json)` | strings | string |
| `payload_validate(profile, fields_json)` | strings | JSON string |
| `payload_parse(profile, raw)` | strings | JSON string |
| `payload_apply_fix(fields_json, fix_json)` | strings | JSON string |
| `payload_expected(profile, fields_json)` | strings | JSON string |
| `payload_profiles()` | — | JSON string |
| `template_catalog()` | — | JSON string |
| `template_png(template, request_json)` | strings | `Uint8Array` |
| `template_meta(template, request_json)` | strings | JSON string |
| `mark_catalog()` | — | JSON string |
| `mark_png(kind, request_json)` | strings | `Uint8Array` |
| `mark_meta(kind, request_json)` | strings | JSON string |
| `art_qr_png(request_json)` | JSON string | `Uint8Array` |
| `art_qr_meta(request_json)` | JSON string | JSON string |

### Classic-script global API (`symbolgen-global.js`)

For pages without a module loader, `symbolgen-global.js` exposes a synchronous global `SymbolGen`
object. It loads `symbolgen_glue.js` and `symbolgen_bg.wasm` synchronously from the same directory
as the script; query string parameters such as `?v=0.4.1` are forwarded to both requests.

```html
<script src="./vendor/symbolgen/symbolgen-global.js?v=0.4.1"></script>
<script>
  SymbolGen.toCanvas('barcode', {
    symbology: 'gs1-128',
    text: '(01)09501101530003(10)L0001',
    scale: 3,
    height: 12,
    includetext: true,
    textxalign: 'center',
    backgroundcolor: 'FFFFFF'
  });

  const svg = SymbolGen.toSvg({ symbology: 'qrcode', text: 'HELLO', scale: 8 });
  const matrix = SymbolGen.matrix({ symbology: 'datamatrix', text: 'HELLO' });
  // matrix: { width, height, modules: Uint8Array }
</script>
```

| Method | Behaviour |
| --- | --- |
| `toCanvas(canvasOrId, request)` | Synchronous. Draws into the canvas element (or element id) and returns the canvas. `(request, canvas)` argument order is also accepted. |
| `toSvg(request)` | Synchronous. Returns an SVG XML string. |
| `toPng(request)` | Synchronous. Returns PNG bytes as a `Uint8Array`. |
| `toRgba(request)` | Synchronous. Returns `{ width, height, data: Uint8Array }` (RGBA8). |
| `structure(request)` | Synchronous. Returns the structure-annotated `Symbol` object. |
| `matrix(request)` | Synchronous. Returns `{ width, height, modules: Uint8Array }`. |
| `listSymbologies()` | Array of the 61 supported symbology names. |
| `version` (property) | Library version string. |
| `payloadProfiles()`, `validatePayload(profile, fields)`, `buildPayload(profile, fields)`, `parsePayload(profile, raw)`, `applyFix(fields, fix)`, `expectedFields(profile, fields)` | Payload profile helpers matching the ESM wrapper. |
| `templateCatalog()`, `markCatalog()`, `renderTemplate(template, request)`, `renderMark(kind, request)`, `renderArtQr(request)` | Template/mark/art QR helpers matching the ESM wrapper (`renderTemplate`/`renderMark` return `{ ...meta, png }`). |

Requests use the same flat object as every other SymbolGen binding: `symbology`, `text` and
option keys (`scale`, `height`, `ecLevel`, `includetext`, `paddingwidth`, `backgroundcolor`, ...).
The ESM and classic-script wrappers also accept `bytes` as a `Uint8Array`, any `ArrayBuffer` view
or an `ArrayBuffer`; it is converted to the JSON byte array the engine expects, and `text` can be
omitted when `bytes` is non-empty (raw QR byte-mode payloads such as animated-QR chunks).
See the [C ABI reference](../api/c-abi.md#request-json) for the full option list.

## Hosting requirements

- **Serve over HTTP(S)**; `file://` pages cannot load the glue and WASM through XHR/fetch.
- **MIME type**: serve `.wasm` as `application/wasm`. IIS, nginx, Apache, GitHub Pages and most
  static hosts already do. If the file is returned as `text/plain` or HTML, wasm compilation fails;
  check the Network panel for `symbolgen_bg.wasm`.
- **Caching**: use a version query (`symbolgen-global.js?v=0.4.1`, `symbolgen.mjs?v=0.4.1`) or
  immutable hashed filenames and update it when you replace the files. The ESM wrapper can pass
  `wasmUrl` with your own version.
- **No COOP/COEP or threads**: the binary is single-threaded. Multi-threaded batch work is done
  with multiple Web Workers, each loading its own instance.

### Content Security Policy

- **ESM path** (`symbolgen.mjs` / `symbolgen.js`): uses `fetch` and `WebAssembly.instantiateStreaming`;
  under a strict CSP allow `script-src 'self'` and `'wasm-unsafe-eval'` (required by current Chrome
  for WebAssembly). No `'unsafe-eval'` is needed.
- **Classic global path** (`symbolgen-global.js`): evaluates the no-modules glue with indirect
  `eval`, so pages with a strict CSP must allow `'unsafe-eval'`. Extension pages such as Chrome
  Manifest V3, which forbid `'unsafe-eval'`, should use the ESM path instead.

## Build from source

```bash
cargo build -p symbolgen-wasm --target wasm32-unknown-unknown --profile wasm
cargo build -p symbolgen-synth-wasm --target wasm32-unknown-unknown --profile wasm

wasm-bindgen --target web --out-dir sdks/web --out-name symbolgen \
  target/wasm32-unknown-unknown/wasm/symbolgen_wasm.wasm
wasm-bindgen --target no-modules --out-dir /tmp/nm --out-name symbolgen \
  target/wasm32-unknown-unknown/wasm/symbolgen_wasm.wasm
cp /tmp/nm/symbolgen.js sdks/web/symbolgen_glue.js

wasm-bindgen --target web --out-dir sdks/web --out-name symbolgen_synth \
  target/wasm32-unknown-unknown/wasm/symbolgen_synth_wasm.wasm
wasm-bindgen --target no-modules --out-dir /tmp/nm-synth --out-name symbolgen_synth \
  target/wasm32-unknown-unknown/wasm/symbolgen_synth_wasm.wasm
cp /tmp/nm-synth/symbolgen_synth.js sdks/web/symbolgen_synth_glue.js
cp /tmp/nm-synth/symbolgen_synth_bg.wasm sdks/web/symbolgen_synth_bg.wasm
```

Each pair of `wasm-bindgen` invocations must use the same `--out-name` so the glue's import module
name matches the shared wasm binary. `python tools/build_npm.py` runs all of these commands,
refreshes `sdks/web`, and assembles the publishable npm package in `dist/npm`.

## Publishing the npm package

`sdks/web/package.json` is the npm manifest. Assemble the package and verify the packed tarball
before publishing:

```bash
python tools/build_npm.py              # cargo build + wasm-bindgen (web + no-modules) + assemble
# or: python tools/build_npm.py --skip-build   # reuse existing sdks/web artifacts

node tools/npm_smoke.mjs dist/npm      # npm pack + temp install + Node ESM/CJS/synth smoke test
cd dist/npm && npm login && npm publish --access public
```

The build script checks that `sdks/web/package.json` and `Cargo.toml` carry the same version and
that every runtime file is listed in the manifest's `files` array. `dist/npm` is self-contained:
it includes `package.json`, the runtime JS/wasm/type files, `README.md` and the licence files.
Publishing can also be run from the repository root as `npm publish dist/npm --access public`.

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| `failed to load ...symbolgen_bg.wasm (HTTP 404)` | Keep `symbolgen-global.js`, `symbolgen_glue.js` and `symbolgen_bg.wasm` in the same directory; ESM pages resolve `symbolgen_bg.wasm` relative to `symbolgen.js` or via `wasmUrl`. |
| `WebAssembly: expected magic word` or compile error | The `.wasm` response is not a valid WASM file (often an HTML 404 or wrong MIME). Serve it as `application/wasm`. |
| `Refused to evaluate a string as JavaScript because 'unsafe-eval' is not allowed` | Use the ESM path (`symbolgen.mjs`), or allow `'unsafe-eval'` for the classic global script. |
| `SharedArrayBuffer`/COOP errors | Not caused by SymbolGen; the engine never uses threads or shared memory. Check other scripts on the page. |
| Slow first render in classic mode | Compiling ~1.2 MB of WASM blocks the main thread once per page; reuse the loaded page state and use Workers for batch workloads. |


## Synthetic datasets (`SymbolGenSynth`)

The base bundle renders symbols; the separate `symbolgen-synth-global.js` bundle generates
reproducible degraded datasets and scene renders from `symbolgen_synth_bg.wasm`:

```html
<script src="./vendor/symbolgen/symbolgen-global.js"></script>
<script src="./vendor/symbolgen/symbolgen-synth-global.js"></script>
<script>
  async function build() {
    const session = await SymbolGenSynth.openBarcodeSession({
      seed: 'monday', samples: 2, symbols: 2, symbology: 'mixed',
      difficulty: true,
      degradations: { module: [3, 4], frame: [1.4, 2.2], rotate: [-6, 6], noise: [0, 6] }
    }, { backgroundsBaseUrl: './backgrounds/' });
    for (let i = 0; i < session.count(); i++) {
      const sample = session.sample(i);       // { meta, png, blob }
      console.log(sample.meta.name, sample.meta.width, sample.meta.barcodes);
    }
    const annotation = session.annotations(); // barcode-benchmark/1.0 object
    const zip = session.buildZip();           // Uint8Array (STORE archive)
    session.dispose();
  }
</script>
```

`SymbolGenSynth` methods:

| Method | Returns | Notes |
| --- | --- | --- |
| `ready()` | `Promise` | Loads the synth glue and wasm on first call; safe to call repeatedly. |
| `version()` | `Promise<string>` | Synth module version. |
| `barcodeBackgroundNames()` | `Promise<string[]>` | Built-in background names (36). |
| `openBarcodeSession(spec, options?)` | `Promise<session>` | `options.backgroundsBaseUrl` preloads `<name>.webp` artwork; `options.workers` (number, `'auto'`, or `0`) controls the parallel Worker pool used by the async methods. Session: `count()`, `workers`, `sampleMeta(i)`, `samplePng(i)`, `sample(i)`, `generateAllAsync(onProgress)`, `buildZipAsync(onProgress)`, `annotations()`, `buildZip()`, `seedInfo()`, `dispose()`. |
| `openMrzSession(spec)` | `Promise<session>` | Two-phase MRZ dataset: `plan(i)` returns the identity/MRZ text; draw the document face, then `renderSample(i, rgba, width, height, mrzRect)`; read `samplePng(i)`, `annotations()`, `buildZip()`, `dispose()`. |
| `taxStampRender(request, backgroundBytes, symbolPngBytes)` | `Promise<{png, meta}>` | Renders a planar/cylindrical tax-stamp scene from a request object, background PNG/WebP bytes and symbol PNG bytes. |

For larger datasets call `generateAllAsync(onProgress)` and `buildZipAsync(onProgress)`: the
wrapper renders samples in a pool of Web Workers (`workers: 'auto'` or omitted resolves to
`hardwareConcurrency - 1`, clamped to 4; `workers: 0` forces the main thread), imports each
returned sample into the main session and then builds annotations/ZIP without re-rendering.
Workers are created from a blob URL and load `symbolgen_synth_glue.js` and
`symbolgen_synth_bg.wasm` from the same directory as the wrapper. If Workers or blob URLs are
blocked the wrapper falls back to the main-thread loop automatically.

The classic wrapper loads its glue with indirect `eval`, so CSP policies that allow classic
scripts must include `'unsafe-eval'` for the synth module. For the worker pool, add
`worker-src blob:` (and keep the synth scripts reachable from workers). The module is only
fetched when one of the methods above is called.
