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
`gs1datamatrix`, `gs1qrcode`, `gs1dotcode`, `gs1-128composite`, `gs1composite`.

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
  `value`), `hri`, `fnc1`, `issues`, `normalized`, plus `digitalLink` for URI input.
- Advanced Digital Link decomposition: `gs1::parse_digital_link_uri(uri)` (and the
  `digitalLink` object of `gs1::parse` / `parse_payload`) returns `baseUrl`, `primaryKey`
  (`ai`, `title`, `value`), `qualifiers[]` from path segments, `queryElements[]` from query
  keys that are GS1 AIs, `attributes[]` for non-GS1 query key/value pairs (including
  `linkType`, also lifted to `linkType`), `unknown[]` with reasons for orphan segments or
  invalid keys, and `hasQualifiers` (`true` when qualifiers or query elements exist).
  Element-string input sets `digitalLink: null`.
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

Additional subfiles can be appended with `subfiles` (or `additionalSubfiles`):
`[{ "type": "ZV", "elements": [{ "code": "ZVZ", "value": "ABC123" }], "lines": ["ZCAEXTRA"] }]`.
Entry counts, designator offsets and lengths are recomputed for every subfile. `injectErrors`
applies deliberate faults to the finished payload for scanner robustness tests:
`fieldValue` / `dropField` / `duplicateField` (with optional `subfile` index and `code`),
`separator` / `terminator` (replace `\n` / `\r` with `character`), `truncate` (`chars`),
`subfileLengthDelta` and `subfileOffsetDelta` (`index`, `delta`). Field rewrites refresh the whole
designator table.

```bash
symbolgen payload build -p aamva --fields '{"jurisdiction":"CA","lastName":"DOE","firstName":"JANE","birthDate":"01011990","expiryDate":"01012030"}'
```

`parse_payload("aamva", raw)` returns `{ ok, header, iin, aamvaVersion, jurisdictionVersion,
subfileCount, subfileTypes, cardType, jurisdiction: { code, name, country }, subfiles[], fields,
errors }`. The parser reports malformed entry counts, non-numeric or out-of-range designators and
designator/body type mismatches. `validate_payload("aamva", fields)` performs field-level checks
(card type, real calendar dates, sex/eye/hair colour code sets, USA/CAN country, per-field length
limits, subfile count/types) and attaches a `fix` descriptor where a mechanical fix exists.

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
runs the complete BCBP decoder: `{ ok, formatCode, raw, length, legCount, version, versionLabel,
passengerName, surname, givenNames, electronicTicket, pnr, passengerStatus,
passengerStatusLabel, unique, legs[], security, fields, allFields, checks[], warnings, errors,
referenceYear }`. Every leg carries `pnr`, `from`, `to`, `carrier`, `flightNumber`,
`julianDate`, `flightDate`, `compartment`, `compartmentLabel`, `seat`, `seatRaw`, `sequence`,
`passengerStatus`, `blockSize`, `uniqueSize`, `repeatedSize`, `airlineUse`, airport city/name,
carrier name and the ordered `fields[]` metadata (code, label, item, raw, offset, value, meaning).
`checks[]` reports nine structural checks (`format`, `length`, `legs`, `version`, `airports`,
`julian`, `seat`, `item6`, `security`); conditional and repeated-slot parsing follows IATA
Resolution 792 item 4 and item 10.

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
returns `{ mode: "mpm", payload, entries[], formatIndicator, pointOfInitiation, isDynamic,
crcDeclared, crcComputed, crcValid, errors }`. `symbolgen::payload::emv` also exposes
`currency_name(code)` (ISO 4217 numeric → alphabetic), `mcc_note(code)` and `presets()`.

### Consumer-Presented Mode (EMV QRCPS-CPM v1.0)

Set `"mode": "cpm"` (or provide `applications`) to build a Base64 BER-TLV consumer-presented
payload instead:

| Field | Notes |
| --- | --- |
| `applications[]` | One or two application templates (`61`): `aid` (5–16 bytes, required), optional `label` (`50`), `pan` or `objects` with `5A` (PAN, BCD encoded), `track2` (`57`, hex), `objects: [{ tag, value, encoding }]` and `transparent` objects nested in `63`. |
| `objects[]` | Extra objects inside the application template; `encoding` is `hex`, `ascii`, `utf8`, `bcd` or `auto`. |
| `common` / `commonTransparent` / `otherTemplates` | Optional common data template (`62`), its transparent template (`64`) and additional top-level templates. |

