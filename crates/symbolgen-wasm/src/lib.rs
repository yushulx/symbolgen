//! WebAssembly bindings for SymbolGen (`wasm-bindgen`, native ES modules).
//!
//! The exported primitives accept flat JSON request objects (`symbology`, `text` and option keys)
//! and return PNG bytes, RGBA pixel buffers, SVG strings, module matrices, or the serialized
//! structure-annotated `Symbol` IR.

use wasm_bindgen::prelude::*;

fn js_error(msg: impl AsRef<str>) -> JsValue {
    js_sys::Error::new(msg.as_ref()).into()
}

/// Library version string.
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Returns the list of supported symbology names as a JSON array.
#[wasm_bindgen]
pub fn list_symbologies() -> String {
    let mut out = String::from("[");
    for (i, id) in symbolgen_core::SYMBOLOGY_NAMES.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('"');
        out.push_str(id);
        out.push('"');
    }
    out.push(']');
    out
}

/// Encodes a flat JSON request and returns the structure-annotated `Symbol` as JSON.
#[wasm_bindgen]
pub fn encode_json(request_json: &str) -> Result<String, JsValue> {
    let symbol =
        symbolgen::encode_request_json(request_json).map_err(|e| js_error(format!("{e:?}")))?;
    serde_json::to_string(&symbol).map_err(|e| js_error(e.to_string()))
}

/// Encodes and renders a flat JSON request to PNG bytes (opaque white background by default).
#[wasm_bindgen]
pub fn render_png(request_json: &str) -> Result<Vec<u8>, JsValue> {
    symbolgen::render_request_png(request_json).map_err(js_error)
}

/// Encodes and renders a flat JSON request to an SVG document string.
#[wasm_bindgen]
pub fn render_svg(request_json: &str) -> Result<String, JsValue> {
    symbolgen::render_request_svg(request_json).map_err(js_error)
}

/// Encodes and renders a flat JSON request to an RGBA8 pixel buffer returned as
/// `{ width: number, height: number, data: Uint8Array }`.
#[wasm_bindgen]
pub fn render_rgba(request_json: &str) -> Result<JsValue, JsValue> {
    let img =
        symbolgen::render_request_rgba(request_json).map_err(|e| js_error(format!("{e:?}")))?;
    let obj = js_sys::Object::new();
    js_sys::Reflect::set(&obj, &"width".into(), &JsValue::from(img.width))
        .map_err(|e| js_error(format!("{e:?}")))?;
    js_sys::Reflect::set(&obj, &"height".into(), &JsValue::from(img.height))
        .map_err(|e| js_error(format!("{e:?}")))?;
    let data = js_sys::Uint8Array::from(img.data.as_slice());
    js_sys::Reflect::set(&obj, &"data".into(), &data.into())
        .map_err(|e| js_error(format!("{e:?}")))?;
    Ok(obj.into())
}

/// Core module matrix of a symbol: `width`, `height` and row-major `0`/`1` modules.
#[wasm_bindgen]
pub struct ModuleMatrix {
    width: u32,
    height: u32,
    modules: Vec<u8>,
}

#[wasm_bindgen]
impl ModuleMatrix {
    #[wasm_bindgen(getter)]
    pub fn width(&self) -> u32 {
        self.width
    }
    #[wasm_bindgen(getter)]
    pub fn height(&self) -> u32 {
        self.height
    }
    #[wasm_bindgen(getter)]
    pub fn modules(&self) -> Vec<u8> {
        self.modules.clone()
    }
}

/// Encodes a flat JSON request and returns its core module matrix.
#[wasm_bindgen]
pub fn module_matrix(request_json: &str) -> Result<ModuleMatrix, JsValue> {
    let matrix =
        symbolgen::module_matrix_json(request_json).map_err(|e| js_error(format!("{e:?}")))?;
    Ok(ModuleMatrix {
        width: matrix.width,
        height: matrix.height,
        modules: matrix.modules,
    })
}

/// Validates structured payload fields for a profile; returns a JSON ValidationResult.
#[wasm_bindgen]
pub fn payload_validate(profile: &str, fields_json: &str) -> Result<String, JsValue> {
    let fields: serde_json::Value =
        serde_json::from_str(fields_json).map_err(|e| js_error(e.to_string()))?;
    let result = symbolgen::payload::validate_payload(profile, &fields);
    serde_json::to_string(&result).map_err(|e| js_error(e.to_string()))
}

