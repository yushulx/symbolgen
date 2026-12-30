//! Port of the CodePool tax-stamp model test suite (82 assertions/tests in the
//! JavaScript oracle). The four canvas-scene geometry tests of the JS file are
//! covered by `symbolgen-synth`'s tax-stamp scene tests; the two repository
//! housekeeping checks are JavaScript-repo specific.

use serde_json::{json, Value};
use symbolgen_payload::{gs1, taxstamp};

fn values(profile_id: &str, overrides: Value) -> Value {
    let mut base = taxstamp::defaults(profile_id);
    if let (Some(b), Some(o)) = (base.as_object_mut(), overrides.as_object()) {
        for (k, v) in o {
            b.insert(k.clone(), v.clone());
        }
    }
    base
}

fn profile(profile_id: &str) -> Value {
    taxstamp::profiles()
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == profile_id)
        .cloned()
        .unwrap_or_else(|| panic!("missing profile {profile_id}"))
}

fn encode_ok(profile_id: &str, overrides: Value, symbology: Option<&str>) -> Value {
    let default_sym = taxstamp::default_symbology_id(profile_id).unwrap();
    let sym = symbology.unwrap_or(&default_sym);
    let result = taxstamp::encode(profile_id, &values(profile_id, overrides), sym, &json!({}));
    assert_eq!(
        result["ok"],
        json!(true),
        "encode failed: {}",
        result["errors"]
    );
    result
}

fn parse(raw: &str, options: Value) -> Value {
    taxstamp::parse(raw, &options)
}

fn has(list: &Value, needle: &str) -> bool {
    list.as_array()
        .map(|a| {
            a.iter()
                .any(|v| v.as_str().map(|s| s.contains(needle)).unwrap_or(false))
        })
        .unwrap_or(false)
}

fn lc(value: &Value) -> String {
    value.as_str().unwrap_or("").to_lowercase()
}

/* ------------------------------------------------------------------ *
 * Generic Synthetic Tax Stamp
 * ------------------------------------------------------------------ */

#[test]
fn synthetic_encode_produces_documented_ts1_shape() {
    let built = encode_ok("synthetic", json!({}), None);
    let payload = built["payload"].as_str().unwrap();
    assert!(payload.starts_with("TS1|"));
    assert!(payload.contains("|ISS=TEST-01|"));
    assert!(payload.contains("|SER=0000000001|"));
    assert!(!payload.contains(taxstamp::FNC1));
}

#[test]
fn synthetic_round_trip_preserves_every_field() {
    let input = values("synthetic", json!({}));
    let built = encode_ok("synthetic", json!({}), None);
    let parsed = parse(built["payload"].as_str().unwrap(), json!({}));
    assert_eq!(parsed["profile"], json!("synthetic"));
    assert_eq!(parsed["parseStatus"], json!("success"));
    assert_eq!(parsed["validationErrors"], json!([]));
    assert_eq!(parsed["authenticationStatus"], json!("not_verified"));
    assert_eq!(parsed["synthetic"], json!(true));
    for spec in profile("synthetic")["fields"].as_array().unwrap() {
        let id = spec["id"].as_str().unwrap();
        assert_eq!(parsed["values"][id], input[id], "field {id}");
    }
}

#[test]
fn synthetic_empty_optional_fields_are_omitted() {
    let built = encode_ok(
        "synthetic",
        json!({"TIME": "", "MFR": "", "NAME": ""}),
        None,
    );
    let payload = built["payload"].as_str().unwrap();
    assert!(!payload.contains("TIME="));
    assert!(!payload.contains("MFR="));
    let parsed = parse(payload, json!({}));
    assert_eq!(parsed["validationErrors"], json!([]));
}

#[test]
fn synthetic_custom_fields_survive_round_trip() {
    let built = encode_ok("synthetic", json!({"X-LINE": "07", "X-SHIFT": "B"}), None);
    let parsed = parse(built["payload"].as_str().unwrap(), json!({}));
    assert_eq!(parsed["values"]["X-LINE"], json!("07"));
    assert_eq!(parsed["values"]["X-SHIFT"], json!("B"));
    assert_eq!(parsed["validationErrors"], json!([]));
}

#[test]
fn synthetic_unknown_key_preserved_and_flagged() {
    let parsed = parse("TS1|ISS=TEST-01|SER=0001|ZZZ=keepme", json!({}));
    assert_eq!(parsed["unknown"]["ZZZ"], json!("keepme"));
    assert!(has(&parsed["warnings"], "Unrecognised key ZZZ"));
    assert_eq!(parsed["values"]["ISS"], json!("TEST-01"));
}

