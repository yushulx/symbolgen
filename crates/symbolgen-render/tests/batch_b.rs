//! Batch B coverage: templates, PDF export, MRZ layout, logo budget and
//! non-barcode marks.

use serde_json::json;
use symbolgen_core::encode;
use symbolgen_core::SymbologyId;
use symbolgen_render::logo::evaluate_logo_budget;
use symbolgen_render::marks::{render_mark, MARK_NAMES};
use symbolgen_render::mrz_layout::{self, MRZ_CHAR_PITCH_MM, MRZ_LINE_HEIGHT_MM};
use symbolgen_render::templates::{render_template, render_template_with_logo, TEMPLATE_NAMES};
use symbolgen_render::RgbaImage;

fn sample_logo(size: u32) -> RgbaImage {
    let mut data = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let idx = ((y * size + x) * 4) as usize;
            let inside = x >= size / 5 && x < size * 4 / 5 && y >= size / 5 && y < size * 4 / 5;
            let c = if inside {
                [190, 40, 40, 255]
            } else {
                [255, 255, 255, 255]
            };
            data[idx..idx + 4].copy_from_slice(&c);
        }
    }
    RgbaImage {
        width: size,
        height: size,
        data,
    }
}

#[test]
fn every_template_renders_raster_and_pdf() {
    for name in TEMPLATE_NAMES {
        let request = if *name == "aamva_card" {
            json!({"fields": {"side": "front"}})
        } else if *name == "aamva_card_back" {
            json!({"fields": {"side": "back"}})
        } else {
            json!({"fields": {}})
        };
        let out = render_template(name, &request)
            .unwrap_or_else(|e| panic!("template {name} failed: {e}"));
        assert!(
            out.width > 50 && out.height > 50,
            "{name} size {}x{}",
            out.width,
            out.height
        );
        assert!(out.width_mm > 10.0 && out.height_mm > 10.0, "{name}");
        let png = out.png().unwrap();
        assert!(
            png.starts_with(&[0x89, b'P', b'N', b'G']),
            "{name} PNG signature"
        );
        assert!(out.pdf.starts_with(b"%PDF-1.4"), "{name} PDF header");
        assert!(out.pdf.ends_with(b"%%EOF\n"), "{name} PDF trailer");
        assert!(out.meta["template"] == json!(*name));
        assert_eq!(out.meta["widthMm"].as_f64().unwrap(), out.width_mm);
        if *name != "bare_symbol" {
            let haystack = String::from_utf8_lossy(&out.pdf);
            assert!(
                haystack.contains("SPECIMEN"),
                "{name} mentions SPECIMEN in PDF"
            );
        }
    }
}

#[test]
fn aamva_card_back_encodes_pdf417() {
    let out = render_template("aamva_card", &json!({"fields": {"side": "back"}})).unwrap();
    assert_eq!(out.meta["side"], json!("back"));
    assert!(out.meta["aamvaLength"].as_u64().unwrap() > 100);
    assert!(out.meta["aamvaVersion"] == json!("10"));
}

