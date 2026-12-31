/*
 * SymbolGen Synth ESM API for browsers (Node.js uses symbolgen-synth.node.mjs through the
 * `node` export condition). A thin asynchronous facade over symbolgen_synth_bg.wasm:
 * deterministic dataset sessions, degraded scene renders, benchmark annotations and ZIP archives.
 *
 *   import { SymbolGenSynth } from 'symbolgen/synth';
 *   const session = await SymbolGenSynth.openBarcodeSession({ seed: 'monday', samples: 2 });
 *   const sample = session.sample(0);       // { meta, png, blob }
 *   const zip = session.buildZip();         // Uint8Array (STORE archive)
 *   session.dispose();
 */
import init, * as wasm from './symbolgen_synth.js';

function toError(e) {
  if (e instanceof Error) return e;
  if (e && e.message) return new Error(e.message);
  return new Error(String(e));
}

function bytesOf(value) {
  if (value instanceof Uint8Array) return value;
  if (value instanceof ArrayBuffer) return new Uint8Array(value);
  if (ArrayBuffer.isView(value)) return new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
  return new Uint8Array(value);
}

async function defaultReadBackgroundBytes(url, cache) {
  if (cache.has(url)) return cache.get(url);
  let bytes = null;
  try {
    const response = await fetch(url);
    if (response.ok) bytes = new Uint8Array(await response.arrayBuffer());
  } catch (e) {
    bytes = null;
  }
  cache.set(url, bytes);
  return bytes;
}

function normalizeSpecForRust(spec, backgroundNames) {
  const out = Object.assign({}, spec || {});
  if (!out.backgroundNames && backgroundNames && backgroundNames.length) {
    out.backgroundNames = backgroundNames.slice();
  }
  if (out.docType === undefined && spec && spec.docType !== undefined) out.docType = spec.docType;
  return out;
}

/* Parallel worker pool (browsers only). Each worker loads symbolgen_synth_glue.js and
 * symbolgen_synth_bg.wasm from the package directory, opens its own deterministic session and
 * renders a share of the sample indices. The main session imports the returned samples so
 * annotations and ZIP export reuse them without regenerating any image. */
function workerScriptSource() {
  return [
    "'use strict';",
    "var sessions = {};",
    "self.onmessage = function (event) {",
    "  var msg = event.data || {};",
    "  Promise.resolve().then(function () {",
    "    if (msg.type === 'init') {",
    "      return fetch(msg.glueUrl).then(function (res) {",
    "        if (!res.ok) throw new Error('failed to load the WebAssembly glue (HTTP ' + res.status + ')');",
    "        return res.text();",
    "      }).then(function (source) {",
    "        (0, eval)(source + ';self.__symbolGenSynthWorkerBindings = wasm_bindgen;');",
    "        var wb = self.__symbolGenSynthWorkerBindings;",
    "        if (!wb) throw new Error('the WebAssembly glue did not load in the worker');",
    "        return wb({ module_or_path: msg.wasmUrl }).then(function () {",
    "          var inner = new wb.SynthBarcodeSession(msg.specJson);",
    "          var backgrounds = msg.backgrounds || [];",
    "          for (var i = 0; i < backgrounds.length; i++) {",
    "            inner.add_background(backgrounds[i].name, new Uint8Array(backgrounds[i].bytes));",
    "          }",
    "          sessions[msg.sessionId] = inner;",
    "          return { type: 'ready', id: msg.id, count: inner.count() };",
    "        });",
    "      });",
    "    }",
    "    if (msg.type === 'sample') {",
    "      var session = sessions[msg.sessionId];",
    "      if (!session) throw new Error('session not initialised');",
    "      var meta = session.sample_meta_json(msg.index);",
    "      var png = session.sample_png(msg.index);",
    "      return { type: 'sample', id: msg.id, index: msg.index, meta: meta, png: png };",
    "    }",
    "    if (msg.type === 'dispose') {",
    "      var s = sessions[msg.sessionId];",
    "      if (s) { try { s.free(); } catch (e) { /* already freed */ } delete sessions[msg.sessionId]; }",
    "      return { type: 'disposed', id: msg.id };",
    "    }",
    "    throw new Error('unknown worker message: ' + msg.type);",
    "  }).then(function (response) {",
    "    var transfer = response && response.png ? [response.png.buffer] : [];",
    "    self.postMessage(response, transfer);",
    "  }).catch(function (err) {",
    "    self.postMessage({ type: 'error', id: msg.id, message: err && err.message ? err.message : String(err) });",
    "  });",
    "};",
  ].join('\n');
}

