package com.symbolgen;

/**
 * SymbolGen Android SDK wrapper around the bundled JNI library (libsymbolgen.so).
 *
 * <p>Copy this file into {@code app/src/main/java/com/symbolgen/SymbolGen.java}, place the
 * {@code jniLibs} folder next to it ({@code app/src/main/jniLibs/...}), and call the static helpers
 * from a background thread. Every method returns UTF-8 text or binary data produced by the local
 * SymbolGen engine; errors raise {@link IllegalStateException} with the native error message.</p>
 *
 * <pre>{@code
 * String svg = SymbolGen.renderSvg("{\"symbology\":\"qrcode\",\"text\":\"HELLO\",\"scale\":8}");
 * byte[] png = SymbolGen.renderPng("{\"symbology\":\"qrcode\",\"text\":\"HELLO\",\"scale\":8}");
 * }</pre>
 *
 * <p>The class loads {@code libsymbolgen.so} from the APK's {@code jniLibs}. The library is built
 * with the {@code jni-bridge} Cargo feature, so it exports both the JNI entry points below and the
 * plain C ABI declared in {@code include/symbolgen.h}.</p>
 */
public final class SymbolGen {
    static {
        System.loadLibrary("symbolgen");
    }

    private SymbolGen() {
    }

    /** Returns the native library version string. */
    public static native String nativeVersion();

    /** Returns the last error message recorded on the calling thread (empty string when none). */
    public static native String nativeLastError();

    /** Returns the supported {@code symbology} list as a JSON array. */
    public static native String nativeListSymbologies();

    /** Encodes a flat JSON request and returns the structure-annotated Symbol as JSON. */
    public static native String nativeEncodeJson(String requestJson);

    /** Encodes and renders a flat JSON request to an SVG document string. */
    public static native String nativeRenderSvg(String requestJson);

    /** Encodes and renders a flat JSON request to PNG bytes. */
    public static native byte[] nativeRenderPng(String requestJson);

    /** Encodes a flat JSON request and returns its core module matrix as JSON ({width,height,modules}). */
    public static native String nativeModuleMatrixJson(String requestJson);

    /** Lists payload profiles as JSON. */
    public static native String nativePayloadProfiles();

    /** Validates payload fields and returns the ValidationResult JSON. */
    public static native String nativePayloadValidate(String profile, String fieldsJson);

    /** Builds the canonical payload string for a profile and fields object. */
    public static native String nativePayloadBuild(String profile, String fieldsJson);

    /** Parses raw payload text (or profile {@code "auto"}) and returns the ParseResult JSON. */
    public static native String nativePayloadParse(String profile, String rawText);

    /** Applies a structured fix descriptor to a fields object and returns the updated fields JSON. */
    public static native String nativePayloadApplyFix(String fieldsJson, String fixJson);

    /** Returns the ground-truth expected fields for a profile as JSON. */
    public static native String nativePayloadExpected(String profile, String fieldsJson);

    /** Returns the document template catalog (ids and descriptions) as JSON. */
    public static native String nativeTemplateCatalog();

    /** Returns the non-barcode mark catalog (ids and descriptions) as JSON. */
    public static native String nativeMarkCatalog();

    /** Renders a document template to PNG bytes. */
    public static native byte[] nativeTemplatePng(String template, String requestJson);

    /** Renders a document template to a vector PDF document. */
    public static native byte[] nativeTemplatePdf(String template, String requestJson);

    /** Renders a document template and returns geometry plus metadata as JSON. */
    public static native String nativeTemplateMeta(String template, String requestJson);

    /** Renders a non-barcode mark to PNG bytes. */
    public static native byte[] nativeMarkPng(String kind, String requestJson);

    /** Renders a non-barcode mark to a vector PDF document. */
    public static native byte[] nativeMarkPdf(String kind, String requestJson);

    /** Renders a non-barcode mark and returns geometry plus metadata as JSON. */
    public static native String nativeMarkMeta(String kind, String requestJson);

    /** Renders a stylised QR code to PNG bytes. */
    public static native byte[] nativeArtQrPng(String requestJson);

    /** Renders a stylised QR code and returns geometry plus the scannability report as JSON. */
    public static native String nativeArtQrMeta(String requestJson);

