//! IATA Resolution 792 Bar Coded Boarding Pass (BCBP) encoder, decoder and validator.

use base64::Engine;
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

#[allow(dead_code)]
const SIZE_FORMAT: usize = 1;
#[allow(dead_code)]
const SIZE_LEGS: usize = 1;
const SIZE_NAME: usize = 20;
#[allow(dead_code)]
const SIZE_ETI: usize = 1;
#[allow(dead_code)]
const SIZE_VARIABLE: usize = 2;
const MAX_LEGS: usize = 4;

const UNIQUE_SLOTS: &[(&str, usize, bool)] = &[
    ("passengerDescription", 1, false),
    ("checkinSource", 1, false),
    ("issuanceSource", 1, false),
    ("issueDate", 4, false),
    ("documentType", 1, false),
    ("issuerAirline", 3, false),
    ("bagTag1", 13, false),
    ("bagTag2", 13, false),
    ("bagTag3", 13, false),
    ("nonConsecutiveTag1", 13, false),
    ("nonConsecutiveTag2", 13, false),
];

const REPEATED_SLOTS: &[(&str, usize, bool)] = &[
    ("airlineNumericCode", 3, true),
    ("docFormSerial", 10, false),
    ("selectee", 1, false),
    ("intlDocVerification", 1, false),
    ("marketingCarrier", 3, false),
    ("ffAirline", 3, false),
    ("ffNumber", 16, false),
    ("idAdIndicator", 1, false),
    ("freeBaggage", 3, false),
    ("fastTrack", 1, false),
];

fn get_str(fields: &Value, key: &str) -> String {
    fields
        .get(key)
        .map(|v| match v {
            Value::String(s) => s.clone(),
            Value::Null => String::new(),
            other => other.to_string(),
        })
        .unwrap_or_default()
}

fn upper(s: &str) -> String {
    s.trim().to_uppercase()
}

#[allow(dead_code)]
fn alnum_only(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric()).collect()
}

fn digits_only(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_digit()).collect()
}

fn pad_right(s: &str, len: usize, ch: char) -> String {
    let mut v: Vec<char> = s.chars().collect();
    v.truncate(len);
    while v.len() < len {
        v.push(ch);
    }
    v.into_iter().collect()
}

fn pad_left(s: &str, len: usize, ch: char) -> String {
    let mut v: Vec<char> = s.chars().collect();
    v.truncate(len);
    while v.len() < len {
        v.insert(0, ch);
    }
    v.into_iter().collect()
}

fn hex2(n: usize) -> String {
    format!("{:02X}", n.min(255))
}

fn encode_flight_number(value: &str) -> Result<String, String> {
    let v: String = upper(value)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let mut digits = String::new();
    let mut suffix = String::new();
    for c in v.chars() {
        if c.is_ascii_digit() && suffix.is_empty() && digits.len() < 4 {
            digits.push(c);
        } else if c.is_ascii_uppercase() && suffix.is_empty() {
            suffix.push(c);
        } else {
            return Err(format!("Flight number \"{value}\" is not valid"));
        }
    }
    if digits.is_empty() {
        return Err(format!("Flight number \"{value}\" is not valid"));
    }
    let padded = format!("{:0>4}{}", digits, suffix);
    Ok(pad_right(&padded, 5, ' '))
}

fn encode_seat(value: &str) -> Result<String, String> {
    let v: String = upper(value)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if v.is_empty() {
        return Ok("    ".into());
    }
    if v == "INF" {
        return Ok("INF ".into());
    }
    let mut digits = String::new();
    let mut letters = String::new();
    for c in v.chars() {
        if c.is_ascii_digit() && letters.is_empty() {
            digits.push(c);
        } else if c.is_ascii_uppercase() {
            letters.push(c);
        } else {
            return Err(format!("Seat \"{value}\" is not valid"));
        }
    }
    if digits.is_empty() || digits.len() > 3 || letters.is_empty() || letters.len() > 2 {
        return Err(format!("Seat \"{value}\" is not valid"));
    }
    Ok(pad_right(
        &format!("{}{}", pad_left(&digits, 3, '0'), letters),
        4,
        ' ',
    ))
}

fn encode_sequence(value: &str) -> String {
    let d = digits_only(value);
    if d.is_empty() {
        return "     ".into();
    }
    if d.len() >= 5 {
        return d[..5].to_string();
    }
    pad_right(&format!("{:0>4}", d), 5, ' ')
}

fn pack_slots(slots: &[(&str, usize, bool)], lookup: &dyn Fn(&str) -> String) -> String {
    let mut last = -1i32;
    for (i, (code, _, _)) in slots.iter().enumerate() {
        if !lookup(code).trim().is_empty() {
            last = i as i32;
        }
    }
    if last < 0 {
        return String::new();
    }
    let mut out = String::new();
    for (code, len, numeric) in slots.iter().take(last as usize + 1) {
        let v = lookup(code);
        out.push_str(&if *numeric {
            pad_left(&v, *len, '0')
        } else {
            pad_right(&v, *len, ' ')
        });
    }
    out
}

fn leg_lookup(leg: &Value) -> impl Fn(&str) -> String + '_ {
    move |code: &str| get_str(leg, code)
}

fn repeated_for_leg(leg: &Value) -> String {
    let lookup = leg_lookup(leg);
    pack_slots(REPEATED_SLOTS, &|c| lookup(c))
}

fn unique_block(record: &Value) -> String {
    let bag = record
        .get("bagTags")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let noncon = record
        .get("nonConsecutiveTags")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let bag_str = |i: usize| -> String {
        bag.get(i)
            .map(|v| {
                v.as_str()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| v.to_string())
            })
            .unwrap_or_default()
    };
    let noncon_str = |i: usize| -> String {
        noncon
            .get(i)
            .map(|v| {
                v.as_str()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| v.to_string())
            })
            .unwrap_or_default()
    };
    let lookup = |code: &str| -> String {
        match code {
            "bagTag1" => bag_str(0),
            "bagTag2" => bag_str(1),
            "bagTag3" => bag_str(2),
            "nonConsecutiveTag1" => noncon_str(0),
            "nonConsecutiveTag2" => noncon_str(1),
            other => get_str(record, other),
        }
    };
    pack_slots(UNIQUE_SLOTS, &|c| lookup(c))
}

