//! SymbolGen facade — unified encoding, rendering and structured-payload API.
//!
//! This crate ties the pure-Rust encoding core (`symbolgen-core`), the bitmap/vector
//! renderers (`symbolgen-render`) and the structured payload profiles (`symbolgen-payload`)
//! into the API surface consumed by the C ABI, WebAssembly bindings and CLI.

pub use symbolgen_core as core;
pub use symbolgen_payload as payload;
pub use symbolgen_render as render;
#[cfg(feature = "synth")]
pub use symbolgen_synth as synth;

pub use symbolgen_core::{
    encode, encode_with_options, structured_append_parity, CodewordInfo, EcLevelInput, EncodeError,
    EncodeOptions, EncodeResult, Geometry, RsBlockInfo, Segment, SegmentGroup, SegmentRole,
    StructuredAppend, Symbol, SymbolMeta, SymbologyId, SYMBOLOGY_NAMES,
};
pub use symbolgen_render::art_qr::{
    render_art_qr, render_art_qr_json, render_art_qr_with_logo, ArtQrOptions, ArtQrOutput,
};
pub use symbolgen_render::marks::{
    mark_catalog, render_mark, render_mark_json, MarkOutput, MARK_NAMES,
};
pub use symbolgen_render::templates::{
    render_template, render_template_json, render_template_with_logo, template_catalog,
    TemplateOutput, TEMPLATE_NAMES,
};
pub use symbolgen_render::{
    parse_color, render_png, render_rgba, render_svg, RenderOptions, RgbaImage,
};

use serde_json::{json, Value};

/// Resolves a symbology name to a [`SymbologyId`].
pub fn resolve_symbology(name: &str) -> Result<SymbologyId, String> {
    SymbologyId::from_name(name).ok_or_else(|| format!("unknown symbology: {name:?}"))
}

/// Extracts the symbology, text and encoding options from a flat JSON request object.
pub fn parse_encode_request(
    request: &Value,
) -> Result<(SymbologyId, String, EncodeOptions), String> {
    let obj = request
        .as_object()
        .ok_or_else(|| "encode request must be a JSON object".to_string())?;
    let name = obj
        .get("symbology")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "encode request requires a string `symbology` field".to_string())?;
    let symbology = resolve_symbology(name)?;
    let text = obj
        .get("text")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "encode request requires a string `text` field".to_string())?
        .to_string();
    let mut options_value = request.clone();
    if let Some(map) = options_value.as_object_mut() {
        map.remove("symbology");
        map.remove("text");
    }
    let options: EncodeOptions = serde_json::from_value(options_value)
        .map_err(|e| format!("invalid encode options: {e}"))?;
    Ok((symbology, text, options))
}

/// Parses render options from the same flat JSON object used for encoding.
pub fn parse_render_request(request: &Value) -> Result<RenderOptions, String> {
    serde_json::from_value(request.clone()).map_err(|e| format!("invalid render options: {e}"))
}

/// Encodes a symbol from a flat JSON request object.
pub fn encode_request_value(request: &Value) -> Result<Symbol, String> {
    let (symbology, text, options) = parse_encode_request(request)?;
    encode_with_options(symbology, &text, &options).map_err(|e| e.to_string())
}

/// Encodes a symbol from a JSON request string.
pub fn encode_request_json(request_json: &str) -> Result<Symbol, String> {
    let value: Value =
        serde_json::from_str(request_json).map_err(|e| format!("invalid JSON: {e}"))?;
    encode_request_value(&value)
}

/// Encodes and renders a symbol to RGBA pixels from a flat JSON request object.
pub fn render_request_value_rgba(request: &Value) -> Result<RgbaImage, String> {
    let symbol = encode_request_value(request)?;
    let render_opts = parse_render_request(request)?;
    Ok(render_rgba(&symbol, &render_opts))
}

/// Encodes and renders a symbol to RGBA pixels.
pub fn render_request_rgba(request_json: &str) -> Result<RgbaImage, String> {
    let value: Value =
        serde_json::from_str(request_json).map_err(|e| format!("invalid JSON: {e}"))?;
    render_request_value_rgba(&value)
}

/// Encodes and renders a symbol to PNG bytes.
pub fn render_request_png(request_json: &str) -> Result<Vec<u8>, String> {
    let value: Value =
        serde_json::from_str(request_json).map_err(|e| format!("invalid JSON: {e}"))?;
    let symbol = encode_request_value(&value)?;
    let render_opts = parse_render_request(&value)?;
    render_png(&symbol, &render_opts).map_err(|e| e.to_string())
}

/// Encodes and renders a symbol to an SVG document.
pub fn render_request_svg(request_json: &str) -> Result<String, String> {
    let value: Value =
        serde_json::from_str(request_json).map_err(|e| format!("invalid JSON: {e}"))?;
    let symbol = encode_request_value(&value)?;
    let render_opts = parse_render_request(&value)?;
    Ok(render_svg(&symbol, &render_opts))
}