The payload starts with `85 05 "CPV01"`, is Base64-encoded per RFC 4648 and enforces the
one-instance rule for non-repeatable templates and objects. `parse_payload` sniffs CPM payloads
(`hQVDUFY…`), decodes BER-TLV and returns `{ mode: "cpm", payload, base64Valid, formatIndicator,
valid, errors, payloadBytes, applications[] (aid, label, objects, tags, transparent), common,
otherTemplates, entries[] }`; `payload.profiles` and `auto` detection route CPM payloads to
`emv`. The official Annex B Example 1 and Example 2 round-trip byte for byte in
`symbolgen-payload/tests/emv_cpm.rs`.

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
| `surname`, `givenNames` | Upper-cased and transliterated with the full ICAO Doc 9303 Part 3 §6 tables (Latin diacritics and Cyrillic). Unmappable characters become `<` with a warning; CJK names require `nameTransliteration: "pinyin"` or `surnameLatin` / `givenNamesLatin`. |
| `transliterationStyle` | `expanded` (default, e.g. `ä` → `AE`), `simple` (`A`) or `xxsuffix` (`ä` → `AE` with the five ambiguous letters `Ä/Å/Ö/Ü/Ñ` expanded per the XX convention). |
| `cyrillicLanguage` | `russian` (default), `belarusian`, `bulgarian`, `serbian`, `ukrainian` or `macedonian`; selects the language-specific Cyrillic rows (including the Ukrainian first-character rules). |
| `nameTransliteration` | `"pinyin"` (or `pinyin: true`) enables Hanyu Pinyin for Chinese names using the built-in common surname table (polyphonic surnames such as 单 → SHAN, 解 → XIE, 曾 → ZENG, 区 → OU are handled; a warning asks to verify other polyphonic characters). |
| `surnameLatin`, `givenNamesLatin` | Explicit Latin overrides applied before transliteration (or `surnamePinyin` / `givenNamesPinyin` aliases). |
| `documentNumber` | Up to 9 characters (TD1/TD2/TD3/MRVA/MRVB). |
| `birthDate`, `expiryDate` | `YYMMDD`. |
| `sex` | `M`, `F` or `<`. |
| `optionalData` | TD3/MRVA/MRVB; `optionalData1` and `optionalData2` for TD1. |
| `injectError` | Test injection for TD3: `documentNumberCheck`, `birthDateCheck`, `expiryDateCheck`, `composite` or `documentNumberChar`. MRVA supports `documentNumberCheck`. Other formats ignore the option. |

- `build_payload("mrz", fields)` returns the MRZ text (lines joined with `\n`).
- `validate_payload("mrz", fields)` returns `{ ok, issues, canonicalPayload, normalizedFields, checkDigits }`;
  transliteration warnings use severity `warning`, check digit problems use severity `error`.
  Unknown transliteration option values fall back to the defaults with a warning.
- `symbolgen::payload::mrz` exposes `sanitize_mrz_field_with(input, &options)` taking
  `TransliterationOptions { style, cyrillic, pinyin }`; `icao_latin_char` and
  `icao_cyrillic_char` expose the individual table rows.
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

Excise tax-stamp profiles (synthetic TS1, GS1 element strings, GS1 Digital Link, EU 2018/574
unit/aggregated identifiers, documented issuer layouts) with validation, automatic detection,
random test data and expected scan fields. Suggested carriers: `datamatrix`, `qrcode`, `dotcode`,
`code128`, `gs1datamatrix`, `gs1-128`, `gs1dlqrcode`. Every result reports
`authenticationStatus: "not_verified"`; the SDK never claims a stamp is authentic or tax paid.

Select the sub-profile with `fields.profile` (default `synthetic`):

| Profile | Fields | Output |
| --- | --- | --- |
| `synthetic` | `ISS`, `SER`, `CAT`, `REF`, `NAME`, `LOT`, `DATE`, `TIME`, `CTY`, `MFR`, optional `X-*` custom fields | `TS1|KEY=VALUE|...` |
| `gs1` | `gtin`, `sscc`, `productionDate`, `expiryDate`, `lot`, `serial`, `tpc` (AI 235), `internal` (AI 91) | GS1 element string with FNC1 separators; HRI and optional Digital Link |
| `gs1dl` | `host`, `gtin`, `lot`, `serial`, `expiryDate`, `productionDate`, `tpc` | GS1 Digital Link URI (path qualifiers 22 → 10 → 21; AI 235 stands alone) |
| `eu-unit` | `issuerCode`, `serial`, `productCode`, `stampDate`, `stampHour` | EU unit UI (`YYMMDDhh` UTC timestamp, max 50 characters) |
| `eu-aggregated` | `issuerCode`, `serial`, `facilityCode`, `stampDate`, `stampHour` | EU aggregated UI (max 100 characters) |
| `raw` | `text` | Custom raw text |
| `ie-qcswsc`, `allexis-qcall` | — | Parsing-only documented issuer layouts (Ireland QCSWSC v2.04, Allexis QCALL, unit and aggregated levels) |

