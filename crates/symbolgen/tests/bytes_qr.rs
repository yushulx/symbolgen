//! Raw-byte QR payloads through the `bytes` encode option.

use serde_json::json;
use symbolgen::{encode_request_json, module_matrix_json, render_request_png};

#[test]
fn bytes_qr_matches_text_qr_for_ascii_payload() {
    let text = "Hello, SymbolGen bytes 123!";
    for ec in ["L", "M", "Q", "H"] {
        let by_text = json!({ "symbology": "qrcode", "text": text, "ecLevel": ec });
        let by_bytes = json!({
            "symbology": "qrcode",
            "bytes": text.as_bytes(),
            "ecLevel": ec
        });
        let a = module_matrix_json(&by_text.to_string()).unwrap();
        let b = module_matrix_json(&by_bytes.to_string()).unwrap();
        assert_eq!(a.width, b.width, "width differs at EC {ec}");
        assert_eq!(a.height, b.height, "height differs at EC {ec}");
        assert_eq!(a.modules, b.modules, "modules differ at EC {ec}");
    }
}

#[test]
fn bytes_qr_encodes_binary_payload_and_forced_version() {
    // Arbitrary bytes including NUL, GS, 0x80 and bytes that are not valid UTF-8 on their own.
    let raw = [
        0x52u8, b'1', b'/', b'2', b'|', 0x00, 0x1D, 0x7C, 0x80, 0xFF, 0xFE, b'A',
    ];
    let req = json!({
        "symbology": "qrcode",
        "bytes": raw,
        "ecLevel": "L",
        "version": 4
    });
    let symbol = encode_request_json(&req.to_string()).expect("bytes QR encodes");
    assert_eq!(symbol.meta.symbology, symbolgen::SymbologyId::QrCode);
    let matrix = module_matrix_json(&req.to_string()).unwrap();
    // Forced version 4 is 33 x 33 modules (core matrix without quiet zone).
    assert_eq!(matrix.width, 33);
    assert_eq!(matrix.height, 33);
    let png = render_request_png(&req.to_string()).unwrap();
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));

    // `text` is optional when `bytes` is present, and an explicit empty text is accepted too.
    let no_text = json!({ "symbology": "qrcode", "bytes": raw, "ecLevel": "L", "version": 4 });
    let empty_text =
        json!({ "symbology": "qrcode", "text": "", "bytes": raw, "ecLevel": "L", "version": 4 });
    assert_eq!(
        module_matrix_json(&no_text.to_string()).unwrap().modules,
        module_matrix_json(&empty_text.to_string()).unwrap().modules
    );
}

#[test]
fn bytes_qr_respects_capacity_and_symbology_scope() {
    // 3000 raw bytes cannot fit QR version 4 at level L.
    let too_long = json!({
        "symbology": "qrcode",
        "bytes": vec![0xAAu8; 3000],
        "ecLevel": "L",
        "version": 4
    });
    let err = encode_request_json(&too_long.to_string()).unwrap_err();
    assert!(
        err.contains("capacity") || err.contains("does not fit"),
        "unexpected error: {err}"
    );

    // Raw bytes are a QR-only option.
    let code128 = json!({ "symbology": "code128", "bytes": [65, 66, 67] });
    let err = encode_request_json(&code128.to_string()).unwrap_err();
    assert!(err.contains("bytes"), "unexpected error: {err}");

    let gs1 = json!({ "symbology": "gs1qrcode", "bytes": [65, 66, 67] });
    let err = encode_request_json(&gs1.to_string()).unwrap_err();
    assert!(err.contains("bytes"), "unexpected error: {err}");

    // Neither text nor bytes is an error.
    let empty = json!({ "symbology": "qrcode" });
    let err = encode_request_json(&empty.to_string()).unwrap_err();
    assert!(
        err.contains("text") && err.contains("bytes"),
        "unexpected error: {err}"
    );
}