/// Core module matrix of a symbol: one byte per module (`0` or `1`), row-major, without quiet zone.
#[derive(Debug, Clone)]
pub struct ModuleMatrix {
    pub width: u32,
    pub height: u32,
    pub modules: Vec<u8>,
}

/// Extracts the core module matrix of a symbol. Linear symbols produce a single-row matrix;
/// hex grids are rasterised onto lattice cells.
pub fn module_matrix(symbol: &Symbol) -> ModuleMatrix {
    let (width, height, modules) = symbol.core_matrix();
    ModuleMatrix {
        width,
        height,
        modules,
    }
}

/// Encodes a flat JSON request and returns its core module matrix.
pub fn module_matrix_json(request_json: &str) -> Result<ModuleMatrix, String> {
    let symbol = encode_request_json(request_json)?;
    Ok(module_matrix(&symbol))
}

// ---------------------------------------------------------------------------
// Document templates, non-barcode marks and art QR (cross-platform JSON surface)
// ---------------------------------------------------------------------------

fn parse_json_request(request_json: &str, kind: &str) -> Result<Value, String> {
    serde_json::from_str(request_json).map_err(|e| format!("invalid {kind} JSON: {e}"))
}

/// Template catalog (ids and descriptions) as JSON.
pub fn template_catalog_json() -> String {
    template_catalog().to_string()
}

/// Mark catalog (ids and descriptions) as JSON.
pub fn mark_catalog_json() -> String {
    mark_catalog().to_string()
}

fn template_meta_value(out: &TemplateOutput) -> Value {
    json!({
        "template": out.template,
        "width": out.width,
        "height": out.height,
        "widthMm": out.width_mm,
        "heightMm": out.height_mm,
        "dpi": out.dpi,
        "meta": out.meta,
    })
}

fn mark_meta_value(out: &MarkOutput) -> Value {
    json!({
        "kind": out.kind,
        "width": out.width,
        "height": out.height,
        "widthMm": out.width_mm,
        "heightMm": out.height_mm,
        "dpi": out.dpi,
        "meta": out.meta,
    })
}

/// Renders a document template to PNG bytes. `request_json` is the template request object
/// (`fields` plus optional `dpi`).
pub fn template_png(template: &str, request_json: &str) -> Result<Vec<u8>, String> {
    let request = parse_json_request(request_json, "template")?;
    render_template(template, &request)?.png()
}

/// Renders a document template to a vector PDF document.
pub fn template_pdf(template: &str, request_json: &str) -> Result<Vec<u8>, String> {
    let request = parse_json_request(request_json, "template")?;
    Ok(render_template(template, &request)?.pdf)
}

/// Renders a document template and returns dimensions plus metadata as JSON.
pub fn template_meta(template: &str, request_json: &str) -> Result<Value, String> {
    let request = parse_json_request(request_json, "template")?;
    let out = render_template(template, &request)?;
    Ok(template_meta_value(&out))
}

/// Renders a non-barcode mark to PNG bytes.
pub fn mark_png(kind: &str, request_json: &str) -> Result<Vec<u8>, String> {
    let request = parse_json_request(request_json, "mark")?;
    render_mark(kind, &request)?.png()
}

/// Renders a non-barcode mark to a vector PDF document.
pub fn mark_pdf(kind: &str, request_json: &str) -> Result<Vec<u8>, String> {
    let request = parse_json_request(request_json, "mark")?;
    Ok(render_mark(kind, &request)?.pdf)
}

/// Renders a non-barcode mark and returns dimensions plus metadata as JSON.
pub fn mark_meta(kind: &str, request_json: &str) -> Result<Value, String> {
    let request = parse_json_request(request_json, "mark")?;
    let out = render_mark(kind, &request)?;
    Ok(mark_meta_value(&out))
}

/// Renders a stylised QR code to PNG bytes from a `{"text": ..., ...ArtQrOptions}` request.
pub fn art_qr_png(request_json: &str) -> Result<Vec<u8>, String> {
    let request = parse_json_request(request_json, "art QR")?;
    render_art_qr_json(&request)?.png()
}

/// Renders a stylised QR code and returns geometry plus the scannability report as JSON.
pub fn art_qr_meta(request_json: &str) -> Result<Value, String> {
    let request = parse_json_request(request_json, "art QR")?;
    let out = render_art_qr_json(&request)?;
    Ok(json!({
        "width": out.width,
        "height": out.height,
        "moduleSize": out.module_size,
        "modules": out.modules,
        "quietZone": out.quiet_zone,
        "ecLevel": out.ec_level,
        "report": out.report,
    }))
}
