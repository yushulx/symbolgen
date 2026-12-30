//! EMVCo Consumer-Presented Mode (EMV QRCPS-CPM v1.0) payload tests.
//!
//! The two official example payloads from Annex B of the specification are reproduced byte
//! for byte (BER-TLV hex and Base64), parsed back into their templates and data objects, and
//! the error paths are exercised.

use serde_json::{json, Value};
use symbolgen_payload::{build_payload, parse_payload, validate_payload};

const EXAMPLE1_B64: &str = "hQVDUFYwMWEaTwegAAAAVVVVVw8SNFZ4kBI0WNGRIgESNF8=";
const EXAMPLE2_B64: &str = "hQVDUFYwMWETTwegAAAAVVVVUAhQcm9kdWN0MWETTwegAAAAZmZmUAhQcm9kdWN0MmJJWggSNFZ4kBI0WF8gDkNBUkRIT0xERVIvRU1WXy0IcnVlc2RlZW5kIZ8QBwYBCgMAAACfJghYT9OF+iNLzJ82AgABnzcEbVjvEw==";

fn example1_fields() -> Value {
    json!({
        "mode": "cpm",
        "applications": [{
            "aid": "A0000000555555",
            "track2": "1234567890123458D191220112345F"
        }]
    })
}

fn example2_fields() -> Value {
    json!({
        "mode": "cpm",
        "applications": [
            {"aid": "A0000000555555", "label": "Product1"},
            {"aid": "A0000000666666", "label": "Product2"}
        ],
        "common": [
            {"tag": "5A", "value": "1234567890123458"},
            {"tag": "5F20", "value": "CARDHOLDER/EMV"},
            {"tag": "5F2D", "value": "ruesdeen"}
        ],
        "commonTransparent": [
            {"tag": "9F10", "value": "06010A03000000"},
            {"tag": "9F26", "value": "584FD385FA234BCC"},
            {"tag": "9F36", "value": "0001"},
            {"tag": "9F37", "value": "6D58EF13"}
        ]
    })
}

#[test]
fn cpm_official_example_1_round_trip() {
    let built = build_payload("emv", &example1_fields()).expect("build example 1");
    assert_eq!(built, EXAMPLE1_B64);

    let parsed = parse_payload("emv", &built);
    assert_eq!(parsed["mode"], "cpm");
    assert_eq!(parsed["base64Valid"], true);
    assert_eq!(parsed["valid"], true);
    assert_eq!(parsed["formatIndicator"], "CPV01");
    assert_eq!(parsed["errors"].as_array().unwrap().len(), 0);
    assert_eq!(parsed["payloadBytes"], 35);
    let apps = parsed["applications"].as_array().unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0]["aid"], "A0000000555555");
    let objects = apps[0]["objects"].as_array().unwrap();
    assert_eq!(objects[0]["tag"], "4F");
    assert_eq!(objects[0]["hex"], "A0000000555555");
    assert_eq!(objects[0]["name"], "Application Dedicated File (ADF) Name");
    assert_eq!(objects[1]["tag"], "57");
    assert_eq!(objects[1]["hex"], "1234567890123458D191220112345F");
    assert_eq!(objects[1]["name"], "Track 2 Equivalent Data");
    // Auto-detection in the profile router finds the same payload.
    let auto = parse_payload("auto", &built);
    assert_eq!(auto["mode"], "cpm");
    assert_eq!(auto["valid"], true);
}

#[test]
fn cpm_official_example_2_round_trip() {
    let built = build_payload("emv", &example2_fields()).expect("build example 2");
    assert_eq!(built, EXAMPLE2_B64);

    let parsed = parse_payload("emv", &built);
    assert_eq!(parsed["valid"], true, "errors: {:?}", parsed["errors"]);
    assert_eq!(parsed["payloadBytes"], 124);
    let apps = parsed["applications"].as_array().unwrap();
    assert_eq!(apps.len(), 2);
    assert_eq!(apps[0]["aid"], "A0000000555555");
    assert_eq!(apps[0]["label"], "Product1");
    assert_eq!(apps[1]["aid"], "A0000000666666");
    assert_eq!(apps[1]["label"], "Product2");
    assert!(apps[1]["transparent"].is_null());

    let common = &parsed["common"];
    assert_eq!(common["tag"], "62");
    assert_eq!(common["name"], "Common Data Template");
    let common_children = common["children"].as_array().unwrap();
    assert_eq!(common_children.len(), 3);
    assert_eq!(common_children[0]["tag"], "5A");
    assert_eq!(common_children[0]["hex"], "1234567890123458");
    assert_eq!(common_children[1]["tag"], "5F20");
    assert_eq!(common_children[1]["text"], "CARDHOLDER/EMV");
    assert_eq!(common_children[2]["tag"], "5F2D");
    assert_eq!(common_children[2]["text"], "ruesdeen");

    let transparent = &common["transparent"];
    assert_eq!(transparent["tag"], "64");
    let children = transparent["children"].as_array().unwrap();
    let tags: Vec<&str> = children
        .iter()
        .map(|c| c["tag"].as_str().unwrap())
        .collect();
    assert_eq!(tags, ["9F10", "9F26", "9F36", "9F37"]);
    assert_eq!(children[0]["name"], "Issuer Application Data");
    assert_eq!(children[1]["hex"], "584FD385FA234BCC");
    assert_eq!(children[1]["name"], "Application Cryptogram");
    assert_eq!(children[2]["hex"], "0001");
    assert_eq!(children[3]["length"], 4);
    assert_eq!(children[3]["hex"], "6D58EF13");
}

