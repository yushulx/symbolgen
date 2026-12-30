// Node smoke test for the generated WebAssembly bindings.
//
// Usage: node tools/wasm_smoke.mjs [sdks/web]
//
// Copies the ES module glue next to the wasm file into a temporary directory as `.mjs` so Node
// can import it without a package.json, initializes it synchronously and exercises encoding,
// rendering, module matrices and payload helpers.

import { copyFileSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const webDir = resolve(process.argv[2] || join(import.meta.dirname, '..', 'sdks', 'web'));
const work = mkdtempSync(join(tmpdir(), 'symbolgen-wasm-'));

function assert(condition, message) {
  if (!condition) throw new Error(`wasm smoke failed: ${message}`);
}

try {
  copyFileSync(join(webDir, 'symbolgen.js'), join(work, 'symbolgen.mjs'));
  copyFileSync(join(webDir, 'symbolgen_bg.wasm'), join(work, 'symbolgen_bg.wasm'));

  const wasm = await import(pathToFileURL(join(work, 'symbolgen.mjs')).href);
  wasm.initSync({ module: readFileSync(join(work, 'symbolgen_bg.wasm')) });

  const version = wasm.version();
  assert(/^\d+\.\d+\.\d+/.test(version), `unexpected version ${version}`);

  const symbologies = JSON.parse(wasm.list_symbologies());
  assert(Array.isArray(symbologies) && symbologies.length === 60, 'expected 60 symbologies');
  assert(symbologies.includes('patch') && symbologies.includes('qrcode'), 'missing patch/qrcode');
  for (const name of ['rmqr', 'hanxin', 'gridmatrix', 'mailmark', 'japanpost', 'fim', 'telepen', 'pharmacode2', 'ean2', 'ean5']) {
    assert(symbologies.includes(name), `missing ${name}`);
  }

  const request = JSON.stringify({ symbology: 'qrcode', text: 'HELLO', scale: 6, ecLevel: 'H' });
  const structure = JSON.parse(wasm.encode_json(request));
  assert(structure.meta.symbology === 'qrcode', 'encode_json symbology mismatch');
  assert(structure.geometry.width === 21 && structure.geometry.height === 21, 'unexpected QR size');

  const png = wasm.render_png(request);
  assert(png instanceof Uint8Array && png.length > 100, 'render_png returned no bytes');
  assert(png[0] === 0x89 && png[1] === 0x50 && png[2] === 0x4e && png[3] === 0x47, 'bad PNG signature');

  const svg = wasm.render_svg(request);
  assert(typeof svg === 'string' && svg.startsWith('<svg'), 'render_svg did not return SVG');

  const rgba = wasm.render_rgba(request);
  assert(rgba.width > 0 && rgba.height > 0, 'render_rgba has no size');
  assert(rgba.data.length === rgba.width * rgba.height * 4, 'render_rgba byte length mismatch');

  const matrix = wasm.module_matrix(JSON.stringify({ symbology: 'datamatrix', text: 'HELLO' }));
  assert(matrix.width === matrix.height && matrix.modules.length === matrix.width * matrix.height, 'module_matrix mismatch');

  const patch = wasm.module_matrix(JSON.stringify({ symbology: 'patch', text: 'Patch 2' }));
  assert(patch.width === 20 && patch.height === 1, 'patch matrix size mismatch');

  const vin = wasm.payload_build(
    'vin',
    JSON.stringify({ wmi: '1HG', vds: 'CM826', year: '2003', plant: 'A', serial: '004352' }),
  );
  assert(vin === '1HGCM82633A004352', 'payload_build VIN mismatch');

  const report = JSON.parse(
    wasm.payload_validate('vin', JSON.stringify({ vin: '1HGCM82643A004352' })),
  );
  assert(report.ok === false && report.issues[0].fix.action === 'setVin', 'payload_validate fix mismatch');

  assert(JSON.parse(wasm.payload_profiles()).length === 12, 'expected 12 payload profiles');

  const templates = JSON.parse(wasm.template_catalog());
  assert(Array.isArray(templates) && templates.length === 12, 'expected 12 templates');
  const templateReq = JSON.stringify({ fields: { symbology: 'qrcode', text: 'HELLO' } });
  const templatePng = wasm.template_png('bare_symbol', templateReq);
  assert(templatePng instanceof Uint8Array && templatePng[0] === 0x89, 'template_png failed');
  const templatePdf = wasm.template_pdf('bare_symbol', templateReq);
  assert(templatePdf.length > 100 && templatePdf[0] === 0x25 && templatePdf[1] === 0x50, 'template_pdf failed');
  const templateMeta = JSON.parse(wasm.template_meta('bare_symbol', templateReq));
  assert(templateMeta.template === 'bare_symbol' && templateMeta.width > 50, 'template_meta failed');

  const marks = JSON.parse(wasm.mark_catalog());
  assert(Array.isArray(marks) && marks.length === 14, 'expected 14 marks');
  const markPng = wasm.mark_png('micr', '{}');
  assert(markPng instanceof Uint8Array && markPng[0] === 0x89, 'mark_png failed');
  const markPdf = wasm.mark_pdf('micr', '{}');
  assert(markPdf.length > 100 && markPdf[0] === 0x25 && markPdf[1] === 0x50, 'mark_pdf failed');
  const markMeta = JSON.parse(wasm.mark_meta('micr', '{}'));
  assert(markMeta.kind === 'micr' && markMeta.meta.routingValid === true, 'mark_meta failed');

  const artReq = JSON.stringify({ text: 'https://example.com/art', moduleSize: 6 });
  const artPng = wasm.art_qr_png(artReq);
  assert(artPng instanceof Uint8Array && artPng[0] === 0x89, 'art_qr_png failed');
  const artMeta = JSON.parse(wasm.art_qr_meta(artReq));
  assert(artMeta.report.scannable === true && artMeta.ecLevel === 'H', 'art_qr_meta failed');

  console.log(
    `WASM smoke OK: version ${version}, ${symbologies.length} symbologies, ` +
      `${templates.length} templates, ${marks.length} marks, PNG ${png.length} bytes, ` +
      `RGBA ${rgba.width}x${rgba.height}`,
  );
} finally {
  rmSync(work, { recursive: true, force: true });
}
