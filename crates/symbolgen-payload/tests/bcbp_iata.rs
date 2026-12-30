//! IATA Resolution 792 BCBP tests: the four official/self-test vectors must decode to the
//! documented fields, pass every structural check, and re-encode byte for byte.

use serde_json::{json, Map, Value};
use symbolgen_payload::bcbp;

const VECTORS: [(&str, &str); 4] = [
    (
        "IATA example 1 — single leg, no conditional data",
        "M1DESMARAIS/LUC       EABC123 YULFRAAC 0834 326J001A0025 100",
    ),
    (
        "IATA example 2 — single leg with unique, repeated and security data",
        "M1DESMARAIS/LUC       EAB12C3 YULFRAAC 0834 326J003A0027 167>5321WW1325BAC 0014123456002001412346700100141234789012A0141234567890 1AC AC 1234567890123    4PCYLX58Z^108ABCDEFGH",
    ),
    (
        "IATA example 4 — two legs",
        "M2DESMARAIS/LUC       EAB12C3 YULFRAAC 0834 326J003A0027 167>5321WW1325BAC 0014123456002001412346700100141234789012A0141234567890 1AC AC 1234567890123    4PCYLX58ZDEF456 FRAGVALH 3664 327C012C0002 12E2A0140987654321 1AC AC 1234567890123    3PCNWQ^108ABCDEFGH",
    ),
    (
        "Version 6 with empty conditional blocks",
        "M1DESMARAIS/LUC       EABC123 YULFRAAC 0834 226F001A0025 106>60000",
    ),
];

fn record_from_decoded(decoded: &Value) -> Value {
    let mut record = Map::new();
    record.insert("passengerName".into(), decoded["passengerName"].clone());
    record.insert("pnr".into(), json!(decoded["pnr"]));
    record.insert(
        "electronicTicket".into(),
        json!(decoded["electronicTicket"]),
    );
    record.insert(
        "version".into(),
        match decoded["version"].as_str() {
            Some(v) => json!(v),
            None => json!("0"),
        },
    );
    let mut bag_tags: Vec<Value> = Vec::new();
    let mut noncon: Vec<Value> = Vec::new();
    if let Some(unique) = decoded["unique"].as_array() {
        for field in unique {
            let code = field["code"].as_str().unwrap_or("");
            let raw = field["raw"].as_str().unwrap_or("").to_string();
            if code.starts_with("bagTag") {
                bag_tags.push(json!(raw));
            } else if code.starts_with("nonConsecutiveTag") {
                noncon.push(json!(raw));
            } else if code == "issueDate" {
                record.insert("issueDate".into(), json!(raw.trim()));
            } else {
                record.insert(code.into(), json!(raw.trim()));
            }
        }
    }
    if !bag_tags.is_empty() {
        record.insert("bagTags".into(), Value::Array(bag_tags));
    }
    if !noncon.is_empty() {
        record.insert("nonConsecutiveTags".into(), Value::Array(noncon));
    }
    let mut legs_out: Vec<Value> = Vec::new();
    if let Some(legs) = decoded["legs"].as_array() {
        for leg in legs {
            let mut out = Map::new();
            out.insert("pnr".into(), leg["pnr"].clone());
            out.insert("airlineUse".into(), leg["airlineUse"].clone());
            if let Some(fields) = leg["fields"].as_array() {
                for field in fields {
                    let code = field["code"].as_str().unwrap_or("");
                    let raw = field["raw"].as_str().unwrap_or("");
                    let value = field["value"].as_str().unwrap_or("");
                    let val = match code {
                        "pnr" => None,
                        "flightNumber" | "seat" | "sequence" | "passengerStatus" => Some(value),
                        "compartment" => Some(raw.trim()),
                        _ => Some(raw.trim()),
                    };
                    if let Some(v) = val {
                        out.insert(code.into(), json!(v));
                    }
                }
            }
            legs_out.push(Value::Object(out));
        }
    }
    record.insert("legs".into(), Value::Array(legs_out));
    if let Some(sec) = decoded["security"].as_object() {
        record.insert(
            "security".into(),
            json!({"type": sec["type"], "data": sec["data"]}),
        );
    }
    Value::Object(record)
}