    /** Library version string. */
    public static String version() {
        return check(nativeVersion());
    }

    /** Returns the last native error message (never {@code null}). */
    public static String lastError() {
        String message = nativeLastError();
        return message == null ? "" : message;
    }

    /** Supported {@code symbology} identifiers as a JSON array string. */
    public static String listSymbologies() {
        return check(nativeListSymbologies());
    }

    /** Structure-annotated Symbol JSON for a flat request. */
    public static String encodeJson(String requestJson) {
        return check(nativeEncodeJson(requestJson));
    }

    /** SVG document string for a flat request. */
    public static String renderSvg(String requestJson) {
        return check(nativeRenderSvg(requestJson));
    }

    /** PNG bytes for a flat request. */
    public static byte[] renderPng(String requestJson) {
        byte[] data = nativeRenderPng(requestJson);
        if (data == null) {
            throw new IllegalStateException(lastError());
        }
        return data;
    }

    /** Core module matrix as JSON ({width,height,modules}). */
    public static String moduleMatrixJson(String requestJson) {
        return check(nativeModuleMatrixJson(requestJson));
    }

    /** Payload profile descriptions as JSON. */
    public static String payloadProfiles() {
        return check(nativePayloadProfiles());
    }

    /** ValidationResult JSON for payload fields. */
    public static String payloadValidate(String profile, String fieldsJson) {
        return check(nativePayloadValidate(profile, fieldsJson));
    }

    /** Canonical payload text for profile fields. */
    public static String payloadBuild(String profile, String fieldsJson) {
        return check(nativePayloadBuild(profile, fieldsJson));
    }

    /** ParseResult JSON for raw payload text. */
    public static String payloadParse(String profile, String rawText) {
        return check(nativePayloadParse(profile, rawText));
    }

    /** Updated fields JSON after applying a fix descriptor. */
    public static String payloadApplyFix(String fieldsJson, String fixJson) {
        return check(nativePayloadApplyFix(fieldsJson, fixJson));
    }

    /** Ground-truth expected fields JSON. */
    public static String payloadExpected(String profile, String fieldsJson) {
        return check(nativePayloadExpected(profile, fieldsJson));
    }

    /** Document template catalog as JSON. */
    public static String templateCatalog() {
        return check(nativeTemplateCatalog());
    }

    /** Non-barcode mark catalog as JSON. */
    public static String markCatalog() {
        return check(nativeMarkCatalog());
    }

    /** PNG bytes for a document template (for example {@code bare_symbol}, {@code gs1_shipping_label}). */
    public static byte[] templatePng(String template, String requestJson) {
        return requireBytes(nativeTemplatePng(template, requestJson));
    }

    /** Vector PDF document for a document template. */
    public static byte[] templatePdf(String template, String requestJson) {
        return requireBytes(nativeTemplatePdf(template, requestJson));
    }

    /** Template geometry and metadata as JSON. */
    public static String templateMeta(String template, String requestJson) {
        return check(nativeTemplateMeta(template, requestJson));
    }

    /** PNG bytes for a non-barcode mark (for example {@code micr}, {@code omr}, {@code quality_card}). */
    public static byte[] markPng(String kind, String requestJson) {
        return requireBytes(nativeMarkPng(kind, requestJson));
    }

    /** Vector PDF document for a non-barcode mark. */
    public static byte[] markPdf(String kind, String requestJson) {
        return requireBytes(nativeMarkPdf(kind, requestJson));
    }

    /** Mark geometry and metadata as JSON. */
    public static String markMeta(String kind, String requestJson) {
        return check(nativeMarkMeta(kind, requestJson));
    }

    /** PNG bytes for a stylised art QR code. */
    public static byte[] artQrPng(String requestJson) {
        return requireBytes(nativeArtQrPng(requestJson));
    }

    /** Art QR geometry and scannability report as JSON. */
    public static String artQrMeta(String requestJson) {
        return check(nativeArtQrMeta(requestJson));
    }

    private static byte[] requireBytes(byte[] data) {
        if (data == null) {
            throw new IllegalStateException(lastError());
        }
        return data;
    }

    private static String check(String value) {
        if (value == null) {
            throw new IllegalStateException(lastError());
        }
        return value;
    }
}
