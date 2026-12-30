package com.symbolgen;

import android.util.Base64;

import java.util.Map;

/**
 * SymbolGen deterministic dataset and scene engine for Android (barcode/MRZ stress datasets and
 * tax-stamp scene rendering).
 *
 * <p>Uses the same {@code libsymbolgen.so} as {@link SymbolGen} (built with the {@code jni-bridge}
 * Cargo feature, synth enabled by default). Dataset sessions hold native memory and must be closed
 * with {@link AutoCloseable#close()} or a try-with-resources block.</p>
 *
 * <pre>{@code
 * try (SymbolGenSynth.BarcodeSession session =
 *          SymbolGenSynth.openBarcodeSession("{\"seed\":\"demo\",\"samples\":4}")) {
 *     byte[] png = session.samplePng(0);
 *     String meta = session.sampleMetaJson(0);
 *     byte[] zip = session.buildZip();
 * }
 * }</pre>
 */
public final class SymbolGenSynth {
    static {
        System.loadLibrary("symbolgen");
    }

    private SymbolGenSynth() {
    }

    private static native String nativeVersion();

    private static native String nativeLastError();

    private static native String nativeBarcodeBackgrounds();

    private static native long nativeBarcodeOpen(String specJson);

    private static native int nativeBarcodeCount(long handle);

    private static native int nativeBarcodeAddBackground(long handle, String name, byte[] bytes);

    private static native String nativeBarcodeSeedJson(long handle);

    private static native String nativeBarcodeSampleMeta(long handle, int index);

    private static native byte[] nativeBarcodeSamplePng(long handle, int index);

    private static native int nativeBarcodeImportSample(
            long handle, int index, String metaJson, byte[] png);

    private static native String nativeBarcodeAnnotations(long handle);

    private static native byte[] nativeBarcodeZip(long handle);

    private static native void nativeBarcodeClose(long handle);

    private static native long nativeMrzOpen(String specJson);

    private static native int nativeMrzCount(long handle);

    private static native String nativeMrzSeedJson(long handle);

    private static native String nativeMrzPlan(long handle, int index);

    private static native String nativeMrzRenderSample(
            long handle, int index, byte[] rgba, int width, int height, String mrzRectJson);

    private static native byte[] nativeMrzSamplePng(long handle, int index);

    private static native String nativeMrzAnnotations(long handle);

    private static native byte[] nativeMrzZip(long handle);

    private static native void nativeMrzClose(long handle);

    private static native String nativeTaxstampRender(
            String requestJson, byte[] background, byte[] symbolPng);

    /** Returns the native library version string. */
    public static String version() {
        return checkString(nativeVersion());
    }

    /** Returns the last error message recorded on the calling thread (empty string when none). */
    public static String lastError() {
        String message = nativeLastError();
        return message == null ? "" : message;
    }

    /** Built-in barcode background names as a JSON array string. */
    public static String barcodeBackgrounds() {
        return checkString(nativeBarcodeBackgrounds());
    }

    /** Opens a barcode stress dataset session from a JSON spec. */
    public static BarcodeSession openBarcodeSession(String specJson) {
        long handle = nativeBarcodeOpen(specJson);
        if (handle == 0) {
            throw failure();
        }
        return new BarcodeSession(handle);
    }

    /** Opens a barcode dataset session and registers background artwork up front. */
    public static BarcodeSession openBarcodeSession(String specJson, Map<String, byte[]> backgrounds) {
        BarcodeSession session = openBarcodeSession(specJson);
        try {
            if (backgrounds != null) {
                for (Map.Entry<String, byte[]> entry : backgrounds.entrySet()) {
                    session.addBackground(entry.getKey(), entry.getValue());
                }
            }
            return session;
        } catch (RuntimeException error) {
            session.close();
            throw error;
        }
    }

    /** Opens an MRZ stress dataset session from a JSON spec. */
    public static MrzSession openMrzSession(String specJson) {
        long handle = nativeMrzOpen(specJson);
        if (handle == 0) {
            throw failure();
        }
        return new MrzSession(handle);
    }

    /**
     * Renders one tax-stamp scene from a request JSON, background image bytes and the symbol PNG
     * bytes. The returned {@link TaxstampResult} carries the rendered PNG and metadata JSON.
     */
    public static TaxstampResult renderTaxstamp(String requestJson, byte[] background, byte[] symbolPng) {
        String json = checkString(nativeTaxstampRender(requestJson, background, symbolPng));
        String pngBase64 = extractJsonString(json, "pngBase64");
        if (pngBase64 == null) {
            throw new IllegalStateException("SymbolGenSynth: native tax-stamp result has no pngBase64");
        }
        byte[] png = Base64.decode(pngBase64, Base64.DEFAULT);
        int marker = json.indexOf("\"meta\"");
        String metaJson = marker < 0 ? "{}" : json.substring(json.indexOf(':', marker) + 1).trim();
        if (metaJson.endsWith("}")) {
            // Strip the outer object's closing brace so metaJson is the inner object.
            metaJson = metaJson.substring(0, metaJson.length() - 1).trim();
        }
        return new TaxstampResult(png, metaJson);
    }

