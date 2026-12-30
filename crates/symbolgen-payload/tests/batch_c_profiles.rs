//! Batch C payload profile tests: NDEF, HIBCC, ISBT 128, UIC 918.3 and
//! advanced GS1 Digital Link decomposition.

use serde_json::json;
use symbolgen_payload::{
    build_payload, expected_fields, gs1, hibcc, isbt128, list_profiles, ndef, parse_payload,
    uic9183, validate_payload, PROFILE_NAMES,
};

#[test]
fn profile_registry_lists_batch_c_profiles() {
    let profiles = list_profiles();
    let ids: Vec<String> = profiles
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap().to_string())
        .collect();
    for name in ["ndef", "hibcc", "isbt128", "uic9183"] {
        assert!(
            PROFILE_NAMES.contains(&name),
            "{name} missing from PROFILE_NAMES"
        );
        assert!(
            ids.contains(&name.to_string()),
            "{name} missing from list_profiles"
        );
    }
    assert_eq!(PROFILE_NAMES.len(), 12);
    let ndef_entry = profiles
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == "ndef")
        .unwrap();
    assert!(ndef_entry["symbologies"]
        .as_array()
        .unwrap()
        .iter()
        .any(|s| s == "qrcode"));
}

#[test]
fn ndef_uri_record_matches_known_wire_bytes() {
    let payload = build_payload(
        "ndef",
        &json!({"kind": "uri", "uri": "https://www.example.com"}),
    )
    .expect("build ndef uri");
    let parsed = ndef::parse_payload(&payload);
    assert_eq!(
        parsed["hex"], "d1010c55026578616d706c652e636f6d",
        "URI https://www.example.com must use prefix code 0x02"
    );
    assert_eq!(parsed["recordCount"], 1);
    assert_eq!(parsed["records"][0]["kind"], "uri");
    assert_eq!(parsed["records"][0]["uri"], "https://www.example.com");
    assert_eq!(parsed["size"], 16);
}

#[test]
fn ndef_text_and_multiple_records_roundtrip() {
    let payload = build_payload(
        "ndef",
        &json!({"kind": "text", "text": "Hello", "language": "en", "encoding": "hex"}),
    )
    .unwrap();
    assert_eq!(payload, "d101085482656e48656c6c6f");

    let message = json!({
        "records": [
            {"kind": "uri", "uri": "https://example.org/a"},
            {"kind": "text", "text": "Card", "language": "fr"},
            {"kind": "aar", "package": "com.example.app"},
            {"kind": "mime", "mimeType": "text/plain", "data": "hi"},
            {"kind": "external", "domainType": "example.com:type", "data": "payload"},
            {"kind": "smartposter", "uri": "https://example.org", "title": "Example", "language": "en"}
        ]
    });
    let payload = build_payload("ndef", &message).unwrap();
    let parsed = ndef::parse_payload(&payload);
    assert_eq!(parsed["recordCount"], 6);
    let records = parsed["records"].as_array().unwrap();
    assert_eq!(records[0]["uri"], "https://example.org/a");
    assert_eq!(records[1]["text"], "Card");
    assert_eq!(records[1]["language"], "fr");
    assert_eq!(records[2]["kind"], "aar");
    assert_eq!(records[2]["package"], "com.example.app");
    assert_eq!(records[3]["mimeType"], "text/plain");
    assert_eq!(records[3]["data"], "hi");
    assert_eq!(records[4]["domainType"], "example.com:type");
    assert_eq!(records[5]["kind"], "smartposter");
    assert_eq!(records[5]["uri"], "https://example.org");
    assert_eq!(records[5]["title"], "Example");
    assert_eq!(records[5]["language"], "en");

    // Auto-sniff a Base64 NDEF payload.
    let sniffed = parse_payload("auto", &payload);
    assert_eq!(sniffed["recordCount"], 6);
}

#[test]
fn ndef_validation_and_generic_api() {
    let invalid = validate_payload("ndef", &json!({"kind": "uri"}));
    assert_eq!(invalid["ok"], false);
    let valid = validate_payload("ndef", &json!({"kind": "uri", "uri": "tel:+12345"}));
    assert_eq!(valid["ok"], true);
    assert!(!valid["canonicalPayload"].as_str().unwrap().is_empty());
    let expected = expected_fields("ndef", &json!({"kind": "uri", "uri": "tel:+12345"}));
    assert_eq!(expected["recordCount"], 1);
    assert_eq!(expected["records"][0]["uri"], "tel:+12345");
}

