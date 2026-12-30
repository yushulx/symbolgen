//! Batch C render tests: stylised Art QR output, gradients, shapes, logo
//! budget enforcement and scannability warnings.

use serde_json::json;
use symbolgen_render::art_qr::{
    contrast_ratio, render_art_qr, render_art_qr_json, render_art_qr_with_logo, ArtQrOptions,
};
use symbolgen_render::RgbaImage;

fn solid_logo(width: u32, height: u32, rgba: [u8; 4]) -> RgbaImage {
    let mut data = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..width * height {
        data.extend_from_slice(&rgba);
    }
    RgbaImage {
        width,
        height,
        data,
    }
}

#[test]
fn art_qr_defaults_render_png_and_report() {
    let out = render_art_qr_json(&json!({"text": "https://example.com"})).unwrap();
    assert_eq!(out.ec_level, "H");
    assert_eq!(out.quiet_zone, 4);
    assert_eq!(out.module_size, 8);
    let side = (out.modules + 8) * 8;
    assert_eq!(out.width, side);
    assert_eq!(out.height, side);
    assert_eq!(out.image.width, side);
    assert_eq!(out.image.data.len(), (side * side * 4) as usize);
    let png = out.png().unwrap();
    assert_eq!(
        &png[0..8],
        &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]
    );
    let report = &out.report;
    assert_eq!(report["ok"], true);
    assert_eq!(report["scannable"], true);
    assert_eq!(report["shape"], "rounded");
    assert_eq!(report["finderStyle"], "rounded");
    assert_eq!(report["ecLevel"], "H");
    assert!((report["contrastRatio"].as_f64().unwrap() - 21.0).abs() < 0.01);
    assert_eq!(report["warnings"].as_array().unwrap().len(), 0);
    assert!(report["logo"].is_null());

    // Quiet zone corner pixel is background; a finder module pixel is ink.
    let corner = &out.image.data[0..4];
    assert_eq!(corner, &[255, 255, 255, 255]);
    let finder_px = ((4 * 8 + 4) * side + (4 * 8 + 4)) as usize * 4;
    assert_eq!(&out.image.data[finder_px..finder_px + 4], &[0, 0, 0, 255]);
}

#[test]
fn art_qr_shapes_and_gradient_change_pixels() {
    let square = render_art_qr_json(&json!({
        "text": "ART QR 12345",
        "shape": "square",
        "finderStyle": "square",
        "moduleSize": 6
    }))
    .unwrap();
    let dots = render_art_qr_json(&json!({
        "text": "ART QR 12345",
        "shape": "dots",
        "finderStyle": "circle",
        "gap": 0.18,
        "moduleSize": 6
    }))
    .unwrap();
    assert_eq!(square.modules, dots.modules);
    assert_ne!(square.image.data, dots.image.data);
    assert_eq!(dots.report["shape"], "dots");
    assert_eq!(dots.report["finderStyle"], "circle");
    assert_eq!(dots.report["scannable"], true);

    let diamond = render_art_qr_json(&json!({"text": "ART QR 12345", "shape": "diamond"})).unwrap();
    assert_eq!(diamond.report["shape"], "diamond");

    let gradient = render_art_qr_json(&json!({
        "text": "ART QR 12345",
        "fgColor": "#000080",
        "fgColor2": "#B00020",
        "gradient": "linear",
        "moduleSize": 8
    }))
    .unwrap();
    assert_eq!(gradient.report["gradient"], "linear");
    assert_eq!(gradient.report["scannable"], true);
    // Find dark-module pixels of both colours somewhere in the symbol area.
    let mut first: Option<[u8; 4]> = None;
    let mut distinct = false;
    let side = gradient.width as usize;
    for px in gradient.image.data.chunks_exact(4) {
        if px[0] != 255 || px[1] != 255 || px[2] != 255 {
            let c = [px[0], px[1], px[2], px[3]];
            match first {
                None => first = Some(c),
                Some(f) if f != c => {
                    distinct = true;
                    break;
                }
                _ => {}
            }
        }
    }
    assert!(
        distinct,
        "linear gradient must produce more than one foreground colour"
    );
    let _ = side;

    // fgColor2 without a gradient is rejected.
    let bad = render_art_qr_json(&json!({"text": "X", "fgColor2": "#ff0000"}));
    assert!(bad.is_err());
    // Out-of-range gap is rejected.
    let bad = render_art_qr_json(&json!({"text": "X", "gap": 0.5}));
    assert!(bad.is_err());
    // Unknown shape / gradient are rejected.
    assert!(render_art_qr_json(&json!({"text": "X", "shape": "hex"})).is_err());
    assert!(render_art_qr_json(&json!({"text": "X", "gradient": "spiral"})).is_err());
    assert!(render_art_qr_json(&json!({"text": "X", "fgColor": "not-a-colour"})).is_err());
}

