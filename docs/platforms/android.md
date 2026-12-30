# Android guide

## Download

[`symbolgen-android.tar.gz`](https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-android.tar.gz)
(built with NDK, `jni-bridge` feature enabled, targets `arm64-v8a`, `armeabi-v7a` and `x86_64`).

```bash
curl -LO https://github.com/yushulx/symbolgen/releases/latest/download/SHA256SUMS.txt
curl -LO https://github.com/yushulx/symbolgen/releases/latest/download/symbolgen-android.tar.gz
sha256sum -c SHA256SUMS.txt --ignore-missing
mkdir -p symbolgen && tar -xzf symbolgen-android.tar.gz -C symbolgen
```

Archive layout:

```text
symbolgen/
├── jniLibs/arm64-v8a/libsymbolgen.so
├── jniLibs/armeabi-v7a/libsymbolgen.so
├── jniLibs/x86_64/libsymbolgen.so
├── java/com/symbolgen/SymbolGen.java        Java wrapper (JNI bindings + error checks)
├── java/com/symbolgen/SymbolGenSynth.java   Dataset/scene wrapper (barcode/MRZ sessions, tax-stamp)
├── include/symbolgen.h                      C header for direct NDK usage
├── README.md
├── LICENSE-MIT
├── LICENSE-APACHE
├── NOTICE
└── LICENSES/BWIPP-MIT.txt
```

## Integrate the prebuilt SDK

1. Copy the native libraries into your app module:

   ```text
   app/src/main/jniLibs/arm64-v8a/libsymbolgen.so
   app/src/main/jniLibs/armeabi-v7a/libsymbolgen.so
   app/src/main/jniLibs/x86_64/libsymbolgen.so
   ```

2. Copy the Java wrapper into the app sources, keeping the package and class name:

   ```text
   app/src/main/java/com/symbolgen/SymbolGen.java
   app/src/main/java/com/symbolgen/SymbolGenSynth.java
   ```

   The JNI symbol names are derived from `com.symbolgen.SymbolGen` and
   `com.symbolgen.SymbolGenSynth`; do not rename or move the classes unless you rebuild the native
   library with matching names.

3. Keep the wrapper when minifying (ProGuard/R8):

   ```text
   -keep class com.symbolgen.SymbolGen { *; }
   -keep class com.symbolgen.SymbolGenSynth { *; }
   ```

Minimum SDK 21. The wrapper calls `System.loadLibrary("symbolgen")` in its static initializer.

## Kotlin example

```kotlin
import android.graphics.BitmapFactory
import android.util.Log
import android.widget.ImageView
import com.symbolgen.SymbolGen
import java.util.concurrent.Executors

private val worker = Executors.newSingleThreadExecutor()

fun renderQr(requestJson: String, imageView: ImageView) {
    worker.execute {
        try {
            val png: ByteArray = SymbolGen.renderPng(requestJson)
            val bitmap = BitmapFactory.decodeByteArray(png, 0, png.size)
            imageView.post { imageView.setImageBitmap(bitmap) }
        } catch (e: IllegalStateException) {
            Log.e("SymbolGen", "render failed: ${e.message}")
        }
    }
}

// renderQr("{\"symbology\":\"qrcode\",\"text\":\"HELLO\",\"scale\":8}", imageView)

fun gs1Example() {
    val fields = """{"gtin":"0950600013435","lot":"L2601A"}"""
    val hri = SymbolGen.payloadBuild("gs1", fields)        // (01)09506000134352(10)L2601A
    val report = SymbolGen.payloadValidate("gs1", fields)  // {"ok":true,...}
    val parsed = SymbolGen.payloadParse("auto", hri)       // ParseResult JSON
}
```

`SymbolGen` methods throw `IllegalStateException` with the native error message when the native call
returns `NULL`. Run generation on a background thread; the native calls are thread-safe and error
messages are per thread.

## `com.symbolgen.SymbolGen` API

