use serde_json::json;
use symbolgen_synth::barcode::BarcodeDataset;

fn easy_spec() -> String {
    json!({
        "seed": "codepool",
        "samples": 1,
        "symbols": 2,
        "symbology": "mixed",
        "payload": "",
        "difficulty": true,
        "degradations": {
            "module": [2, 2],
            "frame": [1.4, 1.4],
            "rotate": [-4, 4],
            "tilt": [-8, 8],
            "persp": [0, 0.03],
            "crop": [0.9, 1],
            "blur": [0, 0.4],
            "motion": [0, 2],
            "contrast": [0.9, 1],
            "noise": [0, 4],
            "light": [0, 0.1],
            "glare": [0, 0.05],
            "occlusion": [0, 0.02],
            "scale": [0.95, 1]
        },
        "generated": "2026-12-30T00:00:00.000Z"
    })
    .to_string()
}

#[test]
fn barcode_dataset_is_deterministic_and_matches_schema() {
    let mut a = BarcodeDataset::from_json(&easy_spec()).unwrap();
    let mut b = BarcodeDataset::from_json(&easy_spec()).unwrap();
    assert_eq!(a.sample_count(), 1);
    let png_a = a.sample_png(0).unwrap();
    let png_b = b.sample_png(0).unwrap();
    assert_eq!(png_a, png_b);
    assert!(png_a.starts_with(&[0x89, b'P', b'N', b'G']));
    let meta_a = a.sample_meta_json(0).unwrap();
    let meta_b = b.sample_meta_json(0).unwrap();
    assert_eq!(meta_a, meta_b);
    let meta: serde_json::Value = serde_json::from_str(&meta_a).unwrap();
    assert_eq!(meta["barcodes"].as_array().unwrap().len(), 2);
    assert!(meta["width"].as_u64().unwrap() > 64);
    assert!(meta["height"].as_u64().unwrap() > 64);

    let mut c = BarcodeDataset::from_json(&easy_spec()).unwrap();
    let ann = c.annotations_value().unwrap();
    assert_eq!(ann["format"], "barcode-benchmark/1.0");
    assert_eq!(ann["images"].as_array().unwrap().len(), 1);
    for image in ann["images"].as_array().unwrap() {
        assert!(image["file"]
            .as_str()
            .unwrap()
            .starts_with("barcode-stress-"));
        assert!(image["barcodes"][0]["text"].is_string());
        assert_eq!(image["barcodes"][0]["points"].as_array().unwrap().len(), 4);
    }
    let mut d = BarcodeDataset::from_json(&easy_spec()).unwrap();
    let zip = d.build_zip().unwrap();
    assert_eq!(&zip[0..4], b"PK\x03\x04");
    assert!(zip.windows(14).any(|w| w == b"annotations.js"));
}

#[test]
fn barcode_dataset_clean_qr_is_readable_by_structure() {
    let spec = json!({
        "seed": "clean-check",
        "samples": 1,
        "symbols": 1,
        "symbology": "qrcode",
        "degradations": {
            "module": [3, 3],
            "frame": [1.6, 1.6],
            "contrast": [1, 1],
            "crop": [1, 1],
            "scale": [1, 1]
        }
    })
    .to_string();
    let mut ds = BarcodeDataset::from_json(&spec).unwrap();
    let meta: serde_json::Value = serde_json::from_str(&ds.sample_meta_json(0).unwrap()).unwrap();
    let barcode = &meta["barcodes"][0];
    assert_eq!(barcode["format"], "QR_CODE");
    assert!(barcode["text"].as_str().unwrap().starts_with("DS-0001-"));
    assert_eq!(meta["degradations"]["module"].as_f64(), Some(3.0));
    assert_eq!(meta["degradations"]["frame"].as_f64(), Some(1.6));
    let png = ds.sample_png(0).unwrap();
    std::fs::create_dir_all("target/synth-preview").unwrap();
    std::fs::write("target/synth-preview/clean-qr.png", &png).unwrap();
    let ann = ds.annotations_value().unwrap();
    assert!(ann["images"][0]["degradations"]["module"].is_i64());
    assert_eq!(ann["images"][0]["degradations"]["module"], 3);
}

#[test]
fn imported_samples_feed_annotations_and_zip() {
    let spec = easy_spec();
    let mut worker = BarcodeDataset::from_json(&spec).unwrap();
    let meta = worker.sample_meta_json(0).unwrap();
    let png = worker.sample_png(0).unwrap();

    let mut main = BarcodeDataset::from_json(&spec).unwrap();
    main.import_sample(0, &meta, png.clone()).unwrap();
    let mut reference = BarcodeDataset::from_json(&spec).unwrap();
    assert_eq!(
        reference.annotations_json().unwrap(),
        main.annotations_json().unwrap()
    );
    assert_eq!(reference.build_zip().unwrap(), main.build_zip().unwrap());
    assert_eq!(main.sample_png(0).unwrap(), png);
    assert!(main.import_sample(5, &meta, png.clone()).is_err());
    assert!(main.import_sample(0, "{}", png).is_err());
}