#[test]
fn hibcc_matches_bwipp_golden_vectors() {
    // bwip-js 4.11.4: bcid=hibccode128 text=A123BJC5D6E71 -> *+A123BJC5D6E71G*
    let data = build_payload(
        "hibcc",
        &json!({"lic": "A123", "productNumber": "BJC5D6E71"}),
    )
    .unwrap();
    assert_eq!(data, "+A123BJC5D6E71G");
    assert_eq!(hibcc::check_char("A123BJC5D6E71").unwrap(), 'G');

    // bwip-js 4.11.4: bcid=hibccode128 text=A999XYZ -> *+A999XYZ8*
    let data = build_payload("hibcc", &json!({"lic": "A999", "pcn": "XYZ"})).unwrap();
    assert_eq!(data, "+A999XYZ8");
    assert_eq!(hibcc::check_char("A999XYZ").unwrap(), '8');

    let parsed = hibcc::parse(&data);
    assert_eq!(parsed["ok"], true);
    assert_eq!(parsed["lic"], "A999");
    assert_eq!(parsed["productNumber"], "XYZ");
    assert_eq!(parsed["checkCharacter"], "8");
    assert_eq!(parsed["checkValid"], true);

    // Provided check character must agree.
    let with_check = build_payload(
        "hibcc",
        &json!({"lic": "A999", "productNumber": "XYZ", "checkCharacter": "8"}),
    )
    .unwrap();
    assert_eq!(with_check, "+A999XYZ8");
    let bad_check = build_payload(
        "hibcc",
        &json!({"lic": "A999", "productNumber": "XYZ", "checkCharacter": "7"}),
    );
    assert!(bad_check.is_err());

    // Altered check digit is detected on parse.
    let tampered = hibcc::parse("+A999XYZ9");
    assert_eq!(tampered["ok"], false);
    assert_eq!(tampered["checkValid"], false);
    assert_eq!(tampered["expectedCheckCharacter"], "8");

    // Code 39 wrapper asterisks are tolerated.
    let wrapped = hibcc::parse("*+A999XYZ8*");
    assert_eq!(wrapped["ok"], true);
    assert_eq!(wrapped["lic"], "A999");

    let expected = expected_fields(
        "hibcc",
        &json!({"lic": "A123", "productNumber": "BJC5D6E71"}),
    );
    assert_eq!(expected["barcodeData"], "+A123BJC5D6E71G");
    assert_eq!(expected["lic"], "A123");
    assert_eq!(expected["productNumber"], "BJC5D6E71");
    assert_eq!(expected["checkCharacter"], "G");
}

#[test]
fn isbt128_roundtrip_and_check_value() {
    let fields = json!({
        "din": "A999923456789",
        "productCode": "E0331V1",
        "expiryDate": "271231",
        "collectionDate": "261215",
        "abo": "O",
        "rh": "+"
    });
    let payload = build_payload("isbt128", &fields).unwrap();
    assert!(
        payload.starts_with("=A999923456789>E0331V1}271231~261215\\O+"),
        "{payload}"
    );
    assert_eq!(
        payload.len(),
        "=A999923456789>E0331V1}271231~261215\\O+".len() + 4
    );
    let body = payload.rsplit_once('|').unwrap().0;
    let check = isbt128::check_value(body);
    assert_eq!(payload.rsplit_once('|').unwrap().1, format!("{check:03}"));

    let parsed = parse_payload("isbt128", &payload);
    assert_eq!(parsed["ok"], true);
    assert_eq!(parsed["fields"]["din"], "A999923456789");
    assert_eq!(parsed["fields"]["productCode"], "E0331V1");
    assert_eq!(parsed["fields"]["expiryDate"], "271231");
    assert_eq!(parsed["fields"]["collectionDate"], "261215");
    assert_eq!(parsed["fields"]["abo"], "O");
    assert_eq!(parsed["fields"]["rh"], "+");
    assert_eq!(parsed["checkValid"], true);

    // Auto-sniff an explicit profile payload.
    let auto = parse_payload("auto", &payload);
    assert_eq!(auto["profile"], "isbt128");
    assert_eq!(auto["checkValid"], true);

    // ABO "AB" splits into two letters before Rh.
    let ab = build_payload(
        "isbt128",
        &json!({"din": "A999923456789", "productCode": "E0331V1", "expiryDate": "271231", "abo": "AB", "rh": "-"}),
    )
    .unwrap();
    let parsed_ab = isbt128::parse(&ab);
    assert_eq!(parsed_ab["fields"]["abo"], "AB");
    assert_eq!(parsed_ab["fields"]["rh"], "-");

    // Wrong check suffix is flagged.
    let mut bad = payload.clone();
    bad.pop();
    bad.push(if payload.ends_with('0') { '1' } else { '0' });
    let bad_parsed = isbt128::parse(&bad);
    assert_eq!(bad_parsed["ok"], false);
    assert_eq!(bad_parsed["checkValid"], false);
}

