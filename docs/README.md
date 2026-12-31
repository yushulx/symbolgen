# SymbolGen documentation

SymbolGen is a pure-Rust generator for barcodes, 2D codes, structured payloads and
machine-readable marks. One code base builds for Windows, Linux, macOS, Android, iOS and
WebAssembly without C toolchain dependencies.

## Documentation map

| Document | What it covers |
| --- | --- |
| **Getting started** (this page) | SDK downloads, archive layout, checksum verification, quick start |
| [Supported symbols and constants](api/symbologies.md) | All 61 symbology identifiers, Rust variants, C macros and the 12 payload/document profiles including MRZ |
| [Document templates](api/templates.md) | 12 label/card/MRZ/tax-stamp templates, PNG output, logo budget checks |
| [Non-barcode marks](api/marks.md) | MICR, OMR, calibration charts, print-quality card, OCR receipt, stamp, signature, microtext |
| [C ABI reference](api/c-abi.md) | Every exported C function, struct ownership, error handling, request JSON |
| [Rust API reference](api/rust.md) | Facade functions, `EncodeOptions`, `RenderOptions`, `Symbol` IR, payload API, synth feature |
| [CLI reference](api/cli.md) | `symbolgen encode`, `payload`, `dataset`, `template`, `mark`, `art-qr`, `symbologies`, `profiles`, `templates`, `marks` |
| [Payload profiles](api/payload-profiles.md) | Field names, validation, fixes, parsing and expected output for all 12 profiles |
| [Synthetic datasets](api/synth.md) | Barcode/MRZ benchmark datasets, tax-stamp scene rendering, WASM/CLI/Rust APIs |
| [Architecture](ARCHITECTURE.md) | Data flow, encoder design, renderer, bindings |
| [Windows guide](platforms/windows.md) | DLL / static library, C, C#, MSVC examples |
| [Linux guide](platforms/linux.md) | Shared / static library, GCC example, rpath and install notes |
| [macOS guide](platforms/macos.md) | Apple Silicon and Intel libraries, C, Swift, universal binary |
| [Android guide](platforms/android.md) | `jniLibs`, `com.symbolgen.SymbolGen` Java wrapper, Kotlin example, NDK C ABI |
| [iOS guide](platforms/ios.md) | Static library, Swift bridging header, XCFramework recipe |
| [Web guide](platforms/web.md) | Native ESM and classic global JavaScript APIs, wasm-bindgen exports, hosting and CSP |