#[test]
fn synthetic_duplicate_key_is_an_error() {
    let parsed = parse("TS1|ISS=TEST-01|SER=0001|SER=0002", json!({}));
    assert!(has(&parsed["validationErrors"], "more than once"));
}

#[test]
fn synthetic_missing_required_field_is_an_error() {
    let parsed = parse("TS1|ISS=TEST-01|CAT=TOBACCO", json!({}));
    assert!(parsed["validationErrors"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| {
            let s = lc(e);
            s.contains("serial number") && s.contains("missing")
        }));
    assert_eq!(parsed["parseStatus"], json!("partial"));
}

#[test]
fn synthetic_malformed_segment_is_reported() {
    let parsed = parse("TS1|ISS=TEST-01|SER=0001|BROKEN", json!({}));
    assert!(has(&parsed["validationErrors"], "not KEY=VALUE"));
}

#[test]
fn synthetic_issuer_must_be_designated_test_code() {
    let bad = taxstamp::encode(
        "synthetic",
        &values("synthetic", json!({"ISS": "KE-RA-01"})),
        "datamatrix",
        &json!({}),
    );
    assert_eq!(bad["ok"], json!(false));
    assert!(lc(&bad["errors"]["ISS"]).contains("must start with test"));
}

#[test]
fn synthetic_delimiters_rejected_inside_values() {
    let bad = taxstamp::encode(
        "synthetic",
        &values("synthetic", json!({"NAME": "a|b"})),
        "datamatrix",
        &json!({}),
    );
    assert_eq!(bad["ok"], json!(false));
    assert!(bad["errors"]["NAME"].is_string());
    let bad2 = taxstamp::encode(
        "synthetic",
        &values("synthetic", json!({"NAME": "a=b"})),
        "datamatrix",
        &json!({}),
    );
    assert_eq!(bad2["ok"], json!(false));
}

#[test]
fn synthetic_field_length_limits_enforced() {
    let bad = taxstamp::encode(
        "synthetic",
        &values("synthetic", json!({"SER": "A".repeat(33)})),
        "datamatrix",
        &json!({}),
    );
    assert_eq!(bad["ok"], json!(false));
    assert!(bad["errors"]["SER"]
        .as_str()
        .unwrap()
        .contains("At most 32"));
}

#[test]
fn synthetic_date_and_time_formats_validated() {
    let check = |key: &str, val: &str| {
        taxstamp::encode(
            "synthetic",
            &values("synthetic", json!({key: val})),
            "datamatrix",
            &json!({}),
        )["ok"]
            .clone()
    };
    assert_eq!(check("DATE", "2026-02-30"), json!(false));
    assert_eq!(check("DATE", "03/12/2026"), json!(false));
    assert_eq!(check("TIME", "24:00"), json!(false));
    assert_eq!(check("TIME", "9:00"), json!(false));
    assert_eq!(check("TIME", "23:59"), json!(true));
}

#[test]
fn synthetic_category_is_an_enum() {
    let bad = taxstamp::encode(
        "synthetic",
        &values("synthetic", json!({"CAT": "VAPE"})),
        "datamatrix",
        &json!({}),
    );
    assert_eq!(bad["ok"], json!(false));
    assert!(bad["errors"]["CAT"]
        .as_str()
        .unwrap()
        .contains("Pick one of"));
}

/* ------------------------------------------------------------------ *
 * GS1 serialization
 * ------------------------------------------------------------------ */

#[test]
fn gs1_designated_test_gtin_has_correct_check_digit() {
    let gtin = taxstamp::gtin14_from_base(taxstamp::TEST_GTIN_BASE);
    assert_eq!(gtin.chars().count(), 14);
    assert!(gs1::gtin_valid(&gtin));
}

#[test]
fn gs1_fnc1_only_after_non_final_variable_element() {
    let built = encode_ok("gs1", json!({}), None);
    let payload = built["payload"].as_str().unwrap();
    let parts: Vec<&str> = payload.split(taxstamp::FNC1).collect();
    assert_eq!(
        parts.len(),
        2,
        "lot (AI 10) is the only non-final variable element"
    );
    assert!(parts[0].ends_with("10L2601A"));
    assert_eq!(parts[1], "21S00000001");
    assert!(!payload.ends_with(taxstamp::FNC1));
}

#[test]
fn gs1_final_variable_needs_no_terminator() {
    let built = encode_ok("gs1", json!({"lot": ""}), None);
    assert!(!built["payload"].as_str().unwrap().contains(taxstamp::FNC1));
}

