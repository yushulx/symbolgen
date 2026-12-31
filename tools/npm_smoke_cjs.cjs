// CommonJS require() smoke test (Node.js 22.12+ supports require() of synchronous ESM graphs).
const assert = require('node:assert/strict');

const pkg = require('symbolgen');
assert.equal(typeof pkg.SymbolGen.init, 'function', 'require("symbolgen") should expose SymbolGen');
const resolved = require.resolve('symbolgen');

(async () => {
  const sg = await pkg.SymbolGen.init();
  assert.equal(sg.version, '0.4.0');
  const png = sg.toPng({ symbology: 'qrcode', text: 'CJS', scale: 4 });
  assert.ok(png instanceof Uint8Array && png[0] === 0x89 && png[1] === 0x50);
  const synth = require('symbolgen/synth');
  assert.equal(typeof synth.SymbolGenSynth.openBarcodeSession, 'function');
  console.log(`CJS require smoke OK: ${resolved}`);
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