- `build_payload("taxstamp", fields)` returns the payload string. The Rust function
  `symbolgen::payload::taxstamp::build(profile, &fields)` returns
  `{ ok, profile, builder: { payload, encoderText, displayPayload, hri, digitalLink, timestamp }, authenticationStatus }`.
- `parse_payload("taxstamp", raw)` returns the full model result:
  `{ symbology, profile, profileName, profileVersion, rawPayload, displayPayload, parseStatus,
  fields[], values, unknown, parseStatus, validationErrors[], warnings[], authenticationStatus,
  synthetic, candidates[], hri, digitalLink, detectedProfile, profileForced }`. Automatic
  detection scores every candidate, reports its reason and refuses to guess
  (`parseStatus: "ambiguous"`, `profile: "unknown"`) when two profiles are within 15 confidence
  points; EU payloads also list the aggregated-level reading as a candidate.
- `validate_payload("taxstamp", fields)` validates the selected profile's fields (patterns, GS1
  CSET 82, GTIN/SSCC check digits, dates/times/markets, EU length caps, custom `X-` keys).
- Rust helpers: `taxstamp::{profiles, validate_values, encode, detect, parse, defaults,
  random_values, expected_fields, is_digital_link, read_yymmddhh, gs1_to_digital_link,
  gtin14_from_base, sscc18_from_base}`. `encode(profile, values, symbology, render)` returns
  `{ ok, profile, symbology, payload, displayPayload, hri, digitalLink, encoder, errors, warnings }`;
  `encoder` carries `symbology`, `text`, `scale`, `paddingwidth`, `paddingheight`, `barcolor`,
  `backgroundcolor` and, where applicable, `rotate`, `ecLevel`, `rows`/`columns` or `includetext`.
  `parse(raw, options)` accepts `profileId`, `format`, `issuerCodeLength`, `productCodeLength` and
  `facilityCodeLength`; `expected_fields(profile, values, layout)` returns the independent
  ground-truth field list `[{ id, label, value }]`.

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

## `ndef`

NFC Forum Type 2 / Type 4 NDEF message builder and parser. Suggested carriers: `qrcode`,
`datamatrix`, `azteccode` (payloads are text-safe Base64 or hex).

| Field | Notes |
| --- | --- |
| `kind` | Record type for a single-record shorthand: `uri` (default), `text`, `mime`, `smartposter`, `aar`, `external`, `empty`, `absoluteuri`, `raw`. |
| `uri` / `text` / `language` / `encoding` | URI (compressed with the NFC URI prefix table when a well-known prefix matches) or Text record payload (`encoding` `utf8` default or `utf16`; open type). |
| `mimeType` / `data` | MIME record (`data` is text unless `payloadBase64` is given). |
| `package` | Android Application Record package name. |
| `domainType` / `data` | External record (`domain:type`). |
| `payloadBase64` / `typeBytes` / `tnf` | Generic record fields for `raw` or custom records. |
| `records` | Array of record objects to build a multi-record message (`MB`/`ME` flags and `SR`/`IL` fields are computed). |
| `format` | `base64` (default) or `hex` output encoding for `build_payload`. |

- `ndef::parse_payload(raw)` returns `{ ok, recordCount, size, records[], errors[], encoding, hex }`;
  each record carries `kind`, `tnf`, `id`, and kind-specific fields (`uri`, `text`, `language`,
  `mimeType`, `data`, `package`, `domainType`, nested `records` for Smart Poster).
- `ndef::parse_bytes(&[u8])` parses raw binary NDEF from a tag dump.
- `validate_payload("ndef", fields)` builds a candidate record/message, reports schema errors as
  issues and returns `canonicalPayload` in the requested format; `expected_fields` returns the
  parsed ground-truth record view.

```bash
symbolgen payload build -p ndef --fields '{"kind":"uri","uri":"https://www.example.com"}'
# d1010c55026578616d706c652e636f6d  ({"format":"hex"} gives the same string)
```

## `hibcc`

Health Industry Bar Code (HIBCC) primary data content: `+` + 4-character Labeler Identification
Code (LIC) + product/catalog number (PCN) + mod-43 check character computed over the Code 39
alphabet (`0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-. $/+%`, sum starting at 41). Suggested carriers:
`code128`, `code39`.