/// Validates a BCBP fields object and returns human-readable problems.
pub fn validate_fields(record: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let legs = record
        .get("legs")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    if legs.is_empty() {
        problems.push("A boarding pass needs at least one flight leg.".into());
    }
    if legs.len() > MAX_LEGS {
        problems.push(format!("BCBP allows at most {MAX_LEGS} legs."));
    }
    let name = upper(&get_str(record, "passengerName"));
    if name.is_empty() {
        problems.push("Enter a passenger name.".into());
    } else {
        if name.chars().count() > SIZE_NAME {
            problems.push(format!(
                "The passenger name is limited to {SIZE_NAME} characters."
            ));
        }
        if !name.contains('/') {
            problems.push("Format the passenger name as SURNAME/GIVEN NAME.".into());
        }
    }
    let pnr = upper(&get_str(record, "pnr"));
    if pnr.is_empty() {
        problems.push("Enter a passenger name record (PNR) locator.".into());
    } else if pnr.len() > 7 {
        problems.push("A PNR is at most 7 characters.".into());
    }
    let version = get_str(record, "version");
    let version = if version.is_empty() {
        "6".to_string()
    } else {
        version
    };
    if version.len() != 1 || !version.as_bytes()[0].is_ascii_digit() {
        problems.push(
            "The BCBP version is a single digit, or 0 for a pass with no version field.".into(),
        );
    }
    for (i, leg) in legs.iter().enumerate() {
        let where_ = if legs.len() > 1 {
            format!(" (leg {})", i + 1)
        } else {
            String::new()
        };
        let leg_pnr = {
            let v = get_str(leg, "pnr");
            if v.is_empty() {
                pnr.clone()
            } else {
                upper(&v)
            }
        };
        if leg_pnr.is_empty() {
            problems.push(format!("Enter a PNR locator{where_}."));
        } else if leg_pnr.len() > 7 {
            problems.push(format!("A PNR is at most 7 characters{where_}."));
        }
        let from = upper(&get_str(leg, "from"));
        let to = upper(&get_str(leg, "to"));
        if from.len() != 3 || !from.bytes().all(|b| b.is_ascii_uppercase()) {
            problems.push(format!(
                "Origin airport{where_} must be a 3-letter IATA code."
            ));
        }
        if to.len() != 3 || !to.bytes().all(|b| b.is_ascii_uppercase()) {
            problems.push(format!(
                "Destination airport{where_} must be a 3-letter IATA code."
            ));
        }
        if from == to && !from.is_empty() {
            problems.push(format!(
                "Origin and destination{where_} are the same airport."
            ));
        }
        let carrier = upper(&get_str(leg, "carrier"));
        if carrier.len() != 2
            || !carrier
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        {
            problems.push(format!(
                "Operating carrier{where_} must be a 2-character IATA designator."
            ));
        }
        let flight = upper(&get_str(leg, "flightNumber"));
        if encode_flight_number(&flight).is_err() {
            problems.push(format!(
                "Flight number{where_} must be 1 to 4 digits with an optional trailing letter."
            ));
        }
        let day: u32 = digits_only(&get_str(leg, "julianDate"))
            .parse()
            .unwrap_or(0);
        if !(1..=366).contains(&day) {
            problems.push(format!(
                "Julian date{where_} must be a day of year from 001 to 366."
            ));
        }
        let seat = upper(&get_str(leg, "seat"));
        if !seat.is_empty() && seat != "INF" && encode_seat(&seat).is_err() {
            problems.push(format!(
                "Seat{where_} must be a row and a letter (18A), INF, or left blank."
            ));
        }
    }
    problems
}

/// Encodes a BCBP record into its linear payload string.
pub fn encode(record: &Value) -> Result<String, String> {
    let problems = validate_fields(record);
    if let Some(first) = problems.first() {
        return Err(first.clone());
    }
    let version = {
        let v = get_str(record, "version");
        if v.is_empty() {
            "6".to_string()
        } else {
            v
        }
    };
    let name = pad_right(&upper(&get_str(record, "passengerName")), SIZE_NAME, ' ');
    let eti = if record.get("electronicTicket").and_then(|v| v.as_bool()) == Some(false) {
        ' '
    } else {
        'E'
    };
    let legs = record
        .get("legs")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();
    let leg_count = legs.len();
    let record_pnr = upper(&get_str(record, "pnr"));
    let record_status = upper(&get_str(record, "passengerStatus"));
    let record_use = upper(&get_str(record, "airlineUse"));
    let mut out = String::new();
    for (idx, leg) in legs.iter().enumerate() {
        let pnr = {
            let v = get_str(leg, "pnr");
            if v.is_empty() {
                record_pnr.clone()
            } else {
                upper(&v)
            }
        };
        let status = {
            let v = get_str(leg, "passengerStatus");
            if v.is_empty() {
                record_status.clone()
            } else {
                upper(&v)
            }
        };
        let airline_use = {
            let v = get_str(leg, "airlineUse");
            if v.is_empty() {
                record_use.clone()
            } else {
                upper(&v)
            }
        };
        let repeated = repeated_for_leg(leg);
        let body = if idx == 0 {
            if version == "0" {
                String::new()
            } else {
                let unique = unique_block(record);
                format!(
                    ">{}{}{}{}{}",
                    version,
                    hex2(unique.chars().count()),
                    unique,
                    hex2(repeated.chars().count()),
                    repeated
                ) + &airline_use
            }
        } else {
            format!(
                "{}{}{}",
                hex2(repeated.chars().count()),
                repeated,
                airline_use
            )
        };
        if idx == 0 {
            out.push('M');
            out.push_str(&leg_count.to_string());
            out.push_str(&name);
            out.push(eti);
        }
        out.push_str(&pad_right(&pnr, 7, ' '));
        out.push_str(&pad_right(&upper(&get_str(leg, "from")), 3, ' '));
        out.push_str(&pad_right(&upper(&get_str(leg, "to")), 3, ' '));
        out.push_str(&pad_right(&upper(&get_str(leg, "carrier")), 3, ' '));
        out.push_str(&encode_flight_number(&upper(&get_str(
            leg,
            "flightNumber",
        )))?);
        out.push_str(&pad_left(&digits_only(&get_str(leg, "julianDate")), 3, '0'));
        let compartment = {
            let c = upper(&get_str(leg, "compartment"));
            if c.is_empty() {
                "Y".to_string()
            } else {
                c
            }
        };
        out.push_str(&pad_right(&compartment, 1, ' '));
        out.push_str(&encode_seat(&upper(&get_str(leg, "seat")))?);
        out.push_str(&encode_sequence(&get_str(leg, "sequence")));
        out.push_str(&pad_right(&status, 1, ' '));
        out.push_str(&hex2(body.len()));
        out.push_str(&body);
    }
    if let Some(sec) = record.get("security") {
        if let Some(data) = sec.get("data").and_then(|v| v.as_str()) {
            if !data.is_empty() {
                let ty = sec.get("type").and_then(|v| v.as_str()).unwrap_or("1");
                out.push('^');
                out.push_str(&pad_right(&upper(ty), 1, ' '));
                out.push_str(&hex2(data.len()));
                out.push_str(data);
            }
        }
    }
    Ok(out)
}