#[test]
fn gs1_round_trip_preserves_application_identifiers() {
    let built = encode_ok("gs1", json!({}), None);
    let parsed = parse(
        built["payload"].as_str().unwrap(),
        json!({"format": "GS1 DataMatrix"}),
    );
    assert_eq!(parsed["profile"], json!("gs1"));
    assert_eq!(parsed["validationErrors"], json!([]));
    assert_eq!(
        parsed["values"]["AI01"],
        json!(taxstamp::gtin14_from_base(taxstamp::TEST_GTIN_BASE))
    );
    assert_eq!(parsed["values"]["AI21"], json!("S00000001"));
    assert_eq!(parsed["values"]["AI10"], json!("L2601A"));
    assert_eq!(parsed["hri"], built["hri"]);
}

#[test]
fn gs1_encoder_text_is_bracketed_hri() {
    let built = encode_ok("gs1", json!({}), None);
    assert_eq!(built["encoder"]["text"], built["hri"]);
    let text = built["encoder"]["text"].as_str().unwrap();
    assert!(text.starts_with("(01)"));
    let digits: String = text.chars().skip(4).take(14).collect();
    assert!(digits.chars().all(|c| c.is_ascii_digit()));
    assert_eq!(built["encoder"]["symbology"], json!("gs1datamatrix"));
}

#[test]
fn gs1_wrong_gtin_check_digit_rejected_at_encode() {
    let bad = taxstamp::encode(
        "gs1",
        &values("gs1", json!({"gtin": "09506000134351"})),
        "gs1datamatrix",
        &json!({}),
    );
    assert_eq!(bad["ok"], json!(false));
    assert!(bad["errors"]["gtin"]
        .as_str()
        .unwrap()
        .contains("Check digit"));
}

#[test]
fn gs1_wrong_gtin_check_digit_reported_at_parse() {
    let parsed = parse("0109506000134351", json!({"format": "GS1 DataMatrix"}));
    assert!(has(&parsed["validationErrors"], "AI 01"));
}

#[test]
fn gs1_ai00_and_ai01_cannot_coexist() {
    let bad = taxstamp::encode(
        "gs1",
        &values("gs1", json!({"sscc": "109506000000000017"})),
        "gs1-128",
        &json!({}),
    );
    assert_eq!(bad["ok"], json!(false));
    assert!(bad["errors"]["sscc"]
        .as_str()
        .unwrap()
        .contains("does not allow AI 00 and AI 01"));
}

#[test]
fn gs1_sscc_only_logistic_unit_round_trip() {
    let sscc = taxstamp::sscc18_from_base("10950600000000001");
    let built = encode_ok(
        "gs1",
        json!({
            "gtin": "", "sscc": sscc, "serial": "", "lot": "",
            "productionDate": "", "expiryDate": ""
        }),
        Some("gs1-128"),
    );
    assert_eq!(built["payload"], json!(format!("00{sscc}")));
    let parsed = parse(
        built["payload"].as_str().unwrap(),
        json!({"format": "GS1-128"}),
    );
    assert_eq!(parsed["validationErrors"], json!([]));
    assert_eq!(parsed["values"]["AI00"], json!(sscc));
}

#[test]
fn gs1_ai235_and_ai91_round_trip() {
    let built = encode_ok(
        "gs1",
        json!({"tpc": "TPC12345678", "internal": "LINE-07"}),
        None,
    );
    let parsed = parse(built["payload"].as_str().unwrap(), json!({}));
    assert_eq!(parsed["validationErrors"], json!([]));
    assert_eq!(parsed["values"]["AI235"], json!("TPC12345678"));
    assert_eq!(parsed["values"]["AI91"], json!("LINE-07"));
}

