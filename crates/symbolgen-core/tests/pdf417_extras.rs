//! Batch C extras for PDF417: Compact/Truncated layout (compared with BWIPP
//! `pdf417compact`) and Macro PDF417 control blocks.

use serde_json::Value;
use symbolgen_core::{encode_with_options, EncodeOptions, Geometry, SymbologyId};

fn oracle() -> Value {
    serde_json::from_str(include_str!("fixtures/pdf417_oracle.json")).unwrap()
}

fn matrix_of(sym: &symbolgen_core::Symbol) -> (u32, u32, Vec<u8>) {
    sym.core_matrix()
}

#[test]
fn pdf417_truncated_matches_bwipp_compact_and_full_preserved() {
    let oracle = oracle();
    // BWIPP compact dimensions confirm the layout widths (17*c + 35 vs 17*c + 69).
    for (key, compact) in [
        ("compact_abc", true),
        ("compact_hello", true),
        ("full_abc", false),
        ("full_hello", false),
    ] {
        let entry = &oracle[key];
        let columns = entry["columns"].as_u64().unwrap() as u32;
        let pixx = entry["pixx"].as_u64().unwrap() as u32;
        let expected_width = if compact {
            17 * columns + 35
        } else {
            17 * columns + 69
        };
        assert_eq!(pixx, expected_width, "{key}: BWIPP width formula");
    }
    // Full vs compact with identical payload/EC/rows/columns: compact drops the
    // right row indicator column and replaces the 18-module stop with one dark module.
    for (text, columns, ec) in [("ABC", 2, 2u8), ("Hello, PDF417!", 3, 2)] {
        let base_opts = EncodeOptions {
            columns: Some(columns),
            ec_level: Some(symbolgen_core::EcLevelInput::Number(ec)),
            ..Default::default()
        };
        let full = encode_with_options(SymbologyId::Pdf417, text, &base_opts).unwrap();
        let trunc_opts = EncodeOptions {
            truncated: Some(true),
            ..base_opts.clone()
        };
        let compact = encode_with_options(SymbologyId::Pdf417, text, &trunc_opts).unwrap();
        let (fw, fr, fdark) = matrix_of(&full);
        let (cw, cr, cdark) = matrix_of(&compact);
        assert_eq!(fr, cr);
        assert_eq!(fw, 17 * columns + 69);
        assert_eq!(cw, 17 * columns + 35);
        assert_eq!(fw - cw, 34);
        let prefix = (17 * columns + 34) as usize;
        for r in 0..fr {
            let frow = &fdark[(r * fw) as usize..((r + 1) * fw) as usize];
            let crow = &cdark[(r * cw) as usize..((r + 1) * cw) as usize];
            assert_eq!(&crow[..prefix], &frow[..prefix], "row {r} start/LRI/data");
            assert_eq!(crow[prefix], 1, "compact stop module is dark");
        }
        // Both carry the same codewords and error-correction metadata.
        assert_eq!(
            full.codewords.as_ref().unwrap().codewords,
            compact.codewords.as_ref().unwrap().codewords
        );
    }
}

#[test]
fn pdf417_truncated_symbol_segments_omit_right_indicator() {
    let opts = EncodeOptions {
        columns: Some(2),
        truncated: Some(true),
        ..Default::default()
    };
    let sym = encode_with_options(SymbologyId::Pdf417, "ABC", &opts).unwrap();
    let segments = &sym.segments;
    assert!(!segments.iter().any(|s| s.id.starts_with("rri-")));
    let (width, rows, _) = sym.core_matrix();
    assert_eq!(width, 69);
    let stops: Vec<_> = segments
        .iter()
        .filter(|s| s.id.starts_with("stop-"))
        .collect();
    assert_eq!(stops.len() as u32, rows);
    for s in stops {
        assert_eq!(s.runs.len(), 1, "compact stop is a single module");
    }
    assert!(rows >= 3);
}

