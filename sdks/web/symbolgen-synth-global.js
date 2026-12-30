/*
 * SymbolGen Synth classic-script browser API.
 *
 * Exposes `window.SymbolGenSynth`, an asynchronous facade over the dedicated
 * `symbolgen_synth_bg.wasm` dataset engine (scene synthesis, deterministic
 * degradations, benchmark annotations and STORE-only ZIP archives).
 *
 *   <script src="vendor/symbolgen/symbolgen-synth-global.js"></script>
 *   <script>
 *     const session = await SymbolGenSynth.openBarcodeSession(spec, {
 *       backgroundsBaseUrl: new URL('backgrounds/', location.href).href
 *     });
 *     const sample = await session.sample(0);   // { meta, png, blob }
 *     const zip = await session.buildZip();     // Uint8Array
 *   </script>
 *
 * The wrapper loads `symbolgen_synth_glue.js` and `symbolgen_synth_bg.wasm`
 * from the same directory as this file (query strings such as `?v=0.2.0` are
 * forwarded). The heavy WASM module is only requested on first use, so pages
 * that never open a dataset tab pay no download cost.
 */
(function () {
  'use strict';

  var script = document.currentScript;
  var scriptSrc = script && script.src ? script.src : '';
  var base = scriptSrc ? scriptSrc.replace(/[?#].*$/, '').replace(/[^/]*$/, '') : './';
  var query = '';
  var qi = scriptSrc.indexOf('?');
  if (qi >= 0) {
    query = scriptSrc.slice(qi);
  }

  var readyPromise = null;
  var bindings = null;
  var backgroundCache = {};
  var backgroundNamesCache = null;

  function toError(e) {
    if (e instanceof Error) return e;
    if (e && e.message) return new Error(e.message);
    return new Error(String(e));
  }

  async function loadGlue() {
    var url = base + 'symbolgen_synth_glue.js' + query;
    var response = await fetch(url);
    if (!response.ok) {
      throw new Error('SymbolGenSynth: failed to load ' + url + ' (HTTP ' + response.status + ')');
    }
    var source = await response.text();
    /* Indirect eval runs in global scope; export the closure-scoped binding to
       a dedicated global so it cannot collide with the base engine glue. */
    (0, eval)(source + '\n;window.__symbolGenSynthBindings = wasm_bindgen;');
    if (!window.__symbolGenSynthBindings) {
      throw new Error('SymbolGenSynth: the WebAssembly glue did not load');
    }
    return window.__symbolGenSynthBindings;
  }

  function ensureReady() {
    if (readyPromise) return readyPromise;
    readyPromise = (async function () {
      if (typeof WebAssembly === 'undefined') {
        throw new Error('SymbolGenSynth: WebAssembly is not supported in this browser');
      }
      var wb = bindings || window.__symbolGenSynthBindings || null;
      if (!wb) {
        wb = await loadGlue();
      }
      if (!wb.__symbolGenSynthInitialized) {
        await wb({ module_or_path: base + 'symbolgen_synth_bg.wasm' + query });
        wb.__symbolGenSynthInitialized = true;
      }
      bindings = wb;
      return wb;
    })().catch(function (e) {
      readyPromise = null;
      throw toError(e);
    });
    return readyPromise;
  }

  function bytesOf(value) {
    if (value instanceof Uint8Array) return value;
    if (value instanceof ArrayBuffer) return new Uint8Array(value);
    if (ArrayBuffer.isView(value)) return new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
    return new Uint8Array(value);
  }

  async function fetchBackgroundBytes(url) {
    if (backgroundCache[url] !== undefined) {
      return backgroundCache[url];
    }
    var response = await fetch(url);
    if (!response.ok) {
      backgroundCache[url] = null;
      return null;
    }
    var bytes = new Uint8Array(await response.arrayBuffer());
    backgroundCache[url] = bytes;
    return bytes;
  }

  function normalizeSpecForRust(spec, backgroundNames) {
    var out = Object.assign({}, spec || {});
    if (!out.backgroundNames && backgroundNames && backgroundNames.length) {
      out.backgroundNames = backgroundNames.slice();
    }
    if (out.docType === undefined && spec && spec.docType !== undefined) out.docType = spec.docType;
    return out;
  }

  async function openBarcodeSession(spec, options) {
    var wb = await ensureReady();
    options = options || {};
    var names = options.backgroundNames || null;
    if (!names) {
      names = JSON.parse(wb.barcode_background_names_json());
    }
    var rustSpec = normalizeSpecForRust(spec, names);
    var inner;
    try {
      inner = new wb.SynthBarcodeSession(JSON.stringify(rustSpec));
    } catch (e) {
      throw toError(e);
    }
    var count = inner.count();

    // Preload the background artwork so samples can be composed without
    // yielding to the network in the middle of the loop. Missing files are
    // skipped and the Rust engine falls back to a procedural paper surface.
    if (options.backgroundsBaseUrl && options.preloadBackgrounds !== false) {
      var baseUrl = options.backgroundsBaseUrl;
      if (!/\/$/.test(baseUrl)) baseUrl += '/';
      var jobs = names.map(function (name) {
        return fetchBackgroundBytes(baseUrl + name + '.webp').then(function (bytes) {
          if (bytes) {
            try { inner.add_background(name, bytes); } catch (e) { /* ignore one bad asset */ }
          }
        }).catch(function () { });
      });
      await Promise.all(jobs);
    } else if (Array.isArray(options.backgrounds)) {
      options.backgrounds.forEach(function (entry) {
        if (entry && entry.name && entry.bytes) {
          inner.add_background(entry.name, bytesOf(entry.bytes));
        }
      });
    }

    function checkIndex(index) {
      if (index < 0 || index >= count) {
        throw new Error('SymbolGenSynth: sample index out of range: ' + index);
      }
    }

    return {
      count: function () { return count; },
      seedInfo: function () {
        try { return JSON.parse(inner.seed_json()); } catch (e) { throw toError(e); }
      },
      sampleMeta: function (index) {
        checkIndex(index);
        try { return JSON.parse(inner.sample_meta_json(index)); } catch (e) { throw toError(e); }
      },
      samplePng: function (index) {
        checkIndex(index);
        try { return inner.sample_png(index); } catch (e) { throw toError(e); }
      },
      sample: function (index) {
        checkIndex(index);
        try {
          var meta = JSON.parse(inner.sample_meta_json(index));
          var png = inner.sample_png(index);
          var blob = new Blob([png], { type: 'image/png' });
          return { meta: meta, png: png, blob: blob };
        } catch (e) {
          throw toError(e);
        }
      },
      annotations: function () {
        try { return JSON.parse(inner.annotations_json()); } catch (e) { throw toError(e); }
      },
      buildZip: function () {
        try { return inner.build_zip(); } catch (e) { throw toError(e); }
      },
      dispose: function () {
        try { inner.free(); } catch (e) { /* already freed */ }
      }
    };
  }

  async function openMrzSession(spec) {
    var wb = await ensureReady();
    var rustSpec = normalizeSpecForRust(spec, null);
    var inner;
    try {
      inner = new wb.SynthMrzSession(JSON.stringify(rustSpec));
    } catch (e) {
      throw toError(e);
    }
    var count = inner.count();
    return {
      count: function () { return count; },
      seedInfo: function () {
        try { return JSON.parse(inner.seed_json()); } catch (e) { throw toError(e); }
      },
      plan: function (index) {
        try { return JSON.parse(inner.plan_json(index)); } catch (e) { throw toError(e); }
      },
      renderSample: function (index, rgba, width, height, mrzRect) {
        try {
          return JSON.parse(inner.render_sample(
            index, bytesOf(rgba), width, height, JSON.stringify(mrzRect || {})
          ));
        } catch (e) {
          throw toError(e);
        }
      },
      samplePng: function (index) {
        try { return inner.sample_png(index); } catch (e) { throw toError(e); }
      },
      annotations: function () {
        try { return JSON.parse(inner.annotations_json()); } catch (e) { throw toError(e); }
      },
      buildZip: function () {
        try { return inner.build_zip(); } catch (e) { throw toError(e); }
      },
      dispose: function () {
        try { inner.free(); } catch (e) { /* already freed */ }
      }
    };
  }

  async function taxStampRender(request, backgroundBytes, symbolPngBytes) {
    var wb = await ensureReady();
    var result;
    try {
      result = wb.taxstamp_render(
        JSON.stringify(request || {}),
        bytesOf(backgroundBytes),
        bytesOf(symbolPngBytes)
      );
    } catch (e) {
      throw toError(e);
    }
    try {
      var png = result.get_png();
      var meta = JSON.parse(result.get_meta_json());
      return { png: png, meta: meta };
    } finally {
      try { result.free(); } catch (e) { /* ignore */ }
    }
  }

  async function version() {
    var wb = await ensureReady();
    return wb.synth_version();
  }

  async function barcodeBackgroundNames() {
    if (backgroundNamesCache) return backgroundNamesCache.slice();
    var wb = await ensureReady();
    backgroundNamesCache = JSON.parse(wb.barcode_background_names_json());
    return backgroundNamesCache.slice();
  }

  window.SymbolGenSynth = {
    ready: ensureReady,
    version: version,
    barcodeBackgroundNames: barcodeBackgroundNames,
    openBarcodeSession: openBarcodeSession,
    openMrzSession: openMrzSession,
    taxStampRender: taxStampRender
  };
})();
