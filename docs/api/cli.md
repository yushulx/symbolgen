# CLI reference

The `symbolgen-cli` crate installs the `symbolgen` binary:

```bash
cargo install --path crates/symbolgen-cli
# or run without installing:
cargo run -p symbolgen-cli -- encode -s qrcode -t HELLO -f svg
```

```text
SymbolGen: barcodes, MRZ and structured payload generator

Usage: symbolgen <COMMAND>

Commands:
  encode       Encode a symbol and render it
  payload      Validate, build or parse structured payloads
  dataset      Generate reproducible synthetic datasets (benchmark schemas and ZIP archives)
  symbologies  List supported symbology names
  profiles     List supported structured payload profiles
  help         Print this message or the help of the given subcommand(s)

Options:
  -h, --help     Print help
  -V, --version  Print version
```

Exit status is `0` on success and `1` on failure; errors are printed to stderr as `error: <message>`.

## `symbolgen encode`

```text
Usage: symbolgen encode [OPTIONS] --symbology <SYMBOLOGY> --text <TEXT>

Options:
  -s, --symbology <SYMBOLOGY>  Symbology name (for example qrcode, code128, gs1datamatrix)
  -t, --text <TEXT>            Text/payload to encode. Use "-" to read from stdin
      --options <OPTIONS>      Flat JSON options object
  -f, --format <FORMAT>        Output format [default: png] [possible values: png, svg, matrix, json]
  -o, --output <OUTPUT>        Output file; stdout when omitted (binary formats require a file)
  -h, --help                   Print help
```

`--options` is a JSON object merged with `symbology` (from `-s`) and `text` (from `-t`). It accepts
the same keys as the [C ABI request JSON](c-abi.md#request-json).

| Format | Output |
| --- | --- |
| `png` | PNG bytes. Requires `-o/--output`; writing binary PNG to a terminal is rejected. |
| `svg` | SVG document, printed to stdout or written to `--output`. |
| `matrix` | One-line JSON `{width, height, modules}` with the core module matrix. |
| `json` | Pretty-printed structure-annotated `Symbol` JSON. |

Examples:

```bash
# SVG to stdout
symbolgen encode -s qrcode -t HELLO -f svg > hello.svg

# PNG to a file with options (height is in millimetres for linear codes)
symbolgen encode -s code128 -t ABC123 --options '{"height":12,"scale":3}' -f png -o code128.png

# GS1 Data Matrix with an element string
symbolgen encode -s gs1datamatrix -t '(01)09506000134352(10)L2601A' -f png -o gs1.png

# Read the payload from stdin
printf 'HELLO' | symbolgen encode -s qrcode -t - -f matrix

# Structure JSON for visualizers
symbolgen encode -s qrcode -t HELLO --options '{"ecLevel":"H","mask":0}' -f json -o symbol.json
```

## `symbolgen payload`

### `payload validate`

```text
Usage: symbolgen payload validate [OPTIONS] --profile <PROFILE>

Options:
  -p, --profile <PROFILE>
  -f, --fields <FIELDS>    Fields JSON
  -i, --input <INPUT>      Read fields JSON from a file
```

Prints the pretty-printed ValidationResult JSON. When neither `--fields` nor `--input` is given,
fields are read from stdin (`-f -` also reads stdin).

```bash
symbolgen payload validate -p gs1 --fields '{"gtin":"0950600013435","lot":"L2601A"}'
```

```json
{
  "ok": true,
  "issues": [],
  "canonicalPayload": "(01)09506000134352(10)L2601A",
  "normalizedFields": {
    "elements": [
      { "ai": "01", "value": "09506000134352" },
      { "ai": "10", "value": "L2601A" }
    ]
  }
}
```

A failing validation returns `ok: false` and issue objects with an optional fix:

```bash
symbolgen payload validate -p vin --fields '{"vin":"1HGCM82643A004352"}'
```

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
  ]
}
```

### `payload build`

```text
Usage: symbolgen payload build [OPTIONS] --profile <PROFILE>

Options:
  -p, --profile <PROFILE>
  -f, --fields <FIELDS>
  -i, --input <INPUT>
```

Prints the canonical payload string followed by a newline.

```bash
symbolgen payload build -p vin --fields '{"wmi":"1HG","vds":"CM826","year":"2003","plant":"A","serial":"004352"}'
# 1HGCM82633A004352

