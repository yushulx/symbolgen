# symbolgen

Pure-Rust generator for barcodes, QR codes, 2D codes, structured payloads (GS1, AAMVA, BCBP, EMV,
VIN, MRZ, ...), document templates, machine-readable marks and synthetic datasets, compiled to
WebAssembly. One package works in browsers (ES modules or classic script) and Node.js.

**Live demo:** <https://yushulx.me/tools/symbolgen/> — 102 samples rendered in your browser with
this package, from classic barcodes and high-density Dense QR codes to MRZ passport pages, labels,
receipts, stamps and calibration charts.

## Install

```bash
npm install @yushulx/symbolgen
```

## Browser (ES modules)

```html
<script type="module">
  import { SymbolGen } from '@yushulx/symbolgen';

  // Resolves symbolgen_bg.wasm relative to the module by default; pass wasmUrl to override.
  const sg = await SymbolGen.init();

  const png = sg.toPng({ symbology: 'qrcode', text: 'HELLO', scale: 8, ecLevel: 'H' });
  const svg = sg.toSvg({ symbology: 'gs1-128', text: '(01)09501101530003(10)L0001', includetext: true });
  const rgba = sg.toRgba({ symbology: 'datamatrix', text: 'HELLO' });
  const { width, height, modules } = sg.matrix({ symbology: 'datamatrix', text: 'HELLO' });

  const label = sg.renderTemplate('gs1_shipping_label', { fields: { sscc: '109506000000000017' } });
  document.querySelector('#out').src = URL.createObjectURL(new Blob([label.png], { type: 'image/png' }));
</script>
```

With a bundler, keep `symbolgen_bg.wasm` next to the emitted module (or copy it to your public
folder and pass `wasmUrl: '/assets/symbolgen_bg.wasm'`).

## Node.js

Node.js 18 or newer. `SymbolGen.init()` reads the packaged `symbolgen_bg.wasm` from disk
automatically; the API is identical to the browser entry.

```js
import { SymbolGen } from '@yushulx/symbolgen';
import { writeFileSync } from 'node:fs';

const sg = await SymbolGen.init();
console.log(sg.version, sg.listSymbologies().length);

writeFileSync('qr.png', sg.toPng({ symbology: 'qrcode', text: 'HELLO', scale: 8 }));
writeFileSync('label.png', sg.renderTemplate('gs1_shipping_label', {
  fields: { sscc: '109506000000000017' },
}).png);
```

`SymbolGen.init({ wasmUrl })` / `SymbolGen.init({ wasmPath })` accept a filesystem path, a `file:`
or `http(s)` URL, raw wasm bytes (for example `readFileSync(...)`) or a compiled `WebAssembly.Module`.

CommonJS `require('@yushulx/symbolgen')` also works on Node.js 22.12+ (ESM modules without top-level
await).

## Classic script / CDN

```html
<script src="https://cdn.jsdelivr.net/npm/@yushulx/symbolgen@0.4.1/symbolgen-global.js"></script>
<script>
  SymbolGen.toCanvas('canvas-id', { symbology: 'qrcode', text: 'HELLO', scale: 8 });
  const svg = SymbolGen.toSvg({ symbology: 'code128', text: 'ABC-123', includetext: true });
</script>
```

`symbolgen-global.js` loads `symbolgen_glue.js` and `symbolgen_bg.wasm` from the same directory.
The equivalent subpath export is `@yushulx/symbolgen/global`.

## Synthetic datasets (`@yushulx/symbolgen/synth`)

The dataset engine lives in a separate wasm binary (`symbolgen_synth_bg.wasm`) and is loaded on
first use. It works in both browsers and Node.js:

```js
import { SymbolGenSynth } from '@yushulx/symbolgen/synth';

const session = await SymbolGenSynth.openBarcodeSession({
  seed: 'monday',
  samples: 2,
  symbols: 1,
  symbology: 'qrcode',
  degradations: { module: [3, 4], frame: [1.4, 2.2], rotate: [-6, 6], noise: [0, 6] },
});
const sample = session.sample(0);       // { meta, png, blob }
const zip = session.buildZip();         // Uint8Array (STORE archive with annotations.json)
session.dispose();
```

- `openMrzSession(spec)` returns a two-phase MRZ dataset session (`plan`, `renderSample`, ...).
- `taxStampRender(request, backgroundBytes, symbolPngBytes)` renders a tax-stamp scene.
- In browsers `generateAllAsync()` / `buildZipAsync()` use a Worker pool by default; pass
  `{ workers: 0 }` for the main thread. In Node.js generation always runs on the main thread.
- The classic-script variant is `symbolgen-synth-global.js` (subpath `@yushulx/symbolgen/synth-global`).

## Low-level WASM bindings

`@yushulx/symbolgen/wasm` exposes the raw wasm-bindgen surface (`encode_json`, `render_png`, `render_svg`,
`render_rgba`, `module_matrix`, payload/template/mark/art-QR functions and `init`/`initSync`):

```js
import init, { render_png, version } from '@yushulx/symbolgen/wasm';
import { readFileSync } from 'node:fs';

const wasmUrl = import.meta.resolve('@yushulx/symbolgen/symbolgen_bg.wasm');
await init({ module_or_path: readFileSync(new URL(wasmUrl)) });
const png = render_png(JSON.stringify({ symbology: 'qrcode', text: 'HELLO', scale: 8 }));
```

## Package layout

| Path | Purpose |
| --- | --- |
| `symbolgen.mjs` / `symbolgen.node.mjs` | High-level `SymbolGen` API (browser / Node.js entry). |
| `symbolgen.js`, `symbolgen_bg.wasm`, `symbolgen.d.ts` | wasm-bindgen ESM glue and base wasm. |
| `symbolgen-global.js`, `symbolgen_glue.js` | Classic-script global `SymbolGen` API. |
| `symbolgen-synth.mjs` / `symbolgen-synth.node.mjs` | Synth ESM API (browser / Node.js entry). |
| `symbolgen-synth-global.js`, `symbolgen_synth_glue.js`, `symbolgen_synth.js` | Synth classic-script API and glue. |
| `symbolgen_synth_bg.wasm` | Dedicated dataset-engine wasm. |
| `symbolgen.d.mts`, `symbolgen-synth.d.mts` | High-level TypeScript declarations. |

The engine is single-threaded and needs no `SharedArrayBuffer`, COOP or COEP headers. Serve
`.wasm` files as `application/wasm` when hosting the browser build yourself.

## Documentation

Full API, payload profiles, templates, marks and dataset schemas:
https://github.com/yushulx/symbolgen#readme

## License

MIT OR Apache-2.0. Encoder behaviour and tables were developed with reference to the MIT-licensed
Barcode Writer in Pure PostScript / bwip-js project; see `NOTICE` and `LICENSES/BWIPP-MIT.txt`.
