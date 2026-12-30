//! rMQR matrix golden tests against BWIPP `rectangularmicroqrcode`.

use serde_json::Value;
use symbolgen_core::{encode_with_options, EcLevelInput, EncodeOptions, SymbologyId};

fn oracle() -> Value {
    serde_json::from_str(include_str!("fixtures/rmqr_oracle.json")).unwrap()
}

#[test]
fn rmqr_matches_bwipp_matrices() {
    let oracle = oracle();
    let obj = oracle.as_object().unwrap();
    assert!(obj.len() >= 8, "fixture should contain all cases");
    let mut mismatches: Vec<String> = Vec::new();
    for (key, entry) in obj {
        let text = entry["text"].as_str().unwrap();
        let version = entry["version"].as_str().unwrap();
        let ec = entry["ec"].as_str().unwrap();
        let opts = EncodeOptions {
            version: Some(version.to_string()),
            ec_level: Some(EcLevelInput::Letter(ec.to_string())),
            ..Default::default()
        };
        let sym = encode_with_options(SymbologyId::Rmqr, text, &opts)
            .unwrap_or_else(|e| panic!("{key}: encode failed: {e}"));
        let (width, height, dark) = sym.core_matrix();
        let pixx = entry["pixx"].as_u64().unwrap() as u32;
        let pixy = entry["pixy"].as_u64().unwrap() as u32;
        let pixs: Vec<u8> = entry["pixs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        assert_eq!((width, height), (pixx, pixy), "{key}: dimensions");
        if dark != pixs {
            let diffs: Vec<(usize, usize)> = dark
                .iter()
                .zip(pixs.iter())
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .map(|(i, _)| (i / pixx as usize, i % pixx as usize))
                .collect();
            eprintln!(
                "{key}: matrix mismatch, {} differing modules, first {:?}",
                diffs.len(),
                &diffs[..diffs.len().min(12)]
            );
            mismatches.push(format!("{key} ({} diffs)", diffs.len()));
        }
        assert_eq!(sym.meta.version.as_deref(), Some(version));
        assert_eq!(sym.meta.ec_level.as_deref(), Some(ec));
    }
    assert!(mismatches.is_empty(), "rMQR mismatches: {mismatches:?}");
}

#[test]
fn rmqr_auto_version_selection_and_errors() {
    let sym = encode_with_options(SymbologyId::Rmqr, "123456", &EncodeOptions::default()).unwrap();
    // R11x27-M (footprint 297) is smaller than R7x43 (301) and fits 6 digits.
    assert_eq!(sym.meta.version.as_deref(), Some("R11x27"));
    let (w, h, _) = sym.core_matrix();
    assert_eq!((w, h), (27, 11));

    // Longer numeric payload moves to a wider/other symbol.
    let longer = encode_with_options(
        SymbologyId::Rmqr,
        "12345678901234567890",
        &EncodeOptions::default(),
    )
    .unwrap();
    assert_ne!(longer.meta.version.as_deref(), Some("R7x43"));

    // Level L and Q are not defined for rMQR.
    for ec in ["L", "Q"] {
        let opts = EncodeOptions {
            ec_level: Some(EcLevelInput::Letter(ec.into())),
            ..Default::default()
        };
        let err = encode_with_options(SymbologyId::Rmqr, "1234", &opts).unwrap_err();
        assert!(err.to_string().contains("M and H"), "{err}");
    }
    // Explicit version too small fails clearly.
    let opts = EncodeOptions {
        version: Some("R7x43".into()),
        ec_level: Some(EcLevelInput::Letter("H".into())),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::Rmqr, "12345678901234567890", &opts).is_err());
    // Invalid version string fails.
    let opts = EncodeOptions {
        version: Some("R99x99".into()),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::Rmqr, "1", &opts).is_err());
    // Byte mode rejects invalid explicit numeric content.
    let opts = EncodeOptions {
        mode: Some("numeric".into()),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::Rmqr, "ABC", &opts).is_err());
    // Kanji mode rejects ASCII.
    let opts = EncodeOptions {
        mode: Some("kanji".into()),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::Rmqr, "ABC", &opts).is_err());
}

#[test]
fn rmqr_kanji_bitstream_bytes() {
    let opts = EncodeOptions {
        version: Some("R15x59".into()),
        mode: Some("kanji".into()),
        ..Default::default()
    };
    let sym = encode_with_options(SymbologyId::Rmqr, "漢字日本語", &opts).unwrap();
    let info = sym.codewords.as_ref().unwrap();
    // R15x59-M uses a single RS block, so stored data codewords are in raw order.
    let data: Vec<u8> = info.codewords[..10].iter().map(|v| *v as u8).collect();
    // Mode 4 (3 bits = 100), count 5 (R15x59 Kanji CCI = 5 bits = 00101),
    // then 13-bit values 1855, 2586, 3642, 4091, 2282, terminator 000, byte padding.
    assert_eq!(
        data,
        vec![0x85, 0x39, 0xFA, 0x86, 0x9C, 0x74, 0xFF, 0xB4, 0x75, 0x00]
    );
    assert_eq!(info.codewords[10], 0xEC);
    assert_eq!(info.codewords[11], 0x11);
    assert_eq!(sym.meta.version.as_deref(), Some("R15x59"));
}
