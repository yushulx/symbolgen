declare namespace wasm_bindgen {
    /* tslint:disable */
    /* eslint-disable */

    /**
     * Barcode stress dataset session.
     */
    export class SynthBarcodeSession {
        free(): void;
        [Symbol.dispose](): void;
        /**
         * Registers compressed PNG/WebP bytes for one background name.
         */
        add_background(name: string, bytes: Uint8Array | number[]): void;
        /**
         * Full `barcode-benchmark/1.0` annotation object as JSON.
         */
        annotations_json(): string;
        /**
         * STORE-only ZIP archive containing every PNG plus `annotations.json`.
         */
        build_zip(): Uint8Array;
        count(): number;
        /**
         * Imports a sample generated in another session (for example a Worker)
         * so annotations and ZIP export reuse it without regenerating the image.
         */
        import_sample(index: number, meta_json: string, png: Uint8Array | number[]): void;
        constructor(spec_json: string);
        /**
         * Generates (if needed) one sample and returns its metadata JSON.
         */
        sample_meta_json(index: number): string;
        /**
         * PNG bytes of one sample.
         */
        sample_png(index: number): Uint8Array;
        seed_json(): string;
    }

    /**
     * MRZ stress dataset session.
     */
    export class SynthMrzSession {
        free(): void;
        [Symbol.dispose](): void;
        annotations_json(): string;
        build_zip(): Uint8Array;
        count(): number;
        constructor(spec_json: string);
        /**
         * Identity, MRZ text and page size for sample `index`.
         */
        plan_json(index: number): string;
        /**
         * Applies the degradation pipeline to a rendered RGBA page.
         */
        render_sample(index: number, rgba: Uint8Array | number[], width: number, height: number, mrz_rect_json: string): string;
        sample_png(index: number): Uint8Array;
        seed_json(): string;
    }

    /**
     * Result of a tax-stamp scene render: PNG bytes plus metadata JSON.
     */
    export class SynthRenderResult {
        private constructor();
        free(): void;
        [Symbol.dispose](): void;
        get_meta_json(): string;
        get_png(): Uint8Array;
    }

    /**
     * JSON array of the built-in background names used by the barcode dataset.
     */
    export function barcode_background_names_json(): string;

    /**
     * Version of the synth bindings (matches the workspace version).
     */
    export function synth_version(): string;

    /**
     * Renders one tax-stamp scene from a request JSON, background image bytes and
     * the symbol's RGBA PNG bytes.
     */
    export function taxstamp_render(request_json: string, background_bytes: Uint8Array | number[], symbol_png: Uint8Array | number[]): SynthRenderResult;

}
declare type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

declare interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_synthbarcodesession_free: (a: number, b: number) => void;
    readonly __wbg_synthmrzsession_free: (a: number, b: number) => void;
    readonly __wbg_synthrenderresult_free: (a: number, b: number) => void;
    readonly barcode_background_names_json: (a: number) => void;
    readonly synth_version: (a: number) => void;
    readonly synthbarcodesession_add_background: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly synthbarcodesession_annotations_json: (a: number, b: number) => void;
    readonly synthbarcodesession_build_zip: (a: number, b: number) => void;
    readonly synthbarcodesession_count: (a: number) => number;
    readonly synthbarcodesession_import_sample: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly synthbarcodesession_new: (a: number, b: number, c: number) => void;
    readonly synthbarcodesession_sample_meta_json: (a: number, b: number, c: number) => void;
    readonly synthbarcodesession_sample_png: (a: number, b: number, c: number) => void;
    readonly synthbarcodesession_seed_json: (a: number, b: number) => void;
    readonly synthmrzsession_annotations_json: (a: number, b: number) => void;
    readonly synthmrzsession_build_zip: (a: number, b: number) => void;
    readonly synthmrzsession_count: (a: number) => number;
    readonly synthmrzsession_new: (a: number, b: number, c: number) => void;
    readonly synthmrzsession_plan_json: (a: number, b: number, c: number) => void;
    readonly synthmrzsession_render_sample: (a: number, b: number, c: number, d: number, e: number, f: number, g: number, h: number, i: number) => void;
    readonly synthmrzsession_sample_png: (a: number, b: number, c: number) => void;
    readonly synthmrzsession_seed_json: (a: number, b: number) => void;
    readonly synthrenderresult_get_meta_json: (a: number, b: number) => void;
    readonly synthrenderresult_get_png: (a: number, b: number) => void;
    readonly taxstamp_render: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => void;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_add_to_stack_pointer: (a: number) => number;
    readonly __wbindgen_export: (a: number, b: number, c: number) => void;
    readonly __wbindgen_export2: (a: number, b: number) => number;
    readonly __wbindgen_export3: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_export4: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

declare type SyncInitInput = BufferSource | WebAssembly.Module;

declare namespace wasm_bindgen {
    /**
     * Instantiates the given `module`, which can either be bytes or
     * a precompiled `WebAssembly.Module`.
     *
     * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
     *
     * @returns {InitOutput}
     */
    export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;
}

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
declare function wasm_bindgen (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