#[test]
fn cpm_application_specific_transparent_template_and_pan() {
    let fields = json!({
        "mode": "cpm",
        "applications": [{
            "aid": "A0000000031010",
            "label": "Visa Debit",
            "pan": "4111111111111111",
            "objects": [
                {"tag": "9F08", "value": "0002"},
                {"tag": "9F24", "value": "ABCDEF1234567890ABCDEF12345"}
            ],
            "transparent": [
                {"tag": "9F26", "value": "0011223344556677"},
                {"tag": "9F27", "value": "40"}
            ]
        }],
        "common": [
            {"tag": "5F20", "value": "DOE/JOHN"},
            {"tag": "5F2D", "value": "en"}
        ]
    });
    let built = build_payload("emv", &fields).expect("build");
    let parsed = parse_payload("emv", &built);
    assert_eq!(parsed["valid"], true, "errors: {:?}", parsed["errors"]);
    let app = &parsed["applications"][0];
    assert_eq!(app["aid"], "A0000000031010");
    // 5A Application PAN is compressed numeric: 16 digits packed into 8 bytes.
    let pan = app["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["tag"] == "5A")
        .expect("PAN object");
    assert_eq!(pan["hex"], "4111111111111111");
    assert_eq!(pan["name"], "Application PAN");
    let filler = app["objects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["tag"] == "9F24")
        .expect("PAR object");
    assert_eq!(filler["text"], "ABCDEF1234567890ABCDEF12345");
    let transparent = &app["transparent"];
    assert_eq!(transparent["tag"], "63");
    let children = transparent["children"].as_array().unwrap();
    assert_eq!(children.len(), 2);
    assert_eq!(children[0]["tag"], "9F26");
    assert_eq!(children[1]["tag"], "9F27");
    assert_eq!(children[1]["hex"], "40");
}

#[test]
fn cpm_validation_and_error_paths() {
    // Wrong payload format indicator.
    let bad_pfi = json!({
        "mode": "cpm",
        "payloadFormatIndicator": "CPV02",
        "applications": [{"aid": "A0000000555555"}]
    });
    assert!(build_payload("emv", &bad_pfi)
        .unwrap_err()
        .contains("CPV01"));

    // Missing applications.
    let no_apps = json!({"mode": "cpm"});
    assert!(build_payload("emv", &no_apps)
        .unwrap_err()
        .contains("applications"));

    // Too many applications.
    let three = json!({
        "mode": "cpm",
        "applications": [
            {"aid": "A0000000555555"},
            {"aid": "A0000000666666"},
            {"aid": "A0000000777777"}
        ]
    });
    assert!(build_payload("emv", &three)
        .unwrap_err()
        .contains("one or two"));

    // ADF Name too short.
    let short_aid = json!({"mode": "cpm", "applications": [{"aid": "A00000"}]});
    assert!(build_payload("emv", &short_aid)
        .unwrap_err()
        .contains("5 to 16 bytes"));

    // Same data object in an Application Template and the Common template.
    let dup = json!({
        "mode": "cpm",
        "applications": [{"aid": "A0000000555555", "label": "A"}],
        "common": [{"tag": "50", "value": "B"}]
    });
    assert!(build_payload("emv", &dup)
        .unwrap_err()
        .contains("must not appear in both"));

    // Validation result reports the issue.
    let report = validate_payload("emv", &short_aid);
    assert_eq!(report["ok"], false);
    assert!(!report["issues"].as_array().unwrap().is_empty());

    // Truncated Base64 / BER.
    let parse_err = parse_payload("emv", "hQVDUFYwMQ==");
    assert_eq!(parse_err["mode"], "cpm");
    assert_eq!(parse_err["valid"], false);
    assert!(!parse_err["errors"].as_array().unwrap().is_empty());

    // Valid Base64 that is not CPM: parsed as MPM and rejected on missing CRC.
    let mpm = parse_payload("emv", "000201010212");
    assert_eq!(mpm["mode"], "mpm");
    assert_eq!(mpm["crcValid"], false);
}

#[test]
fn cpm_rejects_duplicate_objects_in_one_template() {
    let fields = json!({
        "mode": "cpm",
        "applications": [{
            "aid": "A0000000555555",
            "objects": [
                {"tag": "9F08", "value": "0002"},
                {"tag": "9F08", "value": "0002"}
            ]
        }]
    });
    assert!(build_payload("emv", &fields)
        .unwrap_err()
        .contains("appears more than once"));
}