#[test]
fn uic9183_build_parse_layout_and_records() {
    let fields = json!({
        "companyCode": "0080",
        "ticketKey": "SYMBOLGEN00000000001",
        "editionTime": "311220261200",
        "international": true,
        "editionLanguage": "de",
        "secondLanguage": "en",
        "layout": {
            "standard": "RCT2",
            "fields": [
                {"line": 3, "column": 2, "height": 1, "width": 20, "format": 0, "text": "Zürich HB"},
                {"line": 5, "column": 2, "height": 1, "width": 20, "format": 1, "text": "ICE 123"}
            ]
        },
        "extraRecords": [
            {"id": "0080VU", "version": "01", "data": "VDVKA-DATA"}
        ]
    });
    let payload = build_payload("uic9183", &fields).unwrap();
    assert!(
        payload.starts_with("U_HEAD0100530080"),
        "header prefix: {payload}"
    );
    assert_eq!(&payload[0..6], "U_HEAD");
    let parsed = parse_payload("uic9183", &payload);
    assert_eq!(parsed["ok"], true);
    assert_eq!(parsed["recordCount"], 3);
    let header = &parsed["header"];
    assert_eq!(header["companyCode"], "0080");
    assert_eq!(header["ticketKey"], "SYMBOLGEN00000000001");
    assert_eq!(header["editionTime"], "311220261200");
    assert_eq!(header["editionDateTime"], "2026-12-31T12:00");
    assert_eq!(header["flags"], 1);
    assert_eq!(header["international"], true);
    assert_eq!(header["editionLanguage"], "de");
    assert_eq!(header["secondLanguage"], "en");
    assert_eq!(header["length"], 53);

    let layout = &parsed["layout"];
    assert_eq!(layout["layoutStandard"], "RCT2");
    assert_eq!(layout["fieldCount"], 2);
    assert_eq!(layout["fields"][0]["text"], "Zürich HB");
    assert_eq!(layout["fields"][0]["line"], 3);
    assert_eq!(layout["fields"][1]["format"], 1);
    let field0_len = "Zürich HB".len(); // 9 chars, 10 UTF-8 bytes (ü = 2 bytes)
    assert_eq!(field0_len, 10);
    assert_eq!(
        layout["length"].as_u64().unwrap(),
        (12 + 4 + 4 + (13 + 10) + (13 + 7)) as u64
    );

    let records = parsed["records"].as_array().unwrap();
    assert_eq!(records[2]["id"], "0080VU");
    assert_eq!(records[2]["kind"], "other");
    assert_eq!(records[2]["data"], "VDVKA-DATA");

    // Auto sniff.
    let auto = parse_payload("auto", &payload);
    assert_eq!(auto["profile"], "uic9183");
    assert_eq!(auto["ok"], true);
    assert!(uic9183::looks_like(&payload));

    let expected = expected_fields("uic9183", &fields);
    assert_eq!(expected["companyCode"], "0080");
    assert_eq!(expected["layoutFields"][0]["text"], "Zürich HB");

    // International tickets must use RCT2.
    let mut bad_layout = fields.clone();
    bad_layout["layout"]["standard"] = json!("RCT1");
    let bad_payload = build_payload("uic9183", &bad_layout).unwrap();
    let bad_parsed = uic9183::parse(&bad_payload);
    assert_eq!(bad_parsed["ok"], false);
    assert!(bad_parsed["errors"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e.as_str().unwrap_or("").contains("RCT2")));

    // Truncated record is rejected.
    let truncated = uic9183::parse(&payload[..payload.len() - 5]);
    assert_eq!(truncated["ok"], false);
}

