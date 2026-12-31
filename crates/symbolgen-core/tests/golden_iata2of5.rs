//! IATA 2 of 5 golden tests against bwip-js 4.11.4 (`bcid: "iata2of5"`) reference bitmaps.
//! Expected runs were read from the middle row of bwip-js PNGs rendered at scale 2.

use symbolgen_core::{encode_with_options, EncodeOptions, Geometry, SymbologyId};

fn encode_runs(text: &str, opts: &EncodeOptions) -> Vec<u16> {
    let sym = SymbologyId::from_name("iata2of5").expect("iata2of5 resolves");
    let symbol = encode_with_options(sym, text, opts).expect("iata2of5 encodes");
    assert_eq!(symbol.symbology, SymbologyId::Iata2Of5);
    match symbol.geometry {
        Geometry::Linear { runs, .. } => runs,
        other => panic!("expected linear geometry, got {other:?}"),
    }
}

#[test]
fn iata2of5_matches_bwipp_reference_runs() {
    let cases: &[(&str, &str, bool, bool, &[u16])] = &[
        // single: text '1' includecheck=false validatecheck=false
        (
            "single",
            "1",
            false,
            false,
            &[1, 1, 1, 1, 3, 1, 1, 1, 1, 1, 1, 1, 3, 1, 3, 1, 1],
        ),
        // two: text '12' includecheck=false validatecheck=false
        (
            "two",
            "12",
            false,
            false,
            &[
                1, 1, 1, 1, 3, 1, 1, 1, 1, 1, 1, 1, 3, 1, 1, 1, 3, 1, 1, 1, 1, 1, 3, 1, 3, 1, 1,
            ],
        ),
        // eight: text '12345678' includecheck=false validatecheck=false
        (
            "eight",
            "12345678",
            false,
            false,
            &[
                1, 1, 1, 1, 3, 1, 1, 1, 1, 1, 1, 1, 3, 1, 1, 1, 3, 1, 1, 1, 1, 1, 3, 1, 3, 1, 3, 1,
                1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 1, 1, 3, 1, 3, 1, 1, 1, 3, 1, 1, 1, 1, 1, 1, 1,
                3, 1, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 3, 1, 3, 1, 1, 1, 1, 1, 3, 1, 1, 1,
                3, 1, 1,
            ],
        ),
        // ten: text '0123456789' includecheck=false validatecheck=false
        (
            "ten",
            "0123456789",
            false,
            false,
            &[
                1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 3, 1, 1, 1, 3, 1, 1, 1, 1, 1, 1, 1, 3, 1, 1, 1, 3, 1,
                1, 1, 1, 1, 3, 1, 3, 1, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 1, 1, 3, 1, 3, 1,
                1, 1, 3, 1, 1, 1, 1, 1, 1, 1, 3, 1, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 3, 1,
                3, 1, 1, 1, 1, 1, 3, 1, 1, 1, 1, 1, 3, 1, 1, 1, 3, 1, 1, 1, 3, 1, 1,
            ],
        ),
        // ten-b: text '9876543210' includecheck=false validatecheck=false
        (
            "ten-b",
            "9876543210",
            false,
            false,
            &[
                1, 1, 1, 1, 1, 1, 3, 1, 1, 1, 3, 1, 1, 1, 3, 1, 1, 1, 1, 1, 3, 1, 1, 1, 1, 1, 1, 1,
                1, 1, 3, 1, 3, 1, 1, 1, 3, 1, 3, 1, 1, 1, 1, 1, 3, 1, 1, 1, 3, 1, 1, 1, 1, 1, 1, 1,
                1, 1, 3, 1, 1, 1, 3, 1, 3, 1, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 1, 1, 1, 1, 3, 1,
                3, 1, 1, 1, 1, 1, 1, 1, 3, 1, 1, 1, 1, 1, 3, 1, 3, 1, 1, 1, 3, 1, 1,
            ],
        ),
        // includecheck: text '12345678' includecheck=true validatecheck=false
        (
            "includecheck",
            "12345678",
            true,
            false,
            &[
                1, 1, 1, 1, 3, 1, 1, 1, 1, 1, 1, 1, 3, 1, 1, 1, 3, 1, 1, 1, 1, 1, 3, 1, 3, 1, 3, 1,
                1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 1, 1, 3, 1, 3, 1, 1, 1, 3, 1, 1, 1, 1, 1, 1, 1,
                3, 1, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 3, 1, 3, 1, 1, 1, 1, 1, 3, 1, 1, 1,
                1, 1, 1, 1, 3, 1, 1, 1, 3, 1, 3, 1, 1,
            ],
        ),
        // validatecheck: text '123456784' includecheck=false validatecheck=true
        (
            "validatecheck",
            "123456784",
            false,
            true,
            &[
                1, 1, 1, 1, 3, 1, 1, 1, 1, 1, 1, 1, 3, 1, 1, 1, 3, 1, 1, 1, 1, 1, 3, 1, 3, 1, 3, 1,
                1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 1, 1, 3, 1, 3, 1, 1, 1, 3, 1, 1, 1, 1, 1, 1, 1,
                3, 1, 3, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 1, 3, 1, 3, 1, 1, 1, 1, 1, 3, 1, 1, 1,
                1, 1, 1, 1, 3, 1, 1, 1, 3, 1, 3, 1, 1,
            ],
        ),
    ];
    for (name, text, include_check, validate_check, expected) in cases {
        let opts = EncodeOptions {
            include_check: include_check.then_some(true),
            validate_check: validate_check.then_some(true),
            ..Default::default()
        };
        assert_eq!(&encode_runs(text, &opts)[..], *expected, "case {name}");
    }
}

#[test]
fn iata2of5_name_alias_and_errors() {
    assert_eq!(
        SymbologyId::from_name("iata2of5"),
        Some(SymbologyId::Iata2Of5)
    );
    assert_eq!(SymbologyId::from_name("IATA"), Some(SymbologyId::Iata2Of5));
    assert_eq!(SymbologyId::Iata2Of5.name(), "iata2of5");
    assert!(SymbologyId::Iata2Of5.is_linear());
    assert_eq!(SymbologyId::Iata2Of5.symbology_identifier(), "]I0");
    // digits only
    assert!(encode_with_options(SymbologyId::Iata2Of5, "12A4", &EncodeOptions::default()).is_err());
    // wrong check digit when validate_check is on (12345678 checksums to 4)
    let opts = EncodeOptions {
        validate_check: Some(true),
        ..Default::default()
    };
    assert!(encode_with_options(SymbologyId::Iata2Of5, "123456780", &opts).is_err());
    assert!(encode_with_options(SymbologyId::Iata2Of5, "123456784", &opts).is_ok());
}