const UNIQUE_FIELD_META: [(&str, &str, u32, usize); 11] = [
    ("passengerDescription", "Passenger description", 15, 1),
    ("checkinSource", "Source of check-in", 12, 1),
    ("issuanceSource", "Source of issuance", 14, 1),
    ("issueDate", "Date of issue (Julian)", 22, 4),
    ("documentType", "Document type", 16, 1),
    ("issuerAirline", "Airline designator of issuer", 21, 3),
    ("bagTag1", "Baggage tag 1", 23, 13),
    ("bagTag2", "Baggage tag 2", 23, 13),
    ("bagTag3", "Baggage tag 3", 23, 13),
    ("nonConsecutiveTag1", "Non-consecutive bag tag 1", 31, 13),
    ("nonConsecutiveTag2", "Non-consecutive bag tag 2", 32, 13),
];

const REPEATED_FIELD_META: [(&str, &str, u32, usize, bool); 10] = [
    ("airlineNumericCode", "Airline numeric code", 142, 3, true),
    (
        "docFormSerial",
        "Document form / serial number",
        143,
        10,
        false,
    ),
    ("selectee", "Selectee indicator", 18, 1, false),
    (
        "intlDocVerification",
        "International documentation verification",
        108,
        1,
        false,
    ),
    (
        "marketingCarrier",
        "Marketing carrier designator",
        19,
        3,
        false,
    ),
    ("ffAirline", "Frequent flyer airline", 20, 3, false),
    ("ffNumber", "Frequent flyer number", 236, 16, false),
    ("idAdIndicator", "ID / AD indicator", 89, 1, false),
    ("freeBaggage", "Free baggage allowance", 118, 3, false),
    ("fastTrack", "Fast track", 254, 1, false),
];

const AIRPORTS: [(&str, &str, &str, &str); 38] = [
    ("ATL", "Atlanta", "Hartsfield-Jackson", "US"),
    ("AMS", "Amsterdam", "Schiphol", "NL"),
    ("AUS", "Austin", "Austin-Bergstrom", "US"),
    ("BCN", "Barcelona", "El Prat", "ES"),
    ("BOS", "Boston", "Logan International", "US"),
    ("BWI", "Baltimore", "Baltimore-Washington", "US"),
    ("CDG", "Paris", "Charles de Gaulle", "FR"),
    ("CLT", "Charlotte", "Douglas International", "US"),
    ("DEN", "Denver", "Denver International", "US"),
    ("DFW", "Dallas", "Fort Worth International", "US"),
    ("DTW", "Detroit", "Metro Wayne County", "US"),
    ("EWR", "Newark", "Liberty International", "US"),
    ("FCO", "Rome", "Fiumicino", "IT"),
    ("FRA", "Frankfurt", "Frankfurt am Main", "DE"),
    ("HKG", "Hong Kong", "Chek Lap Kok", "CN"),
    ("IAD", "Washington", "Dulles International", "US"),
    ("IAH", "Houston", "George Bush Intercontinental", "US"),
    ("JFK", "New York", "John F. Kennedy", "US"),
    ("LAS", "Las Vegas", "Harry Reid International", "US"),
    ("LAX", "Los Angeles", "Los Angeles International", "US"),
    ("LHR", "London", "Heathrow", "GB"),
    ("MAD", "Madrid", "Barajas", "ES"),
    ("MCO", "Orlando", "Orlando International", "US"),
    ("MIA", "Miami", "Miami International", "US"),
    ("MSP", "Minneapolis", "Saint Paul International", "US"),
    ("MUC", "Munich", "Franz Josef Strauss", "DE"),
    ("NRT", "Tokyo", "Narita International", "JP"),
    ("ORD", "Chicago", "O'Hare International", "US"),
    ("PDX", "Portland", "Portland International", "US"),
    ("PHX", "Phoenix", "Sky Harbor International", "US"),
    ("SAN", "San Diego", "San Diego International", "US"),
    ("SEA", "Seattle", "Tacoma International", "US"),
    ("SFO", "San Francisco", "San Francisco International", "US"),
    ("SIN", "Singapore", "Changi", "SG"),
    (
        "SLC",
        "Salt Lake City",
        "Salt Lake City International",
        "US",
    ),
    ("SYD", "Sydney", "Kingsford Smith", "AU"),
    ("YYZ", "Toronto", "Pearson International", "CA"),
    ("YVR", "Vancouver", "Vancouver International", "CA"),
];

const AIRLINES: [(&str, &str, &str); 20] = [
    ("AA", "001", "American Airlines"),
    ("AC", "014", "Air Canada"),
    ("AF", "057", "Air France"),
    ("AS", "027", "Alaska Airlines"),
    ("AY", "105", "Finnair"),
    ("AZ", "055", "ITA Airways"),
    ("BA", "125", "British Airways"),
    ("B6", "279", "JetBlue Airways"),
    ("CX", "160", "Cathay Pacific"),
    ("DL", "006", "Delta Air Lines"),
    ("EK", "176", "Emirates"),
    ("IB", "075", "Iberia"),
    ("JL", "131", "Japan Airlines"),
    ("KL", "074", "KLM"),
    ("LH", "220", "Lufthansa"),
    ("NH", "205", "All Nippon Airways"),
    ("QF", "081", "Qantas"),
    ("SQ", "618", "Singapore Airlines"),
    ("UA", "016", "United Airlines"),
    ("WN", "526", "Southwest Airlines"),
];