/// Builds the canonical payload string for a profile; returns the payload text.
#[wasm_bindgen]
pub fn payload_build(profile: &str, fields_json: &str) -> Result<String, JsValue> {
    let fields: serde_json::Value =
        serde_json::from_str(fields_json).map_err(|e| js_error(e.to_string()))?;
    symbolgen::payload::build_payload(profile, &fields).map_err(js_error)
}

/// Parses raw payload text for a profile; returns a JSON ParseResult.
#[wasm_bindgen]
pub fn payload_parse(profile: &str, raw: &str) -> Result<String, JsValue> {
    let result = symbolgen::payload::parse_payload(profile, raw);
    serde_json::to_string(&result).map_err(|e| js_error(e.to_string()))
}

/// Applies a structured fix descriptor to a fields object; returns updated fields JSON.
#[wasm_bindgen]
pub fn payload_apply_fix(fields_json: &str, fix_json: &str) -> Result<String, JsValue> {
    let fields: serde_json::Value =
        serde_json::from_str(fields_json).map_err(|e| js_error(e.to_string()))?;
    let fix: serde_json::Value =
        serde_json::from_str(fix_json).map_err(|e| js_error(e.to_string()))?;
    let out = symbolgen::payload::apply_fix(&fields, &fix);
    serde_json::to_string(&out).map_err(|e| js_error(e.to_string()))
}

/// Ground-truth expected fields for a profile/fields pair as JSON.
#[wasm_bindgen]
pub fn payload_expected(profile: &str, fields_json: &str) -> Result<String, JsValue> {
    let fields: serde_json::Value =
        serde_json::from_str(fields_json).map_err(|e| js_error(e.to_string()))?;
    let out = symbolgen::payload::expected_fields(profile, &fields);
    serde_json::to_string(&out).map_err(|e| js_error(e.to_string()))
}

/// Lists available payload profiles with descriptions and symbology suggestions.
#[wasm_bindgen]
pub fn payload_profiles() -> String {
    symbolgen::payload::list_profiles().to_string()
}

/// Lists document template ids and descriptions as JSON.
#[wasm_bindgen]
pub fn template_catalog() -> String {
    symbolgen::template_catalog_json()
}

/// Lists non-barcode mark ids and descriptions as JSON.
#[wasm_bindgen]
pub fn mark_catalog() -> String {
    symbolgen::mark_catalog_json()
}

/// Renders a document template to PNG bytes.
#[wasm_bindgen]
pub fn template_png(template: &str, request_json: &str) -> Result<Vec<u8>, JsValue> {
    symbolgen::template_png(template, request_json).map_err(js_error)
}

/// Renders a document template to a vector PDF document.
#[wasm_bindgen]
pub fn template_pdf(template: &str, request_json: &str) -> Result<Vec<u8>, JsValue> {
    symbolgen::template_pdf(template, request_json).map_err(js_error)
}

/// Renders a document template and returns geometry plus metadata as JSON.
#[wasm_bindgen]
pub fn template_meta(template: &str, request_json: &str) -> Result<String, JsValue> {
    symbolgen::template_meta(template, request_json)
        .and_then(|v| serde_json::to_string(&v).map_err(|e| e.to_string()))
        .map_err(js_error)
}

/// Renders a non-barcode mark to PNG bytes.
#[wasm_bindgen]
pub fn mark_png(kind: &str, request_json: &str) -> Result<Vec<u8>, JsValue> {
    symbolgen::mark_png(kind, request_json).map_err(js_error)
}

/// Renders a non-barcode mark to a vector PDF document.
#[wasm_bindgen]
pub fn mark_pdf(kind: &str, request_json: &str) -> Result<Vec<u8>, JsValue> {
    symbolgen::mark_pdf(kind, request_json).map_err(js_error)
}

/// Renders a non-barcode mark and returns geometry plus metadata as JSON.
#[wasm_bindgen]
pub fn mark_meta(kind: &str, request_json: &str) -> Result<String, JsValue> {
    symbolgen::mark_meta(kind, request_json)
        .and_then(|v| serde_json::to_string(&v).map_err(|e| e.to_string()))
        .map_err(js_error)
}

/// Renders a stylised QR code to PNG bytes.
#[wasm_bindgen]
pub fn art_qr_png(request_json: &str) -> Result<Vec<u8>, JsValue> {
    symbolgen::art_qr_png(request_json).map_err(js_error)
}

/// Renders a stylised QR code and returns geometry plus the scannability report as JSON.
#[wasm_bindgen]
pub fn art_qr_meta(request_json: &str) -> Result<String, JsValue> {
    symbolgen::art_qr_meta(request_json)
        .and_then(|v| serde_json::to_string(&v).map_err(|e| e.to_string()))
        .map_err(js_error)
}
