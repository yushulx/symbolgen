//! Batch C long-tail tests: FIM, Pharmacode Two-Track, Telepen, Japan Post and
//! EAN/UPC 2- and 5-digit add-ons. Golden geometry comes from BWIPP 2026
//! (bwip-js 4.11.4 raw output) stored in `fixtures/longtail_oracle.json`.

use serde_json::Value;
use symbolgen_core::{encode, encode_with_options, EncodeOptions, Geometry, SymbologyId};

fn oracle() -> Value {
    serde_json::from_str(include_str!("fixtures/longtail_oracle.json")).unwrap()
}

fn f64_list(v: &Value, key: &str) -> Vec<f64> {
    v[key]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
}

fn runs_of(sym: &symbolgen_core::Symbol) -> Vec<u16> {
    match &sym.geometry {
        Geometry::Linear { runs, .. } => runs.clone(),
        other => panic!("expected linear geometry, got {other:?}"),
    }
}

fn assert_close(actual: &[f64], expected: &[f64], label: &str) {
    assert_eq!(actual.len(), expected.len(), "{label}: length mismatch");
    for (i, (a, e)) in actual.iter().zip(expected.iter()).enumerate() {
        assert!(
            (a - e).abs() < 1e-4,
            "{label}[{i}]: actual {a} vs expected {e}"
        );
    }
}

#[test]
fn fim_patterns_match_spec() {
    let expected: [(&str, Vec<u16>); 5] = [
        ("A", vec![1, 1, 1, 5, 1, 5, 1, 1, 1]),
        ("B", vec![1, 3, 1, 1, 1, 3, 1, 1, 1, 3, 1]),
        ("C", vec![1, 1, 1, 3, 1, 3, 1, 3, 1, 1, 1]),
        ("D", vec![1, 1, 1, 1, 1, 3, 1, 3, 1, 1, 1, 1, 1]),
        ("E", vec![1, 3, 1, 7, 1, 3, 1]),
    ];
    for (letter, runs) in expected {
        let sym = encode_with_options(SymbologyId::Fim, letter, &EncodeOptions::default()).unwrap();
        assert_eq!(sym.symbology, SymbologyId::Fim);
        assert_eq!(runs_of(&sym), runs, "FIM {letter}");
        assert_eq!(sym.meta.hri, letter);
        // Lowercase input is accepted.
        let lower = encode_with_options(
            SymbologyId::Fim,
            &letter.to_lowercase(),
            &EncodeOptions::default(),
        )
        .unwrap();
        assert_eq!(runs_of(&lower), runs);
    }
    assert!(encode(SymbologyId::Fim, "F").is_err());
    assert!(encode(SymbologyId::Fim, "AB").is_err());
    assert!(encode(SymbologyId::Fim, "").is_err());
}

#[test]
fn pharmacode_two_track_matches_laetus_base3_mapping() {
    // Reference derivation from BWIPP: remainder r -> track code via base3map [2,0,1],
    // where 2 = both tracks, 0 = bottom only, 1 = top only; least significant trit last.
    fn bwipp_codes(value: u64) -> Vec<u8> {
        let map = [2u8, 0u8, 1u8];
        let sub = [3u64, 1u64, 2u64];
        let mut v = value;
        let mut codes = Vec::new();
        while v > 0 {
            let r = (v % 3) as usize;
            codes.push(map[r]);
            v = (v - sub[r]) / 3;
        }
        codes.reverse();
        codes
    }
    for value in [4u32, 7, 30, 128, 1234, 117480, 64570080] {
        let sym = encode(SymbologyId::PharmacodeTwoTrack, &value.to_string()).unwrap();
        let codes = bwipp_codes(value as u64);
        let (width, height, dark) = sym.core_matrix();
        assert_eq!(height, 2);
        assert_eq!(width as usize, codes.len() * 2 - 1);
        for (i, code) in codes.iter().enumerate() {
            let col = i * 2;
            let top = dark[col] == 1;
            let bottom = dark[width as usize + col] == 1;
            // BWIPP: code 2 => both, 0 => bottom only, 1 => top only.
            let (exp_top, exp_bottom) = match code {
                2 => (true, true),
                0 => (false, true),
                1 => (true, false),
                _ => unreachable!(),
            };
            assert_eq!(
                (top, bottom),
                (exp_top, exp_bottom),
                "value {value} bar {i}"
            );
            // Separator column between bars is blank.
            if col + 1 < width as usize {
                assert_eq!(dark[col + 1], 0);
                assert_eq!(dark[width as usize + col + 1], 0);
            }
        }
        assert_eq!(sym.meta.hri, value.to_string());
    }
    assert!(encode(SymbologyId::PharmacodeTwoTrack, "3").is_err());
    assert!(encode(SymbologyId::PharmacodeTwoTrack, "64570081").is_err());
    assert!(encode(SymbologyId::PharmacodeTwoTrack, "12A").is_err());
    assert!(encode(SymbologyId::PharmacodeTwoTrack, "123456789").is_err());
}