export function createSynthRuntime(config) {
  const options = config || {};
  const enableWorkers = options.enableWorkers !== false;
  const baseUrl = options.baseUrl || null;
  const readBackgroundBytes = options.readBackgroundBytes || defaultReadBackgroundBytes;

  let readyPromise = null;
  let backgroundNamesCache = null;

  async function ensureReady() {
    if (readyPromise) return readyPromise;
    readyPromise = (async () => {
      if (typeof WebAssembly === 'undefined') {
        throw new Error('SymbolGenSynth: WebAssembly is not supported in this environment');
      }
      await options.initWasm();
      return wasm;
    })().catch((e) => {
      readyPromise = null;
      throw toError(e);
    });
    return readyPromise;
  }

  function resolveWorkerCount(sessionOptions) {
    if (!enableWorkers || !baseUrl || typeof Worker === 'undefined' || typeof Blob === 'undefined' ||
        typeof URL === 'undefined' || typeof URL.createObjectURL !== 'function') {
      return 0;
    }
    const requested = sessionOptions ? sessionOptions.workers : undefined;
    if (requested === 0 || requested === false || requested === '0' || requested === 'none') {
      return 0;
    }
    const cores = (typeof navigator !== 'undefined' && navigator.hardwareConcurrency) || 2;
    let count;
    if (requested === undefined || requested === null || requested === 'auto' || requested === true) {
      count = Math.max(1, Math.min(4, cores - 1));
    } else {
      count = Math.min(8, Math.max(1, Number(requested) || 1));
    }
    return count > 1 ? Math.floor(count) : 0;
  }

  function createBarcodePool(specJson, backgrounds, count) {
    const blobUrl = URL.createObjectURL(new Blob([workerScriptSource()], { type: 'text/javascript' }));
    const glueUrl = baseUrl + 'symbolgen_synth_glue.js';
    const wasmUrl = baseUrl + 'symbolgen_synth_bg.wasm';
    const sessionId = 'pool';
    const slots = [];
    let messageId = 0;
    let disposed = false;

    function disposeAll() {
      if (disposed) return;
      disposed = true;
      const list = slots;
      slots.length = 0;
      for (let i = 0; i < list.length; i++) {
        try {
          list[i].worker.postMessage({ type: 'dispose', id: ++messageId, sessionId });
          list[i].worker.terminate();
        } catch (e) { /* ignore */ }
      }
      try { URL.revokeObjectURL(blobUrl); } catch (e) { /* ignore */ }
    }

    function run(total, onSample, onProgress) {
      return new Promise((resolve, reject) => {
        let nextIndex = 0;
        let pending = 0;
        let completed = 0;
        let failed = false;

        function fail(error) {
          if (failed) return;
          failed = true;
          disposeAll();
          reject(toError(error));
        }

        function dispatch(slot) {
          if (failed || disposed) return;
          if (nextIndex >= total) {
            if (pending === 0 && completed >= total) {
              disposeAll();
              resolve();
            }
            return;
          }
          const index = nextIndex++;
          slot.busy = true;
          pending++;
          slot.worker.postMessage({ type: 'sample', id: ++messageId, sessionId, index });
        }

        function initSlot(slot) {
          slot.worker.onmessage = (event) => {
            const msg = event.data || {};
            if (msg.type === 'ready') {
              dispatch(slot);
              return;
            }
            if (msg.type === 'error') {
              fail(new Error(msg.message || 'worker error'));
              return;
            }
            if (msg.type === 'sample') {
              pending--;
              slot.busy = false;
              try {
                onSample(msg.index, msg.meta, new Uint8Array(msg.png));
              } catch (e) {
                fail(e);
                return;
              }
              completed++;
              if (onProgress) {
                try { onProgress(completed, total); } catch (e) { /* ignore UI errors */ }
              }
              dispatch(slot);
            }
          };
          slot.worker.onerror = (event) => {
            fail(new Error('worker error: ' + (event && event.message ? event.message : 'failed to load')));
          };
          slot.worker.postMessage({
            type: 'init',
            id: ++messageId,
            sessionId,
            glueUrl,
            wasmUrl,
            specJson,
            backgrounds: backgrounds.map((entry) => ({ name: entry.name, bytes: entry.bytes })),
          });
        }

        try {
          for (let i = 0; i < count; i++) {
            const slot = { worker: new Worker(blobUrl), busy: false };
            slots.push(slot);
            initSlot(slot);
          }
        } catch (e) {
          fail(e);
        }
      });
    }

    return { run, dispose: disposeAll };
  }

  async function openBarcodeSession(spec, sessionOptions) {
    await ensureReady();
    const opts = sessionOptions || {};
    let names = opts.backgroundNames || null;
    if (!names) {
      names = JSON.parse(wasm.barcode_background_names_json());
    }
    const rustSpec = normalizeSpecForRust(spec, names);
    let inner;
    try {
      inner = new wasm.SynthBarcodeSession(JSON.stringify(rustSpec));
    } catch (e) {
      throw toError(e);
    }
    const count = inner.count();

    const backgroundEntries = [];
    // Preload background artwork so samples can be composed without yielding to the network in
    // the middle of the loop. Missing files are skipped and Rust falls back to procedural paper.
    if (opts.backgroundsBaseUrl && opts.preloadBackgrounds !== false) {
      let base = String(opts.backgroundsBaseUrl);
      if (!base.endsWith('/')) base += '/';
      const cache = new Map();
      await Promise.all(names.map(async (name) => {
        const bytes = await readBackgroundBytes(base + name + '.webp', cache);
        if (bytes) {
          try { inner.add_background(name, bytes); } catch (e) { /* ignore one bad asset */ }
          backgroundEntries.push({ name, bytes });
        }
      }));
    } else if (Array.isArray(opts.backgrounds)) {
      opts.backgrounds.forEach((entry) => {
        if (entry && entry.name && entry.bytes) {
          const bytes = bytesOf(entry.bytes);
          inner.add_background(entry.name, bytes);
          backgroundEntries.push({ name: entry.name, bytes });
        }
      });
    }

    const workerCount = resolveWorkerCount(opts);
    let generatePromise = null;

    function checkIndex(index) {
      if (index < 0 || index >= count) {
        throw new Error('SymbolGenSynth: sample index out of range: ' + index);
      }
    }

    function generateOnMain(onProgress) {
      const out = new Array(count);
      let chain = Promise.resolve();
      for (let i = 0; i < count; i++) {
        chain = chain.then(() => {
          let meta;
          let png;
          try {
            meta = JSON.parse(inner.sample_meta_json(i));
            png = inner.sample_png(i);
          } catch (e) {
            throw toError(e);
          }
          out[i] = { meta, png, blob: new Blob([png], { type: 'image/png' }) };
          if (onProgress) onProgress(i + 1, count);
        });
      }
      return chain.then(() => out);
    }

    function generateSamples(onProgress) {
      if (!workerCount) return generateOnMain(onProgress);
      const out = new Array(count);
      let pool;
      try {
        pool = createBarcodePool(JSON.stringify(rustSpec), backgroundEntries, workerCount);
      } catch (e) {
        return generateOnMain(onProgress);
      }
      return pool.run(count, (index, metaJson, png) => {
        inner.import_sample(index, metaJson, png);
        out[index] = {
          meta: JSON.parse(metaJson),
          png,
          blob: new Blob([png], { type: 'image/png' }),
        };
      }, onProgress).then(() => out).catch((error) => {
        // A blocked Worker (CSP, missing blob URL support) falls back to the main thread;
        // samples imported so far are reused from the cache.
        try { pool.dispose(); } catch (e) { /* ignore */ }
        if (typeof console !== 'undefined' && console.warn) {
          console.warn('SymbolGenSynth: worker pool unavailable, generating on the main thread:',
            error && error.message ? error.message : error);
        }
        return generateOnMain(onProgress);
      });
    }

    function generateAllAsync(onProgress) {
      if (!generatePromise) generatePromise = generateSamples(onProgress);
      return generatePromise;
    }

    function buildZipAsync(onProgress) {
      return generateAllAsync(onProgress).then(() => {
        try { return inner.build_zip(); } catch (e) { throw toError(e); }
      });
    }

    return {
      count: () => count,
      workers: workerCount,
      generateAllAsync,
      buildZipAsync,
      seedInfo: () => {
        try { return JSON.parse(inner.seed_json()); } catch (e) { throw toError(e); }
      },
      sampleMeta: (index) => {
        checkIndex(index);
        try { return JSON.parse(inner.sample_meta_json(index)); } catch (e) { throw toError(e); }
      },
      samplePng: (index) => {
        checkIndex(index);
        try { return inner.sample_png(index); } catch (e) { throw toError(e); }
      },
      sample: (index) => {
        checkIndex(index);
        try {
          const meta = JSON.parse(inner.sample_meta_json(index));
          const png = inner.sample_png(index);
          return { meta, png, blob: new Blob([png], { type: 'image/png' }) };
        } catch (e) {
          throw toError(e);
        }
      },
      annotations: () => {
        try { return JSON.parse(inner.annotations_json()); } catch (e) { throw toError(e); }
      },
      buildZip: () => {
        try { return inner.build_zip(); } catch (e) { throw toError(e); }
      },
      dispose: () => {
        try { inner.free(); } catch (e) { /* already freed */ }
      },
    };
  }

  async function openMrzSession(spec) {
    await ensureReady();
    const rustSpec = normalizeSpecForRust(spec, null);
    let inner;
    try {
      inner = new wasm.SynthMrzSession(JSON.stringify(rustSpec));
    } catch (e) {
      throw toError(e);
    }
    const count = inner.count();
    return {
      count: () => count,
      seedInfo: () => {
        try { return JSON.parse(inner.seed_json()); } catch (e) { throw toError(e); }
      },
      plan: (index) => {
        try { return JSON.parse(inner.plan_json(index)); } catch (e) { throw toError(e); }
      },
      renderSample: (index, rgba, width, height, mrzRect) => {
        try {
          return JSON.parse(inner.render_sample(
            index, bytesOf(rgba), width, height, JSON.stringify(mrzRect || {}),
          ));
        } catch (e) {
          throw toError(e);
        }
      },
      samplePng: (index) => {
        try { return inner.sample_png(index); } catch (e) { throw toError(e); }
      },
      annotations: () => {
        try { return JSON.parse(inner.annotations_json()); } catch (e) { throw toError(e); }
      },
      buildZip: () => {
        try { return inner.build_zip(); } catch (e) { throw toError(e); }
      },
      dispose: () => {
        try { inner.free(); } catch (e) { /* already freed */ }
      },
    };
  }

  async function taxStampRender(request, backgroundBytes, symbolPngBytes) {
    await ensureReady();
    let result;
    try {
      result = wasm.taxstamp_render(
        JSON.stringify(request || {}),
        bytesOf(backgroundBytes),
        bytesOf(symbolPngBytes),
      );
    } catch (e) {
      throw toError(e);
    }
    try {
      const png = result.get_png();
      const meta = JSON.parse(result.get_meta_json());
      return { png, meta };
    } finally {
      try { result.free(); } catch (e) { /* ignore */ }
    }
  }

  async function version() {
    await ensureReady();
    return wasm.synth_version();
  }

  async function barcodeBackgroundNames() {
    if (backgroundNamesCache) return backgroundNamesCache.slice();
    await ensureReady();
    backgroundNamesCache = JSON.parse(wasm.barcode_background_names_json());
    return backgroundNamesCache.slice();
  }

  return {
    ready: ensureReady,
    version,
    barcodeBackgroundNames,
    openBarcodeSession,
    openMrzSession,
    taxStampRender,
  };
}

export const SymbolGenSynth = createSynthRuntime({
  initWasm: async () => {
    await init();
  },
  baseUrl: new URL('.', import.meta.url).href,
  enableWorkers: true,
});

export default SymbolGenSynth;
