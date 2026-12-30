use serde_json::json;
use symbolgen_payload as payload;

#[test]
fn vin_check_digit_and_analysis() {
    assert_eq!(payload::vin::check_digit("1HGCM82633A004352").unwrap(), '3');
    let analysis = payload::vin::analyze("1HGCM82633A004352", "na");
    assert_eq!(analysis["ok"], true);
    assert_eq!(analysis["checkVerified"], true);
    assert_eq!(analysis["wmi"], "1HG");
    let built = payload::vin::build(&json!({
        "wmi": "1HG", "vds": "CM826", "year": "2003", "plant": "A", "serial": "004352"
    }))
    .unwrap();
    assert_eq!(built.len(), 17);
    let analyzed = payload::vin::analyze(&built, "na");
    assert_eq!(analyzed["checkVerified"], true);
    let fixed = payload::vin::analyze("1HGCM82643A004352", "na");
    assert_eq!(fixed["checkVerified"], false);
    assert_eq!(fixed["checkExpected"], "3");
}

#[test]
fn mrz_td3_build_and_parse() {
    let built = payload::mrz::build(&json!({
        "format": "TD3",
        "documentType": "P",
        "issuingState": "DEU",
        "surname": "ERIKSSON",
        "givenNames": "ANNA MARIA",
        "documentNumber": "L898902C3",
        "nationality": "UTO",
        "birthDate": "740812",
        "sex": "F",
        "expiryDate": "120415",
        "optionalData": "ZE184226B<<<<<"
    }))
    .unwrap();
    assert_eq!(built["format"], "TD3");
    let lines = built["lines"].as_array().unwrap();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].as_str().unwrap().chars().count(), 44);
    assert_eq!(lines[1].as_str().unwrap().chars().count(), 44);
    let parsed = payload::mrz::parse_text(built["text"].as_str().unwrap());
    assert_eq!(parsed["format"], "TD3");
    assert_eq!(parsed["allChecksValid"], true, "parse: {parsed}");
    assert_eq!(parsed["fields"]["surname"], "ERIKSSON");
    assert_eq!(parsed["fields"]["givenNames"], "ANNA MARIA");
}

#[test]
fn mrz_td1_td2_and_transliteration() {
    let td1 = payload::mrz::build(&json!({
        "format": "TD1", "documentType": "I", "issuingState": "D",
        "documentNumber": "D23145890", "birthDate": "740812", "sex": "F",
        "expiryDate": "120415", "nationality": "D",
        "surname": "Mustermann", "givenNames": "Erika",
        "optionalData1": "A1B2C3", "optionalData2": "D4E5"
    }))
    .unwrap();
    assert_eq!(td1["lines"][0].as_str().unwrap().chars().count(), 30);
    assert_eq!(td1["parsed"]["allChecksValid"], true, "{}", td1["parsed"]);
    let td2 = payload::mrz::build(&json!({
        "format": "TD2", "documentType": "I", "issuingState": "UTO",
        "documentNumber": "XA0001854", "birthDate": "700101", "sex": "M",
        "expiryDate": "141231", "nationality": "UTO", "surname": "MÜLLER",
        "givenNames": "JOSÉ", "optionalData": "1234567"
    }))
    .unwrap();
    assert_eq!(td2["parsed"]["allChecksValid"], true);
    assert_eq!(td2["parsed"]["fields"]["surname"], "MUELLER");
    assert_eq!(td2["parsed"]["fields"]["givenNames"], "JOSE");
}

#[test]
fn emv_crc_and_roundtrip() {
    assert_eq!(payload::emv::crc16_ccitt_false("123456789"), 0x29B1);
    assert_eq!(payload::emv::crc_hex("123456789"), "29B1");
    let fields = json!({
        "pointOfInitiation": "12",
        "guid": "BR.GOV.BCB.PIX",
        "merchantId": "A123",
        "mcc": "5411",
        "currency": "840",
        "amount": "12.50",
        "country": "US",
        "merchantName": "Test Merchant",
        "merchantCity": "Seattle",
        "billNumber": "INV-001"
    });
    assert!(payload::emv::validate_fields(&fields).is_empty());
    let built = payload::emv::build_payload(&fields).unwrap();
    let parsed = payload::emv::parse_payload(&built);
    assert_eq!(parsed["crcValid"], true, "{parsed}");
    assert_eq!(parsed["isDynamic"], true);
    assert_eq!(parsed["formatIndicator"], "01");
}

