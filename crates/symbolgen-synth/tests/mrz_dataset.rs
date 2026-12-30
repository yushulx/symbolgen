use serde_json::json;
use symbolgen_synth::mrz::MrzDataset;
use symbolgen_synth::RgbaImage;

fn mock_page(width: u32, height: u32) -> Vec<u8> {
    let mut img = RgbaImage {
        width,
        height,
        data: vec![245u8; (width as usize) * (height as usize) * 4],
    };
    for px in img.data.chunks_exact_mut(4) {
        px[3] = 255;
    }
    // Dark band where the MRZ would be drawn.
    let (x0, y0, x1, y1) = (120u32, 500u32, 780u32, 580u32);
    for y in y0..y1 {
        for x in x0..x1 {
            let o = ((y as usize) * (width as usize) + x as usize) * 4;
            img.data[o] = 20;
            img.data[o + 1] = 20;
            img.data[o + 2] = 20;
        }
    }
    img.data
}

#[test]
fn mrz_dataset_plan_render_and_annotation() {
    let spec = json!({
        "seed": "mrz-check",
        "samples": 1,
        "docType": "passport",
        "degradations": {},
        "generated": "2026-12-30T00:00:00.000Z"
    })
    .to_string();
    let mut ds = MrzDataset::from_json(&spec).unwrap();
    let plan_json = ds.plan_json(0).unwrap();
    let plan: serde_json::Value = serde_json::from_str(&plan_json).unwrap();
    assert_eq!(plan["docKind"], "passport");
    assert_eq!(plan["pageW"], 900);
    assert_eq!(plan["pageH"], 640);
    let mrz_text = plan["mrz"]["text"].as_str().unwrap();
    let lines: Vec<&str> = mrz_text.split('\n').collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].chars().count(), 44);
    assert_eq!(lines[1].chars().count(), 44);

    let pixels = mock_page(900, 640);
    let rect = json!({ "textX": 120, "textY": 500, "textW": 660, "textH": 80 }).to_string();
    let meta_json = ds.render_sample(0, &pixels, 900, 640, &rect).unwrap();
    let meta: serde_json::Value = serde_json::from_str(&meta_json).unwrap();
    assert!(meta["name"].as_str().unwrap().starts_with("mrz-stress-"));
    assert_eq!(meta["mrz"]["format"], "TD3");
    assert_eq!(meta["mrz"]["text"], mrz_text);
    assert_eq!(
        meta["mrz"]["fields"]["documentNumber"],
        plan["record"]["docNumber"]
    );
    assert_eq!(meta["mrz"]["points"].as_array().unwrap().len(), 4);

    let ann = ds.annotations_value().unwrap();
    assert_eq!(ann["format"], "mrz-benchmark/1.0");
    assert_eq!(ann["images"].as_array().unwrap().len(), 1);
    let entry = &ann["images"][0];
    assert!(entry["mrz"]["checkDigits"]["documentNumber"].is_string());
    assert!(entry["document"]["points"].as_array().unwrap().len() == 4);
    let png = ds.sample_png(0).unwrap();
    assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
    let zip = ds.build_zip().unwrap();
    assert_eq!(&zip[0..4], b"PK\x03\x04");
}

#[test]
fn mrz_dataset_is_deterministic_with_degradations() {
    let spec = json!({
        "seed": "mrz-mixed",
        "samples": 1,
        "docType": "idcard",
        "difficulty": true,
        "degradations": {
            "rotate": [-4, 4],
            "persp": [0, 0.05],
            "crop": [0.8, 1],
            "blur": [0, 0.6],
            "motion": [0, 3],
            "contrast": [0.8, 1],
            "noise": [0, 5],
            "light": [0, 0.1],
            "glare": [0, 0.05],
            "scale": [0.85, 1]
        }
    })
    .to_string();
    let mut a = MrzDataset::from_json(&spec).unwrap();
    let mut b = MrzDataset::from_json(&spec).unwrap();
    let pa = a.plan_json(0).unwrap();
    let pb = b.plan_json(0).unwrap();
    assert_eq!(pa, pb);
    let page = mock_page(900, 580);
    let rect = json!({ "textX": 120, "textY": 440, "textW": 660, "textH": 80 }).to_string();
    let ma = a.render_sample(0, &page, 900, 580, &rect).unwrap();
    let mb = b.render_sample(0, &page, 900, 580, &rect).unwrap();
    assert_eq!(ma, mb);
    assert_eq!(a.sample_png(0).unwrap(), b.sample_png(0).unwrap());
    let meta: serde_json::Value = serde_json::from_str(&ma).unwrap();
    assert_eq!(meta["mrz"]["format"], "TD2");
    assert!(meta["degradations"]["inverted"].is_boolean());
    let plan: serde_json::Value = serde_json::from_str(&pa).unwrap();
    assert_eq!(plan["docKind"], "idcard");
}
