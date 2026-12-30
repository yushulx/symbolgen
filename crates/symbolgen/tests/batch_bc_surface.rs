//! Cross-platform JSON surface tests for batch B/C additions exposed by the
//! `symbolgen` facade: catalogs, templates, non-barcode marks, art QR and the
//! new batch C symbologies.

use serde_json::json;
use symbolgen::{
    art_qr_meta, art_qr_png, encode_with_options, mark_catalog, mark_meta, mark_pdf, mark_png,
    template_catalog, template_meta, template_pdf, template_png, EncodeOptions, SymbologyId,
    MARK_NAMES, SYMBOLOGY_NAMES, TEMPLATE_NAMES,
};

fn assert_png(bytes: &[u8]) {
    assert!(
        bytes.starts_with(&[0x89, b'P', b'N', b'G']),
        "expected PNG signature"
    );
}

fn assert_pdf(bytes: &[u8]) {
    assert!(bytes.starts_with(b"%PDF-1.4"), "expected PDF header");
    assert!(bytes.ends_with(b"%%EOF\n"), "expected PDF trailer");
}

#[test]
fn catalogs_cover_batch_b_and_c() {
    assert_eq!(SYMBOLOGY_NAMES.len(), 60);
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
        assert!(
            SYMBOLOGY_NAMES.contains(&name),
            "{name} missing from SYMBOLOGY_NAMES"
        );
        assert!(
            SymbologyId::from_name(name).is_some(),
            "{name} does not resolve"
        );
    }
    assert_eq!(TEMPLATE_NAMES.len(), 12);
    assert_eq!(MARK_NAMES.len(), 14);
    let templates = template_catalog();
    assert_eq!(templates.as_array().unwrap().len(), 12);
    assert!(templates
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["id"] == "gs1_udi_label"));
    let marks = mark_catalog();
    assert_eq!(marks.as_array().unwrap().len(), 14);
    assert!(marks
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["id"] == "quality_card"));
}

#[test]
fn template_surface_returns_png_pdf_and_meta() {
    let request = json!({"fields": {"symbology": "qrcode", "text": "HELLO"}}).to_string();
    let png = template_png("bare_symbol", &request).unwrap();
    assert_png(&png);
    let pdf = template_pdf("bare_symbol", &request).unwrap();
    assert_pdf(&pdf);
    let meta = template_meta("bare_symbol", &request).unwrap();
    assert_eq!(meta["template"], "bare_symbol");
    assert!(meta["width"].as_u64().unwrap() > 50);
    assert!(meta["widthMm"].as_f64().unwrap() > 10.0);
    assert!(meta["meta"].is_object());

    // Template-specific metadata (GS1 shipping label exposes the SSCC).
    let shipping = template_meta(
        "gs1_shipping_label",
        &json!({"fields": {"sscc": "012345678901234567", "gtin": "09506000134352"}}).to_string(),
    )
    .unwrap();
    assert_eq!(shipping["template"], "gs1_shipping_label");

    // Unknown template errors cleanly.
    assert!(template_png("does_not_exist", &request).is_err());
    // Invalid JSON errors cleanly.
    assert!(template_png("bare_symbol", "{not json").is_err());
}

#[test]
fn mark_surface_returns_png_pdf_and_meta() {
    let png = mark_png("micr", "{}").unwrap();
    assert_png(&png);
    let pdf = mark_pdf("micr", "{}").unwrap();
    assert_pdf(&pdf);
    let meta = mark_meta("micr", "{}").unwrap();
    assert_eq!(meta["kind"], "micr");
    assert_eq!(meta["meta"]["routingValid"], true);

    let omr = mark_meta(
        "omr",
        &json!({"fields": {"questions": 6, "options": 4}}).to_string(),
    )
    .unwrap();
    assert_eq!(omr["meta"]["answers"].as_array().unwrap().len(), 6);

    let checker = mark_meta(
        "checkerboard",
        &json!({"fields": {"cols": 4, "rows": 4, "squareMm": 10}}).to_string(),
    )
    .unwrap();
    assert!(checker["widthMm"].as_f64().unwrap() > 40.0);

    assert!(mark_png("nope", "{}").is_err());
    // Invalid MICR routing number (bad ABA check digit) is rejected.
    assert!(mark_meta(
        "micr",
        &json!({"fields": {"routing": "123456789"}}).to_string()
    )
    .is_err());
}