#[test]
fn gs1_elements_validation_and_digital_link() {
    assert_eq!(payload::gs1::check_digit("0950600013435").unwrap(), '2');
    let els = payload::gs1::elements_from_fields(&json!({
        "gtin": "09506000134352", "lot": "L2601A", "expiryDate": "281130", "serial": "S00000001"
    }))
    .unwrap();
    assert_eq!(
        payload::gs1::to_hri(&els),
        "(01)09506000134352(17)281130(10)L2601A(21)S00000001"
    );
    let fnc1 = payload::gs1::to_fnc1_string(&els);
    assert!(fnc1.contains('\u{1d}'));
    let dl = payload::gs1::to_digital_link(&els, None).unwrap();
    let back = payload::gs1::from_digital_link(&dl).unwrap();
    assert_eq!(back.len(), els.len());
    for e in &els {
        assert!(
            back.iter().any(|b| b.ai == e.ai && b.value == e.value),
            "missing {} in {back:?}",
            e.ai
        );
    }
    let bad = vec![payload::gs1::Element {
        ai: "01".into(),
        value: "09506000134353".into(),
    }];
    let (issues, fixed) = payload::gs1::validate_elements(&bad);
    assert!(issues.iter().any(|i| i["code"] == "GS1_BAD_CHECK_DIGIT"));
    assert_eq!(fixed[0].value, "09506000134352");
}

#[test]
fn vcard_escape_fold_and_parse() {
    let payload_text = payload::vcard::build(&json!({
        "firstName": "Alex", "lastName": "Chen", "email": "alex@example.com",
        "phone": "+1 604 555 0142", "company": "Example, Inc.", "website": "https://example.com"
    }))
    .unwrap();
    assert!(payload_text.starts_with("BEGIN:VCARD\r\nVERSION:3.0\r\n"));
    assert!(payload_text.contains("ORG:Example\\, Inc."));
    let parsed = payload::vcard::parse(&payload_text);
    assert_eq!(parsed["fields"]["givenName"], "Alex");
    assert_eq!(parsed["fields"]["company"], "Example, Inc.");
    assert!(parsed["errors"].as_array().unwrap().is_empty());
}

#[test]
fn aamva_build_and_parse() {
    let built = payload::aamva::build(&json!({
        "jurisdiction": "CA", "cardType": "DL", "version": "10",
        "firstName": "JOHN", "lastName": "SAMPLE", "middleName": "A",
        "licenseNumber": "A1234567", "birthDate": "01011990",
        "issueDate": "01012020", "expiryDate": "01012028", "sexCode": "1",
        "street": "123 MAIN ST", "city": "SACRAMENTO", "postal": "95814",
        "documentDiscriminator": "00000000000000000000"
    }))
    .unwrap();
    assert!(
        built.starts_with("@\n\u{1e}\rANSI 636014100101"),
        "header: {}",
        &built[..30]
    );
    let parsed = payload::aamva::parse(&built);
    assert_eq!(parsed["ok"], true, "{parsed}");
    assert_eq!(parsed["fields"]["firstName"], "JOHN");
    assert_eq!(parsed["fields"]["licenceNumber"], serde_json::Value::Null);
    assert_eq!(parsed["fields"]["licenseNumber"], "A1234567");
    assert_eq!(parsed["jurisdiction"]["code"], "CA");
    assert_eq!(
        payload::aamva::list_jurisdictions()
            .as_array()
            .unwrap()
            .len(),
        71
    );
}

