# Payload profiles

`symbolgen-payload` separates the payload contract from the symbology carrier. Every profile
exposes the same five operations through Rust, C, WebAssembly and the CLI:

| Operation | Rust | C ABI | WebAssembly | CLI |
| --- | --- | --- | --- | --- |
| Build canonical payload | `payload::build_payload` | `symbolgen_payload_build` | `payload_build` | `payload build` |
| Validate fields and report fixes | `payload::validate_payload` | `symbolgen_payload_validate` | `payload_validate` | `payload validate` |
| Parse raw payload | `payload::parse_payload` | `symbolgen_payload_parse` | `payload_parse` | `payload parse` |
| Apply a fix descriptor | `payload::apply_fix` | `symbolgen_payload_apply_fix` | `payload_apply_fix` | `payload fix` |
| Ground-truth expected fields | `payload::expected_fields` | `symbolgen_payload_expected` | `payload_expected` | — |
| List profile metadata | `payload::list_profiles` | `symbolgen_payload_profiles` | `payload_profiles` | `profiles` |

## Uniform result shapes

**ValidationResult** (`validate_payload`):

```json
{
  "ok": false,
  "issues": [
    {
      "code": "VIN_CHECK_DIGIT",
      "severity": "error",
      "field": "vin",
      "message": "VIN check digit should be 3",
      "fix": { "action": "setVin", "vin": "1HGCM82633A004352" }
    }
  ],
  "normalizedFields": { "vin": "1HGCM82643A004352" },
  "canonicalPayload": "1HGCM82643A004352"
}
```

- `issues[].severity` is `error` or `warning`; `fix` is `null` or a descriptor understood by
  `apply_fix`: `replaceValue` (`ai`, `value`), `setVin` (`vin`) or `setField` (`field`, `value`).
- Profiles may add fields: `analysis` (VIN), `checkDigits` (MRZ), `capacity` (vCard),
  `authenticationStatus` (taxstamp).

**ParseResult** (`parse_payload`): the exact fields depend on the profile. Pass `"auto"` to let
SymbolGen sniff the profile. Detection order: `BEGIN:VCARD` → vCard; `http://`/`https://` → GS1
Digital Link; `@\n` with `\u001e` → AAMVA; `TS1|` → tax stamp; `(` or `6304` → EMV or GS1;
17 alphanumeric characters → VIN; otherwise complete MRZ lines (TD1/TD2/TD3/MRVA/MRVB) or raw
text. MRZ input must contain full lines (newline separated); a single truncated line falls back to
`{ "profile": "raw" }`.

**Expected fields** (`expected_fields`) is kept separate from parser output so scanner test tables
never treat parser read-back as ground truth.

Supported profile identifiers: `gs1`, `gs1dl` (build only alias for a Digital Link URI), `aamva`,
`bcbp`, `emv`, `vin`, `mrz`, `taxstamp`, `vcard`.

## `gs1`

GS1 Application Identifier element strings and Digital Link URIs. Suggested carriers: `gs1-128`,
`gs1datamatrix`, `gs1qrcode`, `gs1dotcode`, `gs1-128composite`.

Fields (shorthand keys) or explicit `elements: [{ "ai": "01", "value": "..." }]`:

| Field | AI | Notes |
| --- | --- | --- |
| `gtin` | 01 | 13 or 14 digits; 13 digits get the mod-10 check digit appended. |
| `sscc` | 00 | 18 digits. |
| `productionDate` / `prodDate` | 11 | `YYMMDD`. |
| `expiryDate` / `expirationDate` | 17 | `YYMMDD`. |
| `bestBefore` | 15 | `YYMMDD`. |
| `lot` / `batch` / `lotNumber` | 10 | Variable length, CSET 82. |
| `serial` / `serialNumber` | 21 | Variable length, CSET 82. |
| `variant` | 20 | |
| `count` | 30 | |
| `additionalId` | 240 | |
| `orderNumber` | 400 | |
| `internal` | 90 | |

- `build_payload("gs1", fields)` returns HRI text such as `(01)09506000134352(10)L2601A`.
  Add `"format": "fnc1"` to receive the raw element string with `\u001d` separators for encoders.
- `validate_payload("gs1", fields)` checks AI syntax, lengths, character sets, dates, mod-10 check
  digits and reports `replaceValue` fixes for wrong check digits or invalid values.
- `parse_payload("gs1" | "gs1dl", raw)` accepts `(AI)` HRI text, raw element strings with `GS`
  separators and `https://` Digital Link URIs. Result: `inputKind`, `elements[]` (`ai`, `title`,
  `value`), `hri`, `fnc1`, `issues`, `normalized`.
- `build_payload("gs1dl", fields)` builds a Digital Link URI (optional `host`, default
  `https://id.gs1.org`).

