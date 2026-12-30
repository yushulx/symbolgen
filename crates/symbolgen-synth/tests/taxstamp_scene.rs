use serde_json::json;
use symbolgen_core::{encode, SymbologyId};
use symbolgen_render::{render_rgba, RenderOptions};
use symbolgen_synth::image::{encode_png, solid};
use symbolgen_synth::taxstamp::{render_scene_from_bytes, TaxStampRequest};
use symbolgen_synth::RgbaImage;

fn qr_symbol_png() -> Vec<u8> {
    let symbol = encode(SymbologyId::QrCode, "https://example.com/tax-test").unwrap();
    let opts = RenderOptions {
        scale: Some(12.0),
        paddingwidth: Some(4.0),
        paddingheight: Some(4.0),
        ..Default::default()
    };
    let img = render_rgba(&symbol, &opts);
    encode_png(&img).unwrap()
}

fn synthetic_background(w: u32, h: u32) -> Vec<u8> {
    let mut img: RgbaImage = solid(w, h, [255, 255, 255, 255]);
    for y in 0..h {
        for x in 0..w {
            let o = ((y as usize) * (w as usize) + x as usize) * 4;
            let r = 150.0 + 70.0 * (x as f64 / w as f64);
            let g = 140.0 + 60.0 * (y as f64 / h as f64);
            let b = 120.0 + 50.0 * ((x + y) as f64 / (w + h) as f64);
            img.data[o] = r as u8;
            img.data[o + 1] = g as u8;
            img.data[o + 2] = b as u8;
        }
    }
    encode_png(&img).unwrap()
}

#[test]
fn taxstamp_render_planar_and_cylinder_are_deterministic() {
    let bg = synthetic_background(640, 480);
    let sym = qr_symbol_png();
    let planar = json!({
        "sceneId": "tobacco-pack",
        "region": {
            "id": "front",
            "type": "planar",
            "points": [[0.2, 0.3], [0.8, 0.25], [0.82, 0.8], [0.18, 0.85]],
            "fill": 0.82
        },
        "mode": "label",
        "difficulty": "clean",
        "seed": "seed-1",
        "symbolScale": 12,
        "quietModules": 4
    })
    .to_string();
    let (png_a, meta_a) = render_scene_from_bytes(&planar, &bg, &sym).unwrap();
    let (png_b, meta_b) = render_scene_from_bytes(&planar, &bg, &sym).unwrap();
    assert_eq!(png_a, png_b);
    assert_eq!(meta_a, meta_b);
    let meta: serde_json::Value = serde_json::from_str(&meta_a).unwrap();
    assert_eq!(meta["printMode"], "label");
    assert_eq!(meta["geometry"]["distortion"], "planar");
    assert!(meta["geometry"]["corners"].as_array().unwrap().len() == 4);
    assert!(meta["modulePx"].as_f64().unwrap() > 0.0);
    assert_eq!(meta["symbolPx"].as_array().unwrap().len(), 2);
    std::fs::create_dir_all("target/synth-preview").unwrap();
    std::fs::write("target/synth-preview/taxstamp-planar.png", &png_a).unwrap();

    let cylinder = json!({
        "sceneId": "liquor-bottle-neck",
        "region": {
            "id": "neck",
            "type": "cylinder",
            "box": [0.395, 0.295, 0.605, 0.56],
            "arc": 1.9,
            "fill": 0.86
        },
        "mode": "direct",
        "difficulty": "moderate",
        "seed": "seed-2",
        "symbolScale": 12,
        "quietModules": 4
    })
    .to_string();
    let (png_c, meta_c) = render_scene_from_bytes(&cylinder, &bg, &sym).unwrap();
    let meta: serde_json::Value = serde_json::from_str(&meta_c).unwrap();
    assert_eq!(meta["geometry"]["distortion"], "cylinder");
    assert_eq!(meta["geometry"]["arcRadians"], 1.9);
    assert_eq!(meta["printMode"], "direct");
    assert!(!png_c.is_empty());
    let req: TaxStampRequest = serde_json::from_str(&cylinder).unwrap();
    assert_eq!(req.region.kind, "cylinder");
}
