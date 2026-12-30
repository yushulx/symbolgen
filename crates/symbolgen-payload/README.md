# symbolgen-payload

Structured payload models for [SymbolGen](https://github.com/yushulx/symbolgen): validation,
canonical building, parsing, automatic detection and ground-truth fields.

## Profiles

| Profile | Capabilities |
| --- | --- |
| `gs1` | AI element strings, bracketed HRI, FNC1 separators, Digital Link URIs, validation and fixes |
| `aamva` | DL/ID Card Design Standard v8/v9/v10, 71 jurisdictions, multiple subfiles, error injection, field-level checks with fixes |
| `bcbp` | IATA Resolution 792 boarding passes: build, full decoder, nine structural checks, IATA test vectors |
| `emv` | Merchant-Presented Mode (MPM) TLV with CRC-16 and Consumer-Presented Mode (CPM) Base64 BER-TLV |
| `vin` | ISO 3779 / FMVSS 115 analysis and building with check digit handling |
| `mrz` | ICAO Doc 9303 TD1/TD2/TD3/MRVA/MRVB with full transliteration tables, pinyin and check digits |
| `taxstamp` | Synthetic TS1, GS1, GS1 Digital Link, EU 2018/574 unit/aggregated, documented issuer layouts, detection, random data and expected fields |
| `vcard` | vCard 2.1/3.0/4.0 building, folding/escaping and parsing |
| `ndef` | NFC Forum NDEF messages (URI, Text, MIME, Smart Poster, AAR, external, raw) as Base64/hex |
| `hibcc` | HIBCC primary data `+LIC+PCN+check` (mod-43) |
| `isbt128` | ISBT 128-style donation/product data content with mod-1023 check value |
| `uic9183` | UIC 918.3 / TAP TSI rail ticket records (`U_HEAD`, `U_TLAY`, extra records, detached ECDSA P-256) |

## Usage

```rust
use serde_json::json;
use symbolgen_payload::{build_payload, parse_payload, validate_payload};

let payload = build_payload("emv", &json!({
    "pointOfInitiation": "12", "amount": "12.50", "currency": "840",
    "country": "US", "merchantName": "DEMO STORE", "merchantCity": "NEW YORK",
    "guid": "A0000000031010"
}))?;
let report = validate_payload("emv", &json!({ "formatIndicator": "01", "pointOfInitiation": "11" }));
let parsed = parse_payload("emv", &payload);
```

Profile-specific modules (`symbolgen_payload::emv`, `aamva`, `bcbp`, `mrz`, `vin`, `mrz::transliterate`,
`taxstamp`, `gs1`, `vcard`, `ndef`, `hibcc`, `isbt128`, `uic9183`) expose lower-level helpers.

## Documentation

- [Repository](https://github.com/yushulx/symbolgen)
- [Payload profiles](https://github.com/yushulx/symbolgen/blob/main/docs/api/payload-profiles.md)

## License

Licensed under either of MIT or Apache-2.0 at your option. See `LICENSE-MIT`, `LICENSE-APACHE` and
`NOTICE`.
