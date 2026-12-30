//! Han Xin Code tests: numeric matrices compared with BWIPP `hanxin`, plus
//! text/Chinese/mixed mode bitstream vectors and validation checks.
//!
//! BWIPP's Han Xin encoder only compacts Numeric and Byte modes, so matrix
//! comparison uses numeric payloads (where both encoders select Numeric mode)
//! and the Text/Region/GB 18030 mode bitstreams are verified against spec
//! vectors.

use serde_json::Value;
use symbolgen_core::{encode_with_options, EcLevelInput, EncodeOptions, SymbologyId};

fn oracle() -> Value {
    serde_json::from_str(include_str!("fixtures/hanxin_oracle.json")).unwrap()
}

#[test]
fn hanxin_numeric_matches_bwipp_matrices() {
    let oracle = oracle();
    let obj = oracle.as_object().unwrap();
    let mut failures: Vec<String> = Vec::new();
    for (key, entry) in obj {
        let text = entry["text"].as_str().unwrap();
        let ec = entry["ec"].as_str();
        let opts = EncodeOptions {
            ec_level: ec.map(|e| EcLevelInput::Letter(e.to_string())),
            ..Default::default()
        };
        let sym = encode_with_options(SymbologyId::HanXin, text, &opts).unwrap();
        let (width, height, dark) = sym.core_matrix();
        let pixx = entry["pixx"].as_u64().unwrap() as u32;
        let pixy = entry["pixy"].as_u64().unwrap() as u32;
        let pixs: Vec<u8> = entry["pixs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        if (width, height) != (pixx, pixy) {
            failures.push(format!("{key}: dims {width}x{height} vs {pixx}x{pixy}"));
            continue;
        }
        if dark != pixs {
            let diffs = dark.iter().zip(pixs.iter()).filter(|(a, b)| a != b).count();
            failures.push(format!("{key}: {diffs} differing modules"));
        }
    }
    assert!(failures.is_empty(), "Han Xin mismatches: {failures:#?}");
}

fn data_prefix(text: &str, ec: &str, version: u8) -> Vec<u8> {
    let opts = EncodeOptions {
        ec_level: Some(EcLevelInput::Letter(ec.into())),
        version: Some(version.to_string()),
        ..Default::default()
    };
    let sym = encode_with_options(SymbologyId::HanXin, text, &opts).unwrap();
    assert_eq!(
        sym.meta.version.as_deref(),
        Some(version.to_string().as_str())
    );
    let info = sym.codewords.as_ref().unwrap();
    info.codewords.iter().map(|v| *v as u8).collect()
}

#[test]
fn hanxin_text_and_cjk_mode_bitstream_vectors() {
    // Text mode "HELLO": 0010 + values 17,14,21,21,24 (6 bits each) + terminator 63
    // = 40 bits: 24 4e 55 56 3f, followed by zero data padding.
    let cw = data_prefix("HELLO", "L1", 1);
    assert_eq!(&cw[..5], &[0x24, 0x4E, 0x55, 0x56, 0x3F]);
    assert!(cw[5..21].iter().all(|&b| b == 0));
    assert_eq!(cw.len(), 25);

    // Text submode switching: "Hello, World! abc xyz" (L2, version 2): upper/lower
    // run, punctuation submode switches (62) and terminator (63).
    let cw = data_prefix("Hello, World! abc xyz", "L2", 2);
    assert_eq!(
        &cw[..22],
        &[
            0x24, 0x68, 0xBE, 0xFC, 0xBE, 0xA1, 0xCF, 0xA0, 0xCB, 0x5B, 0xE7, 0xF9, 0xD7, 0x3E,
            0x92, 0x59, 0xBE, 0x73, 0xEE, 0xFC, 0xF7, 0xF0
        ]
    );

    // Chinese Region One: "中文测试" in GB 2312 (D6D0, CEC4, B2E2, CAD4) with
    // 12-bit glyph values and 4095 terminator.
    let cw = data_prefix("中文测试", "L1", 1);
    assert_eq!(&cw[..8], &[0x4E, 0x23, 0xB2, 0x70, 0xFD, 0x9B, 0xFF, 0xFF]);
    assert!(cw[8..21].iter().all(|&b| b == 0));

    // Mixed Region One + Numeric: "汉信码123" (L2, version 1).
    let cw = data_prefix("汉信码123", "L2", 1);
    assert_eq!(
        &cw[..10],
        &[0x43, 0xC5, 0xBE, 0x46, 0xE6, 0xFF, 0xF1, 0x1E, 0xFF, 0xF0]
    );

    // GB 18030 double-byte mode ("d"): "漢字テスト" at L3 (version 1).
    let cw = data_prefix("漢字テスト", "L3", 1);
    assert_eq!(
        &cw[..12],
        &[0x62, 0x9E, 0x10, 0x1A, 0x4D, 0x9E, 0x9B, 0x30, 0x36, 0x7F, 0xFF, 0xFC]
    );
}

#[test]
fn hanxin_errors_and_options() {
    // Default error correction level is L2 (matching BWIPP).
    let sym =
        encode_with_options(SymbologyId::HanXin, "123456", &EncodeOptions::default()).unwrap();
    assert_eq!(sym.meta.ec_level.as_deref(), Some("L2"));
    assert_eq!(sym.meta.version.as_deref(), Some("1"));
    let (w, h, _) = sym.core_matrix();
    assert_eq!((w, h), (23, 23));

    // Explicit level changes redundancy and version selection.
    let l4 = encode_with_options(
        SymbologyId::HanXin,
        "123456",
        &EncodeOptions {
            ec_level: Some(EcLevelInput::Letter("L4".into())),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(l4.meta.ec_level.as_deref(), Some("L4"));

    // Forced mask changes the matrix but remains valid.
    let m1 = encode_with_options(
        SymbologyId::HanXin,
        "123456",
        &EncodeOptions {
            mask: Some(1),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(m1.meta.mask, Some(1));
    let m0 = encode_with_options(
        SymbologyId::HanXin,
        "123456",
        &EncodeOptions {
            mask: Some(0),
            ..Default::default()
        },
    )
    .unwrap();
    assert_ne!(m1.core_matrix().2, m0.core_matrix().2);
    assert!(encode_with_options(
        SymbologyId::HanXin,
        "123456",
        &EncodeOptions {
            mask: Some(9),
            ..Default::default()
        }
    )
    .is_err());

    // Invalid EC level.
    assert!(encode_with_options(
        SymbologyId::HanXin,
        "123456",
        &EncodeOptions {
            ec_level: Some(EcLevelInput::Letter("L5".into())),
            ..Default::default()
        }
    )
    .is_err());
    // Input too long for version 84.
    let huge = "1".repeat(8000);
    assert!(encode_with_options(SymbologyId::HanXin, &huge, &EncodeOptions::default()).is_err());
    // Explicit version too small.
    assert!(encode_with_options(
        SymbologyId::HanXin,
        "1234567890123456789012345678901234567890",
        &EncodeOptions {
            version: Some("1".into()),
            ec_level: Some(EcLevelInput::Letter("L4".into())),
            ..Default::default()
        }
    )
    .is_err());
    // Invalid version string.
    assert!(encode_with_options(
        SymbologyId::HanXin,
        "123456",
        &EncodeOptions {
            version: Some("85".into()),
            ..Default::default()
        }
    )
    .is_err());
    // Empty input.
    assert!(encode_with_options(SymbologyId::HanXin, "", &EncodeOptions::default()).is_err());
}