    private static String checkString(String value) {
        if (value == null) {
            throw failure();
        }
        return value;
    }

    private static byte[] checkBytes(byte[] value) {
        if (value == null) {
            throw failure();
        }
        return value;
    }

    private static IllegalStateException failure() {
        String message = lastError();
        if (message == null || message.isEmpty()) {
            message = "native SymbolGen synth call failed";
        }
        return new IllegalStateException(message);
    }

    private static void checkStatus(int status) {
        if (status != 0) {
            throw failure();
        }
    }

    private static IllegalArgumentException badIndex() {
        return new IllegalArgumentException("sample index out of range");
    }

    private static String extractJsonString(String json, String key) {
        String needle = "\"" + key + "\":\"";
        int start = json.indexOf(needle);
        if (start < 0) {
            return null;
        }
        int valueStart = start + needle.length();
        int end = json.indexOf('"', valueStart);
        return end < 0 ? null : json.substring(valueStart, end);
    }

    /** Receives a rendered tax-stamp PNG plus its metadata JSON. */
    public static final class TaxstampResult {
        public final byte[] png;
        public final String metaJson;

        TaxstampResult(byte[] png, String metaJson) {
            this.png = png;
            this.metaJson = metaJson;
        }
    }

    /** Barcode stress dataset session backed by a native `BarcodeDataset`. */
    public static final class BarcodeSession implements AutoCloseable {
        private long handle;

        BarcodeSession(long handle) {
            this.handle = handle;
        }

        private long requireOpen() {
            if (handle == 0) {
                throw new IllegalStateException("SymbolGenSynth: session is closed");
            }
            return handle;
        }

        /** Number of samples in the dataset. */
        public int count() {
            return nativeBarcodeCount(requireOpen());
        }

        /** Registers compressed PNG/WebP bytes for one built-in background name. */
        public void addBackground(String name, byte[] bytes) {
            checkStatus(nativeBarcodeAddBackground(requireOpen(), name, bytes));
        }

        /** Returns `{ seedHash, spec }` as JSON. */
        public String seedJson() {
            return checkString(nativeBarcodeSeedJson(requireOpen()));
        }

        /** Generates (or returns the cached) sample metadata as JSON. */
        public String sampleMetaJson(int index) {
            if (index < 0) {
                throw badIndex();
            }
            return checkString(nativeBarcodeSampleMeta(requireOpen(), index));
        }

        /** PNG bytes of one sample. */
        public byte[] samplePng(int index) {
            if (index < 0) {
                throw badIndex();
            }
            return checkBytes(nativeBarcodeSamplePng(requireOpen(), index));
        }

        /** Imports a sample generated in another session (for example a worker thread). */
        public void importSample(int index, String metaJson, byte[] png) {
            if (index < 0) {
                throw badIndex();
            }
            checkStatus(nativeBarcodeImportSample(requireOpen(), index, metaJson, png));
        }

        /** Full `barcode-benchmark/1.0` annotations object as JSON. */
        public String annotationsJson() {
            return checkString(nativeBarcodeAnnotations(requireOpen()));
        }

        /** STORE-only ZIP archive containing every PNG plus `annotations.json`. */
        public byte[] buildZip() {
            return checkBytes(nativeBarcodeZip(requireOpen()));
        }

        @Override
        public void close() {
            if (handle != 0) {
                nativeBarcodeClose(handle);
                handle = 0;
            }
        }
    }

    /** MRZ stress dataset session backed by a native `MrzDataset`. */
    public static final class MrzSession implements AutoCloseable {
        private long handle;

        MrzSession(long handle) {
            this.handle = handle;
        }

        private long requireOpen() {
            if (handle == 0) {
                throw new IllegalStateException("SymbolGenSynth: session is closed");
            }
            return handle;
        }

        public int count() {
            return nativeMrzCount(requireOpen());
        }

        /** Returns `{ seedHash }` as JSON. */
        public String seedJson() {
            return checkString(nativeMrzSeedJson(requireOpen()));
        }

        /** Identity, MRZ text and page geometry plan for one sample. */
        public String planJson(int index) {
            if (index < 0) {
                throw badIndex();
            }
            return checkString(nativeMrzPlan(requireOpen(), index));
        }

        /**
         * Applies the degradation pipeline to a rendered RGBA page (width * height * 4 bytes) and
         * returns the sample metadata JSON.
         */
        public String renderSample(int index, byte[] rgba, int width, int height, String mrzRectJson) {
            if (index < 0) {
                throw badIndex();
            }
            return checkString(nativeMrzRenderSample(
                    requireOpen(), index, rgba, width, height, mrzRectJson == null ? "{}" : mrzRectJson));
        }

        public byte[] samplePng(int index) {
            if (index < 0) {
                throw badIndex();
            }
            return checkBytes(nativeMrzSamplePng(requireOpen(), index));
        }

        public String annotationsJson() {
            return checkString(nativeMrzAnnotations(requireOpen()));
        }

        public byte[] buildZip() {
            return checkBytes(nativeMrzZip(requireOpen()));
        }

        @Override
        public void close() {
            if (handle != 0) {
                nativeMrzClose(handle);
                handle = 0;
            }
        }
    }
}
