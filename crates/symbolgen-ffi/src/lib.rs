//! Stable C ABI for SymbolGen (DLL / dylib / .so / staticlib).
//!
//! All text APIs accept UTF-8 JSON request strings and return heap-allocated C strings that must be
//! released with `symbolgen_free_string`. Binary RGBA/PNG outputs use explicit structs released with
//! the matching `symbolgen_free_buffer` / `symbolgen_free_rgba` functions. Errors return null or a
//! non-zero status and are available from `symbolgen_last_error` (thread-local).

#![allow(clippy::not_unsafe_ptr_arg_deref)]

use std::cell::RefCell;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};

#[repr(C)]
pub struct SymbolGenBuffer {
    pub data: *mut u8,
    pub len: usize,
}

#[repr(C)]
pub struct SymbolGenRgba {
    pub width: u32,
    pub height: u32,
    pub data: *mut u8,
    pub len: usize,
}

thread_local! {
    static LAST_ERROR: RefCell<Option<CString>> = const { RefCell::new(None) };
}

fn set_last_error(msg: &str) {
    let cleaned = msg.replace('\0', " ");
    LAST_ERROR.with(|cell| {
        *cell.borrow_mut() = CString::new(cleaned).ok();
    });
}

fn clear_last_error() {
    LAST_ERROR.with(|cell| {
        *cell.borrow_mut() = None;
    });
}

fn last_error_string() -> Option<String> {
    LAST_ERROR.with(|cell| {
        cell.borrow()
            .as_ref()
            .map(|c| c.to_string_lossy().into_owned())
    })
}

/// Canonical symbology names supported by this build.
const SYMBOLOGY_IDS: [&str; 60] = symbolgen::SYMBOLOGY_NAMES;

fn list_symbologies_json() -> Result<String, String> {
    serde_json::to_string(&SYMBOLOGY_IDS.to_vec()).map_err(|e| e.to_string())
}

fn parse_fields_json(fields_json: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(fields_json).map_err(|e| format!("invalid fields JSON: {e}"))
}

fn module_matrix_json_string(req: &str) -> Result<String, String> {
    let matrix = symbolgen::module_matrix_json(req)?;
    Ok(serde_json::json!({
        "width": matrix.width,
        "height": matrix.height,
        "modules": matrix.modules
    })
    .to_string())
}

fn to_c_string(s: String) -> *mut c_char {
    let cleaned = s.replace('\0', " ");
    match CString::new(cleaned) {
        Ok(c) => c.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

unsafe fn read_c_str(ptr: *const c_char) -> Result<String, String> {
    if ptr.is_null() {
        return Err("null pointer argument".to_string());
    }
    CStr::from_ptr(ptr)
        .to_str()
        .map(|s| s.to_string())
        .map_err(|e| format!("invalid UTF-8 argument: {e}"))
}

fn guard_string<F>(f: F) -> *mut c_char
where
    F: FnOnce() -> Result<String, String>,
{
    clear_last_error();
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(result)) => to_c_string(result),
        Ok(Err(e)) => {
            set_last_error(&e);
            std::ptr::null_mut()
        }
        Err(_) => {
            set_last_error("internal panic while processing request");
            std::ptr::null_mut()
        }
    }
}

fn guard_status<F>(f: F) -> i32
where
    F: FnOnce() -> Result<(), String>,
{
    clear_last_error();
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(())) => 0,
        Ok(Err(e)) => {
            set_last_error(&e);
            -1
        }
        Err(_) => {
            set_last_error("internal panic while processing request");
            -1
        }
    }
}

/// Returns the thread-local error message from the last failed call (free with `symbolgen_free_string`).
#[no_mangle]
pub extern "C" fn symbolgen_last_error() -> *mut c_char {
    match last_error_string() {
        Some(message) => to_c_string(message),
        None => std::ptr::null_mut(),
    }
}

/// Frees a string allocated by any SymbolGen text function.
#[no_mangle]
pub extern "C" fn symbolgen_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            let _ = CString::from_raw(ptr);
        }
    }
}

/// Frees a binary buffer returned by `symbolgen_render_png`.
#[no_mangle]
pub extern "C" fn symbolgen_free_buffer(buf: SymbolGenBuffer) {
    if !buf.data.is_null() && buf.len > 0 {
        unsafe {
            let _ = Vec::from_raw_parts(buf.data, buf.len, buf.len);
        }
    }
}

/// Frees an RGBA buffer returned by `symbolgen_render_rgba`.
#[no_mangle]
pub extern "C" fn symbolgen_free_rgba(img: SymbolGenRgba) {
    if !img.data.is_null() && img.len > 0 {
        unsafe {
            let _ = Vec::from_raw_parts(img.data, img.len, img.len);
        }
    }
}

/// Returns the SymbolGen library version string.
#[no_mangle]
pub extern "C" fn symbolgen_version() -> *mut c_char {
    guard_string(|| Ok(env!("CARGO_PKG_VERSION").to_string()))
}

/// Returns the supported symbology names as a JSON array.
#[no_mangle]
pub extern "C" fn symbolgen_list_symbologies() -> *mut c_char {
    guard_string(list_symbologies_json)
}

/// Encodes a flat JSON request and returns the structure-annotated `Symbol` as JSON.
#[no_mangle]
pub extern "C" fn symbolgen_encode_json(req_json: *const c_char) -> *mut c_char {
    guard_string(|| {
        let req = unsafe { read_c_str(req_json) }?;
        let symbol = symbolgen::encode_request_json(&req)?;
        serde_json::to_string(&symbol).map_err(|e| e.to_string())
    })
}

/// Encodes and renders a flat JSON request to an SVG document string.
#[no_mangle]
pub extern "C" fn symbolgen_render_svg(req_json: *const c_char) -> *mut c_char {
    guard_string(|| {
        let req = unsafe { read_c_str(req_json) }?;
        symbolgen::render_request_svg(&req)
    })
}

/// Encodes a flat JSON request and returns its core module matrix as JSON `{width,height,modules}`.
#[no_mangle]
pub extern "C" fn symbolgen_module_matrix_json(req_json: *const c_char) -> *mut c_char {
    guard_string(|| {
        let req = unsafe { read_c_str(req_json) }?;
        module_matrix_json_string(&req)
    })
}

/// Encodes and renders a flat JSON request to PNG bytes.
#[no_mangle]
pub extern "C" fn symbolgen_render_png(req_json: *const c_char, out: *mut SymbolGenBuffer) -> i32 {
    guard_status(|| {
        if out.is_null() {
            return Err("null output buffer pointer".to_string());
        }
        let req = unsafe { read_c_str(req_json) }?;
        let mut bytes = symbolgen::render_request_png(&req)?;
        let mut buf = std::mem::take(&mut bytes);
        buf.shrink_to_fit();
        let len = buf.len();
        let data = buf.as_mut_ptr();
        std::mem::forget(buf);
        unsafe {
            *out = SymbolGenBuffer { data, len };
        }
        Ok(())
    })
}

/// Encodes and renders a flat JSON request to an RGBA8 pixel buffer.
#[no_mangle]
pub extern "C" fn symbolgen_render_rgba(req_json: *const c_char, out: *mut SymbolGenRgba) -> i32 {
    guard_status(|| {
        if out.is_null() {
            return Err("null output image pointer".to_string());
        }
        let req = unsafe { read_c_str(req_json) }?;
        let img = symbolgen::render_request_rgba(&req)?;
        let mut data = img.data;
        data.shrink_to_fit();
        let len = data.len();
        let ptr = data.as_mut_ptr();
        let width = img.width;
        let height = img.height;
        std::mem::forget(data);
        unsafe {
            *out = SymbolGenRgba {
                width,
                height,
                data: ptr,
                len,
            };
        }
        Ok(())
    })
}