#[test]
fn bcbp_build_and_parse() {
    let built = payload::bcbp::encode(&json!({
        "passengerName": "MUTHONI/SOFIA",
        "pnr": "EXWWJR",
        "version": "6",
        "legs": [{
            "from": "LHR", "to": "ATL", "carrier": "BA", "flightNumber": "245",
            "julianDate": "123", "compartment": "Y", "seat": "12A",
            "sequence": "12", "passengerStatus": "1"
        }]
    }))
    .unwrap();
    assert!(built.len() >= 60);
    let parsed = payload::bcbp::decode(&built);
    assert_eq!(parsed["ok"], true, "{parsed}");
    assert_eq!(parsed["passengerName"], "MUTHONI/SOFIA");
    assert_eq!(parsed["legs"][0]["from"], "LHR");
    assert_eq!(parsed["legs"][0]["to"], "ATL");
    assert_eq!(parsed["legs"][0]["carrier"], "BA");
    assert_eq!(parsed["legs"][0]["flightNumber"], "245");
    assert_eq!(parsed["legs"][0]["seat"], "12A");
    let sig = payload::bcbp::sign_ecdsa_p256(b"TEST", None).unwrap();
    assert!(!sig.is_empty());
}

#[test]
fn taxstamp_reference_payloads() {
    let synthetic = payload::taxstamp::payload(
        "synthetic",
        &json!({
            "ISS": "TEST-01", "SER": "0000000001", "CAT": "TOBACCO", "REF": "PRD-0001",
            "NAME": "Test Cigarettes 20s", "LOT": "L2601A", "DATE": "2026-03-07",
            "TIME": "09:00", "CTY": "XX", "MFR": "MFR-TEST-01"
        }),
    )
    .unwrap();
    assert_eq!(synthetic, "TS1|ISS=TEST-01|SER=0000000001|CAT=TOBACCO|REF=PRD-0001|NAME=Test Cigarettes 20s|LOT=L2601A|DATE=2026-03-07|TIME=09:00|CTY=XX|MFR=MFR-TEST-01");
    let eu = payload::taxstamp::payload(
        "eu-unit",
        &json!({
            "issuerCode": "TESTEU", "serial": "TST000001", "productCode": "42Gf",
            "stampDate": "2026-03-07", "stampHour": "14"
        }),
    )
    .unwrap();
    assert_eq!(eu, "TESTEUTST00000142Gf26030714");
    let gs1 = payload::taxstamp::payload(
        "gs1",
        &json!({
            "gtin": "09506000134352", "lot": "L2601A", "productionDate": "2026-03-07",
            "expiryDate": "2028-11-30", "serial": "S00000001"
        }),
    )
    .unwrap();
    assert_eq!(
        gs1,
        "0109506000134352112603071728113010L2601A\u{1d}21S00000001"
    );
    let dl = payload::taxstamp::payload(
        "gs1dl",
        &json!({
            "host": "https://id.gs1.org", "gtin": "09506000134352",
            "serial": "S00000001", "lot": "L2601A"
        }),
    )
    .unwrap();
    assert_eq!(
        dl,
        "https://id.gs1.org/01/09506000134352/10/L2601A/21/S00000001"
    );
}

#[test]
fn generic_validate_build_parse_dispatch() {
    let res = payload::validate_payload("vin", &json!({ "vin": "1HGCM82633A004352" }));
    assert_eq!(res["ok"], true);
    let res = payload::validate_payload("vin", &json!({ "vin": "1HGCM82643A004352" }));
    assert_eq!(res["ok"], false);
    let fixed = payload::apply_fix(
        &json!({ "vin": "1HGCM82643A004352" }),
        &res["issues"][0]["fix"],
    );
    assert_eq!(fixed["vin"], "1HGCM82633A004352");
    let emv = payload::build_payload("emv", &json!({
        "pointOfInitiation": "11", "mcc": "5411", "currency": "840",
        "country": "US", "merchantName": "Demo", "merchantCity": "Seattle", "guid": "A0000000031010"
    }))
    .unwrap();
    let parsed = payload::parse_payload("emv", &emv);
    assert_eq!(parsed["crcValid"], true);
    assert_eq!(
        payload::list_profiles().as_array().unwrap().len(),
        payload::PROFILE_NAMES.len()
    );
    assert!(payload::PROFILE_NAMES.len() >= 12);
}