const MONTH_NAMES: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn parse_hex2(text: &str) -> usize {
    usize::from_str_radix(text.trim(), 16).unwrap_or(0)
}

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Converts a Julian day of year (1..=366) into `(year, month, day)`.
fn julian_to_date(day: u32, year: i32) -> Option<(i32, u32, u32)> {
    if !(1..=366).contains(&day) {
        return None;
    }
    let leap = is_leap_year(year);
    if day == 366 && !leap {
        return None;
    }
    let lengths = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut remaining = day;
    for (i, &len) in lengths.iter().enumerate() {
        if remaining <= len {
            return Some((year, i as u32 + 1, remaining));
        }
        remaining -= len;
    }
    None
}

fn resolve_year(last_digit: i32, reference_year: i32) -> i32 {
    let mut candidate = (reference_year / 10) * 10 + last_digit;
    if candidate > reference_year {
        candidate -= 10;
    }
    candidate
}

fn iso_date(ymd: (i32, u32, u32)) -> String {
    format!("{:04}-{:02}-{:02}", ymd.0, ymd.1, ymd.2)
}

fn long_date(ymd: (i32, u32, u32)) -> String {
    format!(
        "{} {} {}",
        ymd.2,
        MONTH_NAMES[(ymd.1 as usize).saturating_sub(1).min(11)],
        ymd.0
    )
}

fn airport_lookup(code: &str) -> Option<(&'static str, &'static str, &'static str, &'static str)> {
    let c = code.trim().to_uppercase();
    AIRPORTS.iter().copied().find(|a| a.0 == c)
}

fn airline_lookup(code: &str) -> Option<(&'static str, &'static str, &'static str)> {
    let c = code.trim().to_uppercase();
    AIRLINES.iter().copied().find(|a| a.0 == c)
}

fn airline_by_numeric(numeric: &str) -> Option<(&'static str, &'static str, &'static str)> {
    let n: String = numeric.chars().filter(|c| c.is_ascii_digit()).collect();
    if n.is_empty() {
        return None;
    }
    AIRLINES.iter().copied().find(|a| a.1 == n)
}

fn enum_meaning(code: &str, value: &str) -> &'static str {
    let v = value.trim().to_uppercase();
    match code {
        "passengerDescription" => match v.as_str() {
            "0" => "Adult",
            "1" => "Male",
            "2" => "Female",
            "3" => "Child",
            "4" => "Infant",
            "5" => "No passenger (cabin baggage)",
            "6" => "Adult travelling with infant",
            "7" => "Unaccompanied minor",
            "X" => "Unspecified (v8)",
            "U" => "Undisclosed (v8)",
            _ => "",
        },
        "checkinSource" => match v.as_str() {
            "W" => "Web",
            "K" => "Airport kiosk",
            "R" => "Remote / off-site kiosk",
            "M" => "Mobile device",
            "O" => "Airport agent",
            "T" => "Town agent",
            "V" => "Third-party vendor",
            _ => "",
        },
        "issuanceSource" => match v.as_str() {
            "W" => "Web printed",
            "K" => "Airport kiosk printed",
            "X" => "Transfer kiosk printed",
            "R" => "Remote / off-site kiosk printed",
            "M" => "Mobile device printed",
            "O" => "Airport agent printed",
            "T" => "Town agent printed",
            "V" => "Third-party vendor printed",
            _ => "",
        },
        "documentType" => match v.as_str() {
            "B" => "Boarding pass",
            "I" => "Itinerary receipt",
            _ => "",
        },
        "compartment" => match v.as_str() {
            "F" => "First",
            "A" | "P" => "First (discounted)",
            "J" => "Business (premium)",
            "C" => "Business",
            "D" | "I" | "Z" => "Business (discounted)",
            "W" | "S" => "Economy (premium)",
            "Y" | "B" | "M" | "H" | "Q" | "K" | "L" | "V" | "N" | "G" | "U" | "E" | "T" | "X" => {
                "Economy"
            }
            _ => "",
        },
        "passengerStatus" => match v.as_str() {
            "0" => "Not checked in",
            "1" => "Checked in",
            "2" => "Boarded",
            "3" => "Bag checked and checked in",
            "4" => "Bag checked and boarded",
            "5" => "Standby (no seat)",
            "6" => "Standby (seat assigned)",
            "7" => "Standby, bag checked",
            "8" => "Standby, bag checked and seat assigned",
            "9" => "Gate hold / other",
            "A" => "Other",
            _ => "",
        },
        "selectee" => match v.as_str() {
            "0" => "Not selected",
            "1" => "Selected",
            "3" => "Selected for additional screening",
            _ => "",
        },
        "intlDocVerification" => match v.as_str() {
            "" => "Not applicable (domestic)",
            "0" => "Not required",
            "1" => "Required",
            "2" => "Verification performed",
            _ => "",
        },
        "fastTrack" => match v.as_str() {
            "Y" => "Yes",
            "N" => "No",
            _ => "",
        },
        _ => "",
    }
}

fn normalize_flight_number(raw: &str) -> String {
    let trimmed = raw.trim();
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return trimmed.to_string();
    }
    let rest = &trimmed[digits.len()..];
    if !rest.trim().chars().all(|c| c.is_ascii_uppercase()) {
        return trimmed.to_string();
    }
    let stripped = digits.trim_start_matches('0');
    if stripped.is_empty() {
        return trimmed.to_string();
    }
    format!("{}{}", stripped, rest.trim())
}

fn decode_seat(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.eq_ignore_ascii_case("INF") {
        return "INF".to_string();
    }
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return trimmed.to_string();
    }
    let letters: String = trimmed[digits.len()..].trim().to_uppercase();
    if letters.chars().all(|c| c.is_ascii_uppercase()) {
        format!("{}{}", digits.trim_start_matches('0'), letters)
    } else {
        trimmed.to_string()
    }
}