/// Validates structured payload fields for a profile; returns JSON ValidationResult.
#[no_mangle]
pub extern "C" fn symbolgen_payload_validate(
    profile: *const c_char,
    fields_json: *const c_char,
) -> *mut c_char {
    guard_string(|| {
        let profile = unsafe { read_c_str(profile) }?;
        let fields_str = unsafe { read_c_str(fields_json) }?;
        let fields: serde_json::Value =
            serde_json::from_str(&fields_str).map_err(|e| format!("invalid fields JSON: {e}"))?;
        Ok(symbolgen::payload::validate_payload(&profile, &fields).to_string())
    })
}

/// Builds the canonical payload string for a profile.
#[no_mangle]
pub extern "C" fn symbolgen_payload_build(
    profile: *const c_char,
    fields_json: *const c_char,
) -> *mut c_char {
    guard_string(|| {
        let profile = unsafe { read_c_str(profile) }?;
        let fields_str = unsafe { read_c_str(fields_json) }?;
        let fields: serde_json::Value =
            serde_json::from_str(&fields_str).map_err(|e| format!("invalid fields JSON: {e}"))?;
        symbolgen::payload::build_payload(&profile, &fields)
    })
}

/// Parses raw payload text for a profile (or `auto`); returns JSON ParseResult.
#[no_mangle]
pub extern "C" fn symbolgen_payload_parse(
    profile: *const c_char,
    raw_text: *const c_char,
) -> *mut c_char {
    guard_string(|| {
        let profile = unsafe { read_c_str(profile) }?;
        let raw = unsafe { read_c_str(raw_text) }?;
        Ok(symbolgen::payload::parse_payload(&profile, &raw).to_string())
    })
}

/// Applies a structured fix descriptor to a fields object; returns updated fields JSON.
#[no_mangle]
pub extern "C" fn symbolgen_payload_apply_fix(
    fields_json: *const c_char,
    fix_json: *const c_char,
) -> *mut c_char {
    guard_string(|| {
        let fields_str = unsafe { read_c_str(fields_json) }?;
        let fix_str = unsafe { read_c_str(fix_json) }?;
        let fields: serde_json::Value =
            serde_json::from_str(&fields_str).map_err(|e| format!("invalid fields JSON: {e}"))?;
        let fix: serde_json::Value =
            serde_json::from_str(&fix_str).map_err(|e| format!("invalid fix JSON: {e}"))?;
        Ok(symbolgen::payload::apply_fix(&fields, &fix).to_string())
    })
}

/// Returns the ground-truth expected fields for a profile as JSON.
#[no_mangle]
pub extern "C" fn symbolgen_payload_expected(
    profile: *const c_char,
    fields_json: *const c_char,
) -> *mut c_char {
    guard_string(|| {
        let profile = unsafe { read_c_str(profile) }?;
        let fields_str = unsafe { read_c_str(fields_json) }?;
        let fields = parse_fields_json(&fields_str)?;
        Ok(symbolgen::payload::expected_fields(&profile, &fields).to_string())
    })
}

/// Lists payload profiles as JSON.
#[no_mangle]
pub extern "C" fn symbolgen_payload_profiles() -> *mut c_char {
    guard_string(|| Ok(symbolgen::payload::list_profiles().to_string()))
}

fn write_buffer(bytes: Vec<u8>, out: *mut SymbolGenBuffer) -> Result<(), String> {
    if out.is_null() {
        return Err("null output buffer pointer".to_string());
    }
    let mut buf = bytes;
    buf.shrink_to_fit();
    let len = buf.len();
    let data = buf.as_mut_ptr();
    std::mem::forget(buf);
    unsafe {
        *out = SymbolGenBuffer { data, len };
    }
    Ok(())
}

/// Returns the template catalog (ids and descriptions) as JSON.
#[no_mangle]
pub extern "C" fn symbolgen_template_catalog() -> *mut c_char {
    guard_string(|| Ok(symbolgen::template_catalog_json()))
}

/// Renders a document template to PNG bytes.
#[no_mangle]
pub extern "C" fn symbolgen_template_png(
    template: *const c_char,
    req_json: *const c_char,
    out: *mut SymbolGenBuffer,
) -> i32 {
    guard_status(|| {
        let template = unsafe { read_c_str(template) }?;
        let req = unsafe { read_c_str(req_json) }?;
        write_buffer(symbolgen::template_png(&template, &req)?, out)
    })
}

/// Renders a document template to a vector PDF document.
#[no_mangle]
pub extern "C" fn symbolgen_template_pdf(
    template: *const c_char,
    req_json: *const c_char,
    out: *mut SymbolGenBuffer,
) -> i32 {
    guard_status(|| {
        let template = unsafe { read_c_str(template) }?;
        let req = unsafe { read_c_str(req_json) }?;
        write_buffer(symbolgen::template_pdf(&template, &req)?, out)
    })
}

/// Renders a document template and returns geometry plus metadata as JSON.
#[no_mangle]
pub extern "C" fn symbolgen_template_meta(
    template: *const c_char,
    req_json: *const c_char,
) -> *mut c_char {
    guard_string(|| {
        let template = unsafe { read_c_str(template) }?;
        let req = unsafe { read_c_str(req_json) }?;
        let meta = symbolgen::template_meta(&template, &req)?;
        serde_json::to_string(&meta).map_err(|e| e.to_string())
    })
}

/// Returns the non-barcode mark catalog (ids and descriptions) as JSON.
#[no_mangle]
pub extern "C" fn symbolgen_mark_catalog() -> *mut c_char {
    guard_string(|| Ok(symbolgen::mark_catalog_json()))
}

/// Renders a non-barcode mark to PNG bytes.
#[no_mangle]
pub extern "C" fn symbolgen_mark_png(
    kind: *const c_char,
    req_json: *const c_char,
    out: *mut SymbolGenBuffer,
) -> i32 {
    guard_status(|| {
        let kind = unsafe { read_c_str(kind) }?;
        let req = unsafe { read_c_str(req_json) }?;
        write_buffer(symbolgen::mark_png(&kind, &req)?, out)
    })
}

/// Renders a non-barcode mark to a vector PDF document.
#[no_mangle]
pub extern "C" fn symbolgen_mark_pdf(
    kind: *const c_char,
    req_json: *const c_char,
    out: *mut SymbolGenBuffer,
) -> i32 {
    guard_status(|| {
        let kind = unsafe { read_c_str(kind) }?;
        let req = unsafe { read_c_str(req_json) }?;
        write_buffer(symbolgen::mark_pdf(&kind, &req)?, out)
    })
}

/// Renders a non-barcode mark and returns geometry plus metadata as JSON.
#[no_mangle]
pub extern "C" fn symbolgen_mark_meta(kind: *const c_char, req_json: *const c_char) -> *mut c_char {
    guard_string(|| {
        let kind = unsafe { read_c_str(kind) }?;
        let req = unsafe { read_c_str(req_json) }?;
        let meta = symbolgen::mark_meta(&kind, &req)?;
        serde_json::to_string(&meta).map_err(|e| e.to_string())
    })
}

/// Renders a stylised QR code to PNG bytes.
#[no_mangle]
pub extern "C" fn symbolgen_art_qr_png(req_json: *const c_char, out: *mut SymbolGenBuffer) -> i32 {
    guard_status(|| {
        let req = unsafe { read_c_str(req_json) }?;
        write_buffer(symbolgen::art_qr_png(&req)?, out)
    })
}