symbolgen payload build -p emv --fields '{"pointOfInitiation":"12","merchantName":"Test Merchant","merchantCity":"Beijing","mcc":"5411","currency":"156","country":"CN","amount":"12.50","guid":"A0000000031010"}'
```

### `payload parse`

```text
Usage: symbolgen payload parse [OPTIONS] --profile <PROFILE>

Options:
  -p, --profile <PROFILE>
  -r, --raw <RAW>        Raw payload text; "-" reads stdin
  -i, --input <INPUT>    Read raw payload text from a file
```

Prints the pretty-printed ParseResult JSON. Pass `-p auto` to sniff the profile; MRZ text must
contain complete lines (use `--input` or a shell newline for multi-line MRZ data).

```bash
symbolgen payload parse -p gs1 --raw '0109506000134352'
```

```json
{
  "inputKind": "elementString",
  "elements": [{ "ai": "01", "title": "GTIN", "value": "09506000134352" }],
  "hri": "(01)09506000134352",
  "fnc1": "0109506000134352",
  "issues": [],
  "normalized": [{ "ai": "01", "value": "09506000134352" }]
}
```

### `payload fix`

```text
Usage: symbolgen payload fix [OPTIONS] --fields <FIELDS> --fix <FIX>

Options:
  -f, --fields <FIELDS>  Fields JSON
  -x, --fix <FIX>        Fix descriptor JSON, for example {"action":"setVin","vin":"..."}
```

Prints the updated fields JSON.

```bash
symbolgen payload fix -f '{"vin":"1HGCM82643A004352"}' -x '{"action":"setVin","vin":"1HGCM82633A004352"}'
```

```json
{
  "vin": "1HGCM82633A004352"
}
```

## `symbolgen symbologies`

Prints the 50 supported symbology names, one per line:

```text
qrcode
gs1qrcode
gs1dlqrcode
...
auspost
patch
```

## `symbolgen dataset barcode`

Generates a reproducible barcode stress dataset in the `barcode-benchmark/1.0` schema:

```bash
symbolgen dataset barcode --seed monday --samples 4 --symbols 4 --symbology mixed --preset mixed --zip barcode-stress.zip
symbolgen dataset barcode --seed clean --samples 1 --symbology qrcode --preset clean --out out-dir
```

Options: `--seed`, `--samples` (1-60), `--symbols` (1-16, defaults from the preset), `--symbology`
(canonical name or `mixed`), `--payload` (pinned payload), `--preset` (`clean`, `easy`, `medium`,
`hard`, `mixed`), `--degradations '<json>'` (overrides preset ranges), `--backgrounds <dir>`
(optional `<name>.webp` / `<name>.png` artwork), `--zip <file>` (STORE archive with PNG samples and
`annotations.json`), `--out <dir>` (individual PNG files plus `annotations.json`) and
`--generated <timestamp>`. See [synth.md](synth.md) for the schema, degradation ids and presets.

## `symbolgen profiles`

Prints the payload profile metadata as a single JSON array line (formatted here for readability):

```json
[
  { "id": "gs1", "description": "GS1 Application Identifier element strings and Digital Link URIs",
    "symbologies": ["gs1-128", "gs1datamatrix", "gs1qrcode", "gs1dotcode", "gs1-128composite"] },
  { "id": "aamva", "description": "AAMVA DL/ID Card Design Standard (v8/v9/v10)", "symbologies": ["pdf417"] },
  { "id": "bcbp", "description": "IATA Resolution 792 Bar Coded Boarding Pass",
    "symbologies": ["pdf417", "azteccode", "qrcode", "datamatrix"] },
  { "id": "emv", "description": "EMVCo Merchant-Presented Mode payment QR TLV payload", "symbologies": ["qrcode"] },
  { "id": "vin", "description": "ISO 3779 / FMVSS 115 Vehicle Identification Number",
    "symbologies": ["code39", "code128", "qrcode", "datamatrix"] },
  { "id": "mrz", "description": "ICAO Doc 9303 Machine Readable Zone (TD1/TD2/TD3/MRVA/MRVB) text and document datasets",
    "symbologies": ["pdf417", "azteccode", "qrcode", "datamatrix"] },
  { "id": "taxstamp", "description": "Excise tax-stamp profiles (TS1, GS1, GS1 Digital Link, EU 2018/574, raw)",
    "symbologies": ["datamatrix", "qrcode", "dotcode", "code128", "gs1datamatrix"] },
  { "id": "vcard", "description": "vCard 2.1 / 3.0 / 4.0 contact payload", "symbologies": ["qrcode"] }
]
```
