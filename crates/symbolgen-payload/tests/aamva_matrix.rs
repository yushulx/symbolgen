//! AAMVA 71-jurisdiction x 3-version x 2-card-type matrix plus multi-subfile and
//! field-level error injection tests.

use serde_json::{json, Value};
use symbolgen_payload::aamva;

fn sample_fields(code: &str, country: &str, version: &str, card: &str) -> Value {
    json!({
        "jurisdiction": code,
        "version": version,
        "cardType": card,
        "lastName": "SAMPLE",
        "firstName": "TEST",
        "middleName": "Q",
        "licenseNumber": "D12345678",
        "birthDate": "19900102",
        "issueDate": "20200103",
        "expiryDate": "20300104",
        "sexCode": "F",
        "eyeColor": "BRO",
        "hairColor": "BRO",
        "height": "070 in",
        "weightLbs": "150 lb",
        "street": "1 TEST ST",
        "city": "TESTVILLE",
        "postal": "12345",
        "vehicleClass": "C",
        "restrictions": "NONE",
        "endorsements": "NONE",
        "country": country,
        "documentDiscriminator": "DD1234567890123456",
        "complianceType": "F",
        "cardRevisionDate": "01012020"
    })
}

#[test]
fn jurisdiction_version_card_type_matrix() {
    let jurisdictions = aamva::list_jurisdictions();
    let list = jurisdictions.as_array().unwrap();
    assert_eq!(list.len(), 71, "AAMVA jurisdiction table");

    let mut total = 0usize;
    for jur in list {
        let code = jur["code"].as_str().unwrap();
        let iin = jur["iin"].as_str().unwrap();
        let country = jur["country"].as_str().unwrap();
        for version in ["08", "09", "10"] {
            for card in ["DL", "ID"] {
                let fields = sample_fields(code, country, version, card);
                let raw = aamva::build(&fields)
                    .unwrap_or_else(|e| panic!("{code} v{version} {card}: {e}"));
                assert_eq!(&raw[..9], "@\n\u{1e}\rANSI ", "{code} header prefix");
                assert_eq!(&raw[9..15], iin, "{code} IIN");
                assert_eq!(&raw[15..17], version);
                assert_eq!(&raw[17..19], "01");
                assert_eq!(&raw[19..21], "01", "single subfile");
                let des = &raw[21..31];
                assert_eq!(&des[0..2], card);
                assert_eq!(&des[2..6], "0031", "offset = 21 header + 10 designator");
                let length: usize = des[6..10].parse().unwrap();
                let body = &raw[31..];
                assert_eq!(length, body.len(), "{code}: designator length");
                assert_eq!(&body[0..2], card);
                assert!(body.ends_with('\r'));

                let parsed = aamva::parse(&raw);
                assert_eq!(
                    parsed["ok"],
                    json!(true),
                    "{code} v{version} {card}: {}",
                    parsed["errors"]
                );
                assert_eq!(parsed["aamvaVersion"], json!(version));
                assert_eq!(parsed["subfileCount"], json!(1));
                assert_eq!(parsed["subfileTypes"], json!([card]));
                assert_eq!(parsed["cardType"], json!(card));
                assert_eq!(parsed["fields"]["lastName"], json!("SAMPLE"));
                assert_eq!(parsed["fields"]["jurisdictionCode"], json!(code));
                assert_eq!(parsed["fields"]["country"], json!(country));
                assert_eq!(parsed["fields"]["eyeColor"], json!("BRO"));
                total += 1;
            }
        }
    }
    assert_eq!(total, 71 * 3 * 2);
}

#[test]
fn multi_subfile_designators_are_consistent() {
    let fields = json!({
        "jurisdiction": "CA", "version": "10", "cardType": "DL",
        "lastName": "SAMPLE", "firstName": "TEST",
        "subfiles": [
            {"type": "ZV", "elements": [{"code": "ZVZ", "value": "ABC123"}]},
            {"type": "ZC", "elements": ["ZCAEXTRA"]}
        ]
    });
    let raw = aamva::build(&fields).unwrap();
    assert_eq!(&raw[19..21], "03");
    let header_len = 21 + 3 * 10;
    let mut expected_offset = header_len;
    let mut expected_kinds = vec!["DL", "ZV", "ZC"];
    for i in 0..3 {
        let des = &raw[21 + i * 10..21 + i * 10 + 10];
        assert_eq!(&des[0..2], expected_kinds.remove(0));
        let offset: usize = des[2..6].parse().unwrap();
        let length: usize = des[6..10].parse().unwrap();
        assert_eq!(offset, expected_offset, "subfile {i} offset");
        assert_eq!(&raw[offset..offset + 2], &des[0..2]);
        expected_offset += length;
    }
    assert_eq!(expected_offset, raw.len());

    let parsed = aamva::parse(&raw);
    assert_eq!(parsed["ok"], json!(true));
    assert_eq!(parsed["subfileCount"], json!(3));
    assert_eq!(parsed["subfileTypes"], json!(["DL", "ZV", "ZC"]));
    assert_eq!(parsed["fields"]["ZVZ"], json!("ABC123"));
    // Uppercase raw lines are parsed as DE codes.
    assert_eq!(parsed["fields"]["ZCA"], json!("EXTRA"));
}