#[test]
fn iata_vectors_decode_to_expected_fields_and_checks() {
    let expected = [
        (
            1usize,
            "ABC123",
            "YUL",
            "FRA",
            "AC",
            "834",
            "1A",
            "J",
            "25",
            Value::Null,
        ),
        (
            1,
            "AB12C3",
            "YUL",
            "FRA",
            "AC",
            "834",
            "3A",
            "J",
            "27",
            json!("5"),
        ),
        (
            2,
            "AB12C3",
            "YUL",
            "FRA",
            "AC",
            "834",
            "3A",
            "J",
            "27",
            json!("5"),
        ),
        (
            1,
            "ABC123",
            "YUL",
            "FRA",
            "AC",
            "834",
            "1A",
            "F",
            "25",
            json!("6"),
        ),
    ];
    for (
        (name, payload),
        (legs, pnr, from, to, carrier, flight, seat, compartment, sequence, version),
    ) in VECTORS.iter().zip(expected.iter())
    {
        let decoded = bcbp::decode(payload);
        assert_eq!(decoded["ok"], true, "{name}: {decoded}");
        assert_eq!(decoded["passengerName"], "DESMARAIS/LUC", "{name}");
        assert_eq!(decoded["surname"], "DESMARAIS", "{name}");
        assert_eq!(decoded["givenNames"], "LUC", "{name}");
        assert_eq!(decoded["electronicTicket"], true, "{name}");
        assert_eq!(decoded["legCount"], *legs, "{name}");
        assert_eq!(decoded["legs"].as_array().unwrap().len(), *legs, "{name}");
        assert_eq!(&decoded["version"], version, "{name}: version");
        let first = &decoded["legs"][0];
        assert_eq!(first["from"], *from, "{name}");
        assert_eq!(first["to"], *to, "{name}");
        assert_eq!(first["carrier"], *carrier, "{name}");
        assert_eq!(first["flightNumber"], *flight, "{name}");
        assert_eq!(first["seat"], *seat, "{name}");
        assert_eq!(first["compartment"], *compartment, "{name}");
        assert_eq!(first["sequence"], *sequence, "{name}");
        assert_eq!(first["pnr"], *pnr, "{name}");
        assert_eq!(first["carrierName"], "Air Canada", "{name}");
        assert_eq!(first["toCity"], "Frankfurt", "{name}");
        assert_eq!(first["route"], "YUL → FRA", "{name}");
        assert!(first["fields"].as_array().unwrap().len() >= 10, "{name}");
        let checks = decoded["checks"].as_array().unwrap();
        assert_eq!(checks.len(), 9, "{name}: check count");
        for check in checks {
            assert_eq!(
                check["ok"], true,
                "{name}: check {} failed: {}",
                check["id"], check["detail"]
            );
        }
        assert!(
            decoded["warnings"].as_array().unwrap().is_empty(),
            "{name}: warnings"
        );
    }
}