#[test]
fn art_qr_surface_returns_png_and_scannability_report() {
    let request = json!({"text": "https://example.com/art", "moduleSize": 6}).to_string();
    let png = art_qr_png(&request).unwrap();
    assert_png(&png);
    let meta = art_qr_meta(&request).unwrap();
    assert_eq!(meta["ecLevel"], "H");
    assert_eq!(meta["report"]["scannable"], true);
    assert_eq!(meta["report"]["ok"], true);
    assert!(meta["modules"].as_u64().unwrap() >= 21);

    // Low contrast and tiny modules are flagged by the report.
    let warned = art_qr_meta(
        &json!({
            "text": "https://example.com/art",
            "fgColor": "#999999",
            "moduleSize": 2
        })
        .to_string(),
    )
    .unwrap();
    assert_eq!(warned["report"]["scannable"], false);
    assert!(!warned["report"]["warnings"].as_array().unwrap().is_empty());

    // Invalid options are rejected.
    assert!(art_qr_png(&json!({"text": "X", "gap": 0.9}).to_string()).is_err());
    assert!(art_qr_png(&json!({"text": "X", "shape": "hexagon"}).to_string()).is_err());
}

#[test]
fn batch_c_symbologies_encode_through_facade() {
    let cases: &[(SymbologyId, &str)] = &[
        (SymbologyId::Rmqr, "12345"),
        (SymbologyId::HanXin, "12345"),
        (SymbologyId::GridMatrix, "1234"),
        (SymbologyId::Mailmark, "JGB 012100123412345678AB19XY1A 0"),
        (SymbologyId::JapanPost, "1234567"),
        (SymbologyId::Fim, "A"),
        (SymbologyId::Telepen, "ABC123"),
        (SymbologyId::PharmacodeTwoTrack, "1234"),
        (SymbologyId::Ean2, "12"),
        (SymbologyId::Ean5, "12345"),
    ];
    for (symbology, text) in cases {
        let symbol = encode_with_options(*symbology, text, &EncodeOptions::default())
            .unwrap_or_else(|e| panic!("{symbology:?} failed: {e}"));
        let (w, h, dark) = symbol.core_matrix();
        assert!(
            w > 0 && h > 0 && dark.len() == (w as usize) * (h as usize),
            "{symbology:?}"
        );
        assert_eq!(symbol.meta.symbology, *symbology);
    }

    // Existing symbology options added in batch C: EAN-13 add-on, PDF417 truncated/macro,
    // QR Kanji / structured append, rMQR fixed version and Han Xin EC level.
    let ean = encode_with_options(
        SymbologyId::Ean13,
        "4006381333931",
        &EncodeOptions {
            addon: Some("12".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(ean.meta.hri.ends_with("+12"));

    let pdf = encode_with_options(
        SymbologyId::Pdf417,
        "MACRO TEST",
        &EncodeOptions {
            truncated: Some(true),
            macro_segment_index: Some(1),
            macro_file_id: Some("1".into()),
            macro_last: Some(true),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(pdf.segments.iter().all(|s| s.id != "rri-l"));

    let qr_sa = encode_with_options(
        SymbologyId::QrCode,
        "A",
        &EncodeOptions {
            ec_level: Some(symbolgen::EcLevelInput::Letter("H".into())),
            mode: Some("byte".into()),
            structured_append: Some(symbolgen::StructuredAppend {
                index: 0,
                total: 2,
                parity: 0x5A,
            }),
            ..Default::default()
        },
    )
    .unwrap();
    let sa_cw = &qr_sa.codewords.as_ref().unwrap().codewords;
    assert_eq!((sa_cw[0], sa_cw[1], sa_cw[2]), (0x30, 0x15, 0xA4));
}
