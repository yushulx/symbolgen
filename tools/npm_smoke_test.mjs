// Node package smoke test for the published npm tarball layout (installed as `@yushulx/symbolgen`).
// Invoked by tools/npm_smoke.mjs after `npm pack` + `npm install` into a temporary project.

import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { fileURLToPath } from 'node:url';

// Loading the wasm must not depend on the current working directory.
process.chdir(tmpdir());

const PNG_MAGIC = [0x89, 0x50, 0x4e, 0x47];

function assertPng(bytes, label) {
  assert.ok(bytes instanceof Uint8Array, `${label}: expected Uint8Array`);
  assert.ok(bytes.length > 100, `${label}: PNG too small (${bytes.length})`);
  assert.deepEqual([...bytes.subarray(0, 4)], PNG_MAGIC, `${label}: bad PNG signature`);
}

assert.match(import.meta.resolve('@yushulx/symbolgen'), /symbolgen\.node\.mjs$/, 'node condition should select symbolgen.node.mjs');

const { SymbolGen, SymbolGenSymbol, default: DefaultSymbolGen } = await import('@yushulx/symbolgen');
assert.equal(SymbolGen, DefaultSymbolGen, 'default export should be SymbolGen');

const sg = await SymbolGen.init();
assert.equal(sg.version, '0.4.0');
assert.ok((await SymbolGen.init()) instanceof SymbolGen, 'repeated init should reuse the wasm instance');

const symbologies = sg.listSymbologies();
assert.equal(symbologies.length, 61);
assert.ok(symbologies.includes('qrcode') && symbologies.includes('datamatrix') && symbologies.includes('patch'));

// ---- encoding / rendering ---------------------------------------------------
const qrRequest = { symbology: 'qrcode', text: 'HELLO', scale: 6, ecLevel: 'H' };
const png = sg.toPng(qrRequest);
assertPng(png, 'toPng');
const svg = sg.toSvg(qrRequest);
assert.ok(svg.startsWith('<svg') && svg.includes('</svg>'), 'toSvg');
const rgba = sg.toRgba(qrRequest);
assert.ok(rgba.width > 0 && rgba.height > 0);
assert.equal(rgba.data.length, rgba.width * rgba.height * 4, 'toRgba byte length');
const matrix = sg.matrix({ symbology: 'datamatrix', text: 'HELLO' });
assert.equal(matrix.width, matrix.height);
assert.equal(matrix.modules.length, matrix.width * matrix.height, 'matrix module count');

// Handle form: encode once, inspect / render multiple times, then free.
const symbol = sg.encode({ symbology: 'pdf417', text: 'HELLO', columns: 4 });
assert.ok(symbol instanceof SymbolGenSymbol);
const structure = symbol.structure();
assert.equal(structure.meta.symbology, 'pdf417');
assert.ok(structure.geometry.width > 0 && structure.geometry.height > 0);
assertPng(symbol.toPng({ scale: 3 }), 'symbol.toPng');
assert.ok(symbol.toSvg({ scale: 3 }).startsWith('<svg'), 'symbol.toSvg');
assert.equal(symbol.matrix({ scale: 3 }).modules.length > 0, true, 'symbol.matrix');
symbol.free();
assert.throws(() => symbol.toPng(), /freed/, 'use-after-free should throw');

// ---- payload profiles -------------------------------------------------------
assert.equal(sg.buildPayload('vin', { wmi: '1HG', vds: 'CM826', year: '2003', plant: 'A', serial: '004352' }), '1HGCM82633A004352');
const report = sg.validatePayload('vin', { vin: '1HGCM82643A004352' });
assert.equal(report.ok, false);
assert.equal(report.issues[0].fix.action, 'setVin');
const parsedVin = sg.parsePayload('vin', '1HGCM82633A004352');
assert.equal(typeof parsedVin, 'object');
assert.equal(sg.payloadProfiles().length, 12);
assert.equal(typeof sg.expectedFields('vin', { vin: '1HGCM82633A004352' }), 'object');

// ---- templates, marks, art QR ------------------------------------------------
assert.equal(sg.templateCatalog().length, 12);
const label = sg.renderTemplate('bare_symbol', { fields: { symbology: 'qrcode', text: 'HELLO' } });
assert.equal(label.template, 'bare_symbol');
assertPng(label.png, 'renderTemplate');
assert.equal(sg.markCatalog().length, 14);
const mark = sg.renderMark('micr', {});
assert.equal(mark.kind, 'micr');
assertPng(mark.png, 'renderMark');
const art = sg.renderArtQr({ text: 'https://example.com/art', moduleSize: 6 });
assert.equal(art.report.scannable, true);
assertPng(art.png, 'renderArtQr');

assert.throws(() => sg.toPng({ symbology: 'not-a-symbology', text: 'X' }), Error, 'unknown symbology should throw');

// ---- low-level wasm export ---------------------------------------------------
const low = await import('@yushulx/symbolgen/wasm');
const lowWasmPath = fileURLToPath(import.meta.resolve('@yushulx/symbolgen/symbolgen_bg.wasm'));
low.initSync({ module: readFileSync(lowWasmPath) });
assert.equal(low.version(), '0.4.0');
assertPng(low.render_png(JSON.stringify(qrRequest)), 'low-level render_png');
assert.equal(low.list_symbologies().includes('qrcode'), true);