/// Renders a stylised QR code and returns geometry plus the scannability report as JSON.
#[no_mangle]
pub extern "C" fn symbolgen_art_qr_meta(req_json: *const c_char) -> *mut c_char {
    guard_string(|| {
        let req = unsafe { read_c_str(req_json) }?;
        let meta = symbolgen::art_qr_meta(&req)?;
        serde_json::to_string(&meta).map_err(|e| e.to_string())
    })
}

#[cfg(feature = "jni-bridge")]
mod jni_bridge {
    //! JNI exports for the Android wrapper `com.symbolgen.SymbolGen`.
    //! Enable with the `jni-bridge` feature; the Android release libraries are built with it.
    use std::panic::{catch_unwind, AssertUnwindSafe};

    use jni::objects::{JClass, JString};
    use jni::sys::{jbyteArray, jstring};
    use jni::JNIEnv;

    use super::{
        last_error_string, list_symbologies_json, module_matrix_json_string, parse_fields_json,
        set_last_error,
    };

    fn require_string(
        env: &mut JNIEnv,
        value: &JString<'_>,
        label: &str,
    ) -> Result<String, String> {
        env.get_string(value)
            .map(|s| s.into())
            .map_err(|e| format!("invalid Java string argument `{label}`: {e}"))
    }

    fn jstring_from_result(env: &mut JNIEnv, result: Result<String, String>) -> jstring {
        match result {
            Ok(text) => match env.new_string(text) {
                Ok(s) => s.into_raw(),
                Err(e) => {
                    set_last_error(&format!("JNI string allocation failed: {e}"));
                    std::ptr::null_mut()
                }
            },
            Err(e) => {
                set_last_error(&e);
                std::ptr::null_mut()
            }
        }
    }

    fn jbytes_from_result(env: &mut JNIEnv, result: Result<Vec<u8>, String>) -> jbyteArray {
        match result {
            Ok(bytes) => match env.byte_array_from_slice(&bytes) {
                Ok(arr) => arr.into_raw(),
                Err(e) => {
                    set_last_error(&format!("JNI byte array allocation failed: {e}"));
                    std::ptr::null_mut()
                }
            },
            Err(e) => {
                set_last_error(&e);
                std::ptr::null_mut()
            }
        }
    }

    fn run_string<F: FnOnce() -> Result<String, String>>(env: &mut JNIEnv, f: F) -> jstring {
        let result = catch_unwind(AssertUnwindSafe(f))
            .unwrap_or_else(|_| Err("internal panic while processing request".to_string()));
        jstring_from_result(env, result)
    }