#[test]
fn art_qr_logo_budget_and_warnings() {
    let logo = solid_logo(24, 24, [200, 30, 30, 255]);
    let ok_opts = ArtQrOptions {
        module_size: Some(8),
        logo_size_percent: Some(16.0),
        ..Default::default()
    };
    let with_logo = render_art_qr_with_logo("https://example.com", &ok_opts, Some(&logo)).unwrap();
    let report = &with_logo.report;
    assert_eq!(report["logo"]["ok"], true);
    assert_eq!(report["scannable"], true);
    // A pixel right at the logo centre must carry the logo colour.
    let side = with_logo.width as usize;
    let centre = (side / 2 * side + side / 2) * 4;
    assert_eq!(
        &with_logo.image.data[centre..centre + 4],
        &[200, 30, 30, 255]
    );

    // Too large a logo fails the budget unless explicitly allowed.
    let big_opts = ArtQrOptions {
        module_size: Some(8),
        logo_size_percent: Some(36.0),
        ..Default::default()
    };
    let err = render_art_qr_with_logo("https://example.com", &big_opts, Some(&logo)).unwrap_err();
    assert!(err.contains("safety budget"), "unexpected error: {err}");
    let forced_opts = ArtQrOptions {
        allow_over_budget: true,
        ..big_opts
    };
    let forced = render_art_qr_with_logo("https://example.com", &forced_opts, Some(&logo)).unwrap();
    assert_eq!(forced.report["logo"]["ok"], false);
    assert_eq!(forced.report["scannable"], false);

    // Invalid logo size percentage fails.
    let tiny = ArtQrOptions {
        logo_size_percent: Some(2.0),
        ..Default::default()
    };
    assert!(render_art_qr_with_logo("https://example.com", &tiny, Some(&logo)).is_err());

    // Low contrast, tiny module size and reduced quiet zone produce warnings.
    let low = ArtQrOptions {
        fg_color: Some("#999999".into()),
        bg_color: Some("#FFFFFF".into()),
        module_size: Some(1),
        quiet_zone: Some(2),
        ..Default::default()
    };
    let warned = render_art_qr("WARNING TEST", &low).unwrap();
    assert_eq!(warned.report["scannable"], false);
    let warnings = warned.report["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 3);
    assert!(warnings
        .iter()
        .any(|w| w.as_str().unwrap().contains("Quiet zone")));
    assert!(warnings
        .iter()
        .any(|w| w.as_str().unwrap().contains("Module size")));
    assert!(warnings
        .iter()
        .any(|w| w.as_str().unwrap().contains("contrast")));

    // WCAG contrast helper sanity values.
    assert!((contrast_ratio([0, 0, 0, 255], [255, 255, 255, 255]) - 21.0).abs() < 0.001);
    assert!((contrast_ratio([255, 255, 255, 255], [255, 255, 255, 255]) - 1.0).abs() < 0.001);
}