| Field | Notes |
| --- | --- |
| `lic` | 4-character Labeler Identification Code (aliases `labelerId`, `labelerIdentificationCode`). |
| `productNumber` | Product/catalog number, 1–18 characters (aliases `pcn`, `productCode`, `catalogNumber`). |
| `checkCharacter` | Optional pre-computed check character (must agree with the calculated value). |

- `hibcc::build(fields)` returns `+LICPCN<check>` (for example `+A123BJC5D6E71G`).
- `hibcc::check_char(data)` returns the check character; `hibcc::parse(raw)` returns
  `{ ok, profile, lic, productNumber, checkCharacter, expectedCheckCharacter, checkValid }` and
  tolerates Code 39 `*...*` wrappers. A tampered check character sets `ok: false`.
- `validate_payload("hibcc", fields)` / `expected_fields` expose `barcodeData`, `lic`,
  `productNumber`, `checkCharacter`.

## `isbt128`

ISBT 128-style blood/tissue product data content (documented data-content subset, not a Code 128
symbology encoder): `=` donation identification number, `>` product code, `}` expiry,
`~` collection (optional), `\` ABO/Rh (optional), followed by `|NNN` where `NNN` is the mod-1023
weighted check value. Suggested carriers: `code128`, `datamatrix`.

| Field | Notes |
| --- | --- |
| `din` | 13 alphanumeric characters (alias `donationIdentificationNumber`). |
| `productCode` | 1–8 alphanumeric characters (alias `product`). |
| `expiryDate` / `expiryDateTime` | `YYMMDD` or `YYYYMMDD`. |
| `collectionDate` / `collectionDateTime` | Optional, 6 or 8 digits. |
| `abo`, `rh` | Optional blood group (`A`, `B`, `AB`, `O`) and Rh (`+` / `-`); `abo: "AB"` is emitted as two characters. |

- `isbt128::check_value(data)` returns the 0–1022 weighted check value: character value
  (`ASCII - 31`) × position weight (`(i % 19) + 2`), summed modulo 1023.
- `isbt128::build(fields)` returns `=DIN>PRODUCT}EXPIRY[~COLLECTION][\ABO]|NNN`;
  `isbt128::parse(raw)` returns `{ ok, profile, fields{din, productCode, expiryDate,
  collectionDate, abo, rh}, checkValue, checkValid }`.

## `uic9183`

UIC 918.3 / TAP TSI Annex B.7–B.12 rail ticket data container (TLB) record sequence. Suggested
carriers: `azteccode`, `pdf417`, `qrcode`, `datamatrix`.

| Field | Notes |
| --- | --- |
| `companyCode` | 4 digits (default `0080`). |
| `ticketKey` | Unambiguous key, up to 20 characters (aliases `key`, `unambiguousKey`). |
| `editionTime` | 12 digits `DDMMYYYYHHMM` (alias `issueTime`). |
| `flags` | 0–7 bitmask, or booleans `international`, `agent`, `specimen`. |
| `editionLanguage`, `secondLanguage` | 2-letter codes (default `en`, second default empty). |
| `layout` | `{ "standard": "RCT2", "fields": [...] }`, or top-level `layoutFields[]`; each field has `line` 0–14, `column` 0–71, `height`/`width` 1–99, `format` 0–9 and `text` (≤ 9999 UTF-8 bytes). |
| `extraRecords` | `[{ "id": "0080VU", "version": "01", "data": "..." }]` raw carrier records appended after the layout. |

- `uic9183::build(fields)` returns the record stream starting with `U_HEAD` (53 characters),
  followed by `U_TLAY` and any extra records. International tickets require layout standard
  `RCT2`; parse flags violations in `errors[]`.
- `uic9183::parse(raw)` returns `{ ok, profile, recordCount, header{companyCode, ticketKey,
  editionTime, editionDateTime, flags, international, agent, specimen, editionLanguage,
  secondLanguage, length}, layout{layoutStandard, fieldCount, length, fields[]}, records[], errors[] }`.
- `uic9183::looks_like(raw)` recognises the `U_HEAD` prefix for `parse_payload("auto", …)`.
- Detached sealing helpers `uic9183::sign_payload(payload, key)` and
  `uic9183::verify_payload(payload, signature, public_key)` reuse the deterministic ECDSA P-256 /
  SHA-256 scheme shared with BCBP; they sign the barcode text as a companion value.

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
- `payload::gs1::parse_digital_link_uri`
- `payload::ndef::{build_payload, parse_payload, parse_bytes, expected_fields}`
- `payload::hibcc::{build, parse, check_char}`
- `payload::isbt128::{build, parse, check_value}`
- `payload::uic9183::{build, parse, looks_like, sign_payload, verify_payload, expected_fields}`