Live demos built with SymbolGen are listed in the [README](../README.md#live-demos) and hosted on
[Dynamsoft CodePool](https://www.dynamsoft.com/codepool/).

## SDK downloads

Official builds are attached to [GitHub Releases](https://github.com/yushulx/symbolgen/releases).
Every link below resolves to the newest release, and every tag `vX.Y.Z` keeps the same asset names.

| Platform | Architecture | Release asset | Archive contents | Guide |
| --- | --- | --- | --- | --- |
| Windows | x64 | [`symbolgen-windows-x64.zip`](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-windows-x64.zip) | `include/symbolgen.h`, `lib/symbolgen.dll`, `lib/symbolgen.dll.lib`, `lib/symbolgen.lib` | [Windows](platforms/windows.md) |
| Linux | x86_64 | [`symbolgen-linux-x64.tar.gz`](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-linux-x64.tar.gz) | `include/symbolgen.h`, `lib/libsymbolgen.so`, `lib/libsymbolgen.a` | [Linux](platforms/linux.md) |
| macOS | Apple Silicon (arm64) | [`symbolgen-macos-arm64.tar.gz`](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-macos-arm64.tar.gz) | `include/symbolgen.h`, `lib/libsymbolgen.dylib`, `lib/libsymbolgen.a` | [macOS](platforms/macos.md) |
| Android | arm64-v8a, armeabi-v7a, x86_64 | [`symbolgen-android.tar.gz`](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-android.tar.gz) | `jniLibs/<abi>/libsymbolgen.so`, `java/com/symbolgen/SymbolGen.java`, `include/symbolgen.h` | [Android](platforms/android.md) |
| iOS | arm64 device | [`symbolgen-ios.tar.gz`](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-ios.tar.gz) | `include/symbolgen.h`, `lib/libsymbolgen.a` | [iOS](platforms/ios.md) |
| Web / Node | wasm32 | [`symbolgen-web.tar.gz`](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-web.tar.gz) | ESM and classic-script browser builds, Node.js entry points (`symbolgen.node.mjs`, `symbolgen-synth.node.mjs`), base and synth wasm binaries, TypeScript declarations, `package.json` | [Web](platforms/web.md) |
| Checksums | — | [`SHA256SUMS.txt`](https://github.com/yushulx/symbolgen/releases/latest/download/SHA256SUMS.txt) | SHA-256 of every archive in the release | — |

Every archive also contains `README.md`, `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`,
`LICENSES/BWIPP-MIT.txt`, `LICENSES/OCR-B-OFL.txt` and `LICENSES/Lato-OFL.txt`.

Verify a download before unpacking:

```bash
# Linux
curl -LO https://github.com/yushulx/symbolgen/releases/latest/download/SHA256SUMS.txt
curl -LO https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-linux-x64.tar.gz
sha256sum -c SHA256SUMS.txt --ignore-missing
tar -xzf symbolgen-linux-x64.tar.gz
```

```powershell
# Windows PowerShell
Invoke-WebRequest -Uri https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-windows-x64.zip -OutFile symbolgen-windows-x64.zip
Invoke-WebRequest -Uri https://github.com/yushulx/symbolgen/releases/latest/download/SHA256SUMS.txt -OutFile SHA256SUMS.txt
(Get-FileHash .\symbolgen-windows-x64.zip -Algorithm SHA256).Hash
Expand-Archive .\symbolgen-windows-x64.zip -DestinationPath symbolgen
```

Release tags follow `vX.Y.Z` and match the workspace version in `Cargo.toml` (currently `0.4.1`).
Archives are written with fixed timestamps so identical inputs produce identical files and stable
checksums.

## Quick start

### C / C++ / C#

```c
#include <stdio.h>
#include <stdlib.h>
#include "symbolgen.h"

int main(void) {
    SymbolGenBuffer png = {0};
    const char *req = "{\"symbology\":\"qrcode\",\"text\":\"HELLO\",\"scale\":8}";
    if (symbolgen_render_png(req, &png) != 0) {
        char *err = symbolgen_last_error();
        fprintf(stderr, "error: %s\n", err ? err : "unknown");
        symbolgen_free_string(err);
        return 1;
    }
    FILE *f = fopen("hello.png", "wb");
    fwrite(png.data, 1, png.len, f);
    fclose(f);
    symbolgen_free_buffer(png);
    return 0;
}
```

### Rust

```rust
use symbolgen::{render_png, EncodeOptions, SymbologyId, encode_with_options};

let symbol = encode_with_options(
    SymbologyId::QrCode,
    "HELLO",
    &EncodeOptions { ec_level: Some("H".into()), ..Default::default() },
)?;
let png = render_png(&symbol, &Default::default())?;
```

### CLI

```bash
cargo install --path crates/symbolgen-cli
symbolgen encode -s qrcode -t HELLO -f svg > hello.svg
symbolgen payload build -p vin --fields '{"wmi":"1HG","vds":"CM826","year":"2003","plant":"A","serial":"004352"}'
```

### Web

```js
import { SymbolGen } from './vendor/symbolgen/symbolgen.mjs';

const sg = await SymbolGen.init({ wasmUrl: './vendor/symbolgen/symbolgen_bg.wasm' });
const png = sg.toPng({ symbology: 'qrcode', text: 'HELLO', scale: 8 }); // Uint8Array
```

See the [Web guide](platforms/web.md) for the classic-script global API and hosting requirements.

## Building from source

```bash
cargo test --workspace
cargo build -p symbolgen-ffi --release
cargo build -p symbolgen-wasm --target wasm32-unknown-unknown --release
```

`tools/package_release.py` produces the exact archives listed above; the
[release workflow](../.github/workflows/release.yml) runs it for every target and publishes a
GitHub Release on tags matching `v*`.