fn decode_sequence(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    match trimmed.parse::<u64>() {
        Ok(n) => n.to_string(),
        Err(_) => trimmed.to_string(),
    }
}

fn describe_bag_tag(raw: &str) -> Option<(String, u32, String, String)> {
    let v = raw.trim();
    if v.len() != 13 || !v.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let carrier = airline_by_numeric(&v[1..4]);
    Some((
        v[0..10].to_string(),
        v[10..13].parse().unwrap_or(0),
        carrier.map(|c| c.2).unwrap_or("").to_string(),
        carrier.map(|c| c.0).unwrap_or("").to_string(),
    ))
}

fn make_field(
    code: &str,
    label: &str,
    item: u32,
    raw: &str,
    offset: usize,
    leg: Option<usize>,
) -> Value {
    let trimmed = raw.trim();
    let mut value = trimmed.to_string();
    if code == "seat" {
        value = decode_seat(raw);
    } else if code == "sequence" {
        value = decode_sequence(raw);
    } else if code == "flightNumber" {
        value = normalize_flight_number(raw);
    }
    let mut meaning = enum_meaning(code, trimmed).to_string();
    if code.starts_with("bagTag") || code.starts_with("nonConsecutiveTag") {
        if let Some((plate, count, airline, designator)) = describe_bag_tag(trimmed) {
            value = format!("{plate} · {count} bag{}", if count == 1 { "" } else { "s" });
            meaning = if airline.is_empty() {
                String::new()
            } else {
                format!("{airline} ({designator})")
            };
        }
    }
    let mut field = json!({
        "code": code,
        "label": label,
        "item": item,
        "raw": raw,
        "length": raw.chars().count(),
        "offset": offset,
        "leg": leg,
        "value": value
    });
    if !meaning.is_empty() {
        field["meaning"] = json!(meaning);
    }
    field
}

fn slice_chars(text: &str, start: usize, len: usize) -> String {
    text.chars().skip(start).take(len).collect()
}

fn parse_conditional_slots(
    meta: &[(&str, &str, u32, usize)],
    block: &str,
    base_offset: usize,
    leg: Option<usize>,
) -> Vec<Value> {
    let mut fields = Vec::new();
    let mut pos = 0usize;
    let total = block.chars().count();
    for (code, label, item, len) in meta {
        if pos + *len > total {
            break;
        }
        let raw = slice_chars(block, pos, *len);
        fields.push(make_field(code, label, *item, &raw, base_offset + pos, leg));
        pos += len;
    }
    fields
}

fn parse_repeated_slots(block: &str, base_offset: usize, leg: usize) -> Vec<Value> {
    let mut fields = Vec::new();
    let mut pos = 0usize;
    let total = block.chars().count();
    for (code, label, item, len, _numeric) in REPEATED_FIELD_META {
        if pos + len > total {
            break;
        }
        let raw = slice_chars(block, pos, len);
        fields.push(make_field(
            code,
            label,
            item,
            &raw,
            base_offset + pos,
            Some(leg),
        ));
        pos += len;
    }
    fields
}

/// Decodes a BCBP string into a structured record with ordered fields, labels, checks and
/// warnings. Mirrors the field table and checks of the CodePool boarding-pass generator.
pub fn decode(raw: &str) -> Value {
    decode_with_reference_year(raw, None)
}