#[test]
fn uic9183_validation_errors_and_detached_signature() {
    let missing = validate_payload("uic9183", &json!({"editionTime": "311220261200"}));
    assert_eq!(missing["ok"], false);
    assert!(!missing["issues"].as_array().unwrap().is_empty());

    let bad_time = build_payload(
        "uic9183",
        &json!({
            "ticketKey": "K1",
            "editionTime": "999999999999",
            "layoutFields": [{"line": 0, "column": 0, "text": "x"}]
        }),
    );
    assert!(bad_time.is_err());

    let line_out_of_range = build_payload(
        "uic9183",
        &json!({
            "ticketKey": "K1",
            "editionTime": "010120261000",
            "layoutFields": [{"line": 15, "column": 0, "text": "x"}]
        }),
    );
    assert!(line_out_of_range.is_err());

    let payload = build_payload(
        "uic9183",
        &json!({
            "ticketKey": "K1",
            "editionTime": "010120261000",
            "layoutFields": [{"line": 0, "column": 0, "text": "Sample"}]
        }),
    )
    .unwrap();
    assert!(payload.starts_with("U_HEAD0100530080"), "{payload}");
    let parsed = uic9183::parse(&payload);
    assert_eq!(parsed["header"]["editionLanguage"], "en");
    assert_eq!(parsed["header"]["secondLanguage"], "");
    assert_eq!(parsed["layout"]["fields"][0]["height"], 1);

    use p256::ecdsa::SigningKey;
    let key = [7u8; 32];
    let signature = uic9183::sign_payload(&payload, Some(&key)).unwrap();
    let signing = SigningKey::from_slice(&key).unwrap();
    let public_bytes = signing
        .verifying_key()
        .to_sec1_point(false)
        .as_bytes()
        .to_vec();
    assert!(uic9183::verify_payload(&payload, &signature, &public_bytes));
    assert!(!uic9183::verify_payload(
        &(payload.clone() + "X"),
        &signature,
        &public_bytes
    ));
}

#[test]
fn gs1_digital_link_advanced_decomposition() {
    let uri = "https://id.gs1.org/01/09506000134352/10/LOT-1/21/SER%2F1?linkType=gs1:pip&17=261231&extra=abc";
    let parsed = gs1::parse(uri);
    assert_eq!(parsed["inputKind"], "digitalLink");
    let dl = &parsed["digitalLink"];
    assert_eq!(dl["baseUrl"], "https://id.gs1.org");
    assert_eq!(dl["primaryKey"]["ai"], "01");
    assert_eq!(dl["primaryKey"]["value"], "09506000134352");
    let qualifiers = dl["qualifiers"].as_array().unwrap();
    assert_eq!(qualifiers.len(), 2);
    assert_eq!(qualifiers[0]["ai"], "10");
    assert_eq!(qualifiers[0]["value"], "LOT-1");
    assert_eq!(qualifiers[1]["ai"], "21");
    assert_eq!(qualifiers[1]["value"], "SER/1");
    assert_eq!(dl["queryElements"][0]["ai"], "17");
    assert_eq!(dl["queryElements"][0]["value"], "261231");
    assert_eq!(dl["linkType"], "gs1:pip");
    let attributes = dl["attributes"].as_array().unwrap();
    assert!(attributes
        .iter()
        .any(|a| a["key"] == "linkType" && a["value"] == "gs1:pip"));
    assert!(attributes
        .iter()
        .any(|a| a["key"] == "extra" && a["value"] == "abc"));
    assert_eq!(dl["hasQualifiers"], true);
    assert_eq!(dl["unknown"].as_array().unwrap().len(), 0);

    // Element string input has no digitalLink decomposition.
    let elements = gs1::parse("(01)09506000134352(10)LOT-1");
    assert_eq!(elements["inputKind"], "elementString");
    assert!(elements["digitalLink"].is_null());

    let standalone = gs1::parse_digital_link_uri("https://example.com/01/09506000134352/orphan");
    assert_eq!(standalone["unknown"].as_array().unwrap().len(), 1);
}
