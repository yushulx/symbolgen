use symbolgen_core::model::{EncodeOptions, Geometry, SymbologyId};
use symbolgen_core::{encode, encode_with_options};

fn runs_of(text: &str) -> Vec<u16> {
    let symbol = encode(SymbologyId::Patch, text).expect("patch code encodes");
    match symbol.geometry {
        Geometry::Linear { runs, .. } => runs,
        other => panic!("expected linear geometry, got {other:?}"),
    }
}

#[test]
fn patch_patterns_match_twain_wide_narrow_layout() {
    // Four bars separated by three 2-module spaces; wide = 5, narrow = 2 (20 modules total).
    assert_eq!(runs_of("1"), vec![5, 2, 5, 2, 2, 2, 2]);
    assert_eq!(runs_of("2"), vec![5, 2, 2, 2, 2, 2, 5]);
    assert_eq!(runs_of("3"), vec![5, 2, 2, 2, 5, 2, 2]);
    assert_eq!(runs_of("4"), vec![2, 2, 5, 2, 5, 2, 2]);
    assert_eq!(runs_of("6"), vec![2, 2, 2, 2, 5, 2, 5]);
    assert_eq!(runs_of("T"), vec![2, 2, 5, 2, 2, 2, 5]);
}

#[test]
fn patch_aliases_and_binary_values_resolve() {
    for alias in ["patch 1", "PATCH1", "WWNN", "1100"] {
        assert_eq!(runs_of(alias), runs_of("1"), "alias {alias}");
    }
    for alias in ["patch2", "WNNW", "1001"] {
        assert_eq!(runs_of(alias), runs_of("2"), "alias {alias}");
    }
    for alias in ["Patch-3", "WNWN", "1010"] {
        assert_eq!(runs_of(alias), runs_of("3"), "alias {alias}");
    }
    for alias in ["toggle", "Patch 4", "NWWN", "0110"] {
        assert_eq!(runs_of(alias), runs_of("4"), "alias {alias}");
    }
    for alias in ["patch6", "NNWW", "0011"] {
        assert_eq!(runs_of(alias), runs_of("6"), "alias {alias}");
    }
    for alias in ["transfer", "Patch T", "NWNW", "0101"] {
        assert_eq!(runs_of(alias), runs_of("T"), "alias {alias}");
    }
}

#[test]
fn patch_symbol_metadata_and_dimensions() {
    let symbol =
        encode_with_options(SymbologyId::Patch, "patch 2", &EncodeOptions::default()).unwrap();
    assert_eq!(symbol.symbology, SymbologyId::Patch);
    assert_eq!(symbol.meta.hri, "Patch 2");
    assert_eq!(symbol.meta.quiet_zone, 20);
    assert_eq!(symbol.segments.len(), 4);
    let total: u16 = match &symbol.geometry {
        Geometry::Linear { runs, .. } => runs.iter().sum(),
        other => panic!("expected linear geometry, got {other:?}"),
    };
    assert_eq!(total, 20);
    assert_eq!(SymbologyId::from_name("patch"), Some(SymbologyId::Patch));
    assert_eq!(SymbologyId::Patch.name(), "patch");
    assert_eq!(
        serde_json::to_string(&SymbologyId::Patch).unwrap(),
        "\"patch\""
    );
}

#[test]
fn patch_rejects_unknown_or_empty_values() {
    assert!(encode(SymbologyId::Patch, "").is_err());
    assert!(encode(SymbologyId::Patch, "   ").is_err());
    assert!(encode(SymbologyId::Patch, "5").is_err());
    assert!(encode(SymbologyId::Patch, "1111").is_err());
    assert!(encode(SymbologyId::Patch, "PATCH9").is_err());
}
