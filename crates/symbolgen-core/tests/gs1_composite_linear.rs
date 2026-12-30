//! Golden comparison of the generic GS1 Composite encoder (`gs1composite`) with linear
//! GS1-128, EAN-13, UPC-A, EAN-8, UPC-E, GS1 DataBar Omnidirectional and DataBar Truncated
//! components, combined with CC-A or CC-B.
//!
//! The expected dimensions and FNV-1a digests of the module matrices were produced with
//! bwip-js (an independent implementation of the GS1 General Specifications §5.11 composite
//! layout) and the symbol matrices match it row for row.

use symbolgen_core::encode_with_options;
use symbolgen_core::model::{EncodeOptions, Geometry, SymbologyId};

fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn matrix_of(sym: &symbolgen_core::Symbol) -> (usize, usize, Vec<u8>) {
    match &sym.geometry {
        Geometry::Matrix {
            width,
            height,
            dark,
        } => (*width as usize, *height as usize, dark.clone()),
        other => panic!("expected matrix geometry, got {other:?}"),
    }
}

fn opts_from_json(value: serde_json::Value) -> EncodeOptions {
    serde_json::from_value(value).expect("options json")
}

#[test]
fn generic_gs1_composite_linear_combinations_match_reference() {
    let cases: Vec<(&str, serde_json::Value, usize, usize, u64)> = vec![
        (
            "databaromni|(01)00012345678905|(10)ABC123",
            serde_json::json!({}),
            100,
            40,
            0x896a_beef_10c0_960c,
        ),
        (
            "databaromni|(01)10012345678902|(10)ABC123",
            serde_json::json!({}),
            100,
            40,
            0x0885_f757_ac0d_23e8,
        ),
        (
            "databaromni|(01)01234567890128|(15)260101",
            serde_json::json!({}),
            100,
            40,
            0x0d14_71ea_f264_76fb,
        ),
        (
            "databaromni|(01)00012345678905|(10)ABC123",
            serde_json::json!({"ccVersion": "b"}),
            100,
            42,
            0x2de1_afca_fba2_52d4,
        ),
        (
            "databartruncated|(01)00012345678905|(10)ABC123",
            serde_json::json!({}),
            100,
            20,
            0x2a8e_4592_bde1_758c,
        ),
        (
            "databartruncated|(01)10012345678902|(15)260101",
            serde_json::json!({}),
            100,
            20,
            0x6adb_426d_8022_ef28,
        ),
        (
            "ean13|9520123456788|(99)1234-abcd",
            serde_json::json!({}),
            99,
            84,
            0x3267_6bd1_09fe_59dd,
        ),
        (
            "ean13|9520123456788|(99)1234-abcd",
            serde_json::json!({"height": 10}),
            99,
            41,
            0x6c59_6efa_fd92_0f1e,
        ),
        (
            "ean13|9520123456788|(99)1234-abcd",
            serde_json::json!({"ccVersion": "b"}),
            99,
            90,
            0x92a4_032c_a3ac_b883,
        ),
        (
            "upca|036000291452|(10)ABC123",
            serde_json::json!({}),
            99,
            84,
            0xca8e_0ab5_7dc2_538b,
        ),
        (
            "ean8|96385074|(10)ABC123",
            serde_json::json!({}),
            72,
            86,
            0xb755_35a3_3dce_8749,
        ),
        (
            "upce|01234565|(10)ABC123",
            serde_json::json!({}),
            55,
            88,
            0x923d_aec7_7ba3_71f7,
        ),
        (
            "gs1-128|(01)09506000134352|(10)ABC123",
            serde_json::json!({}),
            145,
            43,
            0x9bf1_98e8_eb0a_60d0,
        ),
    ];
    for (text, options, width, height, digest) in cases {
        let opts = opts_from_json(options.clone());
        let sym = encode_with_options(SymbologyId::Gs1Composite, text, &opts)
            .unwrap_or_else(|e| panic!("{text:?} {options}: {e}"));
        assert_eq!(sym.meta.symbology, SymbologyId::Gs1Composite);
        let (w, h, dark) = matrix_of(&sym);
        assert_eq!((w, h), (width, height), "{text:?} {options}: size");
        assert_eq!(fnv1a64(&dark), digest, "{text:?} {options}: matrix digest");
        let version = sym.meta.version.clone().unwrap_or_default();
        assert!(
            version == "CC-A" || version == "CC-B" || version == "CC-C",
            "unexpected composite version {version}"
        );
    }
}

#[test]
fn generic_composite_accepts_two_part_gs1_128_form() {
    let text = "(01)09506000134352|(10)ABC123";
    let a = encode_with_options(
        SymbologyId::Gs1Composite,
        &format!("gs1-128|{text}"),
        &EncodeOptions::default(),
    )
    .expect("three-part form");
    let b = encode_with_options(SymbologyId::Gs1Composite, text, &EncodeOptions::default())
        .expect("two-part form");
    assert_eq!(matrix_of(&a), matrix_of(&b));
    assert_eq!(a.meta.version, b.meta.version);
}

#[test]
fn generic_composite_rejects_unsupported_inputs() {
    let err = encode_with_options(
        SymbologyId::Gs1Composite,
        "ean13|9520123456788|(99)1234-abcd",
        &opts_from_json(serde_json::json!({"ccVersion": "c"})),
    )
    .expect_err("CC-C is only valid with a GS1-128 linear component");
    assert!(err.to_string().contains("CC-C may only be used"), "{err}");

    let err = encode_with_options(
        SymbologyId::Gs1Composite,
        "databarstacked|(01)09506000134352|(10)ABC123",
        &EncodeOptions::default(),
    )
    .expect_err("stacked DataBar composite is not supported yet");
    assert!(
        err.to_string().contains("unsupported GS1 Composite"),
        "{err}"
    );

    let err = encode_with_options(
        SymbologyId::Gs1Composite,
        "a|b|c|d",
        &EncodeOptions::default(),
    )
    .expect_err("four fields are invalid");
    assert!(
        err.to_string().contains("expected linear|composite"),
        "{err}"
    );

    let err = encode_with_options(
        SymbologyId::Gs1Composite,
        "ean13|9520123456788|(99)1234-abcd",
        &opts_from_json(serde_json::json!({"ccColumns": 2})),
    )
    .expect_err("EAN-13 composite needs at least four columns");
    assert!(
        err.to_string()
            .contains("too small for the linear symbology"),
        "{err}"
    );
}
