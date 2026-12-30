# iOS guide

## Download

[`symbolgen-ios.tar.gz`](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-ios.tar.gz)
(arm64 device, built with `aarch64-apple-ios`).

```bash
curl -LO https://github.com/yushulx/symbolgen/releases/latest/download/SHA256SUMS.txt
curl -LO https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-ios.tar.gz
shasum -a 256 -c SHA256SUMS.txt --ignore-missing
mkdir -p symbolgen && tar -xzf symbolgen-ios.tar.gz -C symbolgen
```

Archive layout:

```text
symbolgen/
├── include/symbolgen.h     C header (cbindgen generated)
├── lib/libsymbolgen.a      Static library for arm64 iOS devices
├── README.md
├── LICENSE-MIT
├── LICENSE-APACHE
├── NOTICE
└── LICENSES/BWIPP-MIT.txt
```

Apps should link the static library; it is self-contained and needs no embedded dynamic library.

## Xcode integration

1. Drag `lib/libsymbolgen.a` into the target's **Frameworks, Libraries, and Embedded Content**
   (choose **Do Not Embed**).
2. Add `include/` to **Header Search Paths** (for example `$(PROJECT_DIR)/vendor/symbolgen/include`).
3. Create a bridging header and select it as **Objective-C Bridging Header**:

   ```c
   // SymbolGen-Bridging-Header.h
   #include "symbolgen.h"
   ```

4. Call the C API from Swift:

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

    static func renderPNG(_ requestJson: String) throws -> Data {
        var buffer = SymbolGenBuffer(data: nil, len: 0)
        guard symbolgen_render_png(requestJson, &buffer) == 0 else {
            throw SymbolGenError.native(lastError())
        }
        defer { symbolgen_free_buffer(buffer) }
        guard let data = buffer.data else { return Data() }
        return Data(bytes: data, count: Int(buffer.len))
    }

    static func renderSVG(_ requestJson: String) throws -> String {
        guard let ptr = symbolgen_render_svg(requestJson) else {
            throw SymbolGenError.native(lastError())
        }
        defer { symbolgen_free_string(ptr) }
        return String(cString: ptr)
    }
}

let request = "{\"symbology\":\"qrcode\",\"text\":\"HELLO\",\"scale\":8}"
let png = try SymbolGen.renderPNG(request)
try png.write(to: URL(fileURLWithPath: NSTemporaryDirectory()).appendingPathComponent("hello.png"))
```

Generate on a background queue for batch work (for example dozens of test images) and hop back to
the main queue to update `UIImage` or views. Calls are thread-safe; error messages are per thread.

## Simulator and XCFramework

The release archive ships the device slice only. To run on the iOS Simulator (Apple Silicon) or to
ship an XCFramework, build both slices from source on a Mac:

```bash
rustup target add aarch64-apple-ios aarch64-apple-ios-sim
cargo build -p symbolgen-ffi --release --target aarch64-apple-ios
cargo build -p symbolgen-ffi --release --target aarch64-apple-ios-sim

xcodebuild -create-xcframework \
  -library target/aarch64-apple-ios/release/libsymbolgen.a \
  -headers crates/symbolgen-ffi/include \
  -library target/aarch64-apple-ios-sim/release/libsymbolgen.a \
  -headers crates/symbolgen-ffi/include \
  -output target/SymbolGen.xcframework
```

Then drag `SymbolGen.xcframework` into the project instead of the loose `.a` and header folder.

## Payload profiles and structure JSON

All C ABI functions are available on iOS, including `symbolgen_encode_json` for the
structure-annotated Symbol JSON and the `symbolgen_payload_*` family. Remember to release every
returned string with `symbolgen_free_string` (or use `defer` in Swift as shown above). See the
[C ABI reference](../api/c-abi.md) and [payload profiles](../api/payload-profiles.md).

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| Undefined symbols `_symbolgen_*` | `lib/libsymbolgen.a` is not linked to the target, or the bridging header was not set. |
| `Building for iOS Simulator, but linking in object file built for iOS` | Build the simulator slice (`aarch64-apple-ios-sim`) or create the XCFramework as shown above. |
| App crashes on a null result | Check for `NULL` before creating a Swift `String`; read `symbolgen_last_error()` for the message. |
