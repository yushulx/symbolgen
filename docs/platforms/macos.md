# macOS guide

## Download

[`symbolgen-macos-arm64.tar.gz`](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-macos-arm64.tar.gz)
(Apple Silicon, built with `aarch64-apple-darwin`).

```bash
curl -LO https://github.com/yushulx/symbolgen/releases/latest/download/SHA256SUMS.txt
curl -LO https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-macos-arm64.tar.gz
shasum -a 256 -c SHA256SUMS.txt --ignore-missing
mkdir -p symbolgen && tar -xzf symbolgen-macos-arm64.tar.gz -C symbolgen
```

Archive layout:

```text
symbolgen/
├── include/symbolgen.h       C header (cbindgen generated)
├── lib/libsymbolgen.dylib    Dynamic library
├── lib/libsymbolgen.a        Static library
├── README.md
├── LICENSE-MIT
├── LICENSE-APACHE
├── NOTICE
└── LICENSES/BWIPP-MIT.txt
```

## C example

```c
#include <stdio.h>
#include "symbolgen.h"

int main(void) {
    const char *req = "{\"symbology\":\"qrcode\",\"text\":\"HELLO\",\"scale\":8}";
    SymbolGenBuffer png = {0};
    if (symbolgen_render_png(req, &png) != 0) {
        char *err = symbolgen_last_error();
        fprintf(stderr, "error: %s\n", err ? err : "unknown");
        symbolgen_free_string(err);
        return 1;
    }
    FILE *f = fopen("hello.png", "wb");
    fwrite(png.data, 1, png.len, f);
    fclose(f);
    printf("wrote hello.png (%zu bytes)\n", (size_t)png.len);
    symbolgen_free_buffer(png);
    return 0;
}
```

With the dynamic library:

```bash
clang app.c -Iinclude -Llib -lsymbolgen -Wl,-rpath,@executable_path/lib -o app
./app
# or: DYLD_LIBRARY_PATH=lib ./app
```

With the static library:

```bash
clang app.c -Iinclude lib/libsymbolgen.a -o app-static
```

## Swift

1. Add `lib/libsymbolgen.a` to the target's **Link Binary With Libraries** (or `libsymbolgen.dylib`
   and embed it under **Frameworks**).
2. Add `include/` to **Header Search Paths**.
3. Create a bridging header and select it as **Objective-C Bridging Header**:

   ```c
   // SymbolGen-Bridging-Header.h
   #include "symbolgen.h"
   ```

4. Wrap the C API with helpers that always release native memory:

```swift
import Foundation

enum SymbolGenError: Error {
    case native(String)
}

struct SymbolGen {
    static func version() -> String {
        guard let ptr = symbolgen_version() else { return "" }
        defer { symbolgen_free_string(ptr) }
        return String(cString: ptr)
    }

    static func lastError() -> String {
        guard let ptr = symbolgen_last_error() else { return "unknown error" }
        defer { symbolgen_free_string(ptr) }
        return String(cString: ptr)
    }

    static func renderSVG(_ requestJson: String) throws -> String {
        guard let ptr = symbolgen_render_svg(requestJson) else {
            throw SymbolGenError.native(lastError())
        }
        defer { symbolgen_free_string(ptr) }
        return String(cString: ptr)
    }

    static func renderPNG(_ requestJson: String) throws -> Data {
        var buffer = SymbolGenBuffer(data: nil, len: 0)
        guard symbolgen_render_png(requestJson, &buffer) == 0 else {
            throw SymbolGenError.native(lastError())
        }
        defer { symbolgen_free_buffer(buffer) }
        guard let data = buffer.data else { return Data() }
        return Data(bytes: data, count: Int(buffer.len))
    }

    static func structure(_ requestJson: String) throws -> [String: Any] {
        guard let ptr = symbolgen_encode_json(requestJson) else {
            throw SymbolGenError.native(lastError())
        }
        defer { symbolgen_free_string(ptr) }
        let data = Data(String(cString: ptr).utf8)
        return (try JSONSerialization.jsonObject(with: data)) as? [String: Any] ?? [:]
    }
}

let request = "{\"symbology\":\"qrcode\",\"text\":\"HELLO\",\"scale\":8}"
let png = try SymbolGen.renderPNG(request)
try png.write(to: URL(fileURLWithPath: "hello.png"))
print("SymbolGen \(SymbolGen.version()): \(png.count) PNG bytes")
```

- `string` results are freed with `symbolgen_free_string`; PNG results with
  `symbolgen_free_buffer`. Never release the same pointer twice.
- Errors are stored per thread. Call `lastError()` on the same thread that made the failed call.
- For payload profiles, call `symbolgen_payload_build`, `symbolgen_payload_validate`,
  `symbolgen_payload_parse`, `symbolgen_payload_apply_fix` or `symbolgen_payload_expected` the same
  way and free the returned string.

### Swift Package Manager (system library target)

Create a system library target with a module map:

```c
// Sources/CSymbolGen/module.modulemap
module CSymbolGen {
    header "symbolgen.h"
    link "symbolgen"
    export *
}
```

Add `-L<path-to>/lib` to the target's linker settings and `-I<path-to>/include` to its header
search paths, then `import CSymbolGen`.

## Distribution notes

- Downloaded archives may carry the `com.apple.quarantine` extended attribute. Remove it if the
  loader refuses the dylib: `xattr -dr com.apple.quarantine symbolgen/`.
- When embedding `libsymbolgen.dylib` in a hardened-runtime or sandboxed app, sign it with your
  team identity (or ad-hoc `codesign --force --sign - lib/libsymbolgen.dylib`) and enable
  **Embed & Sign**.
- The static library avoids runtime loading and signing entirely and is recommended for App Store
  builds.

## Rust and CLI

```bash
cargo build -p symbolgen-ffi --release
cargo install --path crates/symbolgen-cli
symbolgen encode -s qrcode -t HELLO -f png -o hello.png
```

All functions and JSON options are documented in the [C ABI reference](../api/c-abi.md).
