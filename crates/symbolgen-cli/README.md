# symbolgen-cli

Command-line interface for [SymbolGen](https://github.com/yushulx/symbolgen).

## Commands

```bash
# Encode and render any of the 60 supported symbologies
symbolgen encode --symbology qrcode --text HELLO --scale 8 --out hello.png
symbolgen encode --symbology gs1-128 --text "(01)09506000134352(10)L2601A" --svg out.svg

# Inspect supported symbologies and payload profiles
symbolgen symbologies
symbolgen profiles

# Validate, build, parse and repair structured payloads
symbolgen payload validate -p vin --fields '{"vin":"1HGCM82643A004352"}'
symbolgen payload build -p taxstamp --fields '{"profile":"eu-unit","issuerCode":"TESTEU","serial":"TST000001","productCode":"42Gf","stampDate":"2026-03-07","stampHour":"14"}'
symbolgen payload parse -p auto --raw 'https://id.gs1.org/01/09506000134352/10/L2601A'

# Render document templates and non-barcode marks (PNG, PDF or metadata JSON)
symbolgen templates
symbolgen template gs1_shipping_label --request '{"fields":{"sscc":"109506000000000017"}}' -f pdf -o label.pdf
symbolgen marks
symbolgen mark omr --request '{"fields":{"questions":20,"options":4}}' -f png -o omr.png
symbolgen art-qr --request '{"text":"https://example.com"}' -f json

# Generate deterministic degraded datasets with barcode-benchmark/1.0 ground truth
symbolgen dataset barcode --seed codepool --samples 4 --symbols 4 --preset mixed \
  --backgrounds ./backgrounds --zip barcode-stress.zip
```

## Documentation

- [Repository](https://github.com/yushulx/symbolgen)
- [CLI reference](https://github.com/yushulx/symbolgen/blob/main/docs/api/cli.md)
- [Templates and PDF](https://github.com/yushulx/symbolgen/blob/main/docs/api/templates.md)
- [Non-barcode marks](https://github.com/yushulx/symbolgen/blob/main/docs/api/marks.md)
- [Payload profiles](https://github.com/yushulx/symbolgen/blob/main/docs/api/payload-profiles.md)

## License

Licensed under either of MIT or Apache-2.0 at your option. See `LICENSE-MIT`, `LICENSE-APACHE` and
`NOTICE`.