#[test]
fn pdf417_macro_control_block_codewords() {
    let base = encode_with_options(
        SymbologyId::Pdf417,
        "SEGMENT",
        &EncodeOptions {
            columns: Some(3),
            ec_level: Some(symbolgen_core::EcLevelInput::Number(2)),
            ..Default::default()
        },
    )
    .unwrap();
    let base_cw = base.codewords.as_ref().unwrap().codewords.clone();

    // Non-last segment 7 of file 12345 (no optional fields, no terminator).
    let opts = EncodeOptions {
        columns: Some(3),
        ec_level: Some(symbolgen_core::EcLevelInput::Number(2)),
        macro_segment_index: Some(7),
        macro_file_id: Some("12345".into()),
        macro_last: Some(false),
        ..Default::default()
    };
    let sym = encode_with_options(SymbologyId::Pdf417, "SEGMENT", &opts).unwrap();
    let info = sym.codewords.as_ref().unwrap();
    let cw = &info.codewords;
    assert_eq!(
        info.payload_codewords,
        base.codewords.as_ref().unwrap().payload_codewords + 5
    );
    // Find macro marker 928 right after the base payload codewords (data area starts with length codeword).
    let data_start = 1;
    let base_payload_len = base.codewords.as_ref().unwrap().payload_codewords;
    let macro_pos = data_start + base_payload_len;
    assert_eq!(cw[macro_pos], 928);
    // Segment index 7 -> 100007 = 111 * 900 + 107.
    assert_eq!(cw[macro_pos + 1], 111);
    assert_eq!(cw[macro_pos + 2], 107);
    // File ID "12345" -> padded "012345" -> codewords 12, 345.
    assert_eq!(cw[macro_pos + 3], 12);
    assert_eq!(cw[macro_pos + 4], 345);
    // No terminator and no optional fields for non-last segment.
    assert!(!cw[..info.data_codewords].contains(&922));
    assert!(!cw[..info.data_codewords].contains(&923));
    // Payload codewords before the macro block are identical to the plain symbol's
    // payload (the leading total-codeword-count codeword differs by the macro size).
    assert_eq!(&cw[1..macro_pos], &base_cw[1..macro_pos]);

    // Last segment with segment count optional field.
    let last_opts = EncodeOptions {
        columns: Some(3),
        ec_level: Some(symbolgen_core::EcLevelInput::Number(2)),
        macro_segment_index: Some(8),
        macro_file_id: Some("12345".into()),
        macro_last: Some(true),
        macro_segment_count: Some(9),
        ..Default::default()
    };
    let last = encode_with_options(SymbologyId::Pdf417, "SEGMENT", &last_opts).unwrap();
    let lcw = &last.codewords.as_ref().unwrap().codewords;
    let pos = data_start + base_payload_len;
    assert_eq!(lcw[pos], 928);
    assert_eq!(lcw[pos + 1], (100_008 / 900) as u16);
    assert_eq!(lcw[pos + 2], (100_008 % 900) as u16);
    assert_eq!(lcw[pos + 3], 12);
    assert_eq!(lcw[pos + 4], 345);
    assert_eq!(lcw[pos + 5], 923); // optional field marker
    assert_eq!(lcw[pos + 6], 1); // segment count field
    assert_eq!(lcw[pos + 7], 902); // numeric compaction latch for "9"
    let data_end = last.codewords.as_ref().unwrap().data_codewords;
    let tail = &lcw[..data_end];
    assert!(tail.contains(&922), "last segment must terminate with 922");
    // Terminator is the last macro codeword before padding.
    let pad_start = 1 + last.codewords.as_ref().unwrap().payload_codewords;
    assert_eq!(lcw[pad_start - 1], 922);
}

#[test]
fn pdf417_macro_validation_errors() {
    let missing_index = EncodeOptions {
        macro_file_id: Some("12345".into()),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::Pdf417, "X", &missing_index).is_err());
    let missing_file = EncodeOptions {
        macro_segment_index: Some(0),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::Pdf417, "X", &missing_file).is_err());
    let bad_file = EncodeOptions {
        macro_segment_index: Some(0),
        macro_file_id: Some("12A45".into()),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::Pdf417, "X", &bad_file).is_err());
    let bad_chunk = EncodeOptions {
        macro_segment_index: Some(0),
        macro_file_id: Some("999".into()),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::Pdf417, "X", &bad_chunk).is_err());
    let bad_index = EncodeOptions {
        macro_segment_index: Some(99_999),
        macro_file_id: Some("001".into()),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::Pdf417, "X", &bad_index).is_err());
    let bad_count = EncodeOptions {
        macro_segment_index: Some(0),
        macro_file_id: Some("001".into()),
        macro_last: Some(true),
        macro_segment_count: Some(0),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::Pdf417, "X", &bad_count).is_err());
    let _ = Geometry::Matrix {
        width: 1,
        height: 1,
        dark: vec![1],
    };
}