#[test]
fn error_injection_kinds_are_reported_by_parse() {
    let base = sample_fields("CA", "USA", "10", "DL");

    let mut with_field = base.clone();
    with_field["injectErrors"] = json!([{"kind": "fieldValue", "code": "DCS", "value": "CHANGED"}]);
    let raw = aamva::build(&with_field).unwrap();
    let parsed = aamva::parse(&raw);
    assert_eq!(parsed["ok"], json!(true));
    assert_eq!(parsed["fields"]["lastName"], json!("CHANGED"));

    let mut with_drop = base.clone();
    with_drop["injectErrors"] = json!([{"kind": "dropField", "code": "DAD"}]);
    let raw = aamva::build(&with_drop).unwrap();
    let parsed = aamva::parse(&raw);
    assert_eq!(parsed["ok"], json!(true));
    assert!(parsed["fields"].get("middleName").is_none());

    let mut with_dup = base.clone();
    with_dup["injectErrors"] = json!([{"kind": "duplicateField", "code": "DCS"}]);
    let raw = aamva::build(&with_dup).unwrap();
    // Designators were recomputed after the rewrite, so the payload stays valid.
    let parsed = aamva::parse(&raw);
    assert_eq!(parsed["ok"], json!(true));
    let body = &raw[31..];
    assert_eq!(body.matches("DCSSAMPLE").count(), 2);

    let mut bad_offset = base.clone();
    bad_offset["injectErrors"] = json!([{"kind": "subfileOffsetDelta", "index": 0, "delta": 9999}]);
    let raw = aamva::build(&bad_offset).unwrap();
    let parsed = aamva::parse(&raw);
    assert_eq!(parsed["ok"], json!(false));
    assert!(parsed["errors"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e.as_str().unwrap_or("").contains("outside the payload")));

    let mut truncated = base.clone();
    truncated["injectErrors"] = json!([{"kind": "truncate", "chars": 10}]);
    let raw = aamva::build(&truncated).unwrap();
    let parsed = aamva::parse(&raw);
    assert_eq!(parsed["ok"], json!(false));

    let mut bad_term = base.clone();
    bad_term["injectErrors"] = json!([{"kind": "terminator", "character": "X"}]);
    let raw = aamva::build(&bad_term).unwrap();
    assert!(!raw.contains('\r'));
    let parsed = aamva::parse(&raw);
    assert_eq!(parsed["ok"], json!(false));
    assert!(parsed["errors"]
        .as_array()
        .map(|a| !a.is_empty())
        .unwrap_or(false));

    assert!(aamva::build(&json!({
        "jurisdiction": "CA", "injectErrors": [{"kind": "nope"}]
    }))
    .is_err());
}

#[test]
fn field_level_validation_offers_fixes() {
    let issues = aamva::validate_fields(&json!({
        "jurisdiction": "CA", "version": "10", "cardType": "DL",
        "lastName": "SAMPLE", "firstName": "TEST",
        "birthDate": "19900230", "eyeColor": "PURPLE", "sexCode": "Z",
        "vehicleClass": "CDL", "country": "MEX"
    }));
    let codes: Vec<String> = issues
        .iter()
        .filter_map(|i| i["code"].as_str().map(str::to_string))
        .collect();
    assert!(
        codes.contains(&"AAMVA_DATE_INVALID".to_string()),
        "{codes:?}"
    );
    assert!(codes.iter().any(|c| c.contains("EYE")), "{codes:?}");
    assert!(codes.iter().any(|c| c.contains("SEX")), "{codes:?}");
    assert!(codes.iter().any(|c| c.contains("COUNTRY")), "{codes:?}");
    assert!(issues
        .iter()
        .any(|i| i.get("fix").map(|f| !f.is_null()).unwrap_or(false)));
}

#[test]
fn build_rejects_unsupported_card_type_and_version() {
    assert!(aamva::build(&json!({"jurisdiction": "CA", "version": "11"})).is_err());
    assert!(aamva::build(&json!({"jurisdiction": "CA", "cardType": "ZZ"})).is_err());
    assert!(aamva::build(&json!({"jurisdiction": "ZZ"})).is_err());
}