    fn run_bytes<F: FnOnce() -> Result<Vec<u8>, String>>(env: &mut JNIEnv, f: F) -> jbyteArray {
        let result = catch_unwind(AssertUnwindSafe(f))
            .unwrap_or_else(|_| Err("internal panic while processing request".to_string()));
        jbytes_from_result(env, result)
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeVersion(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        run_string(&mut env, || Ok(env!("CARGO_PKG_VERSION").to_string()))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeLastError(
        env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        let message = last_error_string().unwrap_or_default();
        match env.new_string(message) {
            Ok(s) => s.into_raw(),
            Err(_) => std::ptr::null_mut(),
        }
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeListSymbologies(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        run_string(&mut env, list_symbologies_json)
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeEncodeJson(
        mut env: JNIEnv,
        _class: JClass,
        request_json: JString,
    ) -> jstring {
        let req = match require_string(&mut env, &request_json, "requestJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_string(&mut env, || {
            let symbol = symbolgen::encode_request_json(&req)?;
            serde_json::to_string(&symbol).map_err(|e| e.to_string())
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeRenderSvg(
        mut env: JNIEnv,
        _class: JClass,
        request_json: JString,
    ) -> jstring {
        let req = match require_string(&mut env, &request_json, "requestJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_string(&mut env, || symbolgen::render_request_svg(&req))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeRenderPng(
        mut env: JNIEnv,
        _class: JClass,
        request_json: JString,
    ) -> jbyteArray {
        let req = match require_string(&mut env, &request_json, "requestJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_bytes(&mut env, || symbolgen::render_request_png(&req))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeModuleMatrixJson(
        mut env: JNIEnv,
        _class: JClass,
        request_json: JString,
    ) -> jstring {
        let req = match require_string(&mut env, &request_json, "requestJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_string(&mut env, || module_matrix_json_string(&req))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativePayloadProfiles(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        run_string(&mut env, || {
            Ok(symbolgen::payload::list_profiles().to_string())
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativePayloadValidate(
        mut env: JNIEnv,
        _class: JClass,
        profile: JString,
        fields_json: JString,
    ) -> jstring {
        let profile = match require_string(&mut env, &profile, "profile") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        let fields_json = match require_string(&mut env, &fields_json, "fieldsJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_string(&mut env, || {
            let fields = parse_fields_json(&fields_json)?;
            Ok(symbolgen::payload::validate_payload(&profile, &fields).to_string())
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativePayloadBuild(
        mut env: JNIEnv,
        _class: JClass,
        profile: JString,
        fields_json: JString,
    ) -> jstring {
        let profile = match require_string(&mut env, &profile, "profile") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        let fields_json = match require_string(&mut env, &fields_json, "fieldsJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_string(&mut env, || {
            let fields = parse_fields_json(&fields_json)?;
            symbolgen::payload::build_payload(&profile, &fields)
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativePayloadParse(
        mut env: JNIEnv,
        _class: JClass,
        profile: JString,
        raw_text: JString,
    ) -> jstring {
        let profile = match require_string(&mut env, &profile, "profile") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        let raw_text = match require_string(&mut env, &raw_text, "rawText") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_string(&mut env, || {
            Ok(symbolgen::payload::parse_payload(&profile, &raw_text).to_string())
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativePayloadApplyFix(
        mut env: JNIEnv,
        _class: JClass,
        fields_json: JString,
        fix_json: JString,
    ) -> jstring {
        let fields_json = match require_string(&mut env, &fields_json, "fieldsJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        let fix_json = match require_string(&mut env, &fix_json, "fixJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_string(&mut env, || {
            let fields = parse_fields_json(&fields_json)?;
            let fix: serde_json::Value =
                serde_json::from_str(&fix_json).map_err(|e| format!("invalid fix JSON: {e}"))?;
            Ok(symbolgen::payload::apply_fix(&fields, &fix).to_string())
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativePayloadExpected(
        mut env: JNIEnv,
        _class: JClass,
        profile: JString,
        fields_json: JString,
    ) -> jstring {
        let profile = match require_string(&mut env, &profile, "profile") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        let fields_json = match require_string(&mut env, &fields_json, "fieldsJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_string(&mut env, || {
            let fields = parse_fields_json(&fields_json)?;
            Ok(symbolgen::payload::expected_fields(&profile, &fields).to_string())
        })
    }

    fn require_pair(
        env: &mut JNIEnv,
        first: &JString<'_>,
        first_label: &str,
        second: &JString<'_>,
        second_label: &str,
    ) -> Result<(String, String), String> {
        let a = require_string(env, first, first_label)?;
        let b = require_string(env, second, second_label)?;
        Ok((a, b))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeTemplateCatalog(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        run_string(&mut env, || Ok(symbolgen::template_catalog_json()))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeMarkCatalog(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        run_string(&mut env, || Ok(symbolgen::mark_catalog_json()))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeTemplatePng(
        mut env: JNIEnv,
        _class: JClass,
        template: JString,
        request_json: JString,
    ) -> jbyteArray {
        let (template, req) = match require_pair(
            &mut env,
            &template,
            "template",
            &request_json,
            "requestJson",
        ) {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_bytes(&mut env, || symbolgen::template_png(&template, &req))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeTemplatePdf(
        mut env: JNIEnv,
        _class: JClass,
        template: JString,
        request_json: JString,
    ) -> jbyteArray {
        let (template, req) = match require_pair(
            &mut env,
            &template,
            "template",
            &request_json,
            "requestJson",
        ) {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_bytes(&mut env, || symbolgen::template_pdf(&template, &req))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeTemplateMeta(
        mut env: JNIEnv,
        _class: JClass,
        template: JString,
        request_json: JString,
    ) -> jstring {
        let (template, req) = match require_pair(
            &mut env,
            &template,
            "template",
            &request_json,
            "requestJson",
        ) {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_string(&mut env, || {
            let meta = symbolgen::template_meta(&template, &req)?;
            serde_json::to_string(&meta).map_err(|e| e.to_string())
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeMarkPng(
        mut env: JNIEnv,
        _class: JClass,
        kind: JString,
        request_json: JString,
    ) -> jbyteArray {
        let (kind, req) = match require_pair(&mut env, &kind, "kind", &request_json, "requestJson")
        {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_bytes(&mut env, || symbolgen::mark_png(&kind, &req))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeMarkPdf(
        mut env: JNIEnv,
        _class: JClass,
        kind: JString,
        request_json: JString,
    ) -> jbyteArray {
        let (kind, req) = match require_pair(&mut env, &kind, "kind", &request_json, "requestJson")
        {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_bytes(&mut env, || symbolgen::mark_pdf(&kind, &req))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeMarkMeta(
        mut env: JNIEnv,
        _class: JClass,
        kind: JString,
        request_json: JString,
    ) -> jstring {
        let (kind, req) = match require_pair(&mut env, &kind, "kind", &request_json, "requestJson")
        {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_string(&mut env, || {
            let meta = symbolgen::mark_meta(&kind, &req)?;
            serde_json::to_string(&meta).map_err(|e| e.to_string())
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeArtQrPng(
        mut env: JNIEnv,
        _class: JClass,
        request_json: JString,
    ) -> jbyteArray {
        let req = match require_string(&mut env, &request_json, "requestJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_bytes(&mut env, || symbolgen::art_qr_png(&req))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGen_nativeArtQrMeta(
        mut env: JNIEnv,
        _class: JClass,
        request_json: JString,
    ) -> jstring {
        let req = match require_string(&mut env, &request_json, "requestJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_string(&mut env, || {
            let meta = symbolgen::art_qr_meta(&req)?;
            serde_json::to_string(&meta).map_err(|e| e.to_string())
        })
    }
}

// ===========================================================================
// Synth dataset engine (C ABI)
// ===========================================================================

#[cfg(feature = "synth")]
mod synth_core {
    //! Shared implementation used by both the C ABI and the JNI exports.
    use serde_json::json;
    use symbolgen::synth::barcode::{BarcodeDataset, BACKGROUND_NAMES};
    use symbolgen::synth::mrz::MrzDataset;

    pub enum Session {
        Barcode(Box<BarcodeDataset>),
        Mrz(Box<MrzDataset>),
    }

    impl Session {
        pub fn open_barcode(spec_json: &str) -> Result<Box<Session>, String> {
            let dataset = BarcodeDataset::from_json(spec_json)?;
            Ok(Box::new(Session::Barcode(Box::new(dataset))))
        }

        pub fn open_mrz(spec_json: &str) -> Result<Box<Session>, String> {
            let dataset = MrzDataset::from_json(spec_json)?;
            Ok(Box::new(Session::Mrz(Box::new(dataset))))
        }
    }

    pub fn background_names_json() -> String {
        serde_json::to_string(&BACKGROUND_NAMES[..]).unwrap_or_else(|_| "[]".to_string())
    }

    pub fn barcode_mut(session: &mut Session) -> Result<&mut BarcodeDataset, String> {
        match session {
            Session::Barcode(dataset) => Ok(dataset),
            Session::Mrz(_) => Err("session is not a barcode dataset".to_string()),
        }
    }

    pub fn mrz_mut(session: &mut Session) -> Result<&mut MrzDataset, String> {
        match session {
            Session::Mrz(dataset) => Ok(dataset),
            Session::Barcode(_) => Err("session is not an MRZ dataset".to_string()),
        }
    }

    pub fn barcode_seed_json(dataset: &BarcodeDataset) -> String {
        json!({"seedHash": dataset.base_seed(), "spec": dataset.spec_json()}).to_string()
    }

    pub fn mrz_seed_json(dataset: &MrzDataset) -> String {
        json!({"seedHash": dataset.base_seed()}).to_string()
    }
}

/// Opaque handle for a synth dataset session (barcode or MRZ).
#[cfg(feature = "synth")]
#[repr(C)]
pub struct SymbolGenSynthSession {
    _private: [u8; 0],
}

#[cfg(feature = "synth")]
unsafe fn synth_session<'a>(
    session: *mut SymbolGenSynthSession,
) -> Result<&'a mut synth_core::Session, String> {
    if session.is_null() {
        return Err("null synth session handle".to_string());
    }
    Ok(&mut *(session as *mut synth_core::Session))
}

#[cfg(feature = "synth")]
unsafe fn read_ffi_bytes<'a>(ptr: *const u8, len: usize, label: &str) -> Result<&'a [u8], String> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err(format!("null {label} buffer"));
    }
    Ok(std::slice::from_raw_parts(ptr, len))
}

#[cfg(feature = "synth")]
fn write_ffi_buffer(out: *mut SymbolGenBuffer, mut bytes: Vec<u8>) -> Result<(), String> {
    if out.is_null() {
        return Err("null output buffer pointer".to_string());
    }
    bytes.shrink_to_fit();
    let len = bytes.len();
    let data = bytes.as_mut_ptr();
    std::mem::forget(bytes);
    unsafe {
        *out = SymbolGenBuffer { data, len };
    }
    Ok(())
}

#[cfg(feature = "synth")]
fn synth_open_guard(kind: u8, spec_json: *const c_char) -> *mut SymbolGenSynthSession {
    clear_last_error();
    let result = catch_unwind(AssertUnwindSafe(
        || -> Result<*mut SymbolGenSynthSession, String> {
            let spec = unsafe { read_c_str(spec_json) }?;
            let session = if kind == 0 {
                synth_core::Session::open_barcode(&spec)?
            } else {
                synth_core::Session::open_mrz(&spec)?
            };
            Ok(Box::into_raw(session) as *mut SymbolGenSynthSession)
        },
    ));
    match result {
        Ok(Ok(ptr)) => ptr,
        Ok(Err(e)) => {
            set_last_error(&e);
            std::ptr::null_mut()
        }
        Err(_) => {
            set_last_error("internal panic while opening synth session");
            std::ptr::null_mut()
        }
    }
}

#[cfg(feature = "synth")]
fn synth_status_guard<F: FnOnce() -> Result<(), String>>(f: F) -> i32 {
    guard_status(f)
}

#[cfg(feature = "synth")]
fn synth_count_guard<F: FnOnce() -> Result<u32, String>>(f: F) -> u32 {
    clear_last_error();
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => {
            set_last_error(&e);
            0
        }
        Err(_) => {
            set_last_error("internal panic while processing request");
            0
        }
    }
}

/// Returns the synth bindings version string.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_version() -> *mut c_char {
    guard_string(|| Ok(env!("CARGO_PKG_VERSION").to_string()))
}

/// Returns the built-in background names as a JSON array.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_barcode_backgrounds() -> *mut c_char {
    guard_string(|| Ok(synth_core::background_names_json()))
}

/// Opens a barcode dataset session; returns null on error (see `symbolgen_last_error`).
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_barcode_open(
    spec_json: *const c_char,
) -> *mut SymbolGenSynthSession {
    synth_open_guard(0, spec_json)
}

/// Number of samples in a barcode dataset session.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_barcode_count(session: *mut SymbolGenSynthSession) -> u32 {
    synth_count_guard(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::barcode_mut(session)?;
        Ok(dataset.sample_count() as u32)
    })
}

/// Registers compressed PNG/WebP bytes for one background name.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_barcode_add_background(
    session: *mut SymbolGenSynthSession,
    name: *const c_char,
    data: *const u8,
    len: usize,
) -> i32 {
    synth_status_guard(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::barcode_mut(session)?;
        let name = unsafe { read_c_str(name) }?;
        let bytes = unsafe { read_ffi_bytes(data, len, "background") }?;
        dataset.set_background(&name, bytes.to_vec());
        Ok(())
    })
}

/// Returns `{ seedHash, spec }` for a barcode dataset session as JSON.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_barcode_seed_json(
    session: *mut SymbolGenSynthSession,
) -> *mut c_char {
    guard_string(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::barcode_mut(session)?;
        Ok(synth_core::barcode_seed_json(dataset))
    })
}

/// Generates (or returns the cached) sample metadata as JSON.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_barcode_sample_meta(
    session: *mut SymbolGenSynthSession,
    index: u32,
) -> *mut c_char {
    guard_string(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::barcode_mut(session)?;
        dataset.sample_meta_json(index as usize)
    })
}

/// Generates one sample and writes its PNG bytes to `out`.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_barcode_sample_png(
    session: *mut SymbolGenSynthSession,
    index: u32,
    out: *mut SymbolGenBuffer,
) -> i32 {
    synth_status_guard(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::barcode_mut(session)?;
        let png = dataset.sample_png(index as usize)?;
        write_ffi_buffer(out, png)
    })
}

/// Imports a sample produced by another session (for example a Web Worker).
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_barcode_import_sample(
    session: *mut SymbolGenSynthSession,
    index: u32,
    meta_json: *const c_char,
    png_data: *const u8,
    png_len: usize,
) -> i32 {
    synth_status_guard(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::barcode_mut(session)?;
        let meta = unsafe { read_c_str(meta_json) }?;
        let png = unsafe { read_ffi_bytes(png_data, png_len, "sample PNG") }?;
        dataset.import_sample(index as usize, &meta, png.to_vec())
    })
}

/// Returns the `barcode-benchmark/1.0` annotations object as JSON.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_barcode_annotations(
    session: *mut SymbolGenSynthSession,
) -> *mut c_char {
    guard_string(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::barcode_mut(session)?;
        dataset.annotations_json()
    })
}

/// Writes the STORE-only ZIP archive of a barcode dataset session to `out`.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_barcode_zip(
    session: *mut SymbolGenSynthSession,
    out: *mut SymbolGenBuffer,
) -> i32 {
    synth_status_guard(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::barcode_mut(session)?;
        let zip = dataset.build_zip()?;
        write_ffi_buffer(out, zip)
    })
}

/// Releases a barcode dataset session.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_barcode_close(session: *mut SymbolGenSynthSession) {
    if !session.is_null()
        && matches!(
            unsafe { &*(session as *mut synth_core::Session) },
            synth_core::Session::Barcode(_)
        )
    {
        unsafe {
            drop(Box::from_raw(session as *mut synth_core::Session));
        }
    }
}

/// Opens an MRZ dataset session; returns null on error (see `symbolgen_last_error`).
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_mrz_open(spec_json: *const c_char) -> *mut SymbolGenSynthSession {
    synth_open_guard(1, spec_json)
}

/// Number of samples in an MRZ dataset session.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_mrz_count(session: *mut SymbolGenSynthSession) -> u32 {
    synth_count_guard(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::mrz_mut(session)?;
        Ok(dataset.sample_count() as u32)
    })
}

/// Returns `{ seedHash }` for an MRZ dataset session as JSON.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_mrz_seed_json(
    session: *mut SymbolGenSynthSession,
) -> *mut c_char {
    guard_string(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::mrz_mut(session)?;
        Ok(synth_core::mrz_seed_json(dataset))
    })
}

/// Returns the identity, MRZ text and page geometry plan for sample `index`.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_mrz_plan(
    session: *mut SymbolGenSynthSession,
    index: u32,
) -> *mut c_char {
    guard_string(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::mrz_mut(session)?;
        dataset.plan_json(index as usize)
    })
}

/// Applies the degradation pipeline to a rendered RGBA page and returns sample JSON.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_mrz_render_sample(
    session: *mut SymbolGenSynthSession,
    index: u32,
    rgba: *const u8,
    rgba_len: usize,
    width: u32,
    height: u32,
    mrz_rect_json: *const c_char,
) -> *mut c_char {
    guard_string(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::mrz_mut(session)?;
        let pixels = unsafe { read_ffi_bytes(rgba, rgba_len, "RGBA") }?;
        let rect = unsafe { read_c_str(mrz_rect_json) }?;
        dataset.render_sample(index as usize, pixels, width, height, &rect)
    })
}

/// Writes the PNG bytes of an MRZ sample to `out`.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_mrz_sample_png(
    session: *mut SymbolGenSynthSession,
    index: u32,
    out: *mut SymbolGenBuffer,
) -> i32 {
    synth_status_guard(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::mrz_mut(session)?;
        let png = dataset.sample_png(index as usize)?;
        write_ffi_buffer(out, png)
    })
}

/// Returns the MRZ benchmark annotations object as JSON.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_mrz_annotations(
    session: *mut SymbolGenSynthSession,
) -> *mut c_char {
    guard_string(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::mrz_mut(session)?;
        dataset.annotations_json()
    })
}

/// Writes the STORE-only ZIP archive of an MRZ dataset session to `out`.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_mrz_zip(
    session: *mut SymbolGenSynthSession,
    out: *mut SymbolGenBuffer,
) -> i32 {
    synth_status_guard(|| {
        let session = unsafe { synth_session(session) }?;
        let dataset = synth_core::mrz_mut(session)?;
        let zip = dataset.build_zip()?;
        write_ffi_buffer(out, zip)
    })
}

/// Releases an MRZ dataset session.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_mrz_close(session: *mut SymbolGenSynthSession) {
    if !session.is_null()
        && matches!(
            unsafe { &*(session as *mut synth_core::Session) },
            synth_core::Session::Mrz(_)
        )
    {
        unsafe {
            drop(Box::from_raw(session as *mut synth_core::Session));
        }
    }
}

/// Renders one tax-stamp scene; returns the metadata JSON and writes PNG bytes to `out_png`.
#[cfg(feature = "synth")]
#[no_mangle]
pub extern "C" fn symbolgen_synth_taxstamp_render(
    request_json: *const c_char,
    background_data: *const u8,
    background_len: usize,
    symbol_png: *const u8,
    symbol_len: usize,
    out_png: *mut SymbolGenBuffer,
) -> *mut c_char {
    guard_string(|| {
        if out_png.is_null() {
            return Err("null output buffer pointer".to_string());
        }
        let request = unsafe { read_c_str(request_json) }?;
        let background = unsafe { read_ffi_bytes(background_data, background_len, "background") }?;
        let symbol = unsafe { read_ffi_bytes(symbol_png, symbol_len, "symbol PNG") }?;
        let (png, meta) =
            symbolgen::synth::taxstamp::render_scene_from_bytes(&request, background, symbol)?;
        write_ffi_buffer(out_png, png)?;
        Ok(meta)
    })
}

/// Wrapper so cbindgen sees the synth module through a public re-export path.
#[cfg(feature = "synth")]
#[allow(unused_imports)]
use synth_core as _synth_core_reexport;

#[cfg(all(feature = "jni-bridge", feature = "synth"))]
mod jni_synth {
    //! JNI exports for `com.symbolgen.SymbolGenSynth`.
    use std::panic::{catch_unwind, AssertUnwindSafe};

    use base64::Engine as _;
    use jni::objects::{JByteArray, JClass, JString};
    use jni::sys::{jbyteArray, jint, jlong, jstring};
    use jni::JNIEnv;

    use super::{
        clear_last_error, last_error_string, set_last_error, synth_core, SymbolGenSynthSession,
    };

    fn require_string(
        env: &mut JNIEnv,
        value: &JString<'_>,
        label: &str,
    ) -> Result<String, String> {
        env.get_string(value)
            .map(|s| s.into())
            .map_err(|e| format!("invalid Java string argument `{label}`: {e}"))
    }

    fn require_bytes(env: &mut JNIEnv, value: &jbyteArray, label: &str) -> Result<Vec<u8>, String> {
        if value.is_null() {
            return Err(format!("null byte array argument `{label}`"));
        }
        let array = unsafe { JByteArray::from_raw(*value) };
        env.convert_byte_array(array)
            .map_err(|e| format!("invalid byte array argument `{label}`: {e}"))
    }

    fn string_result(env: &mut JNIEnv, result: Result<String, String>) -> jstring {
        match result {
            Ok(text) => match env.new_string(text) {
                Ok(s) => s.into_raw(),
                Err(e) => {
                    set_last_error(&format!("JNI string allocation failed: {e}"));
                    std::ptr::null_mut()
                }
            },
            Err(e) => {
                set_last_error(&e);
                std::ptr::null_mut()
            }
        }
    }

    fn bytes_result(env: &mut JNIEnv, result: Result<Vec<u8>, String>) -> jbyteArray {
        match result {
            Ok(bytes) => match env.byte_array_from_slice(&bytes) {
                Ok(arr) => arr.into_raw(),
                Err(e) => {
                    set_last_error(&format!("JNI byte array allocation failed: {e}"));
                    std::ptr::null_mut()
                }
            },
            Err(e) => {
                set_last_error(&e);
                std::ptr::null_mut()
            }
        }
    }

    fn run_string<F: FnOnce() -> Result<String, String>>(env: &mut JNIEnv, f: F) -> jstring {
        clear_last_error();
        let result = catch_unwind(AssertUnwindSafe(f))
            .unwrap_or_else(|_| Err("internal panic while processing request".to_string()));
        string_result(env, result)
    }

    fn run_bytes<F: FnOnce() -> Result<Vec<u8>, String>>(env: &mut JNIEnv, f: F) -> jbyteArray {
        clear_last_error();
        let result = catch_unwind(AssertUnwindSafe(f))
            .unwrap_or_else(|_| Err("internal panic while processing request".to_string()));
        bytes_result(env, result)
    }

    fn run_status<F: FnOnce() -> Result<(), String>>(f: F) -> jint {
        clear_last_error();
        match catch_unwind(AssertUnwindSafe(f)) {
            Ok(Ok(())) => 0,
            Ok(Err(e)) => {
                set_last_error(&e);
                -1
            }
            Err(_) => {
                set_last_error("internal panic while processing request");
                -1
            }
        }
    }

    fn run_open<F: FnOnce() -> Result<Box<synth_core::Session>, String>>(f: F) -> jlong {
        clear_last_error();
        match catch_unwind(AssertUnwindSafe(f)) {
            Ok(Ok(session)) => Box::into_raw(session) as jlong,
            Ok(Err(e)) => {
                set_last_error(&e);
                0
            }
            Err(_) => {
                set_last_error("internal panic while opening synth session");
                0
            }
        }
    }

    unsafe fn session_from_handle<'a>(
        handle: jlong,
    ) -> Result<&'a mut synth_core::Session, String> {
        if handle == 0 {
            return Err("null synth session handle".to_string());
        }
        Ok(&mut *(handle as *mut SymbolGenSynthSession as *mut synth_core::Session))
    }

