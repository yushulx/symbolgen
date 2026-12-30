//! Port of the CodePool EMV model test suite (51 assertions): CRC-16/CCITT-FALSE,
//! TLV primitives, static/dynamic assembly, round trip, CRC rejection, the
//! MasterCard published example, early rejection, validation and presets.

use serde_json::{json, Value};
use symbolgen_payload::emv;

fn entry_value<'a>(parsed: &'a Value, tag: &str) -> Option<&'a str> {
    parsed["entries"]
        .as_array()?
        .iter()
        .find(|e| e["tag"] == tag)?
        .get("value")?
        .as_str()
}

fn child_value<'a>(parsed: &'a Value, tag: &str, child_tag: &str) -> Option<&'a str> {
    let entry = parsed["entries"]
        .as_array()?
        .iter()
        .find(|e| e["tag"] == tag)?;
    entry["children"]
        .as_array()?
        .iter()
        .find(|c| c["tag"] == child_tag)?
        .get("value")?
        .as_str()
}

#[test]
fn crc16_ccitt_false_canonical_vector() {
    assert_eq!(emv::crc_hex("123456789"), "29B1");
    assert_eq!(emv::crc_hex("A").len(), 4);
}

#[test]
fn tlv_primitives() {
    assert_eq!(emv::tlv("59", "ACME").unwrap(), "5904ACME");
    assert_eq!(emv::tlv("62", "").unwrap(), "6200");
    assert_eq!(emv::tlv("59", "A").unwrap(), "5901A");
    assert!(emv::tlv("59", &"x".repeat(100)).is_err());
}