```bash
symbolgen payload validate -p gs1 --fields '{"gtin":"0950600013435","lot":"L2601A"}'
symbolgen payload parse -p auto --raw 'https://id.gs1.org/01/09506000134352/10/L2601A'
```

## `aamva`

AAMVA DL/ID Card Design Standard v8 (2013), v9 (2016) and v10 (2020), 71 US/Canadian/Mexican
jurisdictions. Suggested carrier: `pdf417`.

| Field | Notes |
| --- | --- |
| `jurisdiction` | Two-letter jurisdiction code (`CA`, `TX`, `ON`, `CU`, `HL`, ...). Required. |
| `version` | `8`/`9`/`10`, `08`/`09`/`10`, or `2013`/`2016`/`2020`. Default `10`. |
| `cardType` | `DL` (default) or `ID`. |
| `jurisdictionVersion` | Two digits, default `01`. |
| `firstName`, `lastName`, `middleName`, `nameSuffix` | DAC, DCS, DAD, DCU. |
| `licenseNumber` | DAQ (defaults to `SAMPLE123`). |
| `birthDate`, `issueDate`, `expiryDate` | DBB, DBD, DBA (`MMDDYYYY` or `YYYYMMDD`, pass-through). |
| `sexCode`, `eyeColor`, `hairColor`, `height`, `weightLbs` | DBC, DAY, DAZ, DAU, DAW. |
| `street`, `city`, `jurisdictionCode`, `postal`, `country` | DAG, DAI, DAJ, DAK, DCG. |
| `vehicleClass`, `restrictions`, `endorsements` | DCA, DCB, DCD. |
| `documentDiscriminator`, `complianceType`, `cardRevisionDate`, `limitedDuration` | DCF, DDA, DDB, DDD. |
| `familyNameTruncation`, `givenNameTruncation`, `middleNameTruncation` | DDE, DDF, DDG. |
| `weightRange`, `raceEthnicity` | DCE, DCL. |

Any key may also be given as its AAMVA data element code (`DCS`, `DAC`, ...). The builder emits
the `@\n\u001e\rANSI ` header, IIN, version, jurisdiction version, entry count, subfile designator
(offset/length) and the `DL`/`ID` subfile.

```bash
symbolgen payload build -p aamva --fields '{"jurisdiction":"CA","lastName":"DOE","firstName":"JANE","birthDate":"01011990","expiryDate":"01012030"}'
```

`parse_payload("aamva", raw)` returns `{ ok, header, iin, aamvaVersion, jurisdictionVersion,
subfileCount, jurisdiction: { code, name, country }, subfiles[], fields, errors }`.

## `bcbp`

IATA Resolution 792 Bar Coded Boarding Pass. Suggested carriers: `pdf417`, `azteccode`, `qrcode`,
`datamatrix`.

| Field | Notes |
| --- | --- |
| `passengerName` | `SURNAME/GIVEN NAME`, upper-cased and padded to 20 characters. Required. |
| `pnr` | Record locator, up to 7 characters. Can be overridden per leg. |
| `version` | Single digit, default `6`; `0` omits the version/conditional block. |
| `electronicTicket` | Boolean; the ETI indicator is `E` unless `false`. |
| `legs[]` | 1–4 legs with `from`, `to` (IATA codes), `carrier` (2 chars), `flightNumber` (1–4 digits plus optional letter), `julianDate` (1–366), `compartment` (default `Y`), `seat` (`18A`, `INF` or empty), `sequence`, `passengerStatus`, `airlineUse`, `pnr`. |
| `passengerStatus`, `airlineUse` | Optional record-level defaults. |
| `bagTags`, `nonConsecutiveTags` | Optional string arrays for item 10 unique slots. |
| `security` | Optional `{ "type": "1", "data": "..." }` security block (`^` + type + hex length + data). |

`validate_fields` reports human-readable problems for missing names, malformed codes, flight
numbers, Julian dates and seats. `build_payload` returns the BCBP string. `parse_payload("bcbp", raw)`
decodes the core fields and returns `{ ok, formatCode, legCount, passengerName, electronicTicket,
legs[], checks, errors }`; each leg carries `pnr`, `from`, `to`, `carrier`, `flightNumber`,
`julianDate`, `compartment`, `seat`, `sequence` and `passengerStatus`.

```bash
symbolgen payload build -p bcbp --fields '{"passengerName":"MUTHONI/SOFIA","pnr":"EXWWJR","legs":[{"from":"LHR","to":"ATL","carrier":"BA","flightNumber":"245","julianDate":"045","seat":"18A","sequence":"0025"}]}'
```

## `emv`

EMVCo Merchant-Presented Mode (MPM) payment QR payload with TLV encoding and CRC-16/CCITT-FALSE
(tag `63`). Suggested carrier: `qrcode` with an opaque white background.

