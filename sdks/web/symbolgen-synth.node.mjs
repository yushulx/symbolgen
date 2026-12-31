/*
 * SymbolGen Synth ESM API for Node.js (selected through the package `node` export condition).
 * Same asynchronous API as the browser ESM module; loads symbolgen_synth_bg.wasm from disk and
 * generates on the main thread (the browser worker pool is not used).
 */
import { readFile } from 'node:fs/promises';
import init from './symbolgen_synth.js';
import { createSynthRuntime } from './symbolgen-synth.mjs';

const WASM_URL = new URL('./symbolgen_synth_bg.wasm', import.meta.url);

async function readBackgroundBytes(url) {
  try {
    if (/^https?:\/\//i.test(url)) {
      const response = await fetch(url);
      if (!response.ok) return null;
      return new Uint8Array(await response.arrayBuffer());
    }
    const target = url.startsWith('file:') ? new URL(url) : url;
    return new Uint8Array(await readFile(target));
  } catch (e) {
    return null;
  }
}

export const SymbolGenSynth = createSynthRuntime({
  initWasm: async () => {
    const bytes = await readFile(WASM_URL);
    await init({ module_or_path: bytes });
  },
  baseUrl: null,
  enableWorkers: false,
  readBackgroundBytes,
});

export default SymbolGenSynth;
