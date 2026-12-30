# Linux guide

## Download

[`symbolgen-linux-x64.tar.gz`](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-linux-x64.tar.gz)
(x86_64, built with `x86_64-unknown-linux-gnu`).

```bash
curl -LO https://github.com/yushulx/symbolgen/releases/latest/download/SHA256SUMS.txt
curl -LO https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-linux-x64.tar.gz
sha256sum -c SHA256SUMS.txt --ignore-missing
mkdir -p symbolgen && tar -xzf symbolgen-linux-x64.tar.gz -C symbolgen
```

Archive layout:

```text
symbolgen/
├── include/symbolgen.h     C header (cbindgen generated)
├── lib/libsymbolgen.so     Shared library
├── lib/libsymbolgen.a      Static library
├── README.md
├── LICENSE-MIT
├── LICENSE-APACHE
├── NOTICE
└── LICENSES/BWIPP-MIT.txt
```

Requirements: x86_64 Linux (glibc-based). The library has no runtime dependencies beyond
libc/libm/libdl/libpthread. The release archive is built on GitHub's Ubuntu runner; if your
distribution ships an older glibc and reports a versioned symbol error, rebuild from source on
that distribution.

## C example

`app.c`:

```c
#include <stdio.h>
#include <stdlib.h>
#include "symbolgen.h"

int main(void) {
    const char *req = "{\"symbology\":\"qrcode\",\"text\":\"HELLO\",\"ecLevel\":\"H\",\"scale\":8}";
    SymbolGenBuffer png = {0};
    if (symbolgen_render_png(req, &png) != 0) {
        char *err = symbolgen_last_error();
        fprintf(stderr, "error: %s\n", err ? err : "unknown");
        symbolgen_free_string(err);
        return 1;
    }
    FILE *f = fopen("hello.png", "wb");
    if (!f) {
        symbolgen_free_buffer(png);
        return 1;
    }
    fwrite(png.data, 1, png.len, f);
    fclose(f);
    printf("wrote hello.png (%zu bytes)\n", (size_t)png.len);
    symbolgen_free_buffer(png);
    return 0;
}
```

Build against the shared library with an rpath so the executable finds `lib/libsymbolgen.so`
relative to itself (`$ORIGIN` works without setting `LD_LIBRARY_PATH`):

```bash
gcc app.c -Iinclude -Llib -lsymbolgen -Wl,-rpath,'$ORIGIN/lib' -o app
./app
```

Or use `LD_LIBRARY_PATH`:

```bash
gcc app.c -Iinclude -Llib -lsymbolgen -o app
LD_LIBRARY_PATH=lib ./app
```

Static linking:

```bash
gcc app.c -Iinclude lib/libsymbolgen.a -lpthread -ldl -lm -o app-static
```

## System-wide installation

```bash
sudo cp lib/libsymbolgen.so /usr/local/lib/
sudo ldconfig
sudo cp include/symbolgen.h /usr/local/include/
gcc app.c -lsymbolgen -o app
```

## C++ and other languages

The header is C-compatible; in C++ wrap the `extern "C"` declarations or include `symbolgen.h`
inside `extern "C" { ... }` if your build does not do it automatically. Python `ctypes`, Node.js
FFI or Go `cgo` can load `libsymbolgen.so` directly. All functions and request options are listed
in the [C ABI reference](../api/c-abi.md).

## Rust and CLI

```bash
cargo build -p symbolgen-ffi --release
cargo install --path crates/symbolgen-cli
symbolgen encode -s qrcode -t HELLO -f svg > hello.svg
```

## Build from source

```bash
cargo build -p symbolgen-ffi --release --target x86_64-unknown-linux-gnu
# output: target/x86_64-unknown-linux-gnu/release/libsymbolgen.so and libsymbolgen.a
```

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| `libsymbolgen.so: cannot open shared object file` | Set `LD_LIBRARY_PATH=lib`, install to `/usr/local/lib` with `ldconfig`, or link with `-Wl,-rpath`. |
| `GLIBC_2.xx not found` | The release archive is built on Ubuntu's stable toolchain; rebuild from source on an older distribution for older glibc. |
| Undefined symbols when linking statically | Add `-lpthread -ldl -lm` (Rust standard library requires them). |
| Wrong result when passing non-ASCII text | Arguments must be UTF-8; all returned strings are UTF-8. |