#[test]
fn iata_example_2_conditional_blocks_and_security() {
    let decoded = bcbp::decode(VECTORS[1].1);
    let unique = decoded["unique"].as_array().unwrap();
    let codes: Vec<&str> = unique.iter().filter_map(|f| f["code"].as_str()).collect();
    assert_eq!(
        codes,
        [
            "passengerDescription",
            "checkinSource",
            "issuanceSource",
            "issueDate",
            "documentType",
            "issuerAirline",
            "bagTag1",
            "bagTag2",
            "bagTag3"
        ]
    );
    let get = |code: &str| {
        unique
            .iter()
            .find(|f| f["code"] == code)
            .cloned()
            .unwrap_or(Value::Null)
    };
    assert_eq!(get("passengerDescription")["meaning"], "Male");
    assert_eq!(get("checkinSource")["meaning"], "Web");
    assert_eq!(get("issuanceSource")["meaning"], "Web printed");
    assert_eq!(get("issueDate")["raw"], "1325");
    assert_eq!(get("issueDate")["value"], "2021-11-21");
    assert_eq!(get("issueDate")["meaning"], "21 November 2021");
    assert_eq!(get("documentType")["meaning"], "Boarding pass");
    assert_eq!(get("issuerAirline")["value"], "AC");
    assert_eq!(get("bagTag1")["value"], "0014123456 · 2 bags");
    assert_eq!(get("bagTag1")["meaning"], "Air Canada (AC)");

    let leg = &decoded["legs"][0];
    assert_eq!(leg["blockSize"], 103);
    assert_eq!(leg["uniqueSize"], 50);
    assert_eq!(leg["repeatedSize"], 42);
    assert_eq!(leg["airlineUse"], "LX58Z");
    let fields = leg["fields"].as_array().unwrap();
    assert_eq!(fields.len(), 20);
    let repeated = &fields[10..];
    let numeric = repeated
        .iter()
        .find(|f| f["code"] == "airlineNumericCode")
        .unwrap();
    assert_eq!(numeric["value"], "014");
    let doc = repeated
        .iter()
        .find(|f| f["code"] == "docFormSerial")
        .unwrap();
    assert_eq!(doc["value"], "1234567890");
    let marketing = repeated
        .iter()
        .find(|f| f["code"] == "marketingCarrier")
        .unwrap();
    assert_eq!(marketing["value"], "AC");
    let ff = repeated.iter().find(|f| f["code"] == "ffNumber").unwrap();
    assert_eq!(ff["value"], "1234567890123");
    let baggage = repeated
        .iter()
        .find(|f| f["code"] == "freeBaggage")
        .unwrap();
    assert_eq!(baggage["value"], "4PC");
    let fast = repeated.iter().find(|f| f["code"] == "fastTrack").unwrap();
    assert_eq!(fast["value"], "Y");
    assert_eq!(fast["meaning"], "Yes");

    let sec = &decoded["security"];
    assert_eq!(sec["type"], "1");
    assert_eq!(sec["size"], 8);
    assert_eq!(sec["data"], "ABCDEFGH");
    assert_eq!(sec["truncated"], false);
    assert_eq!(sec["offset"], 164);
}

#[test]
fn iata_example_4_second_leg_fields() {
    let decoded = bcbp::decode(VECTORS[2].1);
    let legs = decoded["legs"].as_array().unwrap();
    assert_eq!(legs.len(), 2);
    let second = &legs[1];
    assert_eq!(second["pnr"], "DEF456");
    assert_eq!(second["from"], "FRA");
    assert_eq!(second["to"], "GVA");
    assert_eq!(second["carrier"], "LH");
    assert_eq!(second["flightNumber"], "3664");
    assert_eq!(second["julianDate"], "327");
    assert_eq!(second["compartment"], "C");
    assert_eq!(second["seat"], "12C");
    assert_eq!(second["sequence"], "2");
    assert_eq!(second["blockSize"], 46);
    assert_eq!(second["uniqueSize"], 0);
    assert_eq!(second["repeatedSize"], 42);
    assert_eq!(second["airlineUse"], "WQ");
    assert_eq!(second["fields"].as_array().unwrap().len(), 20);
    // The second leg repeats the repeated block but not the unique block.
    assert_eq!(decoded["unique"].as_array().unwrap().len(), 9);
}

#[test]
fn iata_vectors_round_trip_through_encode() {
    for (name, payload) in VECTORS {
        let decoded = bcbp::decode(payload);
        let record = record_from_decoded(&decoded);
        let reencoded = bcbp::encode(&record)
            .unwrap_or_else(|e| panic!("{name}: re-encode failed: {e}\nrecord: {record}"));
        assert_eq!(
            reencoded, payload,
            "{name}: re-encoded payload differs\nrecord: {record}"
        );
    }
}

#[test]
fn bcbp_decode_reports_warnings_and_bad_checks() {
    // Wrong format code.
    let bad_format = bcbp::decode("X1DESMARAIS/LUC       EABC123 YULFRAAC 0834 326J001A0025 100");
    assert_eq!(bad_format["ok"], false);
    // Julian day out of range: replace 326 with 999.
    let payload = "M1DESMARAIS/LUC       EABC123 YULFRAAC 0834 999J001A0025 100";
    let decoded = bcbp::decode(payload);
    assert_eq!(decoded["ok"], true);
    let julian = decoded["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "julian")
        .unwrap();
    assert_eq!(julian["ok"], false);
    // Truncated payload warns about the incomplete leg.
    let truncated = bcbp::decode("M1DESMARAIS/LUC       EABC123 YULFRAAC");
    assert_eq!(truncated["ok"], false);
}
