//! WebAssembly bindings for `symbolgen-synth`.
//!
//! Exposes stateful dataset sessions so browser pages can render samples one
//! at a time (keeping the UI responsive), read benchmark annotations and
//! download STORE-only ZIP archives without reimplementing any geometry or
//! degradation logic in JavaScript.

use symbolgen_synth::barcode::{BarcodeDataset, BACKGROUND_NAMES};
use symbolgen_synth::mrz::MrzDataset;
use symbolgen_synth::taxstamp;
use wasm_bindgen::prelude::*;

fn js_err(message: impl Into<String>) -> JsValue {
    JsValue::from_str(&message.into())
}

/// Version of the synth bindings (matches the workspace version).
#[wasm_bindgen]
pub fn synth_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// JSON array of the built-in background names used by the barcode dataset.
#[wasm_bindgen]
pub fn barcode_background_names_json() -> String {
    serde_json::to_string(&BACKGROUND_NAMES[..]).unwrap_or_else(|_| "[]".into())
}

/// Barcode stress dataset session.
#[wasm_bindgen]
pub struct SynthBarcodeSession {
    dataset: BarcodeDataset,
}

#[wasm_bindgen]
impl SynthBarcodeSession {
    #[wasm_bindgen(constructor)]
    pub fn new(spec_json: &str) -> Result<SynthBarcodeSession, JsValue> {
        let dataset = BarcodeDataset::from_json(spec_json).map_err(js_err)?;
        Ok(Self { dataset })
    }

    pub fn count(&self) -> u32 {
        self.dataset.sample_count() as u32
    }

    /// Registers compressed PNG/WebP bytes for one background name.
    pub fn add_background(&mut self, name: &str, bytes: &[u8]) {
        self.dataset.set_background(name, bytes.to_vec());
    }

    pub fn seed_json(&self) -> String {
        let mut out = serde_json::Map::new();
        out.insert(
            "seedHash".into(),
            serde_json::json!(self.dataset.base_seed()),
        );
        out.insert("spec".into(), self.dataset.spec_json());
        serde_json::to_string(&serde_json::Value::Object(out)).unwrap_or_else(|_| "{}".into())
    }

    /// Generates (if needed) one sample and returns its metadata JSON.
    pub fn sample_meta_json(&mut self, index: u32) -> Result<String, JsValue> {
        self.dataset
            .sample_meta_json(index as usize)
            .map_err(js_err)
    }

    /// PNG bytes of one sample.
    pub fn sample_png(&mut self, index: u32) -> Result<Vec<u8>, JsValue> {
        self.dataset.sample_png(index as usize).map_err(js_err)
    }

    /// Imports a sample generated in another session (for example a Worker)
    /// so annotations and ZIP export reuse it without regenerating the image.
    pub fn import_sample(
        &mut self,
        index: u32,
        meta_json: &str,
        png: &[u8],
    ) -> Result<(), JsValue> {
        self.dataset
            .import_sample(index as usize, meta_json, png.to_vec())
            .map_err(js_err)
    }

    /// Full `barcode-benchmark/1.0` annotation object as JSON.
    pub fn annotations_json(&mut self) -> Result<String, JsValue> {
        self.dataset.annotations_json().map_err(js_err)
    }

    /// STORE-only ZIP archive containing every PNG plus `annotations.json`.
    pub fn build_zip(&mut self) -> Result<Vec<u8>, JsValue> {
        self.dataset.build_zip().map_err(js_err)
    }
}

/// MRZ stress dataset session.
#[wasm_bindgen]
pub struct SynthMrzSession {
    dataset: MrzDataset,
}

#[wasm_bindgen]
impl SynthMrzSession {
    #[wasm_bindgen(constructor)]
    pub fn new(spec_json: &str) -> Result<SynthMrzSession, JsValue> {
        let dataset = MrzDataset::from_json(spec_json).map_err(js_err)?;
        Ok(Self { dataset })
    }

    pub fn count(&self) -> u32 {
        self.dataset.sample_count() as u32
    }

    pub fn seed_json(&self) -> String {
        serde_json::json!({ "seedHash": self.dataset.base_seed() }).to_string()
    }

    /// Identity, MRZ text and page size for sample `index`.
    pub fn plan_json(&mut self, index: u32) -> Result<String, JsValue> {
        self.dataset.plan_json(index as usize).map_err(js_err)
    }

    /// Applies the degradation pipeline to a rendered RGBA page.
    pub fn render_sample(
        &mut self,
        index: u32,
        rgba: &[u8],
        width: u32,
        height: u32,
        mrz_rect_json: &str,
    ) -> Result<String, JsValue> {
        self.dataset
            .render_sample(index as usize, rgba, width, height, mrz_rect_json)
            .map_err(js_err)
    }

    pub fn sample_png(&self, index: u32) -> Result<Vec<u8>, JsValue> {
        self.dataset.sample_png(index as usize).map_err(js_err)
    }

    pub fn annotations_json(&self) -> Result<String, JsValue> {
        self.dataset.annotations_json().map_err(js_err)
    }

    pub fn build_zip(&self) -> Result<Vec<u8>, JsValue> {
        self.dataset.build_zip().map_err(js_err)
    }
}

/// Result of a tax-stamp scene render: PNG bytes plus metadata JSON.
#[wasm_bindgen]
pub struct SynthRenderResult {
    png: Vec<u8>,
    meta_json: String,
}

#[wasm_bindgen]
impl SynthRenderResult {
    pub fn get_png(&self) -> Vec<u8> {
        self.png.clone()
    }

    pub fn get_meta_json(&self) -> String {
        self.meta_json.clone()
    }
}

/// Renders one tax-stamp scene from a request JSON, background image bytes and
/// the symbol's RGBA PNG bytes.
#[wasm_bindgen]
pub fn taxstamp_render(
    request_json: &str,
    background_bytes: &[u8],
    symbol_png: &[u8],
) -> Result<SynthRenderResult, JsValue> {
    let (png, meta_json) =
        taxstamp::render_scene_from_bytes(request_json, background_bytes, symbol_png)
            .map_err(js_err)?;
    Ok(SynthRenderResult { png, meta_json })
}