#[test]
fn telepen_matches_bwipp_runs() {
    let oracle = oracle();
    for key in ["telepen", "telepen2"] {
        let entry = &oracle[key];
        let input = entry["input"].as_str().unwrap();
        let expected: Vec<u16> = f64_list(entry, "sbs").iter().map(|v| *v as u16).collect();
        let sym = encode(SymbologyId::Telepen, input).unwrap();
        assert_eq!(runs_of(&sym), expected, "telepen {input}");
        assert_eq!(sym.meta.hri, input);
    }
    // Compressed numeric mode: digits only, odd length padded with leading zero.
    let opts = EncodeOptions {
        mode: Some("numeric".into()),
        ..Default::default()
    };
    let a = encode_with_options(SymbologyId::Telepen, "123", &opts).unwrap();
    let b = encode_with_options(SymbologyId::Telepen, "0123", &opts).unwrap();
    assert_eq!(runs_of(&a), runs_of(&b));
    let even = encode_with_options(SymbologyId::Telepen, "1234", &opts).unwrap();
    assert_ne!(runs_of(&a), runs_of(&even));
    assert!(encode_with_options(SymbologyId::Telepen, "12AB", &opts).is_err());
    assert!(encode(SymbologyId::Telepen, "café").is_err());
    assert!(encode(SymbologyId::Telepen, "").is_err());
}

#[test]
fn japanpost_matches_bwipp_geometry() {
    let oracle = oracle();
    for key in ["japanpost", "japanpost2", "japanpost3"] {
        let entry = &oracle[key];
        let input = entry["input"].as_str().unwrap();
        let sym = encode(SymbologyId::JapanPost, input).unwrap();
        match &sym.geometry {
            Geometry::LinearVariable {
                widths,
                bar_heights_in,
                bar_baselines_in,
                height_in,
            } => {
                let widths_f: Vec<f64> = widths.iter().map(|w| f64::from(*w)).collect();
                let bhs: Vec<f64> = bar_heights_in.iter().map(|v| f64::from(*v)).collect();
                let bbs: Vec<f64> = bar_baselines_in.iter().map(|v| f64::from(*v)).collect();
                assert_close(&widths_f, &f64_list(entry, "sbs"), &format!("{key} sbs"));
                assert_close(&bhs, &f64_list(entry, "bhs"), &format!("{key} bhs"));
                assert_close(&bbs, &f64_list(entry, "bbs"), &format!("{key} bbs"));
                assert!((f64::from(*height_in) - 0.175).abs() < 1e-6);
                assert_eq!(sym.meta.hri, input);
            }
            other => panic!("unexpected geometry {other:?}"),
        }
    }
    // Lowercase letters are normalised, non-ASCII/invalid rejected.
    let upper = encode(SymbologyId::JapanPost, "A1-23").unwrap();
    let lower = encode(SymbologyId::JapanPost, "a1-23").unwrap();
    assert_eq!(upper.core_matrix(), lower.core_matrix());
    assert!(encode(SymbologyId::JapanPost, "123456789012345678901").is_err());
    assert!(encode(SymbologyId::JapanPost, "123_45").is_err());
}

#[test]
fn ean2_ean5_addons_match_bwipp_and_combine_with_ean13() {
    let oracle = oracle();
    for (key, sym_id) in [
        ("ean2", SymbologyId::Ean2),
        ("ean2b", SymbologyId::Ean2),
        ("ean5", SymbologyId::Ean5),
        ("ean5b", SymbologyId::Ean5),
    ] {
        let entry = &oracle[key];
        let input = entry["input"].as_str().unwrap();
        let expected: Vec<u16> = f64_list(entry, "sbs").iter().map(|v| *v as u16).collect();
        let sym = encode(sym_id, input).unwrap();
        let runs = runs_of(&sym);
        // BWIPP appends a trailing space element for add-on symbols; compare the
        // leading run sequence (all bar/space widths of the addon).
        assert_eq!(&runs[..expected.len()], &expected[..], "{key}");
        assert!(runs.len() == expected.len() || runs.len() == expected.len() + 1);
        assert_eq!(sym.meta.hri, input);
    }
    assert!(encode(SymbologyId::Ean2, "1").is_err());
    assert!(encode(SymbologyId::Ean2, "12345").is_err());
    assert!(encode(SymbologyId::Ean5, "1234").is_err());
    assert!(encode(SymbologyId::Ean5, "12A45").is_err());

    let plain = encode(SymbologyId::Ean13, "5901234123457").unwrap();
    let opts = EncodeOptions {
        addon: Some("12".into()),
        ..Default::default()
    };
    let combined = encode_with_options(SymbologyId::Ean13, "5901234123457", &opts).unwrap();
    assert_eq!(combined.meta.hri, "5901234123457+12");
    let base_runs = runs_of(&plain);
    let comb_runs = runs_of(&combined);
    assert!(comb_runs.len() > base_runs.len());
    assert_eq!(&comb_runs[..base_runs.len()], &base_runs[..]);
    // The add-on tail after the 7-module gap must equal the standalone EAN-2 runs.
    let ean2_runs = runs_of(&encode(SymbologyId::Ean2, "12").unwrap());
    let tail_len = ean2_runs.len();
    assert_eq!(&comb_runs[comb_runs.len() - tail_len..], &ean2_runs[..]);

    // UPC-A uses a 9-module gap.
    let upca_opts = EncodeOptions {
        addon: Some("12345".into()),
        ..Default::default()
    };
    let upca = encode_with_options(SymbologyId::UpcA, "036000291452", &upca_opts).unwrap();
    assert_eq!(upca.meta.hri, "036000291452+12345");

    let bad_addon = EncodeOptions {
        addon: Some("123".into()),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::Ean13, "5901234123457", &bad_addon).is_err());
    let bad_addon_chars = EncodeOptions {
        addon: Some("1A".into()),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::Ean13, "5901234123457", &bad_addon_chars).is_err());
}