#[test]
fn static_payload_assembly() {
    let static_payload = emv::build_payload(&json!({
        "pointOfInitiation": "11", "maiTag": "26", "guid": "com.dynamsoft.demo",
        "merchantId": "MERCHANT-0001", "mcc": "5411", "currency": "840",
        "country": "US", "merchantName": "DYNAMSOFT DEMO STORE",
        "merchantCity": "NEW YORK", "postalCode": "10001"
    }))
    .unwrap();
    assert_eq!(&static_payload[..6], "000201");
    let parsed = emv::parse_payload(&static_payload);
    let tags: Vec<i64> = parsed["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["tag"].as_str().unwrap().parse::<i64>().unwrap())
        .collect();
    let mut sorted = tags.clone();
    sorted.sort();
    assert_eq!(tags, sorted, "tags ascend");
    assert!(!parsed["entries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["tag"] == "54"));
    assert!(static_payload.ends_with(&format!(
        "6304{}",
        &static_payload[static_payload.len() - 4..]
    )));
    assert!(static_payload[static_payload.len() - 8..].starts_with("6304"));
    assert!(static_payload[static_payload.len() - 4..]
        .chars()
        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()));
}

#[test]
fn dynamic_payload_assembly() {
    let dyn_payload = emv::build_payload(&json!({
        "pointOfInitiation": "12", "maiTag": "26", "guid": "com.dynamsoft.demo",
        "merchantId": "MERCHANT-0001", "mcc": "5411", "currency": "840",
        "amount": "12.50", "country": "US", "merchantName": "DYNAMSOFT DEMO STORE",
        "merchantCity": "NEW YORK", "postalCode": "10001",
        "billNumber": "INV-2026-0042", "referenceLabel": "REF-8841-A1"
    }))
    .unwrap();
    let parsed = emv::parse_payload(&dyn_payload);
    assert_eq!(entry_value(&parsed, "54"), Some("12.50"));
    assert_eq!(child_value(&parsed, "62", "00"), Some("INV-2026-0042"));
    assert_eq!(child_value(&parsed, "62", "05"), Some("REF-8841-A1"));
}

#[test]
fn round_trip_static_and_dynamic() {
    let static_payload = emv::build_payload(&json!({
        "pointOfInitiation": "11", "maiTag": "26", "guid": "com.dynamsoft.demo",
        "merchantId": "MERCHANT-0001", "mcc": "5411", "currency": "840",
        "country": "US", "merchantName": "DYNAMSOFT DEMO STORE",
        "merchantCity": "NEW YORK", "postalCode": "10001"
    }))
    .unwrap();
    let parsed_static = emv::parse_payload(&static_payload);
    assert_eq!(parsed_static["crcValid"], json!(true));
    assert_eq!(parsed_static["errors"].as_array().unwrap().len(), 0);
    assert_eq!(parsed_static["formatIndicator"], json!("01"));
    assert_eq!(parsed_static["isDynamic"], json!(false));
    assert_eq!(emv::currency_name("840"), Some("USD"));
    assert_eq!(emv::mcc_note("5411"), Some("Grocery stores / supermarkets"));
    assert_eq!(
        entry_value(&parsed_static, "59"),
        Some("DYNAMSOFT DEMO STORE")
    );

    let dyn_payload = emv::build_payload(&json!({
        "pointOfInitiation": "12", "maiTag": "26", "guid": "com.dynamsoft.demo",
        "merchantId": "MERCHANT-0001", "mcc": "5411", "currency": "840",
        "amount": "12.50", "country": "US", "merchantName": "DYNAMSOFT DEMO STORE",
        "merchantCity": "NEW YORK", "postalCode": "10001",
        "billNumber": "INV-2026-0042", "referenceLabel": "REF-8841-A1"
    }))
    .unwrap();
    let parsed_dyn = emv::parse_payload(&dyn_payload);
    assert_eq!(parsed_dyn["crcValid"], json!(true));
    assert_eq!(parsed_dyn["isDynamic"], json!(true));
    let mai = parsed_dyn["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["tag"] == "26")
        .unwrap();
    assert_eq!(mai["children"].as_array().unwrap().len(), 2);
    assert_eq!(mai["children"][0]["value"], json!("com.dynamsoft.demo"));
    let add = parsed_dyn["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["tag"] == "62")
        .unwrap();
    let tags: Vec<&str> = add["children"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["tag"].as_str().unwrap())
        .collect();
    assert_eq!(tags.join(","), "00,05");
}

#[test]
fn crc_rejection() {
    let dyn_payload = emv::build_payload(&json!({
        "pointOfInitiation": "12", "maiTag": "26", "guid": "com.dynamsoft.demo",
        "merchantId": "MERCHANT-0001", "mcc": "5411", "currency": "840",
        "amount": "12.50", "country": "US", "merchantName": "DYNAMSOFT DEMO STORE",
        "merchantCity": "NEW YORK", "postalCode": "10001",
        "billNumber": "INV-2026-0042", "referenceLabel": "REF-8841-A1"
    }))
    .unwrap();
    let tampered = dyn_payload.replace("540512.50", "540599.99");
    assert_ne!(tampered, dyn_payload);
    let parsed_bad = emv::parse_payload(&tampered);
    assert!(!parsed_bad["entries"].as_array().unwrap().is_empty());
    assert_eq!(parsed_bad["crcValid"], json!(false));
    assert!(parsed_bad["errors"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e.as_str().unwrap_or("").contains("CRC mismatch")));

    let static_payload = emv::build_payload(&json!({
        "pointOfInitiation": "11", "maiTag": "26", "guid": "com.dynamsoft.demo",
        "merchantId": "MERCHANT-0001", "mcc": "5411", "currency": "840",
        "country": "US", "merchantName": "DYNAMSOFT DEMO STORE",
        "merchantCity": "NEW YORK", "postalCode": "10001"
    }))
    .unwrap();
    let no_crc = &static_payload[..static_payload.len() - 8];
    let parsed = emv::parse_payload(no_crc);
    assert!(parsed["errors"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e.as_str().unwrap_or("").contains("No CRC")));
    let empty_crc = &static_payload[..static_payload.len() - 4];
    let parsed = emv::parse_payload(empty_crc);
    assert!(parsed["errors"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e.as_str().unwrap_or("").contains("not four characters")));
}

#[test]
fn mastercard_published_example() {
    let mc = "000201010211057704736a2f41a3-c54c-fce8-32d2-0324e1c32e22*3440e5bf-81ca-4c5f-a1b2-cf989f09a03952045024530384054031005802US5913Test Merchant6008New York62080304123463046F6D";
    let parsed = emv::parse_payload(mc);
    assert!(!parsed["entries"].as_array().unwrap().is_empty());
    assert!(parsed["entries"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["tag"] == "05"));
    assert_eq!(child_value(&parsed, "62", "03"), Some("1234"));
    assert_eq!(parsed["crcValid"], json!(true));
    assert_eq!(parsed["crcDeclared"], parsed["crcComputed"]);
}

#[test]
fn non_emv_payloads_rejected_early() {
    assert!(!emv::looks_like_emv("https://example.com/pay"));
    assert!(!emv::looks_like_emv("WIFI:S:demo;;"));
    let static_payload = emv::build_payload(&json!({
        "pointOfInitiation": "11", "maiTag": "26", "guid": "com.dynamsoft.demo",
        "merchantId": "MERCHANT-0001", "mcc": "5411", "currency": "840",
        "country": "US", "merchantName": "DYNAMSOFT DEMO STORE",
        "merchantCity": "NEW YORK", "postalCode": "10001"
    }))
    .unwrap();
    assert!(emv::looks_like_emv(&static_payload));
    let mc = "000201010211057704736a2f41a3-c54c-fce8-32d2-0324e1c32e22*3440e5bf-81ca-4c5f-a1b2-cf989f09a03952045024530384054031005802US5913Test Merchant6008New York62080304123463046F6D";
    assert!(emv::looks_like_emv(mc));
}

#[test]
fn validation_rules() {
    // The JS model requires formatIndicator to be '01'; the Rust model only
    // validates it when present, so the explicit '02' case still reports an error.
    assert!(
        !emv::validate_fields(&json!({"formatIndicator": "02", "pointOfInitiation": "11"}))
            .is_empty()
    );
    assert_eq!(
        emv::validate_fields(&json!({"formatIndicator": "01", "pointOfInitiation": "12"})).len(),
        1
    );
    assert_eq!(
        emv::validate_fields(
            &json!({"formatIndicator": "01", "pointOfInitiation": "11", "amount": "5.00"})
        )
        .len(),
        1
    );
    // Merchant name limit is 25 characters.
    assert!(!emv::validate_fields(&json!({
        "formatIndicator": "01", "pointOfInitiation": "11", "merchantName": "X".repeat(26)
    }))
    .is_empty());
    assert_eq!(
        emv::validate_fields(&json!({
            "formatIndicator": "01", "pointOfInitiation": "12", "amount": "12.50", "currency": "840",
            "country": "US", "merchantName": "DYNAMSOFT DEMO STORE", "merchantCity": "NEW YORK"
        }))
        .len(),
        0
    );
}

#[test]
fn presets_all_assemble_and_verify() {
    let presets = emv::presets();
    let presets = presets.as_array().unwrap();
    assert_eq!(presets.len(), 3);
    for preset in presets {
        let payload = emv::build_payload(&preset["fields"]).unwrap();
        let parsed = emv::parse_payload(&payload);
        assert_eq!(parsed["crcValid"], json!(true), "{}", preset["id"]);
        assert_eq!(
            parsed["errors"].as_array().unwrap().len(),
            0,
            "{}",
            preset["id"]
        );
        assert!(payload.len() <= 4296, "{}", preset["id"]);
    }
}
