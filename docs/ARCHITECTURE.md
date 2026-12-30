# SymbolGen Architecture

## Data flow

```
JSON / Rust structs ──► symbolgen-core ──► Symbol IR ──► symbolgen-render ──► RGBA / PNG / SVG
        │                     ▲
        │                     └── golden module matrices
        └──► symbolgen-payload ──► canonical payload text ──► symbolgen-core
```

`Symbol` is a structure-annotated intermediate representation:

- `geometry`: `Linear` runs, `LinearVariable` bar heights (postal codes), `Matrix` bitmaps or
  `HexGrid` (MaxiCode).
- `segments`: named regions with roles and groups used by structure visualizers.
- `codewords`: optional codeword / parity metadata with repair budgets.
- `meta`: symbology, version, EC level, mask, rows/columns, AIM symbology identifier, HRI and quiet
  zone.

## Encoder design

Every encoder is implemented in Rust in `symbolgen-core/src/encoders/`. There are no C or
JavaScript runtime dependencies. Third-party attribution is recorded in `NOTICE` and `LICENSES/`.

### GS1-128 Composite

The composite encoder implements GS1 General Specifications section 5.11:

- Method selection (method 10 date/AI 10, method 11 AI 90, freeform method 0).
- Character-set state machine over numeric, alphanumeric, ISO646 and alpha modes with lookahead
  latching, fill pattern padding and numeric/alpha shift prefixes.
- CC-A base-928 conversion into MicroPDF417 compact rows, CC-B byte stream into MicroPDF417 compact
  rows, and CC-C byte stream into PDF417 compact component rows with automatic CC-A → CC-B → CC-C
  capacity upgrades.
- Composite assembly with the linear GS1-128 row, inverted separator row, horizontal padding and
  row heights expressed in the final matrix bitmap.

## Renderer

`symbolgen-render` maps geometry primitives to integer rectangles (or paths in SVG) at exact
module boundaries. HRI text uses a built-in 5x7 bitmap font emitted as vector rectangles so SVG
output is identical on every platform. Rotation is an exact pixel partition for N/R/L/I
orientations.

## Payload profiles

`symbolgen-payload` separates the payload contract from the symbology carrier: a profile produces
canonical text (or GS1 FNC1 bytes) plus validation issues with optional fix descriptors, and can
parse raw payloads back into structured fields with checksum verdicts.

## Synthetic datasets

`symbolgen-synth` (and its optional facade re-export `symbolgen::synth`) layers deterministic
dataset generation on top of the encoders and payload profiles: a seeded mulberry32 RNG,
homography/cylinder warps, printing artefacts, camera degradations, computed ground-truth quads,
benchmark annotations (`barcode-benchmark/1.0`,
`mrz-benchmark/1.0`) and STORE-only ZIP archives. `symbolgen-synth-wasm` exposes it through a
dedicated WebAssembly module (`symbolgen_synth_bg.wasm`) so the base encoding bundle stays small.
See `docs/api/synth.md`.

## Bindings

- `symbolgen-ffi`: C ABI with panic guards and thread-local error reporting.
- `symbolgen-wasm`: flat JSON request API over `wasm-bindgen`, the ESM wrapper (`symbolgen.mjs`)
  and the classic-script global API (`symbolgen-global.js`).
- `symbolgen-synth-wasm`: dedicated synth bindings and the asynchronous global
  `window.SymbolGenSynth` API (`symbolgen-synth-global.js`).
- `symbolgen-cli`: clap front end over the Rust facade, including `dataset barcode`.