/// Same as [`decode`], with an explicit reference year for the year-less Julian dates.
pub fn decode_with_reference_year(text: &str, reference_year: Option<i32>) -> Value {
    let reference_year = reference_year.unwrap_or(2026);
    let raw = text.trim_end_matches(['\r', '\n', '\0']);
    if raw.is_empty() {
        return json!({"ok": false, "error": "The barcode was empty.", "errors": ["The barcode was empty."], "checks": [], "warnings": []});
    }
    let chars: Vec<char> = raw.chars().collect();
    let len = chars.len();
    let mut warnings: Vec<String> = Vec::new();
    if len < 60 {
        let msg = format!(
            "Only {len} characters: a BCBP payload is at least 58, plus a 2-character size field."
        );
        return json!({"ok": false, "error": msg, "errors": [msg], "checks": [], "warnings": []});
    }
    let format_code = chars[0].to_string();
    if format_code != "M" {
        if format_code == "S" {
            warnings.push("The payload starts with \"S\", the legacy format that was withdrawn in 2007. It is parsed here as a modern pass.".into());
        } else {
            let msg = format!("The payload starts with \"{format_code}\" rather than \"M\", so it is not a BCBP boarding pass.");
            return json!({"ok": false, "error": msg, "errors": [msg], "checks": [], "warnings": []});
        }
    }
    let leg_digit = chars[1];
    let mut leg_count: usize = leg_digit.to_digit(10).unwrap_or(0) as usize;
    if leg_count == 0 {
        warnings.push(format!(
            "The leg count field is \"{leg_digit}\"; assuming a single leg."
        ));
        leg_count = 1;
    } else if leg_count > MAX_LEGS {
        warnings.push(format!(
            "The payload declares {leg_count} legs; the standard allows at most {MAX_LEGS}."
        ));
    }
    let name_raw: String = chars[2..22.min(len)].iter().collect::<String>();
    let passenger_name = name_raw.trim().to_string();
    let mut parts = passenger_name.splitn(2, '/');
    let surname = parts.next().unwrap_or("").trim().to_string();
    let given_names = parts.next().unwrap_or("").trim().to_string();
    let eti = chars.get(22).copied().unwrap_or(' ');
    let take = |pos: usize, n: usize| -> String {
        chars[pos.min(len)..(pos + n).min(len)].iter().collect()
    };
    let mut pnr = String::new();
    let mut passenger_status = String::new();
    let mut version: Option<String> = None;
    let mut unique: Vec<Value> = Vec::new();
    let mut legs: Vec<Value> = Vec::new();
    let mut security = Value::Null;
    let mut pos = 23usize;

    for i in 0..leg_count {
        if pos + 37 > len {
            warnings.push(format!(
                "The payload ends before leg {} is complete.",
                i + 1
            ));
            break;
        }
        let leg_start = pos;
        let mut fields: Vec<Value> = Vec::new();
        let mut leg_pnr = take(pos, 7).trim().to_string();
        fields.push(make_field(
            "pnr",
            "Operating carrier PNR",
            7,
            &take(pos, 7),
            pos + 1,
            Some(i + 1),
        ));
        pos += 7;
        if i == 0 {
            pnr = leg_pnr.clone();
        } else if leg_pnr.is_empty() {
            leg_pnr = pnr.clone();
        }
        let from = take(pos, 3).trim().to_string();
        fields.push(make_field(
            "from",
            "From airport",
            26,
            &take(pos, 3),
            pos + 1,
            Some(i + 1),
        ));
        pos += 3;
        let to = take(pos, 3).trim().to_string();
        fields.push(make_field(
            "to",
            "To airport",
            38,
            &take(pos, 3),
            pos + 1,
            Some(i + 1),
        ));
        pos += 3;
        let carrier = take(pos, 3).trim().to_string();
        fields.push(make_field(
            "carrier",
            "Operating carrier",
            42,
            &take(pos, 3),
            pos + 1,
            Some(i + 1),
        ));
        pos += 3;
        let flight_raw = take(pos, 5);
        let flight_number = normalize_flight_number(&flight_raw);
        fields.push(make_field(
            "flightNumber",
            "Flight number",
            43,
            &flight_raw,
            pos + 1,
            Some(i + 1),
        ));
        pos += 5;
        let julian_date = take(pos, 3);
        fields.push(make_field(
            "julianDate",
            "Date of flight (Julian)",
            46,
            &julian_date,
            pos + 1,
            Some(i + 1),
        ));
        pos += 3;
        let compartment = take(pos, 1).trim().to_string();
        fields.push(make_field(
            "compartment",
            "Compartment code",
            71,
            &take(pos, 1),
            pos + 1,
            Some(i + 1),
        ));
        pos += 1;
        let seat_raw = take(pos, 4);
        let seat = decode_seat(&seat_raw);
        fields.push(make_field(
            "seat",
            "Seat number",
            104,
            &seat_raw,
            pos + 1,
            Some(i + 1),
        ));
        pos += 4;
        let sequence = decode_sequence(&take(pos, 5));
        fields.push(make_field(
            "sequence",
            "Check-in sequence number",
            107,
            &take(pos, 5),
            pos + 1,
            Some(i + 1),
        ));
        pos += 5;
        let status_raw = take(pos, 1);
        let leg_status = status_raw.trim().to_string();
        fields.push(make_field(
            "passengerStatus",
            "Passenger status",
            113,
            &status_raw,
            pos + 1,
            Some(i + 1),
        ));
        pos += 1;
        if i == 0 {
            passenger_status = leg_status.clone();
        }
        let size_raw = take(pos, 2);
        pos += 2;
        let declared_size = parse_hex2(&size_raw);
        let available = declared_size.min(len.saturating_sub(pos));
        let block: String = chars[pos..pos + available].iter().collect::<String>();
        let block_start = pos;
        let mut body = block.clone();
        let mut unique_size = 0usize;
        let repeated_size: usize;
        let airline_use;
        if i == 0 && body.starts_with('>') {
            let bchars: Vec<char> = body.chars().collect();
            version = bchars.get(1).map(|c| c.to_string());
            let mut p = 2usize;
            unique_size = parse_hex2(
                &bchars[p.min(bchars.len())..(p + 2).min(bchars.len())]
                    .iter()
                    .collect::<String>(),
            );
            p += 2;
            let uniq_slice: String = bchars
                [p.min(bchars.len())..(p + unique_size).min(bchars.len())]
                .iter()
                .collect();
            unique =
                parse_conditional_slots(&UNIQUE_FIELD_META, &uniq_slice, block_start + p + 1, None);
            p += unique_size;
            repeated_size = parse_hex2(
                &bchars[p.min(bchars.len())..(p + 2).min(bchars.len())]
                    .iter()
                    .collect::<String>(),
            );
            p += 2;
            let rep_slice: String = bchars
                [p.min(bchars.len())..(p + repeated_size).min(bchars.len())]
                .iter()
                .collect();
            let rep_fields = parse_repeated_slots(&rep_slice, block_start + p + 1, i + 1);
            fields.extend(rep_fields);
            p += repeated_size;
            airline_use = bchars[p.min(bchars.len())..].iter().collect::<String>();
            body = airline_use.clone();
        } else {
            let bchars: Vec<char> = body.chars().collect();
            repeated_size = parse_hex2(&bchars[..2.min(bchars.len())].iter().collect::<String>());
            let q = 2usize;
            let rep_slice: String = bchars
                [q.min(bchars.len())..(q + repeated_size).min(bchars.len())]
                .iter()
                .collect();
            let rep_fields = parse_repeated_slots(&rep_slice, block_start + q + 1, i + 1);
            fields.extend(rep_fields);
            let q2 = q + repeated_size;
            airline_use = bchars[q2.min(bchars.len())..].iter().collect::<String>();
            body = airline_use.clone();
        }
        let _ = &mut body;
        pos = (block_start + declared_size).min(len);
        if declared_size != available {
            warnings.push(format!(
                "Leg {} declares a {declared_size}-byte data block but {available} bytes are present.",
                i + 1
            ));
        }
        let flight_date = julian_date
            .trim()
            .parse::<u32>()
            .ok()
            .and_then(|d| julian_to_date(d, reference_year));
        let from_airport = airport_lookup(&from);
        let to_airport = airport_lookup(&to);
        let carrier_info = airline_lookup(&carrier);
        let numeric_code = fields
            .iter()
            .find(|f| f["code"] == "airlineNumericCode")
            .and_then(|f| f["value"].as_str())
            .map(|s| s.to_string());
        let carrier_numeric_name = numeric_code
            .as_deref()
            .and_then(airline_by_numeric)
            .map(|a| a.2.to_string());
        let mut leg = json!({
            "index": i + 1,
            "start": leg_start + 1,
            "pnr": leg_pnr,
            "from": from,
            "to": to,
            "carrier": carrier,
            "flightNumber": flight_number,
            "julianDate": julian_date,
            "flightDate": flight_date.map(iso_date),
            "flightDateLabel": flight_date.map(long_date).unwrap_or_default(),
            "compartment": compartment,
            "compartmentLabel": enum_meaning("compartment", &compartment),
            "seat": seat,
            "seatRaw": seat_raw,
            "sequence": sequence,
            "passengerStatus": leg_status,
            "blockSize": declared_size,
            "blockSizeRaw": size_raw,
            "uniqueSize": unique_size,
            "repeatedSize": repeated_size,
            "airlineUse": airline_use,
            "fromCity": from_airport.map(|a| a.1).unwrap_or(""),
            "fromName": from_airport.map(|a| a.2).unwrap_or(""),
            "toCity": to_airport.map(|a| a.1).unwrap_or(""),
            "toName": to_airport.map(|a| a.2).unwrap_or(""),
            "carrierName": carrier_info.map(|a| a.2).unwrap_or(""),
            "route": format!("{} → {}", from, to),
            "fields": fields
        });
        if let Some(name) = carrier_numeric_name {
            leg["carrierNumericName"] = json!(name);
        }
        legs.push(leg);
    }

    if pos < len && chars[pos] == '^' {
        let sec_start = pos;
        let type_str = take(pos + 1, 1);
        let size_text = take(pos + 2, 2);
        let sec_size = parse_hex2(&size_text);
        let data_start = pos + 4;
        let data = take(data_start, sec_size);
        let data_chars = data.chars().count();
        security = json!({
            "type": type_str,
            "sizeText": size_text,
            "size": sec_size,
            "data": data,
            "offset": sec_start + 1,
            "truncated": data_chars != sec_size
        });
    } else if pos < len {
        warnings.push(format!(
            "{} trailing characters after the last leg were ignored.",
            len - pos
        ));
    }

    if let Some(ver) = &version {
        if !matches!(
            ver.as_str(),
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"
        ) {
            warnings.push(format!(
                "Unknown BCBP version \"{ver}\". The layout is assumed to be the v2–v8 layout."
            ));
        }
    }
    let version_label = match &version {
        None => "no version field (item 6 was 00)".to_string(),
        Some(v) => format!("version {v}"),
    };

    // Resolve the year-less date of issue from the reference year.
    for field in unique.iter_mut() {
        if field["code"] != "issueDate" {
            continue;
        }
        let digits: String = field["raw"]
            .as_str()
            .unwrap_or("")
            .trim()
            .chars()
            .filter(|c| c.is_ascii_digit())
            .collect();
        if digits.len() != 4 {
            continue;
        }
        let last_digit = digits[0..1].parse::<i32>().unwrap_or(0);
        let day = digits[1..4].parse::<u32>().unwrap_or(0);
        if let Some(issued) = julian_to_date(day, resolve_year(last_digit, reference_year)) {
            field["value"] = json!(iso_date(issued));
            field["meaning"] = json!(long_date(issued));
        }
    }

    let first = legs.first().cloned().unwrap_or(Value::Null);
    let empty: Vec<Value> = Vec::new();
    let first_leg_fields = first["fields"].as_array().cloned().unwrap_or(empty);
    let mut all_fields = unique.clone();
    all_fields.extend(first_leg_fields.iter().cloned());
    for leg in legs.iter().skip(1) {
        if let Some(fields) = leg["fields"].as_array() {
            for f in fields {
                if f["code"] != "pnr" {
                    all_fields.push(f.clone());
                }
            }
        }
    }

    let checks = build_checks(
        raw,
        &format_code,
        &legs,
        leg_count,
        &version,
        &security,
        &warnings,
    );

    let mut result = json!({
        "ok": true,
        "formatCode": format_code,
        "raw": raw,
        "length": len,
        "legCount": leg_count,
        "version": version,
        "versionLabel": version_label,
        "passengerName": passenger_name,
        "surname": surname,
        "givenNames": given_names,
        "electronicTicket": eti == 'E',
        "pnr": pnr,
        "passengerStatus": passenger_status,
        "passengerStatusLabel": enum_meaning("passengerStatus", &passenger_status),
        "unique": unique,
        "legs": legs,
        "security": security,
        "fields": first_leg_fields,
        "allFields": all_fields,
        "checks": checks,
        "warnings": warnings,
        "referenceYear": reference_year,
        "errors": []
    });
    if let Some(leg) = result["legs"].as_array().and_then(|a| a.first()).cloned() {
        result["route"] = leg["route"].clone();
        result["carrier"] = leg["carrier"].clone();
        result["flightNumber"] = leg["flightNumber"].clone();
        result["seat"] = leg["seat"].clone();
        result["sequence"] = leg["sequence"].clone();
    }
    result
}