#[test]
fn templates_metadata_matches_inputs() {
    let mrz = render_template(
        "mrz_passport_page",
        &json!({"fields": {"record": {
            "format": "td3", "issuingState": "UTO", "surname": "ERIKSSON",
            "givenNames": "ANNA MARIA", "documentNumber": "L898902C3",
            "birthDate": "740812", "sex": "F", "expiryDate": "120415"
        }}}),
    )
    .unwrap();
    assert_eq!(mrz.meta["format"], json!("TD3"));
    let lines = mrz.meta["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].as_str().unwrap().chars().count(), 44);

    let pass = render_template("boarding_pass_paper", &json!({"fields": {}})).unwrap();
    assert_eq!(pass.meta["from"], json!("YUL"));
    assert_eq!(pass.meta["to"], json!("FRA"));
    assert!(pass.meta["barcodeRaw"].as_str().unwrap().starts_with('M'));

    let label = render_template("tax_stamp_scene_label", &json!({"fields": {}})).unwrap();
    assert!(label.meta["notice"].as_str().unwrap().contains("TEST ONLY"));

    let shipping = render_template(
        "gs1_shipping_label",
        &json!({"fields": {
            "sscc": "109506000000000017"
        }}),
    )
    .unwrap();
    assert!(shipping.meta["top"]
        .as_str()
        .unwrap()
        .contains("(00)109506000000000017"));
    assert!(shipping.meta["topHri"]
        .as_str()
        .unwrap()
        .starts_with("(00)"));
}

#[test]
fn mrz_layout_uses_icao_pitch_and_validates_lengths() {
    let td3 = vec![
        "P<UTOERIKSSON<<ANNA<MARIA<<<<<<<<<<<<<<<<<<<".to_string(),
        "L898902C36UTO7408122F1204159ZE184226B<<<<<10".to_string(),
    ];
    let long = td3[0].chars().count();
    assert_eq!(long, 44);
    let block =
        mrz_layout::render_mrz_lines(&td3, None, 300.0, 2.0, [0, 0, 0, 255], [255, 255, 255, 255])
            .unwrap();
    assert_eq!(block.format, "TD3");
    assert_eq!(block.line_count, 2);
    let expected_w = (44.0 * MRZ_CHAR_PITCH_MM + 4.0) / 25.4 * 300.0;
    let expected_h = (2.0 * MRZ_LINE_HEIGHT_MM + 4.0) / 25.4 * 300.0;
    assert!((block.width as f64 - expected_w).abs() <= 2.0);
    assert!((block.height as f64 - expected_h).abs() <= 2.0);
    assert_eq!(block.band_mm[2], 44.0 * MRZ_CHAR_PITCH_MM);

    let td1 = vec!["A".repeat(30), "B".repeat(30), "C".repeat(30)];
    assert_eq!(mrz_layout::detect_format(&td1), Some("TD1"));
    assert!(mrz_layout::render_mrz_lines(
        &td1,
        None,
        300.0,
        0.0,
        [0, 0, 0, 255],
        [255, 255, 255, 255]
    )
    .is_ok());
    let bad = vec!["SHORT".to_string(), "LINES".to_string()];
    assert!(mrz_layout::render_mrz_lines(
        &bad,
        Some("TD3"),
        300.0,
        0.0,
        [0, 0, 0, 255],
        [255, 255, 255, 255]
    )
    .is_err());
    assert_eq!(
        mrz_layout::format_line_lengths("TD2"),
        Some(&[36usize, 36][..])
    );
    let band = mrz_layout::mrz_band_rect("TD3", 125.0, 88.0, 3.0).unwrap();
    assert!((band[2] - 44.0 * MRZ_CHAR_PITCH_MM).abs() < 1e-6);
}

#[test]
fn logo_budget_protects_function_modules_and_respects_ecc() {
    let qr = encode(SymbologyId::QrCode, "LOGO BUDGET TEST PAYLOAD").unwrap();
    let opts = symbolgen_core::EncodeOptions {
        ec_level: Some(symbolgen_core::EcLevelInput::Letter("H".into())),
        ..Default::default()
    };
    let qr_h =
        symbolgen_core::encode_with_options(SymbologyId::QrCode, "LOGO BUDGET TEST PAYLOAD", &opts)
            .unwrap();
    let _ = qr;
    let (w, h, _) = qr_h.core_matrix();
    // A small 3x3-module logo in the centre of a level-H code is accepted.
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let small = evaluate_logo_budget(&qr_h, (cx - 1.5, cy - 1.5, 3.0, 3.0)).unwrap();
    assert!(small.ok, "{}", small.recommendation);
    assert_eq!(small.ec_level, "H");
    assert!(small.covered_percent <= small.budget_percent);
    assert!(small.data_modules > 0 && small.protected_modules > 0);
    // A logo over the top-left finder overlaps protected modules and is rejected.
    let bad = evaluate_logo_budget(&qr_h, (0.0, 0.0, 7.0, 7.0)).unwrap();
    assert!(!bad.ok);
    assert!(bad.protected_overlap > 0);
    assert!(bad.recommendation.contains("function/format"));
    // Huge logo in the data area exceeds the budget.
    let huge = evaluate_logo_budget(&qr_h, (0.0, 0.0, w as f64, h as f64)).unwrap();
    assert!(!huge.ok);
    assert!(huge.covered_percent > huge.budget_percent);
    // Non-QR symbols are rejected.
    let ean = encode(SymbologyId::Ean13, "5901234123457").unwrap();
    assert!(evaluate_logo_budget(&ean, (0.0, 0.0, 1.0, 1.0)).is_err());
}

#[test]
fn bare_symbol_template_checks_logo_budget() {
    let ok = render_template_with_logo(
        "bare_symbol",
        &json!({"fields": {"symbology": "qrcode", "text": "LOGO SMOKE TEST", "options": {"ecLevel": "H"}, "moduleMm": 1.0}}),
        Some(&sample_logo(64)),
    );
    let out = ok.expect("small logo should be accepted");
    assert_eq!(out.meta["logo"]["ok"], json!(true));
    assert!(out.meta["logo"]["ecLevel"] == json!("H"));

    let bad = render_template_with_logo(
        "bare_symbol",
        &json!({"fields": {"symbology": "qrcode", "text": "LOGO SMOKE TEST", "options": {"ecLevel": "L"}, "moduleMm": 0.4}}),
        Some(&sample_logo(64)),
    );
    assert!(bad.is_err(), "oversized logo must be rejected by default");
    assert!(bad.unwrap_err().contains("Logo rejected"));

    let forced = render_template_with_logo(
        "bare_symbol",
        &json!({"fields": {"symbology": "qrcode", "text": "LOGO SMOKE TEST", "options": {"ecLevel": "L"}, "moduleMm": 0.4, "allowOverBudget": true}}),
        Some(&sample_logo(64)),
    )
    .expect("allowOverBudget bypasses the rejection");
    assert_eq!(forced.meta["logo"]["ok"], json!(false));
}

#[test]
fn every_mark_renders_raster_and_pdf() {
    for kind in MARK_NAMES {
        let out =
            render_mark(kind, &json!({})).unwrap_or_else(|e| panic!("mark {kind} failed: {e}"));
        assert!(
            out.width > 20 && out.height > 20,
            "{kind} size {}x{}",
            out.width,
            out.height
        );
        let png = out.png().unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']), "{kind} PNG");
        assert!(out.pdf.starts_with(b"%PDF-1.4"), "{kind} PDF");
        assert!(out.pdf.ends_with(b"%%EOF\n"), "{kind} trailer");
        assert_eq!(out.meta["kind"], json!(*kind));
    }
}

#[test]
fn micr_validates_aba_and_renders_line() {
    let ok = render_mark("micr", &json!({})).unwrap();
    assert_eq!(ok.meta["routingValid"], json!(true));
    assert!(ok.meta["line"].as_str().unwrap().contains("021000021"));
    let bad = render_mark("micr", &json!({"fields": {"routing": "123456789"}}));
    assert!(bad.is_err());
    assert!(bad.unwrap_err().contains("ABA"));
    let cmc = render_mark(
        "micr",
        &json!({"fields": {"standard": "cmc7", "amount": "1234.56"}}),
    )
    .unwrap();
    assert_eq!(cmc.meta["standard"], json!("cmc7"));
    assert!(cmc.meta["line"].as_str().unwrap().contains("1234.56"));
}

#[test]
fn omr_truth_records_bubble_states() {
    let out = render_mark(
        "omr",
        &json!({"fields": {"questions": 12, "options": 4, "seed": "exam-1"}}),
    )
    .unwrap();
    let answers = out.meta["answers"].as_array().unwrap();
    assert_eq!(answers.len(), 12);
    let mut states = std::collections::BTreeSet::new();
    for answer in answers {
        let status = answer["status"].as_str().unwrap().to_string();
        states.insert(status);
        assert!(!answer["correctOption"].as_str().unwrap().is_empty());
        assert_eq!(answer["bubbles"].as_array().unwrap().len(), 4);
    }
    assert!(states.contains("correct"));
    assert!(states.contains("wrong") || states.contains("blank"));
    assert!(states.contains("partial") || states.contains("erased"));
}

#[test]
fn calibration_charts_expose_geometry() {
    let checker = render_mark(
        "checkerboard",
        &json!({"fields": {"cols": 5, "rows": 4, "squareMm": 10, "marginMm": 2}}),
    )
    .unwrap();
    assert_eq!(checker.width_mm, 54.0);
    assert_eq!(checker.height_mm, 44.0);
    assert_eq!(
        checker.meta["innerCorners"].as_array().unwrap().len(),
        6 * 5
    );

    let dots = render_mark("dots", &json!({})).unwrap();
    assert_eq!(dots.meta["centers"].as_array().unwrap().len(), 35);

    let charuco = render_mark(
        "charuco",
        &json!({"fields": {"squaresX": 4, "squaresY": 3}}),
    )
    .unwrap();
    assert_eq!(charuco.meta["dictionary"], json!("symbolgen-4x4-50"));
    assert_eq!(charuco.meta["markers"].as_array().unwrap().len(), 6);

    let sfr = render_mark("sfr", &json!({})).unwrap();
    assert_eq!(sfr.meta["angleDeg"], json!(5.0));
    let edge = sfr.meta["edgeTop"].as_array().unwrap();
    assert_ne!(
        edge[0].as_f64().unwrap(),
        sfr.meta["edgeBottom"][0].as_f64().unwrap()
    );

    let gray = render_mark("grayscale", &json!({})).unwrap();
    assert_eq!(gray.meta["grayscalePatches"].as_array().unwrap().len(), 21);
    assert_eq!(gray.meta["colorPatches"].as_array().unwrap().len(), 24);

    let grid = render_mark("distortion_grid", &json!({})).unwrap();
    assert_eq!(grid.meta["intersections"].as_array().unwrap().len(), 80);
}

#[test]
fn quality_card_receipt_and_text_marks() {
    let card = render_mark(
        "quality_card",
        &json!({"fields": {"symbology": "qrcode", "cols": 3, "rows": 3}}),
    )
    .unwrap();
    let cells = card.meta["cells"].as_array().unwrap();
    assert_eq!(cells.len(), 9);
    assert!(cells.iter().any(|c| c["defects"] == json!(true)));
    let contrasts: Vec<f64> = cells
        .iter()
        .map(|c| c["contrast"].as_f64().unwrap())
        .collect();
    assert!(contrasts[0] > contrasts[2]);

    let receipt = render_mark(
        "receipt",
        &json!({"fields": {"taxRate": 0.1, "payment": 20.0}}),
    )
    .unwrap();
    let subtotal = receipt.meta["subtotal"].as_f64().unwrap();
    let tax = receipt.meta["tax"].as_f64().unwrap();
    let total = receipt.meta["total"].as_f64().unwrap();
    assert!((subtotal + tax - total).abs() < 0.011);
    assert!(receipt.meta["lines"]
        .as_array()
        .unwrap()
        .iter()
        .any(|l| l.as_str().unwrap().contains("TOTAL")));

    let text = render_mark("text_block", &json!({"fields": {"text": "one two three four five six seven eight nine ten", "widthMm": 40, "sizeMm": 3}})).unwrap();
    assert!(text.meta["lineCount"].as_u64().unwrap() >= 2);

    let stamp = render_mark("stamp", &json!({})).unwrap();
    assert_eq!(stamp.meta["centerText"], json!("SPECIMEN"));
    let sig_a = render_mark("signature", &json!({"fields": {"seed": "same-seed"}})).unwrap();
    let sig_b = render_mark("signature", &json!({"fields": {"seed": "same-seed"}})).unwrap();
    let sig_c = render_mark("signature", &json!({"fields": {"seed": "other-seed"}})).unwrap();
    assert_eq!(sig_a.image.data, sig_b.image.data);
    assert_ne!(sig_a.image.data, sig_c.image.data);
    assert!(sig_a.meta["strokes"].as_u64().unwrap() >= 3);

    let micro = render_mark("microtext", &json!({})).unwrap();
    assert_eq!(micro.meta["lines"].as_array().unwrap().len(), 4);
    assert!(micro.meta["charHeightMm"].as_f64().unwrap() < 0.5);
}
