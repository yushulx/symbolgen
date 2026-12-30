//! Grid Matrix golden tests against zint test vectors (AIMD014 examples).

use serde_json::Value;
use symbolgen_core::{encode_with_options, EcLevelInput, EncodeOptions, SymbologyId};

#[test]
fn gridmatrix_matches_zint_golden_matrices() {
    let oracle: Value = serde_json::from_str(include_str!("fixtures/gridmtx_oracle.json")).unwrap();
    let obj = oracle.as_object().unwrap();
    let mut failures = Vec::new();
    for (key, entry) in obj {
        let text = entry["text"].as_str().unwrap();
        let opt1 = entry["option1"].as_i64().unwrap();
        let opt2 = entry["option2"].as_i64().unwrap();
        let opts = EncodeOptions {
            ec_level: if opt1 >= 1 {
                Some(EcLevelInput::Number(opt1 as u8))
            } else {
                None
            },
            version: if opt2 >= 1 {
                Some(opt2.to_string())
            } else {
                None
            },
            ..Default::default()
        };
        let sym = match encode_with_options(SymbologyId::GridMatrix, text, &opts) {
            Ok(s) => s,
            Err(e) => {
                failures.push(format!("{key}: encode error {e}"));
                continue;
            }
        };
        let (w, h, dark) = sym.core_matrix();
        let rows = entry["rows"].as_u64().unwrap() as usize;
        let cols = entry["cols"].as_u64().unwrap() as usize;
        let expected: Vec<u8> = entry["expected"]
            .as_str()
            .unwrap()
            .bytes()
            .map(|b| b - b'0')
            .collect();
        if (w as usize, h as usize) != (cols, rows) {
            failures.push(format!("{key}: dims {}x{} vs {cols}x{rows}", w, h));
            continue;
        }
        if dark != expected {
            let diffs = dark
                .iter()
                .zip(expected.iter())
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .map(|(i, _)| (i / cols, i % cols))
                .collect::<Vec<_>>();
            failures.push(format!(
                "{key}: {} differing modules, first {:?}",
                diffs.len(),
                &diffs[..diffs.len().min(10)]
            ));
        }
    }
    assert!(failures.is_empty(), "Grid Matrix mismatches: {failures:#?}");
}

#[test]
fn gridmatrix_options_and_errors() {
    // Auto layers and ECC for a short payload: version 1 with recommended ECC 5.
    let sym =
        encode_with_options(SymbologyId::GridMatrix, "1234", &EncodeOptions::default()).unwrap();
    assert_eq!(sym.meta.version.as_deref(), Some("1"));
    assert_eq!(sym.meta.ec_level.as_deref(), Some("5"));
    assert_eq!(sym.core_matrix().0, 18);

    // Requested layers larger than needed are honoured.
    let sym = encode_with_options(
        SymbologyId::GridMatrix,
        "1234",
        &EncodeOptions {
            version: Some("2".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(sym.meta.version.as_deref(), Some("2"));
    let (w, h, _) = sym.core_matrix();
    assert_eq!((w, h), (30, 30));

    // Requesting too few layers fails.
    let long = "AAT2556 电池充电器+降压转换器 200mA至2A tel:86 019 82512738";
    assert!(encode_with_options(
        SymbologyId::GridMatrix,
        long,
        &EncodeOptions {
            version: Some("1".into()),
            ..Default::default()
        }
    )
    .is_err());

    // Invalid version / EC level strings and values.
    assert!(encode_with_options(
        SymbologyId::GridMatrix,
        "1234",
        &EncodeOptions {
            version: Some("14".into()),
            ..Default::default()
        }
    )
    .is_err());
    assert!(encode_with_options(
        SymbologyId::GridMatrix,
        "1234",
        &EncodeOptions {
            ec_level: Some(EcLevelInput::Number(6)),
            ..Default::default()
        }
    )
    .is_err());
    // Characters outside GB 2312 are rejected.
    assert!(encode_with_options(SymbologyId::GridMatrix, "😀", &EncodeOptions::default()).is_err());
    assert!(encode_with_options(SymbologyId::GridMatrix, "", &EncodeOptions::default()).is_err());
    // Reader initialisation prefix.
    let init = encode_with_options(
        SymbologyId::GridMatrix,
        "1234",
        &EncodeOptions {
            readerinit: Some(true),
            ..Default::default()
        },
    )
    .unwrap();
    assert_ne!(init.core_matrix().2, sym.core_matrix().2);
}