fn build_checks(
    raw: &str,
    format_code: &str,
    legs: &[Value],
    leg_count: usize,
    version: &Option<String>,
    security: &Value,
    warnings: &[String],
) -> Vec<Value> {
    let mut checks: Vec<Value> = Vec::new();
    let mut add = |id: &str, label: &str, ok: bool, detail: String| {
        checks.push(json!({"id": id, "label": label, "ok": ok, "detail": detail}));
    };
    add(
        "format",
        "Format code is M",
        format_code == "M",
        if format_code == "M" {
            "Mandatory (single) format".to_string()
        } else {
            format!("Found \"{format_code}\"")
        },
    );
    let mut expected = 23usize;
    for leg in legs {
        expected += 37 + leg["blockSize"].as_u64().unwrap_or(0) as usize;
    }
    if let Some(sec) = security.as_object() {
        expected += 4 + sec.get("size").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
    }
    add(
        "length",
        "Payload length matches the declared sizes",
        expected == raw.chars().count(),
        format!(
            "computed {expected} characters, payload has {}",
            raw.chars().count()
        ),
    );
    let legs_ok = legs.len() == leg_count;
    add(
        "legs",
        "Leg count is consistent with the data",
        legs_ok,
        format!(
            "{} leg{} parsed, header declares {leg_count}",
            legs.len(),
            if legs.len() == 1 { "" } else { "s" }
        ),
    );
    let version_ok = match version {
        None => true,
        Some(v) => matches!(
            v.as_str(),
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9"
        ),
    };
    add(
        "version",
        "Version field present and recognised",
        version_ok,
        match version {
            None => "item 6 was 00, so there is no conditional data".to_string(),
            Some(v) => format!("version {v}"),
        },
    );
    let bad_airports: Vec<String> = legs
        .iter()
        .filter(|leg| {
            let from = leg["from"].as_str().unwrap_or("");
            let to = leg["to"].as_str().unwrap_or("");
            !(from.len() == 3 && from.bytes().all(|b| b.is_ascii_uppercase()))
                || !(to.len() == 3 && to.bytes().all(|b| b.is_ascii_uppercase()))
        })
        .map(|leg| {
            format!(
                "{}/{}",
                leg["from"].as_str().unwrap_or(""),
                leg["to"].as_str().unwrap_or("")
            )
        })
        .collect();
    let airports_detail = if bad_airports.is_empty() {
        legs.iter()
            .map(|leg| {
                format!(
                    "{}–{}",
                    leg["from"].as_str().unwrap_or(""),
                    leg["to"].as_str().unwrap_or("")
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        format!("check {}", bad_airports.join(", "))
    };
    add(
        "airports",
        "Airport codes are 3 letters",
        bad_airports.is_empty(),
        airports_detail,
    );
    let bad_dates = legs.iter().any(|leg| {
        let d: i64 = leg["julianDate"]
            .as_str()
            .unwrap_or("")
            .trim()
            .parse()
            .unwrap_or(0);
        !(1..=366).contains(&d)
    });
    let julian_detail = if bad_dates {
        let count = legs
            .iter()
            .filter(|leg| {
                let d: i64 = leg["julianDate"]
                    .as_str()
                    .unwrap_or("")
                    .trim()
                    .parse()
                    .unwrap_or(0);
                !(1..=366).contains(&d)
            })
            .count();
        format!("out of range on {count} leg(s)")
    } else {
        legs.iter()
            .map(|leg| {
                let label = leg["flightDateLabel"].as_str().unwrap_or("");
                if label.is_empty() {
                    leg["julianDate"].as_str().unwrap_or("").to_string()
                } else {
                    label.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    add(
        "julian",
        "Julian flight dates are within 001–366",
        !bad_dates,
        julian_detail,
    );
    let bad_seats: Vec<String> = legs
        .iter()
        .filter(|leg| {
            let seat = leg["seat"].as_str().unwrap_or("");
            if seat.is_empty() || seat == "INF" {
                return false;
            }
            let digits = seat.chars().take_while(|c| c.is_ascii_digit()).count();
            let letters = seat.chars().skip(digits).collect::<String>();
            !((1..=3).contains(&digits)
                && (1..=2).contains(&letters.len())
                && letters.chars().all(|c| c.is_ascii_uppercase()))
        })
        .map(|leg| leg["seatRaw"].as_str().unwrap_or("").to_string())
        .collect();
    let seat_detail = if bad_seats.is_empty() {
        legs.iter()
            .map(|leg| {
                let seat = leg["seat"].as_str().unwrap_or("");
                if seat.is_empty() {
                    "unassigned".to_string()
                } else {
                    seat.to_string()
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        format!("unrecognised: {}", bad_seats.join(", "))
    };
    add(
        "seat",
        "Seat numbers follow the row-plus-letter form",
        bad_seats.is_empty(),
        seat_detail,
    );
    add(
        "item6",
        "Declared block sizes agree with the data present",
        warnings.is_empty(),
        if warnings.is_empty() {
            legs.iter()
                .map(|leg| format!("{} bytes", leg["blockSize"].as_u64().unwrap_or(0)))
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            "see the warnings below".to_string()
        },
    );
    if let Some(sec) = security.as_object() {
        let truncated = sec
            .get("truncated")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let ty = sec.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let size = sec.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let data_len = sec
            .get("data")
            .and_then(|v| v.as_str())
            .map(|s| s.chars().count())
            .unwrap_or(0);
        add(
            "security",
            "Security data length matches the size in item 29",
            !truncated,
            format!("type {ty} · item 29 says {size} · {data_len} characters present"),
        );
    } else {
        add(
            "security",
            "Security data length matches the size in item 29",
            true,
            "no security section — item 30 was left empty".to_string(),
        );
    }
    checks
}

/// Signs data with ECDSA P-256 / SHA-256 (RFC 6979 deterministic) and returns base64 raw r||s.
pub fn sign_ecdsa_p256(data: &[u8], key_bytes: Option<&[u8]>) -> Result<String, String> {
    let default_key: [u8; 32] = [
        0x1f, 0x2e, 0x3d, 0x4c, 0x5b, 0x6a, 0x79, 0x88, 0x97, 0xa6, 0xb5, 0xc4, 0xd3, 0xe2, 0xf1,
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee,
        0xff, 0x01,
    ];
    let key_slice = key_bytes.unwrap_or(&default_key);
    if key_slice.len() != 32 {
        return Err("ECDSA P-256 private key must be 32 bytes".into());
    }
    let signing_key =
        SigningKey::from_slice(key_slice).map_err(|e| format!("Invalid signing key: {e}"))?;
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    let sig: Signature = signing_key.sign(&digest);
    let bytes = sig.to_bytes();
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}

/// Verifies a base64 raw r||s ECDSA P-256 / SHA-256 signature.
pub fn verify_ecdsa_p256(data: &[u8], signature_b64: &str, public_key_sec1: &[u8]) -> bool {
    use p256::ecdsa::{signature::Verifier, VerifyingKey};
    let Ok(key) = VerifyingKey::from_sec1_bytes(public_key_sec1) else {
        return false;
    };
    let Ok(sig_bytes) = base64::engine::general_purpose::STANDARD.decode(signature_b64) else {
        return false;
    };
    let Ok(sig) = Signature::from_slice(&sig_bytes) else {
        return false;
    };
    let mut hasher = Sha256::new();
    hasher.update(data);
    let digest = hasher.finalize();
    key.verify(&digest, &sig).is_ok()
}