// ---- synth module ------------------------------------------------------------
assert.match(import.meta.resolve('@yushulx/symbolgen/synth'), /symbolgen-synth\.node\.mjs$/);
const { SymbolGenSynth } = await import('@yushulx/symbolgen/synth');
assert.equal(await SymbolGenSynth.version(), '0.4.0');
const backgroundNames = await SymbolGenSynth.barcodeBackgroundNames();
assert.equal(backgroundNames.length, 36);

const barcodeSpec = {
  seed: 'smoke',
  samples: 2,
  symbols: 1,
  symbology: 'qrcode',
  degradations: { module: [3, 3], frame: [1.6, 1.6], contrast: [1, 1], crop: [1, 1], scale: [1, 1] },
};
const session = await SymbolGenSynth.openBarcodeSession(barcodeSpec);
assert.equal(session.count(), 2);
assert.equal(session.workers, 0);
const meta0 = session.sampleMeta(0);
assert.equal(meta0.barcodes.length, 1);
const samplePng = session.samplePng(0);
assertPng(samplePng, 'synth samplePng');
const sample0 = session.sample(0);
assert.ok(sample0.blob instanceof Blob, 'synth sample blob');
assert.equal(sample0.blob.size, sample0.png.length);
const annotations = session.annotations();
assert.equal(annotations.format, 'barcode-benchmark/1.0');
assert.equal(annotations.images.length, 2);
const zip = session.buildZip();
assert.ok(zip instanceof Uint8Array && zip[0] === 0x50 && zip[1] === 0x4b, 'synth buildZip');
assert.equal(typeof session.seedInfo().seedHash, 'number');
session.dispose();

const asyncSession = await SymbolGenSynth.openBarcodeSession(barcodeSpec);
let progressCalls = 0;
const samples = await asyncSession.generateAllAsync((done, total) => {
  progressCalls++;
  assert.ok(done >= 1 && done <= total);
});
assert.equal(samples.length, 2);
assert.equal(progressCalls, 2);
assertPng(samples[1].png, 'synth generateAllAsync');
const zipAsync = await asyncSession.buildZipAsync();
assert.ok(zipAsync instanceof Uint8Array && zipAsync[0] === 0x50 && zipAsync[1] === 0x4b, 'synth buildZipAsync');
asyncSession.dispose();

// Explicit background bytes path.
const bgSession = await SymbolGenSynth.openBarcodeSession(
  { ...barcodeSpec, samples: 1 },
  { backgrounds: [{ name: 'concrete', bytes: new Uint8Array(0) }] },
);
assert.equal(bgSession.count(), 1);
assertPng(bgSession.samplePng(0), 'synth explicit background');
bgSession.dispose();

// MRZ two-phase session.
const mrz = await SymbolGenSynth.openMrzSession({ seed: 'smoke', samples: 1, docType: 'passport', degradations: {} });
assert.equal(mrz.count(), 1);
const plan = mrz.plan(0);
assert.equal(plan.docKind, 'passport');
assert.equal(plan.mrz.format, 'TD3');
const W = plan.pageW;
const H = plan.pageH;
const page = new Uint8Array(W * H * 4);
for (let i = 0; i < page.length; i += 4) {
  page[i] = 246;
  page[i + 1] = 246;
  page[i + 2] = 246;
  page[i + 3] = 255;
}
const rendered = mrz.renderSample(0, page, W, H, { textX: 120, textY: 500, textW: 660, textH: 80 });
assert.equal(rendered.mrz.text, plan.mrz.text);
assertPng(mrz.samplePng(0), 'MRZ samplePng');
assert.equal(mrz.annotations().format, 'mrz-benchmark/1.0');
assert.ok(mrz.buildZip()[0] === 0x50, 'MRZ buildZip');
mrz.dispose();

// Tax-stamp scene render.
const tinyPng = Uint8Array.from(Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAEAAAABACAIAAAAlC+aJAAAAgElEQVR4nNXOMREAIBDAsFL/MyKYEYiIH7hGQdY9mzKJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkziJkzh/B6Yef6wCdPV1VzIAAAAASUVORK5CYII=',
  'base64',
));
const scene = await SymbolGenSynth.taxStampRender({
  sceneId: 'smoke-scene',
  region: { id: 'front', type: 'planar', points: [[0.2, 0.25], [0.8, 0.2], [0.82, 0.8], [0.18, 0.85]], fill: 0.82 },
  mode: 'label',
  difficulty: 'clean',
  seed: 'smoke',
  symbolScale: 12,
  quietModules: 4,
}, tinyPng, samplePng);
assertPng(scene.png, 'taxStampRender');
assert.equal(scene.meta.sceneId, 'smoke-scene');
assert.equal(scene.meta.geometry.corners.length, 4);

console.log(
  `Node npm smoke OK: symbolgen ${sg.version}, ${symbologies.length} symbologies, ` +
    `PNG ${png.length} B, synth backgrounds ${backgroundNames.length}, barcode ZIP ${zip.length} B, ` +
    `MRZ ok, scene ${scene.png.length} B`,
);
