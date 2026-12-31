// Node smoke test for the dedicated SymbolGen Synth WebAssembly module.
//
// Usage: node tools/wasm_synth_smoke.mjs [sdks/web]
//
// Loads the no-modules glue in a VM context, initializes it with the wasm
// bytes, and exercises the barcode dataset session, the MRZ two-phase session
// and the tax-stamp scene renderer, including annotation schemas and ZIP
// structure.

import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import vm from 'node:vm';

const webDir = resolve(process.argv[2] || join(import.meta.dirname, '..', 'sdks', 'web'));

function assert(condition, message) {
  if (!condition) throw new Error(`synth wasm smoke failed: ${message}`);
}

const glue = readFileSync(join(webDir, 'symbolgen_synth_glue.js'), 'utf8');
const wasmBytes = readFileSync(join(webDir, 'symbolgen_synth_bg.wasm'));
const sandbox = {
  console,
  TextEncoder,
  TextDecoder,
  WebAssembly,
  URL,
  Response,
  Request,
  Blob,
  Uint8Array,
  Int8Array,
  Uint16Array,
  Int32Array,
  Uint32Array,
  Float32Array,
  Float64Array,
  ArrayBuffer,
  DataView,
  Error,
  Promise,
  setTimeout,
  clearTimeout,
};
sandbox.globalThis = sandbox;
sandbox.self = sandbox;
vm.createContext(sandbox);
vm.runInContext(glue + '\n;globalThis.__wb = wasm_bindgen;', sandbox);
const wb = sandbox.__wb;
await wb(wasmBytes);

const version = wb.synth_version();
assert(/^\d+\.\d+\.\d+/.test(version), `unexpected version ${version}`);
assert(version === '0.3.0', `expected version 0.3.0, got ${version}`);

const backgroundNames = JSON.parse(wb.barcode_background_names_json());
assert(Array.isArray(backgroundNames) && backgroundNames.length === 36, 'expected 36 background names');
assert(backgroundNames.includes('concrete'), 'background list mismatch');

// ---- Barcode dataset -------------------------------------------------------
const barcodeSpec = {
  seed: 'smoke',
  samples: 1,
  symbols: 1,
  symbology: 'qrcode',
  degradations: { module: [3, 3], frame: [1.6, 1.6], contrast: [1, 1], crop: [1, 1], scale: [1, 1] },
};
const barcode = new wb.SynthBarcodeSession(JSON.stringify(barcodeSpec));
assert(barcode.count() === 1, 'barcode count');
const barcodeMetaText = barcode.sample_meta_json(0);
const barcodeMeta = JSON.parse(barcodeMetaText);
assert(barcodeMeta.barcodes.length === 1, 'barcode meta count');
assert(barcodeMeta.barcodes[0].format === 'QR_CODE', 'barcode format');
assert(typeof barcodeMeta.pixelsPerModule === 'number' && barcodeMeta.pixelsPerModule > 0, 'pixelsPerModule');
const barcodePng = barcode.sample_png(0);
assert(barcodePng.length > 1000 && barcodePng[0] === 0x89 && barcodePng[1] === 0x50, 'barcode PNG signature');
const barcodeAnnotation = JSON.parse(barcode.annotations_json());
assert(barcodeAnnotation.format === 'barcode-benchmark/1.0', 'barcode annotation schema');
assert(barcodeAnnotation.images.length === 1, 'barcode annotation image count');
assert(barcodeAnnotation.images[0].barcodes[0].text === barcodeMeta.barcodes[0].text, 'barcode ground truth');
assert(barcodeAnnotation.images[0].barcodes[0].points.length === 4, 'barcode quad');
const barcodeZip = barcode.build_zip();
assert(barcodeZip[0] === 0x50 && barcodeZip[1] === 0x4b && barcodeZip[2] === 3 && barcodeZip[3] === 4, 'barcode ZIP header');

// A second session importing the rendered sample must reuse it verbatim.
const imported = new wb.SynthBarcodeSession(JSON.stringify(barcodeSpec));
imported.import_sample(0, barcodeMetaText, barcodePng);
assert(imported.sample_png(0).length === barcodePng.length, 'imported PNG length');
assert(imported.annotations_json() === barcode.annotations_json(), 'imported annotations');
assert(imported.build_zip().length === barcodeZip.length, 'imported ZIP length');
imported.free();
barcode.free();

