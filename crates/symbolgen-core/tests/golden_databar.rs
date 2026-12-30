//! Differential test comparing Rust encoders bit-for-bit against golden raw vectors.

use serde_json::Value;
use symbolgen_core::encoders::linear::runs_to_modules;
use symbolgen_core::{encode_with_options, EncodeOptions, Geometry, SymbologyId};

fn expand_sbs_to_modules(sbs: &[u16]) -> Vec<u8> {
    runs_to_modules(sbs)
}

#[test]
fn rss14_omni_truncated_and_stacked_match_golden_vectors() {
    let data: Value = serde_json::from_str(include_str!("fixtures/golden_raw.json")).unwrap();
    let arr = data.as_array().unwrap();
    let mut pass = 0usize;
    let mut total = 0usize;
    let mut failures = Vec::new();

    for entry in arr {
        let bcid = entry["symbology"].as_str().unwrap();
        if !matches!(
            bcid,
            "databaromni" | "databartruncated" | "databarstacked" | "databarstackedomni"
        ) {
            continue;
        }
        total += 1;
        let sym = SymbologyId::from_name(bcid).unwrap();
        let text = entry["text"].as_str().unwrap();
        let symb = encode_with_options(sym, text, &EncodeOptions::default())
            .unwrap_or_else(|e| panic!("encode failed for {} {}: {}", bcid, text, e));

        if entry["kind"].as_str() == Some("sbs") {
            let golden_sbs: Vec<u16> = entry["sbs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u16)
                .collect();
            let golden_modules = expand_sbs_to_modules(&golden_sbs);
            let (w, _, mine_modules) = symb.core_matrix();
            if mine_modules == golden_modules && w as usize == golden_modules.len() {
                pass += 1;
            } else {
                failures.push(format!(
                    "{} {}: modules differ (mine len {}, golden len {})",
                    bcid,
                    text,
                    mine_modules.len(),
                    golden_modules.len()
                ));
            }
        } else {
            // Stacked matrices: golden pixs has logical rows of pixx columns and `rowheights` per logical row.
            let golden_pixs: Vec<u8> = entry["bits"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_u64().unwrap() as u8)
                .collect();
            // In export we mapped v?1:0 on pixs; number of logical rows = bits.len() / pixx
            let pw = entry["width"].as_u64().unwrap() as usize;
            let py = entry["height"].as_u64().unwrap() as usize;
            let logical_rows = golden_pixs.len() / pw;
            let row_heights: Vec<usize> = if logical_rows == 3 {
                vec![5, 1, 7]
            } else if logical_rows == 5 {
                vec![33, 1, 1, 1, 33]
            } else {
                vec![1; logical_rows]
            };
            assert_eq!(
                row_heights.iter().sum::<usize>(),
                py,
                "row heights must sum to pixy"
            );
            let mut expanded = Vec::with_capacity(pw * py);
            for (r, &rh) in row_heights.iter().enumerate() {
                for _ in 0..rh {
                    expanded.extend_from_slice(&golden_pixs[r * pw..(r + 1) * pw]);
                }
            }
            if let Geometry::Matrix {
                width,
                height,
                dark,
            } = &symb.geometry
            {
                if *width as usize == pw && *height as usize == py && *dark == expanded {
                    pass += 1;
                } else {
                    let diff = dark
                        .iter()
                        .zip(expanded.iter())
                        .filter(|(a, b)| a != b)
                        .count();
                    failures.push(format!(
                        "{} {}: matrix mismatch {}x{} vs {}x{} diff cells={}",
                        bcid, text, width, height, pw, py, diff
                    ));
                }
            } else {
                failures.push(format!("{} expected matrix geometry", bcid));
            }
        }
    }

    println!("RSS-14 golden match: {}/{}", pass, total);
    for f in failures.iter().take(12) {
        println!("  FAIL {}", f);
    }
    assert_eq!(pass, total, "RSS-14 golden differential mismatches");
}