| Method | Returns | Description |
| --- | --- | --- |
| `version()` | `String` | Library version. |
| `lastError()` | `String` | Last native error message (`""` when none). |
| `listSymbologies()` | `String` | JSON array of the 60 supported symbology names. |
| `encodeJson(requestJson)` | `String` | Structure-annotated `Symbol` JSON. |
| `renderSvg(requestJson)` | `String` | SVG document string. |
| `renderPng(requestJson)` | `byte[]` | PNG bytes (decode with `BitmapFactory` or save to a file). |
| `moduleMatrixJson(requestJson)` | `String` | `{width,height,modules}` core module matrix JSON. |
| `payloadProfiles()` | `String` | Payload profile metadata JSON. |
| `payloadValidate(profile, fieldsJson)` | `String` | ValidationResult JSON. |
| `payloadBuild(profile, fieldsJson)` | `String` | Canonical payload text. |
| `payloadParse(profile, rawText)` | `String` | ParseResult JSON (`profile` may be `"auto"`). |
| `payloadApplyFix(fieldsJson, fixJson)` | `String` | Updated fields JSON. |
| `payloadExpected(profile, fieldsJson)` | `String` | Ground-truth expected fields JSON. |
| `templateCatalog()` | `String` | Document template catalog JSON. |
| `markCatalog()` | `String` | Non-barcode mark catalog JSON. |
| `templatePng(template, requestJson)` | `byte[]` | Template page PNG bytes. |
| `templatePdf(template, requestJson)` | `byte[]` | Template page vector PDF bytes. |
| `templateMeta(template, requestJson)` | `String` | Template geometry and metadata JSON. |
| `markPng(kind, requestJson)` | `byte[]` | Mark PNG bytes. |
| `markPdf(kind, requestJson)` | `byte[]` | Mark vector PDF bytes. |
| `markMeta(kind, requestJson)` | `String` | Mark geometry, truth data and metadata JSON. |
| `artQrPng(requestJson)` | `byte[]` | Stylised art QR PNG bytes. |
| `artQrMeta(requestJson)` | `String` | Art QR geometry and scannability report JSON. |