    fn close_handle(handle: jlong) {
        if handle != 0 {
            unsafe {
                drop(Box::from_raw(
                    handle as *mut SymbolGenSynthSession as *mut synth_core::Session,
                ));
            }
        }
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeVersion(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        run_string(&mut env, || Ok(env!("CARGO_PKG_VERSION").to_string()))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeBarcodeBackgrounds(
        mut env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        run_string(&mut env, || Ok(synth_core::background_names_json()))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeBarcodeOpen(
        mut env: JNIEnv,
        _class: JClass,
        spec_json: JString,
    ) -> jlong {
        let spec = match require_string(&mut env, &spec_json, "specJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return 0;
            }
        };
        run_open(|| synth_core::Session::open_barcode(&spec))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeBarcodeCount(
        _env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) -> jint {
        clear_last_error();
        let result = catch_unwind(AssertUnwindSafe(|| -> Result<jint, String> {
            let session = unsafe { session_from_handle(handle) }?;
            Ok(synth_core::barcode_mut(session)?.sample_count() as jint)
        }));
        match result {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => {
                set_last_error(&e);
                0
            }
            Err(_) => {
                set_last_error("internal panic while processing request");
                0
            }
        }
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeBarcodeAddBackground(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        name: JString,
        bytes: jbyteArray,
    ) -> jint {
        let name = match require_string(&mut env, &name, "name") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return -1;
            }
        };
        let bytes = match require_bytes(&mut env, &bytes, "bytes") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return -1;
            }
        };
        run_status(|| {
            let session = unsafe { session_from_handle(handle) }?;
            synth_core::barcode_mut(session)?.set_background(&name, bytes);
            Ok(())
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeBarcodeSeedJson(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) -> jstring {
        run_string(&mut env, || {
            let session = unsafe { session_from_handle(handle) }?;
            let dataset = synth_core::barcode_mut(session)?;
            Ok(synth_core::barcode_seed_json(dataset))
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeBarcodeSampleMeta(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        index: jint,
    ) -> jstring {
        run_string(&mut env, || {
            let session = unsafe { session_from_handle(handle) }?;
            let dataset = synth_core::barcode_mut(session)?;
            dataset.sample_meta_json(index.max(0) as usize)
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeBarcodeSamplePng(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        index: jint,
    ) -> jbyteArray {
        run_bytes(&mut env, || {
            let session = unsafe { session_from_handle(handle) }?;
            let dataset = synth_core::barcode_mut(session)?;
            dataset.sample_png(index.max(0) as usize)
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeBarcodeImportSample(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        index: jint,
        meta_json: JString,
        png: jbyteArray,
    ) -> jint {
        let meta = match require_string(&mut env, &meta_json, "metaJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return -1;
            }
        };
        let png = match require_bytes(&mut env, &png, "png") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return -1;
            }
        };
        run_status(|| {
            let session = unsafe { session_from_handle(handle) }?;
            synth_core::barcode_mut(session)?.import_sample(index.max(0) as usize, &meta, png)
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeBarcodeAnnotations(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) -> jstring {
        run_string(&mut env, || {
            let session = unsafe { session_from_handle(handle) }?;
            synth_core::barcode_mut(session)?.annotations_json()
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeBarcodeZip(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) -> jbyteArray {
        run_bytes(&mut env, || {
            let session = unsafe { session_from_handle(handle) }?;
            synth_core::barcode_mut(session)?.build_zip()
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeBarcodeClose(
        _env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) {
        close_handle(handle);
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeMrzOpen(
        mut env: JNIEnv,
        _class: JClass,
        spec_json: JString,
    ) -> jlong {
        let spec = match require_string(&mut env, &spec_json, "specJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return 0;
            }
        };
        run_open(|| synth_core::Session::open_mrz(&spec))
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeMrzCount(
        _env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) -> jint {
        clear_last_error();
        let result = catch_unwind(AssertUnwindSafe(|| -> Result<jint, String> {
            let session = unsafe { session_from_handle(handle) }?;
            Ok(synth_core::mrz_mut(session)?.sample_count() as jint)
        }));
        match result {
            Ok(Ok(v)) => v,
            Ok(Err(e)) => {
                set_last_error(&e);
                0
            }
            Err(_) => {
                set_last_error("internal panic while processing request");
                0
            }
        }
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeMrzSeedJson(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) -> jstring {
        run_string(&mut env, || {
            let session = unsafe { session_from_handle(handle) }?;
            let dataset = synth_core::mrz_mut(session)?;
            Ok(synth_core::mrz_seed_json(dataset))
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeMrzPlan(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        index: jint,
    ) -> jstring {
        run_string(&mut env, || {
            let session = unsafe { session_from_handle(handle) }?;
            synth_core::mrz_mut(session)?.plan_json(index.max(0) as usize)
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeMrzRenderSample(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        index: jint,
        rgba: jbyteArray,
        width: jint,
        height: jint,
        mrz_rect_json: JString,
    ) -> jstring {
        let pixels = match require_bytes(&mut env, &rgba, "rgba") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        let rect = match require_string(&mut env, &mrz_rect_json, "mrzRectJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_string(&mut env, || {
            let session = unsafe { session_from_handle(handle) }?;
            synth_core::mrz_mut(session)?.render_sample(
                index.max(0) as usize,
                &pixels,
                width.max(0) as u32,
                height.max(0) as u32,
                &rect,
            )
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeMrzSamplePng(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
        index: jint,
    ) -> jbyteArray {
        run_bytes(&mut env, || {
            let session = unsafe { session_from_handle(handle) }?;
            synth_core::mrz_mut(session)?.sample_png(index.max(0) as usize)
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeMrzAnnotations(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) -> jstring {
        run_string(&mut env, || {
            let session = unsafe { session_from_handle(handle) }?;
            synth_core::mrz_mut(session)?.annotations_json()
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeMrzZip(
        mut env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) -> jbyteArray {
        run_bytes(&mut env, || {
            let session = unsafe { session_from_handle(handle) }?;
            synth_core::mrz_mut(session)?.build_zip()
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeMrzClose(
        _env: JNIEnv,
        _class: JClass,
        handle: jlong,
    ) {
        close_handle(handle);
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeTaxstampRender(
        mut env: JNIEnv,
        _class: JClass,
        request_json: JString,
        background: jbyteArray,
        symbol_png: jbyteArray,
    ) -> jstring {
        let request = match require_string(&mut env, &request_json, "requestJson") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        let background = match require_bytes(&mut env, &background, "background") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        let symbol_png = match require_bytes(&mut env, &symbol_png, "symbolPng") {
            Ok(v) => v,
            Err(e) => {
                set_last_error(&e);
                return std::ptr::null_mut();
            }
        };
        run_string(&mut env, || {
            let (png, meta) = symbolgen::synth::taxstamp::render_scene_from_bytes(
                &request,
                &background,
                &symbol_png,
            )?;
            let meta_value: serde_json::Value =
                serde_json::from_str(&meta).map_err(|e| e.to_string())?;
            Ok(serde_json::json!({
                "pngBase64": base64::engine::general_purpose::STANDARD.encode(png),
                "meta": meta_value
            })
            .to_string())
        })
    }

    #[no_mangle]
    pub extern "system" fn Java_com_symbolgen_SymbolGenSynth_nativeLastError(
        env: JNIEnv,
        _class: JClass,
    ) -> jstring {
        let message = last_error_string().unwrap_or_default();
        match env.new_string(message) {
            Ok(s) => s.into_raw(),
            Err(_) => std::ptr::null_mut(),
        }
    }
}

#[cfg(all(test, feature = "synth"))]
mod synth_abi_tests {
    use super::*;
    use std::ffi::CStr;

    fn c(s: &str) -> CString {
        CString::new(s).unwrap()
    }

    fn take_string(ptr: *mut c_char) -> String {
        assert!(!ptr.is_null(), "expected non-null string result");
        let text = unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned();
        symbolgen_free_string(ptr);
        text
    }

    fn take_buffer(buf: SymbolGenBuffer) -> Vec<u8> {
        assert!(!buf.data.is_null(), "expected non-null buffer result");
        let bytes = unsafe { std::slice::from_raw_parts(buf.data, buf.len) }.to_vec();
        symbolgen_free_buffer(buf);
        bytes
    }

    #[test]
    fn symbolgen_synth_abi_smoke() {
        let version = take_string(symbolgen_synth_version());
        assert!(version.starts_with("0.2."));
        let names = take_string(symbolgen_synth_barcode_backgrounds());
        assert!(names.contains("concrete"));

        let spec = c(
            r#"{"seed":"abi","samples":1,"symbols":1,"symbology":"qrcode","degradations":{"module":[3,3],"frame":[1.6,1.6],"contrast":[1,1],"crop":[1,1],"scale":[1,1]}}"#,
        );
        let session = symbolgen_synth_barcode_open(spec.as_ptr());
        assert!(!session.is_null());
        assert_eq!(symbolgen_synth_barcode_count(session), 1);
        let seed = take_string(symbolgen_synth_barcode_seed_json(session));
        assert!(seed.contains("\"seedHash\""));
        let meta = take_string(symbolgen_synth_barcode_sample_meta(session, 0));
        assert!(meta.contains("QR_CODE"));
        let mut png = SymbolGenBuffer {
            data: std::ptr::null_mut(),
            len: 0,
        };
        assert_eq!(symbolgen_synth_barcode_sample_png(session, 0, &mut png), 0);
        let png_bytes = take_buffer(png);
        assert!(png_bytes.starts_with(&[0x89, b'P', b'N', b'G']));
        let annotations = take_string(symbolgen_synth_barcode_annotations(session));
        assert!(annotations.contains("barcode-benchmark/1.0"));
        let mut zip = SymbolGenBuffer {
            data: std::ptr::null_mut(),
            len: 0,
        };
        assert_eq!(symbolgen_synth_barcode_zip(session, &mut zip), 0);
        let zip_bytes = take_buffer(zip);
        assert!(zip_bytes.starts_with(b"PK\x03\x04"));
        symbolgen_synth_barcode_close(session);

        // A fresh session can import the sample and still build the same ZIP.
        let imported = symbolgen_synth_barcode_open(spec.as_ptr());
        let meta_c = c(&meta);
        assert_eq!(
            symbolgen_synth_barcode_import_sample(
                imported,
                0,
                meta_c.as_ptr(),
                png_bytes.as_ptr(),
                png_bytes.len()
            ),
            0
        );
        let mut zip2 = SymbolGenBuffer {
            data: std::ptr::null_mut(),
            len: 0,
        };
        assert_eq!(symbolgen_synth_barcode_zip(imported, &mut zip2), 0);
        assert_eq!(take_buffer(zip2), zip_bytes);
        symbolgen_synth_barcode_close(imported);

        // Errors report through symbolgen_last_error.
        let bad = c("{ not json");
        assert!(symbolgen_synth_barcode_open(bad.as_ptr()).is_null());
        let err = take_string(symbolgen_last_error());
        assert!(!err.is_empty());

        // MRZ session: plan, render, annotate, zip.
        let mrz_spec = c(r#"{"seed":"abi","samples":1,"docType":"passport","degradations":{}}"#);
        let mrz = symbolgen_synth_mrz_open(mrz_spec.as_ptr());
        assert!(!mrz.is_null());
        assert_eq!(symbolgen_synth_mrz_count(mrz), 1);
        let plan_text = take_string(symbolgen_synth_mrz_plan(mrz, 0));
        let plan: serde_json::Value = serde_json::from_str(&plan_text).unwrap();
        let width = plan["pageW"].as_u64().unwrap() as u32;
        let height = plan["pageH"].as_u64().unwrap() as u32;
        let rgba = vec![246u8; (width as usize) * (height as usize) * 4];
        let rect = c(r#"{"textX":120,"textY":500,"textW":660,"textH":80}"#);
        let rendered = take_string(symbolgen_synth_mrz_render_sample(
            mrz,
            0,
            rgba.as_ptr(),
            rgba.len(),
            width,
            height,
            rect.as_ptr(),
        ));
        assert!(rendered.contains("mrz"));
        let mut mrz_png = SymbolGenBuffer {
            data: std::ptr::null_mut(),
            len: 0,
        };
        assert_eq!(symbolgen_synth_mrz_sample_png(mrz, 0, &mut mrz_png), 0);
        assert!(take_buffer(mrz_png).starts_with(&[0x89, b'P', b'N', b'G']));
        let mrz_ann = take_string(symbolgen_synth_mrz_annotations(mrz));
        assert!(mrz_ann.contains("mrz-benchmark/1.0"));
        let mut mrz_zip = SymbolGenBuffer {
            data: std::ptr::null_mut(),
            len: 0,
        };
        assert_eq!(symbolgen_synth_mrz_zip(mrz, &mut mrz_zip), 0);
        assert!(take_buffer(mrz_zip).starts_with(b"PK\x03\x04"));
        symbolgen_synth_mrz_close(mrz);
    }
}

#[cfg(test)]
mod batch_bc_abi_tests {
    use super::*;
    use std::ffi::CStr;

    fn c(s: &str) -> CString {
        CString::new(s).unwrap()
    }

    fn take_string(ptr: *mut c_char) -> String {
        assert!(!ptr.is_null(), "expected non-null string result");
        let text = unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned();
        symbolgen_free_string(ptr);
        text
    }

    fn take_buffer(buf: SymbolGenBuffer) -> Vec<u8> {
        assert!(!buf.data.is_null(), "expected non-null buffer result");
        let bytes = unsafe { std::slice::from_raw_parts(buf.data, buf.len) }.to_vec();
        symbolgen_free_buffer(buf);
        bytes
    }

    #[test]
    fn symbology_list_includes_batch_c() {
        let list: Vec<String> =
            serde_json::from_str(&take_string(symbolgen_list_symbologies())).unwrap();
        assert_eq!(list.len(), 60);
        for name in [
            "rmqr",
            "hanxin",
            "gridmatrix",
            "mailmark",
            "japanpost",
            "fim",
            "telepen",
            "pharmacode2",
            "ean2",
            "ean5",
        ] {
            assert!(list.iter().any(|n| n == name), "{name} missing");
        }
    }

    #[test]
    fn template_and_mark_abi_smoke() {
        let catalog = take_string(symbolgen_template_catalog());
        assert!(catalog.contains("bare_symbol") && catalog.contains("tax_stamp_scene_label"));

        let tpl = c("bare_symbol");
        let req = c(r#"{"fields":{"symbology":"qrcode","text":"HELLO"}}"#);
        let mut png_buf = SymbolGenBuffer {
            data: std::ptr::null_mut(),
            len: 0,
        };
        assert_eq!(
            symbolgen_template_png(tpl.as_ptr(), req.as_ptr(), &mut png_buf),
            0
        );
        let png = take_buffer(png_buf);
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));

        let mut pdf_buf = SymbolGenBuffer {
            data: std::ptr::null_mut(),
            len: 0,
        };
        assert_eq!(
            symbolgen_template_pdf(tpl.as_ptr(), req.as_ptr(), &mut pdf_buf),
            0
        );
        let pdf = take_buffer(pdf_buf);
        assert!(pdf.starts_with(b"%PDF-1.4") && pdf.ends_with(b"%%EOF\n"));

        let meta: serde_json::Value = serde_json::from_str(&take_string(symbolgen_template_meta(
            tpl.as_ptr(),
            req.as_ptr(),
        )))
        .unwrap();
        assert_eq!(meta["template"], "bare_symbol");
        assert!(meta["widthMm"].as_f64().unwrap() > 10.0);

        // Errors surface through last_error.
        let bad = c("no_such_template");
        let mut err_buf = SymbolGenBuffer {
            data: std::ptr::null_mut(),
            len: 0,
        };
        assert_eq!(
            symbolgen_template_png(bad.as_ptr(), req.as_ptr(), &mut err_buf),
            -1
        );
        let message = take_string(symbolgen_last_error());
        assert!(message.contains("Unknown template"), "{message}");

        let mark_catalog = take_string(symbolgen_mark_catalog());
        assert!(mark_catalog.contains("micr") && mark_catalog.contains("omr"));
        let kind = c("micr");
        let empty = c("{}");
        let mut mark_png = SymbolGenBuffer {
            data: std::ptr::null_mut(),
            len: 0,
        };
        assert_eq!(
            symbolgen_mark_png(kind.as_ptr(), empty.as_ptr(), &mut mark_png),
            0
        );
        assert!(take_buffer(mark_png).starts_with(&[0x89, b'P', b'N', b'G']));
        let mut mark_pdf = SymbolGenBuffer {
            data: std::ptr::null_mut(),
            len: 0,
        };
        assert_eq!(
            symbolgen_mark_pdf(kind.as_ptr(), empty.as_ptr(), &mut mark_pdf),
            0
        );
        assert!(take_buffer(mark_pdf).starts_with(b"%PDF-1.4"));
        let mark_meta: serde_json::Value = serde_json::from_str(&take_string(symbolgen_mark_meta(
            kind.as_ptr(),
            empty.as_ptr(),
        )))
        .unwrap();
        assert_eq!(mark_meta["kind"], "micr");
        assert_eq!(mark_meta["meta"]["routingValid"], true);
    }

    #[test]
    fn art_qr_abi_smoke() {
        let req = c(r#"{"text":"https://example.com/art","moduleSize":6}"#);
        let mut png_buf = SymbolGenBuffer {
            data: std::ptr::null_mut(),
            len: 0,
        };
        assert_eq!(symbolgen_art_qr_png(req.as_ptr(), &mut png_buf), 0);
        assert!(take_buffer(png_buf).starts_with(&[0x89, b'P', b'N', b'G']));
        let meta: serde_json::Value =
            serde_json::from_str(&take_string(symbolgen_art_qr_meta(req.as_ptr()))).unwrap();
        assert_eq!(meta["ecLevel"], "H");
        assert_eq!(meta["report"]["scannable"], true);
        assert!(meta["report"]["logo"].is_null());
    }
}