| Field | Tag | Notes |
| --- | --- | --- |
| `pointOfInitiation` | 01 | `11` static or `12` dynamic. A dynamic code requires `amount`; a static code must omit it. |
| `guid` + optional `merchantId` + optional `maiTag` | 26–51 (default 26) | Merchant account information: sub-tag `00` GUID and sub-tag `04` merchant ID. |
| `mcc` | 52 | Four-digit ISO 18245 merchant category code. |
| `currency` / `currencyCode` | 53 | Three-digit ISO 4217 numeric code. |
| `amount` | 54 | Decimal with two fraction digits, for example `12.50`. |
| `tipIndicator` | 55 | |
| `country` / `countryCode` | 58 | Two-letter ISO 3166-1 alpha-2 code. |
| `merchantName` | 59 | At most 25 characters. |
| `merchantCity` | 60 | At most 15 characters. |
| `postalCode` | 61 | |
| `billNumber`, `referenceLabel` | 62 sub-tags `00`, `05` | Additional data. |
| `formatIndicator` | 00 | Always `01`; other values fail validation. |

`build_payload("emv", fields)` always emits tag 00, the sorted tags and the CRC. `parse_payload`
returns `{ payload, entries[], formatIndicator, pointOfInitiation, isDynamic, crcDeclared,
crcComputed, crcValid, errors }`.

```bash
symbolgen payload build -p emv --fields '{"pointOfInitiation":"12","merchantName":"Test Merchant","merchantCity":"Beijing","mcc":"5411","currency":"156","country":"CN","amount":"12.50","guid":"A0000000031010"}'
# 00020101021226180014A0000000031010520454115303156540512.505802CN5913Test Merchant6007Beijing63043C66
```

## `vin`

ISO 3779 / FMVSS 115 Vehicle Identification Number. Suggested carriers: `code39`, `code128`,
`qrcode`, `datamatrix`.

| Field | Notes |
| --- | --- |
| `vin` | 17-character VIN to analyse, validate or parse. |
| `wmi`, `vds`, `year`, `plant`, `serial` | Used to build a VIN: 3 + 5 characters, a year code or 4-digit year, 1 character, six digits. |
| `standard` | `na` (default, FMVSS 115 mod-11 check digit) or `eu` (ISO 3779, free position 9 default `X`). |
| `position9` | Position 9 character for the `eu` standard. |

- Validation issues: `VIN_INVALID` (length, alphabet, forbidden `I`/`O`/`Q`) and `VIN_CHECK_DIGIT`
  with a `setVin` fix. Under the `eu` standard a check-digit mismatch is not an error.
- `validate_payload` and `parse_payload` return the analysis object: `ok`, `standard`, `vin`, `wmi`,
  `region`, `vds`, `checkChar`, `checkExpected`, `checkVerified`, `modelYears`, `plant`, `serial`,
  `lastFiveNumeric`, `notes`, `errors`.

```bash
symbolgen payload build -p vin --fields '{"wmi":"1HG","vds":"CM826","year":"2003","plant":"A","serial":"004352"}'
# 1HGCM82633A004352
```

## `mrz`

ICAO Doc 9303 Machine Readable Zone: TD1 (3×30), TD2 (2×36), TD3 (2×44), MRVA (2×44), MRVB (2×36).

| Field | Notes |
| --- | --- |
| `format` | `td1`, `td2`, `td3` (default), `mrva`, `mrvb`. |
| `documentType` | Up to 2 characters; defaults to `P` (TD3), `I` (TD1/TD2), `V` (MRVA/MRVB). |
| `issuingState`, `nationality` | Three-letter ICAO codes; common ISO alpha-3 codes such as `DEU` are normalised to `D`. |
| `surname`, `givenNames` | Upper-cased and transliterated (Latin diacritics, common Cyrillic letters); unmappable characters become `<` with a warning. |
| `documentNumber` | Up to 9 characters (TD1/TD2/TD3/MRVA/MRVB). |
| `birthDate`, `expiryDate` | `YYMMDD`. |
| `sex` | `M`, `F` or `<`. |
| `optionalData` | TD3/MRVA/MRVB; `optionalData1` and `optionalData2` for TD1. |
| `injectError` | Test injection for TD3: `documentNumberCheck`, `birthDateCheck`, `expiryDateCheck`, `composite` or `documentNumberChar`. MRVA supports `documentNumberCheck`. Other formats ignore the option. |

- `build_payload("mrz", fields)` returns the MRZ text (lines joined with `\n`).
- `validate_payload("mrz", fields)` returns `{ ok, issues, canonicalPayload, normalizedFields, checkDigits }`;
  transliteration warnings use severity `warning`, check digit problems use severity `error`.