// ---- MRZ dataset -----------------------------------------------------------
const mrz = new wb.SynthMrzSession(JSON.stringify({ seed: 'smoke', samples: 1, docType: 'passport', degradations: {} }));
const plan = JSON.parse(mrz.plan_json(0));
assert(plan.docKind === 'passport' && plan.mrz.format === 'TD3', 'MRZ plan format');
const mrzLines = plan.mrz.text.split('\n');
assert(mrzLines.length === 2 && mrzLines[0].length === 44, 'MRZ TD3 lines');
const W = plan.pageW;
const H = plan.pageH;
const rgba = new Uint8Array(W * H * 4);
for (let i = 0; i < rgba.length; i += 4) {
  rgba[i] = 246;
  rgba[i + 1] = 246;
  rgba[i + 2] = 246;
  rgba[i + 3] = 255;
}
for (let y = 500; y < 580; y++) {
  for (let x = 120; x < 780; x++) {
    const o = (y * W + x) * 4;
    rgba[o] = 20;
    rgba[o + 1] = 20;
    rgba[o + 2] = 20;
  }
}
const mrzMeta = JSON.parse(mrz.render_sample(0, rgba, W, H, JSON.stringify({ textX: 120, textY: 500, textW: 660, textH: 80 })));
assert(mrzMeta.mrz.text === plan.mrz.text, 'MRZ rendered text');
const mrzPng = mrz.sample_png(0);
assert(mrzPng[0] === 0x89 && mrzPng[1] === 0x50, 'MRZ PNG signature');
const mrzAnnotation = JSON.parse(mrz.annotations_json());
assert(mrzAnnotation.format === 'mrz-benchmark/1.0', 'MRZ annotation schema');
assert(mrzAnnotation.images[0].mrz.fields.documentNumber === plan.record.docNumber, 'MRZ ground truth');
const mrzZip = mrz.build_zip();
assert(mrzZip[0] === 0x50 && mrzZip[1] === 0x4b, 'MRZ ZIP header');
mrz.free();

// ---- Tax stamp scene -------------------------------------------------------
const tinyPng = Uint8Array.from(Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAgElEQVR4nNXOMREAIBDAsFL/MyKYEYiIH7hGQdY9mzKJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkzh/B6Yef6wCdPV1VzIAAAAASUVORK5CYII=',
  'base64',
));
const taxstampReq = {
  sceneId: 'smoke-scene',
  region: {
    id: 'front',
    type: 'planar',
    points: [[0.2, 0.25], [0.8, 0.2], [0.82, 0.8], [0.18, 0.85]],
    fill: 0.82,
  },
  mode: 'label',
  difficulty: 'clean',
  seed: 'smoke',
  symbolScale: 12,
  quietModules: 4,
};
// Use the clean QR sample as the symbol bitmap; give it a realistic scale.
const taxBarcode = new wb.SynthBarcodeSession(JSON.stringify({
  seed: 'smoke-symbol',
  samples: 1,
  symbols: 1,
  symbology: 'qrcode',
  degradations: { module: [2, 2], frame: [1.2, 1.2], contrast: [1, 1], crop: [1, 1], scale: [1, 1] },
}));
const taxSymbolPng = taxBarcode.sample_png(0);
taxBarcode.free();
const rendered = wb.taxstamp_render(JSON.stringify(taxstampReq), tinyPng, taxSymbolPng);
const scenePng = rendered.get_png();
const sceneMeta = JSON.parse(rendered.get_meta_json());
rendered.free();
assert(scenePng[0] === 0x89 && scenePng[1] === 0x50, 'scene PNG signature');
assert(sceneMeta.sceneId === 'smoke-scene' && sceneMeta.printMode === 'label', 'scene metadata');
assert(sceneMeta.geometry.corners.length === 4, 'scene geometry corners');

console.log(`synth WASM smoke OK: version ${version}, ${backgroundNames.length} backgrounds, barcode ${barcodePng.length} B, mrz ${mrzPng.length} B, scene ${scenePng.length} B`);
