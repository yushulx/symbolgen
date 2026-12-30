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
    encode, encode_with_options, CodewordInfo, EncodeError, EncodeOptions, EncodeResult, Geometry,
    RsBlockInfo, Segment, SegmentGroup, SegmentRole, Symbol, SymbolMeta, SymbologyId,
};
pub use symbolgen_render::{
    parse_color, render_png, render_rgba, render_svg, RenderOptions, RgbaImage,
};

use serde_json::Value;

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
