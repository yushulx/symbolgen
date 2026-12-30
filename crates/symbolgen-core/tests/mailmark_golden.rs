//! Royal Mail Mailmark 2D (CMDM) tests: matrix golden vectors from BWIPP and
//! validation/normalisation cases derived from libzint's test suite.

use serde_json::Value;
use symbolgen_core::{encode_with_options, EncodeOptions, SymbologyId};

fn enc(
    text: &str,
    version: Option<&str>,
) -> Result<symbolgen_core::Symbol, symbolgen_core::EncodeError> {
    let opts = EncodeOptions {
        version: version.map(str::to_string),
        ..Default::default()
    };
    encode_with_options(SymbologyId::Mailmark, text, &opts)
}

#[test]
fn mailmark_matches_bwipp_matrices() {
    let oracle: Value =
        serde_json::from_str(include_str!("fixtures/mailmark_oracle.json")).unwrap();
    let obj = oracle.as_object().unwrap();
    let mut failures = Vec::new();
    for (key, entry) in obj {
        let text = entry["text"].as_str().unwrap();
        let ty = entry["type"].as_i64().unwrap();
        let sym = match enc(text, Some(&ty.to_string())) {
            Ok(s) => s,
            Err(e) => {
                failures.push(format!("{key}: encode error {e}"));
                continue;
            }
        };
        let pixx = entry["pixx"].as_u64().unwrap() as usize;
        let pixy = entry["pixy"].as_u64().unwrap() as usize;
        let expected: Vec<u8> = entry["pixs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_u64().unwrap() as u8)
            .collect();
        let (w, h, dark) = sym.core_matrix();
        if (w as usize, h as usize) != (pixx, pixy) {
            failures.push(format!("{key}: dims {w}x{h} vs {pixx}x{pixy}"));
            continue;
        }
        if dark != expected {
            let diffs = dark
                .iter()
                .zip(expected.iter())
                .enumerate()
                .filter(|(_, (a, b))| a != b)
                .count();
            failures.push(format!("{key}: {diffs} differing modules"));
        }
    }
    assert!(failures.is_empty(), "Mailmark mismatches: {failures:#?}");
}

#[test]
fn mailmark_normalisation_and_auto_type() {
    let base = "JGB 012100123412345678AB19XY1A 0";
    let padded = format!("{base:<45}");
    let canonical = enc(&padded, Some("7")).unwrap();

    // Input without the JGB prefix is accepted, uppercased and padded.
    let bare = "012100123412345678ab19xy1a 0";
    let auto = enc(bare, None).unwrap();
    assert_eq!(auto.meta.version.as_deref(), Some("24x24"));
    assert_eq!(auto.meta.hri, padded);
    assert_eq!(auto.core_matrix().2, canonical.core_matrix().2);

    // Explicit 24x24 alias gives the same symbol.
    let alias = enc(&padded, Some("24x24")).unwrap();
    assert_eq!(alias.core_matrix().2, canonical.core_matrix().2);

    // A lower-case JGB-prefixed string is uppercased.
    let lower = enc(&format!("{:<45}", "jgb 012100123412345678ab19xy1a 0"), None).unwrap();
    assert_eq!(lower.meta.hri, padded);

    // Length > 45 selects the 16x48 (type 29) symbol.
    let long = "JGB 012100123412345678AB19XY1A 0             1234567890123456789012345";
    let sym = enc(long, None).unwrap();
    assert_eq!(sym.meta.version.as_deref(), Some("16x48"));
    assert_eq!(sym.core_matrix().0, 48);
    assert_eq!(sym.core_matrix().1, 16);

    // Longer input selects the 32x32 (type 9) symbol.
    let longest = "JGB 012100123412345678AB19XY1A 0             123456789012345678901234567890123456789012345";
    let sym = enc(longest, None).unwrap();
    assert_eq!(sym.meta.version.as_deref(), Some("32x32"));
    assert_eq!(sym.core_matrix().0, 32);

    // Limited postcode characters are allowed in 2D Mailmark.
    assert!(enc("JGB 012100123412345678AB19VY1A 0", None).is_ok());
    // DPS may be blank for 2D symbols.
    assert!(enc("JGB 012100123412345678         0AB181XY     ", None).is_ok());
    // Return to sender postcode may be shortened to 2-4 characters.
    assert!(enc("JGB 012100123412345678AB19XY1A 0A18XY", None).is_ok());
    assert!(enc("JGB 012100123412345678AB19XY1A 0AB181XY     ", None).is_ok());
    assert_eq!(
        enc("JGB 012100123412345678AB19XY1A 0", None)
            .unwrap()
            .meta
            .quiet_zone,
        4
    );
}

#[test]
fn mailmark_validation_errors() {
    // Length limits.
    assert!(enc(&"0".repeat(91), None).is_err());
    assert!(enc("012100123412345678AB19XY1A ", None).is_err()); // < 28 without JGB
    assert!(enc("JGB 012100123412345678AB19XY1A ", None).is_err()); // < 32 with JGB
    assert_eq!("012100123412345678AB19XY1A 0".len(), 28);
    let s87 = format!("{}{}", "012100123412345678AB19XY1A 0", "0".repeat(59));
    assert_eq!(s87.len(), 87);
    assert!(enc(&s87, None).is_err()); // > 86 without JGB

    // Symbol type option.
    assert!(enc("JGB 012100123412345678AB19XY1A 0", Some("8")).is_err());
    assert!(enc("JGB 012100123412345678AB19XY1A 0", Some("9x9")).is_err());
    // Capacity of a specific type.
    let s52 = "JGB 012100123412345678AB19XY1A 0             1234567";
    assert!(enc(s52, Some("7")).is_err()); // 52 > 51
    let s71 = "JGB 012100123412345678AB19XY1A 0             12345678901234567890123456";
    assert!(enc(s71, Some("29")).is_err()); // 71 > 70
    assert!(enc(s71, Some("7")).is_err());

    // Characters in the first 45 positions.
    assert!(enc("JGB 012100123412345678AB19XY1A 0            . 23456", None).is_err());

    // Field validation.
    let bad = [
        "JGB  12100123412345678AB19XY1A 0", // Information Type is space
        "JGB 022100123412345678AB19XY1A 0", // Version ID must be 1
        "JGB 01 100123412345678AB19XY1A 0", // Class is space
        "JGB 012100123A12345678AB19XY1A 0", // Supply Chain ID not 7 digits
        "JGB 01210012341234567AAB19XY1A 0", // Item ID not 8 digits
        "JGB 012100123412345678AB19XY11 0", // bad Destination Post Code + DPS
        "JGB 012100123412345678ABC9XY1A 0", // bad Destination Post Code + DPS
        "JGB 012100123412345678AB       0AB181XY     ", // too few DPS chars
        "JGB 012100123412345678A123     0AB181XY     ", // bad Destination Post Code + DPS
        "JGB 012100123412345678AB19XY1A 7", // Service Type out of range
        "JGB 012100123412345678AB19XY1A 0ABC81XY", // bad Return to Sender postcode
        "JGB 012100123412345678AB19XY1A 01B181VY", // bad Return to Sender postcode
        "JGB 012100123412345678AB19XY1A 0AB1811Y", // bad Return to Sender postcode
        "JGB 012100123412345678AB19XY1A 0A1AB1XY", // bad Return to Sender postcode
        "JGB 012100123412345678AB19XY1A 0AB181XYA    ", // Reserved field not spaces
    ];
    let mut failures = Vec::new();
    for (i, case) in bad.iter().enumerate() {
        if enc(case, None).is_ok() {
            failures.push(format!("case {i} unexpectedly accepted: {case:?}"));
        }
    }
    assert!(
        failures.is_empty(),
        "Mailmark validation failures: {failures:#?}"
    );
}
