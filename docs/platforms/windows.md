# Windows guide

## Download

[`symbolgen-windows-x64.zip`](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-windows-x64.zip)
(x64, built with `x86_64-pc-windows-msvc`). See [SDK downloads](../README.md#sdk-downloads) for
checksum verification and all platforms.

```powershell
Invoke-WebRequest -Uri https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-windows-x64.zip -OutFile symbolgen-windows-x64.zip
Expand-Archive .\symbolgen-windows-x64.zip -DestinationPath symbolgen
```

Archive layout:

```text
symbolgen/
├── include/symbolgen.h        C header (cbindgen generated)
├── lib/symbolgen.dll          Dynamic library
├── lib/symbolgen.dll.lib      Import library for symbolgen.dll
├── lib/symbolgen.lib          Static library
├── README.md
├── LICENSE-MIT
├── LICENSE-APACHE
├── NOTICE
└── LICENSES/BWIPP-MIT.txt
```

Requirements: Windows 10 or later, x64. The DLL uses the Microsoft Visual C++ runtime; if loading
fails on a clean machine, install the Microsoft Visual C++ 2015–2022 Redistributable (x64).

## C with MSVC

Link against the import library `symbolgen.dll.lib` and keep `symbolgen.dll` next to the
executable (or on `PATH`):

```bat
cl /nologo /Iinclude app.c lib\symbolgen.dll.lib /Fe:app.exe
copy lib\symbolgen.dll .
app.exe
```

`app.c` (same code works on Linux and macOS):

```c
#include <stdio.h>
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

Prefer the static library? Link `lib\symbolgen.lib` instead of `symbolgen.dll.lib` and add the
Windows system libraries Rust uses (`ws2_32.lib`, `userenv.lib`, `advapi32.lib`, `bcrypt.lib`).
The dynamic library is the smaller and simpler option: the release DLL is self-contained.

Every function and JSON option is documented in the [C ABI reference](../api/c-abi.md).

## C# (.NET)

Copy `symbolgen.dll` to the output directory next to the executable and use P/Invoke:

```csharp
using System;
using System.IO;
using System.Runtime.InteropServices;

internal static class Native
{
    [StructLayout(LayoutKind.Sequential)]
    public struct Buffer
    {
        public IntPtr Data;
        public UIntPtr Len;
    }

    [DllImport("symbolgen", CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr symbolgen_version();

    [DllImport("symbolgen", CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr symbolgen_render_svg([MarshalAs(UnmanagedType.LPUTF8Str)] string requestJson);

    [DllImport("symbolgen", CallingConvention = CallingConvention.Cdecl)]
    public static extern int symbolgen_render_png([MarshalAs(UnmanagedType.LPUTF8Str)] string requestJson, out Buffer buffer);

    [DllImport("symbolgen", CallingConvention = CallingConvention.Cdecl)]
    public static extern IntPtr symbolgen_last_error();

    [DllImport("symbolgen", CallingConvention = CallingConvention.Cdecl)]
    public static extern void symbolgen_free_string(IntPtr ptr);

    [DllImport("symbolgen", CallingConvention = CallingConvention.Cdecl)]
    public static extern void symbolgen_free_buffer(Buffer buffer);
}

class Program
{
    static string LastError()
    {
        IntPtr ptr = Native.symbolgen_last_error();
        if (ptr == IntPtr.Zero) return "unknown error";
        try { return Marshal.PtrToStringUTF8(ptr) ?? "unknown error"; }
        finally { Native.symbolgen_free_string(ptr); }
    }

    static string TakeString(IntPtr ptr, string operation)
    {
        if (ptr == IntPtr.Zero) throw new InvalidOperationException(operation + ": " + LastError());
        try { return Marshal.PtrToStringUTF8(ptr) ?? string.Empty; }
        finally { Native.symbolgen_free_string(ptr); }
    }

    static void Main()
    {
        Console.WriteLine("SymbolGen " + TakeString(Native.symbolgen_version(), "version"));

        string request = "{\"symbology\":\"qrcode\",\"text\":\"HELLO\",\"scale\":8}";
        string svg = TakeString(Native.symbolgen_render_svg(request), "svg");
        Console.WriteLine($"SVG length: {svg.Length}");

        if (Native.symbolgen_render_png(request, out Native.Buffer buffer) != 0)
            throw new InvalidOperationException("png: " + LastError());

        byte[] png = new byte[(int)buffer.Len.ToUInt64()];
        Marshal.Copy(buffer.Data, png, 0, png.Length);
        Native.symbolgen_free_buffer(buffer);
        File.WriteAllBytes("hello.png", png);
        Console.WriteLine($"PNG bytes: {png.Length}");
    }
}
```

Notes:

- Use `CallingConvention.Cdecl` on every import.
- `SymbolGenBuffer.Len` is `uintptr_t`; marshal it as `UIntPtr`.
- Always pair every returned pointer with `symbolgen_free_string` or `symbolgen_free_buffer` in a
  `finally` block.
- Errors are thread-local; call `symbolgen_last_error()` on the same thread.

## Rust and CLI

```rust
use symbolgen::{encode_with_options, render_png, EncodeOptions, SymbologyId};
```

```powershell
cargo install --path crates\symbolgen-cli
symbolgen encode -s qrcode -t HELLO -f png -o hello.png
```

See the [Rust API reference](../api/rust.md) and [CLI reference](../api/cli.md).

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| `symbolgen.dll` not found at startup | Copy the DLL next to the executable or add its folder to `PATH`. |
| `0xc000007b` / `BadImageFormatException` | Bitness mismatch: the package is x64 only. |
| DLL fails to load on a clean machine | Install the Visual C++ 2015–2022 Redistributable (x64). |
| Garbled text output | Pass UTF-8 strings; the library always returns UTF-8. Use `PtrToStringUTF8`. |
| Access violation after a call | A returned pointer was freed twice or with the wrong free function (PNG buffer vs string). |
