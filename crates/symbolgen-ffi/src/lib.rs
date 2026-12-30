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
const SYMBOLOGY_IDS: [&str; 49] = [
    "qrcode",
    "gs1qrcode",
    "gs1dlqrcode",
    "microqrcode",
    "datamatrix",
    "gs1datamatrix",
    "gs1dldatamatrix",
    "datamatrixrectangular",
    "pdf417",
    "micropdf417",
    "azteccode",
    "maxicode",
    "dotcode",
    "gs1dotcode",
    "ean13",
    "ean8",
    "upca",
    "upce",
    "code128",
    "code128a",
    "code128b",
    "code128c",
    "gs1-128",
    "gs1-128composite",
    "code39",
    "code93",
    "rationalizedCodabar",
    "interleaved2of5",
    "itf14",
    "msi",
    "pharmacode",
    "databaromni",
    "databartruncated",
    "databarstacked",
    "databarstackedomni",
    "databarlimited",
    "databarexpanded",
    "databarexpandedstacked",
    "royalmail",
    "code11",
    "industrial2of5",
    "matrix2of5",
    "code32",
    "postnet",
    "planet",
    "onecode",
    "kix",
    "auspost",
    "patch",
];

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
}