Raw native methods are also exposed as `native*` methods (`nativeVersion`, `nativeRenderPng`, ...)
if you prefer to handle `null` results yourself. The request JSON format is shared with every other
platform; see the [C ABI reference](../api/c-abi.md#request-json) and
[payload profiles](../api/payload-profiles.md).

For example, apply a fix from a validation result:

```kotlin
val badFields = """{"vin":"1HGCM82643A004352"}"""
val report = org.json.JSONObject(SymbolGen.payloadValidate("vin", badFields))
val fix = report.getJSONArray("issues").getJSONObject(0).getJSONObject("fix")
val fixed = SymbolGen.payloadApplyFix(badFields, fix.toString())
// fixed == {"vin":"1HGCM82633A004352"}
```

## `com.symbolgen.SymbolGenSynth` API (datasets and scenes)

`SymbolGenSynth` wraps the deterministic dataset engine (barcode/MRZ stress datasets) and the
tax-stamp scene renderer. Sessions implement `AutoCloseable` and hold native memory until closed.

```kotlin
try {
    SymbolGenSynth.openBarcodeSession(
        """{"seed":"demo","samples":4,"symbols":2}""",
        mapOf("concrete" to File(dir, "concrete.webp").readBytes())
    ).use { session ->
        val meta = session.sampleMetaJson(0)
        val png = session.samplePng(0)
        val zip = session.buildZip()
        // session.importSample(index, metaJson, pngBytes) accepts samples rendered in workers.
    }
} catch (error: IllegalStateException) {
    Log.e("SymbolGen", error.message ?: "synth failed")
}
```

| Method | Returns | Description |
| --- | --- | --- |
| `version()` | `String` | Synth module version. |
| `lastError()` | `String` | Last native error message. |
| `barcodeBackgrounds()` | `String` | JSON array of the 36 built-in background names. |
| `openBarcodeSession(specJson)` / `openBarcodeSession(specJson, backgrounds)` | `BarcodeSession` | Opens a barcode dataset and optionally registers background artwork. |
| `BarcodeSession.count()` | `int` | Sample count. |
| `BarcodeSession.addBackground(name, bytes)` | `void` | Registers compressed PNG/WebP background bytes. |
| `BarcodeSession.sampleMetaJson(index)` / `samplePng(index)` | `String` / `byte[]` | Sample metadata and PNG bytes. |
| `BarcodeSession.importSample(index, metaJson, png)` | `void` | Reuses a sample rendered in another session/thread. |
| `BarcodeSession.annotationsJson()` / `buildZip()` | `String` / `byte[]` | `barcode-benchmark/1.0` JSON and STORE-only ZIP archive. |
| `openMrzSession(specJson)` | `MrzSession` | Opens an MRZ dataset session (`count`, `seedJson`, `planJson`, `renderSample(index, rgba, width, height, mrzRectJson)`, `samplePng`, `annotationsJson`, `buildZip`). |
| `renderTaxstamp(requestJson, background, symbolPng)` | `TaxstampResult` | Renders a tax-stamp scene; `result.png` and `result.metaJson`. |

## Direct NDK usage (C ABI)

`libsymbolgen.so` also exports the complete C ABI declared in `include/symbolgen.h`, so native code
can link it without JNI:

```cmake
add_library(symbolgen SHARED IMPORTED)
set_target_properties(symbolgen PROPERTIES
    IMPORTED_LOCATION ${CMAKE_CURRENT_SOURCE_DIR}/../jniLibs/${ANDROID_ABI}/libsymbolgen.so)

target_link_libraries(native-lib symbolgen log)
```

```c
#include "symbolgen.h"

JNIEXPORT jbyteArray JNICALL
Java_com_example_app_Native_renderQr(JNIEnv *env, jclass clazz, jstring request) {
    const char *req = (*env)->GetStringUTFChars(env, request, NULL);
    SymbolGenBuffer png = {0};
    int status = symbolgen_render_png(req, &png);
    (*env)->ReleaseStringUTFChars(env, request, req);
    if (status != 0) return NULL;
    jbyteArray out = (*env)->NewByteArray(env, (jsize)png.len);
    (*env)->SetByteArrayRegion(env, out, 0, (jsize)png.len, (const jbyte *)png.data);
    symbolgen_free_buffer(png);
    return out;
}
```

When calling C functions from Kotlin/Java through your own JNI glue, use `GetStringUTFChars` for
UTF-8 input and free returned pointers with `symbolgen_free_string`, `symbolgen_free_buffer` or
`symbolgen_free_rgba`.

## Build from source

```bash
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk --locked
export ANDROID_NDK_HOME=/path/to/android-ndk   # NDK r27 or newer

cargo ndk -t arm64-v8a -t armeabi-v7a -t x86_64 -o jniLibs \
  build --release -p symbolgen-ffi --features jni-bridge
```

Output: `jniLibs/arm64-v8a/libsymbolgen.so`, `jniLibs/armeabi-v7a/libsymbolgen.so` and
`jniLibs/x86_64/libsymbolgen.so`. The release workflow runs exactly this command.

If your app targets Android 15+ devices with 16 KB memory pages, build with Android NDK r28 or
newer (or add the linker flag `-Wl,-z,max-page-size=16384`) so `libsymbolgen.so` is
16 KB-aligned.

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| `UnsatisfiedLinkError: dlopen failed: library "libsymbolgen.so" not found` | Ensure `jniLibs/<abi>/libsymbolgen.so` is in the APK for the device ABI and `abiFilters` does not exclude it. |
| `NoClassDefFoundError` or method not found | The wrapper class must be `com.symbolgen.SymbolGen`; keep it from R8/ProGuard shrinking. |
| `ExceptionInInitializerError` on `SymbolGen` | `System.loadLibrary("symbolgen")` failed; check the native library is packaged for the device ABI (x86_64 emulator vs arm64 device). |
| Render returns `null` | Read `lastError()` or use the checked helper methods, which throw `IllegalStateException` with the native message. |