- `parse_payload("mrz", raw)` returns `{ format, fields, checks, allChecksValid, errors }`.
- MRZ is a printed OCR-B text zone, not a barcode symbology: `build_payload("mrz", fields)` returns
  the lines to print on a document (or pass to a 2D carrier if a barcode is wanted). For Rust, CLI,
  JavaScript and C examples see [How to generate MRZ](symbologies.md#how-to-generate-mrz); for
  degraded MRZ document datasets with `mrz-benchmark/1.0` ground truth see
  [synth.md](synth.md#mrz-datasets).

```bash
symbolgen payload validate -p mrz --fields '{"format":"td3","issuingState":"UTO","surname":"ERIKSSON","givenNames":"ANNA MARIA","documentNumber":"L898902C3","birthDate":"740812","sex":"F","expiryDate":"120415","optionalData":"ZE184226B"}'
```

## `taxstamp`

Excise tax-stamp profiles. Suggested carriers: `datamatrix`, `qrcode`, `dotcode`, `code128`,
`gs1datamatrix`. Every result reports `authenticationStatus: "not_verified"`; the SDK never claims
a stamp is authentic or tax paid.

Select the sub-profile with `fields.profile` (default `synthetic`):

| Profile | Fields | Output |
| --- | --- | --- |
| `synthetic` | `ISS`, `SER`, `CAT`, `REF`, `NAME`, `LOT`, `DATE`, `TIME`, `CTY`, `MFR` | `TS1|KEY=VALUE|...` |
| `gs1` | `gtin`, `productionDate`, `expiryDate`, `lot`, `serial` | GS1 element string with FNC1 separators; HRI and optional Digital Link |
| `gs1dl` | `gtin`, `lot`, `serial`, optional `host` | GS1 Digital Link URI |
| `eu-unit` | `issuerCode`, `serial`, `productCode`, `stampDate`, `stampHour` | EU unit UI (`YYMMDDhh` UTC timestamp) |
| `eu-aggregated` | `issuerCode`, `serial`, `facilityCode`, `stampDate`, `stampHour` | EU aggregated UI |
| `raw` | `text` | Custom raw text |

- `build_payload("taxstamp", fields)` returns the payload string. The Rust function
  `symbolgen::payload::taxstamp::build(profile, &fields)` returns the full builder object
  `{ ok, profile, builder: { payload, encoderText, displayPayload, hri, digitalLink, timestamp }, authenticationStatus }`.
- `parse_payload("taxstamp", raw)` with profile `auto` detects `synthetic`, `gs1`, `gs1dl`, EU
  payloads (reported as `eu-unit-or-aggregated` with `ambiguous: true` because the two EU lengths
  overlap) or `raw`.

```bash
symbolgen payload build -p taxstamp --fields '{"profile":"eu-unit","issuerCode":"TESTEU","serial":"TST000001","productCode":"42Gf","stampDate":"2026-03-07","stampHour":"14"}'
```

## `vcard`

vCard 2.1, 3.0 (default) and 4.0 contact payloads with escaping, 75-byte UTF-8 folding and CRLF
line endings. Suggested carrier: `qrcode`.

| Field | Notes |
| --- | --- |
| `version` | `2.1`, `3.0` or `4.0`. |
| `givenName`, `familyName`, `fullName` | `N` and `FN`; `fullName` defaults to `givenName familyName`. |
| `company` / `org`, `jobTitle`, `email`, `phone`, `website` / `url`, `address`, `note` | Optional properties. |

At least one of name, company, email or phone is required.

- `validate_payload("vcard", fields)` adds `capacity: { bytes, qrMaxBytes: { L: 2953, M: 2331, Q: 1663, H: 1273 } }`.
- `parse_payload("vcard", raw)` unfolds lines and returns `{ fields, properties, errors }`.

```bash
symbolgen payload build -p vcard --fields '{"givenName":"Ada","familyName":"Lovelace","company":"Analytical Engines","email":"ada@example.com","phone":"+44 20 7946 0958"}'
```

## Profile helper modules (Rust)

The Rust crate also exposes profile-specific helpers that are not part of the generic JSON
contract:

- `payload::gs1::{list_ais, parse_elements, to_hri, to_fnc1_string, to_digital_link, from_digital_link}`
- `payload::aamva::{list_jurisdictions, find_jurisdiction}`
- `payload::vin::{analyze, check_digit, random_vin, model_year_candidates, normalize_from_barcode}`
- `payload::mrz::{build, parse_text, check_digit, sanitize_mrz_field}` (`build` returns the full
  JSON with `lines`, `checkDigits`, `warnings` and parsed checks)
- `payload::taxstamp::{PROFILES, build, parse, expected_fields}`
- `payload::vcard::{build, parse, capacity_summary}`