#[test]
fn gs1_dates_encode_as_yymmdd_and_parse_back_to_iso() {
    let built = encode_ok(
        "gs1",
        json!({"productionDate": "2026-03-07", "expiryDate": "2028-11-30"}),
        None,
    );
    let payload = built["payload"].as_str().unwrap();
    assert!(payload.contains("11260307"));
    assert!(payload.contains("17281130"));
    let parsed = parse(payload, json!({}));
    let production = parsed["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == "AI11")
        .unwrap();
    assert_eq!(production["display"], json!("2026-03-07"));
}

#[test]
fn gs1_truncated_fixed_length_element_is_an_error() {
    let parsed = parse("010950600013435", json!({}));
    assert!(!parsed["validationErrors"].as_array().unwrap().is_empty());
}

#[test]
fn gs1_unrecognised_ai_reported() {
    let parsed = parse("9999999999", json!({}));
    let errors = parsed["validationErrors"]
        .as_array()
        .map(|a| a.len())
        .unwrap_or(0);
    let warnings = parsed["warnings"].as_array().map(|a| a.len()).unwrap_or(0);
    assert!(errors + warnings > 0);
}

#[test]
fn gs1_gs_and_c1_separator_forms_normalised() {
    let a = parse("010950600013435210L2601A{GS}21S1", json!({}));
    let raw = format!("010950600013435210L2601A{}21S1", taxstamp::FNC1);
    let b = parse(&raw, json!({}));
    assert_eq!(a["values"]["AI21"], json!("S1"));
    assert_eq!(b["values"]["AI21"], json!("S1"));
}

/* ------------------------------------------------------------------ *
 * GS1 Digital Link
 * ------------------------------------------------------------------ */

#[test]
fn gs1dl_qualifiers_in_path_attributes_in_query() {
    let built = encode_ok("gs1dl", json!({"expiryDate": "2028-11-30"}), None);
    let payload = built["payload"].as_str().unwrap();
    assert!(payload.contains("/10/L2601A"));
    assert!(payload.contains("/21/S00000001"));
    assert!(payload.find("/10/").unwrap() < payload.find("/21/").unwrap());
    assert!(payload.contains("?17=281130"));
}

#[test]
fn gs1dl_ai235_cannot_combine_with_lot_serial() {
    let bad = taxstamp::encode(
        "gs1dl",
        &values("gs1dl", json!({"tpc": "TPC00000001"})),
        "gs1dlqrcode",
        &json!({}),
    );
    assert_eq!(bad["ok"], json!(false));
    assert!(bad["errors"]["tpc"]
        .as_str()
        .unwrap()
        .contains("cannot be combined"));
    let ok = encode_ok(
        "gs1dl",
        json!({"tpc": "TPC00000001", "lot": "", "serial": ""}),
        None,
    );
    assert!(ok["payload"]
        .as_str()
        .unwrap()
        .ends_with("/235/TPC00000001"));
}

#[test]
fn gs1dl_out_of_order_qualifier_chain_reported() {
    let parsed = parse(
        "https://id.gs1.org/01/09506000134352/21/S1/10/L1",
        json!({}),
    );
    assert!(has(&parsed["warnings"], "key-qualifier sequence"));
}

#[test]
fn gs1dl_round_trip_preserves_keys() {
    let built = encode_ok("gs1dl", json!({"expiryDate": "2028-11-30"}), None);
    let parsed = parse(built["payload"].as_str().unwrap(), json!({}));
    assert_eq!(parsed["profile"], json!("gs1dl"));
    assert_eq!(parsed["validationErrors"], json!([]));
    assert_eq!(
        parsed["values"]["AI01"],
        json!(taxstamp::gtin14_from_base(taxstamp::TEST_GTIN_BASE))
    );
    assert_eq!(parsed["values"]["AI21"], json!("S00000001"));
    assert_eq!(parsed["values"]["AI17"], json!("281130"));
}

#[test]
fn gs1dl_default_host_matches_reused_renderer() {
    let built = encode_ok("gs1dl", json!({}), None);
    let input = values("gs1dl", json!({}));
    let link = taxstamp::gs1_to_digital_link(&[
        ("01", input["gtin"].as_str().unwrap()),
        ("10", input["lot"].as_str().unwrap()),
        ("21", input["serial"].as_str().unwrap()),
    ]);
    assert_eq!(built["payload"], json!(link.unwrap()));
}

#[test]
fn gs1dl_custom_resolver_host_honoured() {
    let built = encode_ok("gs1dl", json!({"host": "https://example.test/"}), None);
    assert!(built["payload"]
        .as_str()
        .unwrap()
        .starts_with("https://example.test/01/"));
}

#[test]
fn gs1dl_non_ai_query_attributes_preserved() {
    let parsed = parse(
        "https://id.gs1.org/01/09506000134352?linkType=gs1:pip",
        json!({}),
    );
    assert_eq!(parsed["profile"], json!("gs1dl"));
    assert_eq!(parsed["unknown"]["linkType"], json!("gs1:pip"));
}

#[test]
fn gs1dl_uri_without_primary_key_not_digital_link() {
    assert!(!taxstamp::is_digital_link(
        "https://example.com/products/123"
    ));
    let parsed = parse("https://example.com/products/123", json!({}));
    assert_ne!(parsed["profile"], json!("gs1dl"));
}

#[test]
fn gs1dl_misplaced_path_qualifier_in_query_flagged() {
    let parsed = parse("https://id.gs1.org/01/09506000134352?10=L2601A", json!({}));
    assert!(has(&parsed["warnings"], "path qualifier"));
}

#[test]
fn gs1dl_percent_encoded_values_decode() {
    let parsed = parse(
        "https://id.gs1.org/01/09506000134352/21/A%2FB%20C",
        json!({}),
    );
    assert_eq!(parsed["values"]["AI21"], json!("A/B C"));
}

/* ------------------------------------------------------------------ *
 * EU tobacco educational profiles
 * ------------------------------------------------------------------ */

#[test]
fn eu_unit_payload_is_issuer_serial_product_timestamp() {
    let built = encode_ok(
        "eu-unit",
        json!({
            "issuerCode": "TESTEU", "serial": "TST000001", "productCode": "42Gf",
            "stampDate": "2026-03-07", "stampHour": "14"
        }),
        None,
    );
    assert_eq!(built["payload"], json!("TESTEUTST00000142Gf26030714"));
    assert_eq!(built["payload"].as_str().unwrap().chars().count(), 27);
    assert!(taxstamp::is_alnum(built["payload"].as_str().unwrap()));
}

#[test]
fn eu_unit_round_trip_with_declared_widths() {
    let built = encode_ok(
        "eu-unit",
        json!({
            "issuerCode": "TESTEU", "serial": "TST000001", "productCode": "42Gf",
            "stampDate": "2026-03-07", "stampHour": "14"
        }),
        None,
    );
    let parsed = parse(
        built["payload"].as_str().unwrap(),
        json!({"profileId": "eu-unit", "issuerCodeLength": 6, "productCodeLength": 4}),
    );
    assert_eq!(parsed["validationErrors"], json!([]));
    assert_eq!(parsed["values"]["issuerCode"], json!("TESTEU"));
    assert_eq!(parsed["values"]["serial"], json!("TST000001"));
    assert_eq!(parsed["values"]["productCode"], json!("42Gf"));
    assert_eq!(parsed["values"]["timestamp"], json!("26030714"));
    assert_eq!(parsed["synthetic"], json!(true));
}

#[test]
fn eu_unit_fifty_character_cap_enforced() {
    let bad = taxstamp::encode(
        "eu-unit",
        &values("eu-unit", json!({"serial": "A".repeat(40)})),
        "datamatrix",
        &json!({}),
    );
    assert_eq!(bad["ok"], json!(false));
    assert!(bad["errors"]["serial"]
        .as_str()
        .unwrap()
        .contains("at most 50"));
}

#[test]
fn eu_unit_non_alphanumeric_input_rejected() {
    let bad = taxstamp::encode(
        "eu-unit",
        &values("eu-unit", json!({"serial": "TST-0001"})),
        "datamatrix",
        &json!({}),
    );
    assert_eq!(bad["ok"], json!(false));
    assert!(bad["errors"]["serial"].is_string());
}

#[test]
fn eu_unit_invalid_trailing_timestamp_reported() {
    let parsed = parse(
        "TESTEUTST00000142Gf26130714",
        json!({"profileId": "eu-unit"}),
    );
    assert!(has(&parsed["validationErrors"], "YYMMDDhh"));
}

#[test]
fn eu_unit_february_30_is_not_valid_timestamp() {
    assert!(taxstamp::read_yymmddhh("26023014").is_none());
    assert!(taxstamp::read_yymmddhh("26022914").is_none());
    assert!(
        taxstamp::read_yymmddhh("28022914").is_some(),
        "2028 is a leap year"
    );
    assert!(
        taxstamp::read_yymmddhh("26120324").is_none(),
        "hour 24 is out of range"
    );
    assert!(taxstamp::read_yymmddhh("26120323").is_some());
}

#[test]
fn eu_unit_unknown_layout_leaves_middle_block_opaque() {
    let parsed = parse(
        "TESTEUTST00000142Gf26030714",
        json!({"profileId": "eu-unit", "issuerCodeLength": 6, "productCodeLength": 20}),
    );
    assert!(parsed["fields"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| { f["id"] == "middleBlock" && f["status"] == "opaque" }));
    assert!(has(&parsed["warnings"], "Could not split the middle block"));
    assert_eq!(parsed["validationErrors"], json!([]));
}

#[test]
fn eu_unit_level_ambiguity_disclosed() {
    let parsed = parse("TESTEUTST00000142Gf26030714", json!({}));
    assert!(has(
        &parsed["warnings"],
        "also fits the aggregated-level structure"
    ));
    assert!(parsed["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["id"] == "eu-aggregated"));
}

#[test]
fn eu_aggregated_facility_code_and_hundred_cap() {
    let built = encode_ok(
        "eu-aggregated",
        json!({
            "issuerCode": "TESTEU", "serial": "TST000001", "facilityCode": "TESTEU001",
            "stampDate": "2026-03-07", "stampHour": "14"
        }),
        None,
    );
    assert_eq!(built["payload"], json!("TESTEUTST000001TESTEU00126030714"));
    let parsed = parse(
        built["payload"].as_str().unwrap(),
        json!({"profileId": "eu-aggregated", "issuerCodeLength": 6, "facilityCodeLength": 9}),
    );
    assert_eq!(parsed["validationErrors"], json!([]));
    assert_eq!(parsed["values"]["facilityCode"], json!("TESTEU001"));
    let too_long = taxstamp::encode(
        "eu-aggregated",
        &values("eu-aggregated", json!({"serial": "A".repeat(90)})),
        "code128",
        &json!({}),
    );
    assert_eq!(too_long["ok"], json!(false));
    assert!(too_long["errors"]["serial"]
        .as_str()
        .unwrap()
        .contains("at most 100"));
}

#[test]
fn eu_aggregated_code128_offered_dotcode_not() {
    let agg = profile("eu-aggregated");
    let agg_syms: Vec<&str> = agg["symbologies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(agg_syms.contains(&"code128"));
    assert!(!agg_syms.contains(&"dotcode"));
    let unit = profile("eu-unit");
    let unit_syms: Vec<&str> = unit["symbologies"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert!(unit_syms.contains(&"dotcode"));
    assert!(!unit_syms.contains(&"code128"));
}

/* ------------------------------------------------------------------ *
 * Documented ID issuer layouts
 * ------------------------------------------------------------------ */

#[test]
fn ie_qcswsc_published_unit_example_parses() {
    let parsed = parse("QCSWSC1T6hj8Ku642Gf19032710", json!({}));
    assert_eq!(parsed["profile"], json!("ie-qcswsc"));
    assert_eq!(parsed["validationErrors"], json!([]));
    assert_eq!(parsed["values"]["issuerCode"], json!("QCSWSC"));
    assert_eq!(parsed["values"]["serial"], json!("1T6hj8Ku6"));
    assert_eq!(parsed["values"]["productCode"], json!("42Gf"));
    assert_eq!(parsed["values"]["timestamp"], json!("19032710"));
}

#[test]
fn ie_qcswsc_aggregated_example_parses() {
    let parsed = parse("QCSWSC2kd75LD13fd2019032710", json!({}));
    assert_eq!(parsed["profile"], json!("ie-qcswsc"));
    assert_eq!(parsed["values"]["identifierType"], json!("2"));
    assert_eq!(parsed["values"]["facilityCode"], json!("fd20"));
}

#[test]
fn ie_qcswsc_wrong_length_rejected() {
    let parsed = parse(
        "QCSWSC1T6hj8Ku642Gf1903271",
        json!({"profileId": "ie-qcswsc"}),
    );
    assert!(!parsed["validationErrors"].as_array().unwrap().is_empty());
}

#[test]
fn allexis_published_encoded_unit_example_parses() {
    let parsed = parse("5RQCALLU:1rg5ryJoy00AY19032710", json!({}));
    assert_eq!(parsed["profile"], json!("allexis-qcall"));
    assert_eq!(parsed["validationErrors"], json!([]));
    assert_eq!(parsed["values"]["serial"], json!("1rg5ryJoy"));
    assert_eq!(parsed["values"]["productCode"], json!("00AY"));
    assert_eq!(parsed["values"]["timestamp"], json!("19032710"));
}

#[test]
fn allexis_bare_issuer_parses_both_levels() {
    let unit = parse("QCALL1rg5ryJoy00AY19032710", json!({}));
    assert_eq!(unit["profile"], json!("allexis-qcall"));
    assert_eq!(unit["values"]["level"], json!("unit"));
    let agg = parse("QCALL1anbJLPWPQCALLa00619032710", json!({}));
    assert_eq!(agg["profile"], json!("allexis-qcall"));
    assert_eq!(agg["values"]["level"], json!("aggregated"));
    assert_eq!(agg["values"]["facilityCode"], json!("QCALLa006"));
}

#[test]
fn allexis_ambiguous_bare_length_refused() {
    let parsed = parse(
        "QCALL1rg5ryJoy00AY1903271",
        json!({"profileId": "allexis-qcall"}),
    );
    assert!(!parsed["validationErrors"].as_array().unwrap().is_empty());
}

#[test]
fn issuer_profiles_are_parsing_only() {
    for id in ["ie-qcswsc", "allexis-qcall"] {
        assert_eq!(profile(id)["generator"], json!(false));
        let built = taxstamp::encode(id, &json!({}), "datamatrix", &json!({}));
        assert_eq!(built["ok"], json!(false));
    }
}

/* ------------------------------------------------------------------ *
 * Detection, unknown payloads and ambiguity
 * ------------------------------------------------------------------ */

#[test]
fn detect_each_generated_payload_recognised() {
    for id in taxstamp::generator_profiles() {
        if id == "raw" {
            continue;
        }
        let built = encode_ok(id, json!({}), None);
        let detection = taxstamp::detect(built["payload"].as_str().unwrap(), None);
        if id == "eu-aggregated" {
            assert!(detection["candidates"]
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["id"] == "eu-aggregated"));
        } else {
            assert_eq!(detection["profileId"], json!(id), "{id}");
        }
    }
}

#[test]
fn detect_unknown_payload_falls_back_without_inventing_fields() {
    let parsed = parse("EXCISE-TEST-0000000001", json!({}));
    assert_eq!(parsed["profile"], json!("unknown"));
    assert_eq!(parsed["rawPayload"], json!("EXCISE-TEST-0000000001"));
    assert_eq!(parsed["validationErrors"], json!([]));
    assert!(has(&parsed["warnings"], "No supported profile"));
}

#[test]
fn detect_genuinely_ambiguous_payload_not_guessed() {
    let text = "1226030726030714";
    let detection = taxstamp::detect(text, None);
    let ids: Vec<&str> = detection["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["id"].as_str().unwrap())
        .collect();
    assert!(ids.contains(&"gs1"), "GS1 should be a candidate");
    assert!(
        ids.contains(&"eu-unit"),
        "the EU shape should be a candidate"
    );
    assert_eq!(detection["ambiguous"], json!(true));
    assert_eq!(detection["profileId"], json!("unknown"));
    let parsed = parse(text, json!({}));
    assert_eq!(parsed["parseStatus"], json!("ambiguous"));
    assert!(has(&parsed["warnings"], "Select the profile manually"));
}

#[test]
fn parse_manual_profile_overrides_detection() {
    let built = encode_ok("synthetic", json!({}), None);
    let parsed = parse(
        built["payload"].as_str().unwrap(),
        json!({"profileId": "raw"}),
    );
    assert_eq!(parsed["profile"], json!("raw"));
    assert_eq!(parsed["profileForced"], json!(true));
    assert!(parsed["warnings"][0]
        .as_str()
        .unwrap()
        .contains("selected manually"));
}

#[test]
fn parse_empty_payload_fails_cleanly() {
    let parsed = parse("", json!({}));
    assert_eq!(parsed["parseStatus"], json!("failed"));
    assert!(!parsed["validationErrors"].as_array().unwrap().is_empty());
}

#[test]
fn parse_authentication_never_inferred() {
    for payload in [
        "TS1|ISS=TEST-01|SER=0001",
        "0109506000134352",
        "https://id.gs1.org/01/09506000134352",
        "TESTEUTST00000142Gf26030714",
        "QCSWSC1T6hj8Ku642Gf19032710",
        "5RQCALLU:1rg5ryJoy00AY19032710",
        "anything at all",
    ] {
        let parsed = parse(payload, json!({}));
        assert_eq!(
            parsed["authenticationStatus"],
            json!("not_verified"),
            "{payload}"
        );
    }
}

#[test]
fn parse_hostile_text_carried_as_data() {
    let hostile = "TS1|ISS=TEST-01|SER=<img src=x onerror=alert(1)>";
    let parsed = parse(hostile, json!({}));
    assert_eq!(parsed["rawPayload"], json!(hostile));
    assert!(!parsed["validationErrors"].as_array().unwrap().is_empty());
}

/* ------------------------------------------------------------------ *
 * Encoder arguments
 * ------------------------------------------------------------------ */

#[test]
fn encoder_qr_defaults_to_level_h() {
    let built = encode_ok("synthetic", json!({}), Some("qrcode"));
    assert_eq!(built["encoder"]["ecLevel"], json!("H"));
    assert_eq!(built["encoder"]["symbology"], json!("qrcode"));
}

#[test]
fn encoder_dotcode_rejects_even_row_column_sum() {
    let built = taxstamp::encode(
        "synthetic",
        &values("synthetic", json!({})),
        "dotcode",
        &json!({"dotRows": 10, "dotColumns": 20}),
    );
    assert_eq!(built["ok"], json!(false));
    assert!(built["errors"]["_"].as_str().unwrap().contains("odd sum"));
    let ok = taxstamp::encode(
        "synthetic",
        &values("synthetic", json!({})),
        "dotcode",
        &json!({"dotRows": 12, "dotColumns": 41}),
    );
    assert_eq!(ok["ok"], json!(true));
    assert_eq!(ok["encoder"]["rows"], json!(12));
}

#[test]
fn encoder_datamatrix_size_maps_to_rows_and_columns() {
    let built = encode_ok("synthetic", json!({}), Some("datamatrix"));
    assert!(built["encoder"].get("rows").is_none());
    let sized = taxstamp::encode(
        "synthetic",
        &values("synthetic", json!({})),
        "datamatrix",
        &json!({"datamatrixSize": "24x24"}),
    );
    assert_eq!(sized["encoder"]["rows"], json!(24));
    assert_eq!(sized["encoder"]["columns"], json!(24));
}

#[test]
fn encoder_rotation_and_colours_pass_through() {
    let built = taxstamp::encode(
        "synthetic",
        &values("synthetic", json!({})),
        "datamatrix",
        &json!({
            "rotate": "R", "barcolor": "#1A3D5C", "backgroundcolor": "#FFFFFF",
            "quietZone": 20, "scale": 6
        }),
    );
    assert_eq!(built["encoder"]["rotate"], json!("R"));
    assert_eq!(built["encoder"]["barcolor"], json!("1A3D5C"));
    assert_eq!(built["encoder"]["paddingwidth"], json!(10));
    assert_eq!(built["encoder"]["scale"], json!(12));
}

#[test]
fn encoder_human_readable_text_only_linear_symbologies() {
    let linear = taxstamp::encode(
        "synthetic",
        &values("synthetic", json!({})),
        "code128",
        &json!({"includeText": true}),
    );
    assert_eq!(linear["encoder"]["includetext"], json!(true));
    let matrix = taxstamp::encode(
        "synthetic",
        &values("synthetic", json!({})),
        "datamatrix",
        &json!({"includeText": true}),
    );
    assert!(matrix["encoder"].get("includetext").is_none());
}

/* ------------------------------------------------------------------ *
 * Random test data
 * ------------------------------------------------------------------ */

#[test]
fn random_every_profile_produces_valid_payload() {
    for id in taxstamp::generator_profiles() {
        let sym = taxstamp::default_symbology_id(id).unwrap();
        for seed in 1..=25u32 {
            let generated = taxstamp::random_values(id, seed);
            let built = taxstamp::encode(id, &generated, &sym, &json!({}));
            assert_eq!(
                built["ok"],
                json!(true),
                "{id} seed {seed}: {}",
                built["errors"]
            );
        }
    }
}

#[test]
fn random_seed_reproduces_same_data() {
    assert_eq!(
        taxstamp::random_values("synthetic", 42),
        taxstamp::random_values("synthetic", 42)
    );
    assert_ne!(
        taxstamp::random_values("synthetic", 42),
        taxstamp::random_values("synthetic", 43)
    );
}

#[test]
fn random_synthetic_serials_unique_across_batch() {
    let mut seen = std::collections::HashSet::new();
    for seed in 1..=500u32 {
        seen.insert(
            taxstamp::random_values("synthetic", seed)["SER"]
                .as_str()
                .unwrap()
                .to_string(),
        );
    }
    assert!(
        seen.len() > 490,
        "expected near-unique serials, got {}",
        seen.len()
    );
}

/* ------------------------------------------------------------------ *
 * Independent ground truth
 * ------------------------------------------------------------------ */

#[test]
fn expected_fields_agree_with_parser() {
    for id in taxstamp::generator_profiles() {
        let input = values(id, json!({}));
        let built = encode_ok(id, json!({}), None);
        let layout = match id {
            "eu-unit" => json!({"issuerCodeLength": 6, "productCodeLength": 4}),
            "eu-aggregated" => json!({"issuerCodeLength": 6, "facilityCodeLength": 9}),
            _ => json!({}),
        };
        let expected = taxstamp::expected_fields(id, &input, &json!({}));
        let expected = expected.as_array().unwrap();
        assert!(!expected.is_empty(), "no expected fields for {id}");
        let mut options = layout;
        options["profileId"] = json!(id);
        let parsed = parse(built["payload"].as_str().unwrap(), options);
        for field in expected {
            let field_id = field["id"].as_str().unwrap();
            assert!(
                parsed["values"].get(field_id).is_some(),
                "{id}: parser did not report {field_id}"
            );
            assert_eq!(
                parsed["values"][field_id], field["value"],
                "{id}: {field_id} differs between input and parser"
            );
        }
    }
}

#[test]
fn expected_fields_never_claim_authentication() {
    let built = encode_ok("synthetic", json!({}), None);
    assert!(built["payload"].as_str().unwrap().starts_with("TS1|"));
    let parsed = parse(
        built["payload"].as_str().unwrap(),
        json!({"profileId": "synthetic"}),
    );
    assert_eq!(parsed["authenticationStatus"], json!("not_verified"));
}
