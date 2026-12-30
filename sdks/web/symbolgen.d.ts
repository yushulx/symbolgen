/* tslint:disable */
/* eslint-disable */

/**
 * Core module matrix of a symbol: `width`, `height` and row-major `0`/`1` modules.
 */
export class ModuleMatrix {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    readonly height: number;
    readonly modules: Uint8Array;
    readonly width: number;
}

/**
 * Renders a stylised QR code and returns geometry plus the scannability report as JSON.
 */
export function art_qr_meta(request_json: string): string;

/**
 * Renders a stylised QR code to PNG bytes.
 */
export function art_qr_png(request_json: string): Uint8Array;

/**
 * Encodes a flat JSON request and returns the structure-annotated `Symbol` as JSON.
 */
export function encode_json(request_json: string): string;

/**
 * Returns the list of supported symbology names as a JSON array.
 */
export function list_symbologies(): string;

/**
 * Lists non-barcode mark ids and descriptions as JSON.
 */
export function mark_catalog(): string;

/**
 * Renders a non-barcode mark and returns geometry plus metadata as JSON.
 */
export function mark_meta(kind: string, request_json: string): string;

/**
 * Renders a non-barcode mark to a vector PDF document.
 */
export function mark_pdf(kind: string, request_json: string): Uint8Array;

/**
 * Renders a non-barcode mark to PNG bytes.
 */
export function mark_png(kind: string, request_json: string): Uint8Array;

/**
 * Encodes a flat JSON request and returns its core module matrix.
 */
export function module_matrix(request_json: string): ModuleMatrix;

/**
 * Applies a structured fix descriptor to a fields object; returns updated fields JSON.
 */
export function payload_apply_fix(fields_json: string, fix_json: string): string;

/**
 * Builds the canonical payload string for a profile; returns the payload text.
 */
export function payload_build(profile: string, fields_json: string): string;

/**
 * Ground-truth expected fields for a profile/fields pair as JSON.
 */
export function payload_expected(profile: string, fields_json: string): string;

/**
 * Parses raw payload text for a profile; returns a JSON ParseResult.
 */
export function payload_parse(profile: string, raw: string): string;

/**
 * Lists available payload profiles with descriptions and symbology suggestions.
 */
export function payload_profiles(): string;

/**
 * Validates structured payload fields for a profile; returns a JSON ValidationResult.
 */
export function payload_validate(profile: string, fields_json: string): string;

/**
 * Encodes and renders a flat JSON request to PNG bytes (opaque white background by default).
 */
export function render_png(request_json: string): Uint8Array;

/**
 * Encodes and renders a flat JSON request to an RGBA8 pixel buffer returned as
 * `{ width: number, height: number, data: Uint8Array }`.
 */
export function render_rgba(request_json: string): any;

/**
 * Encodes and renders a flat JSON request to an SVG document string.
 */
export function render_svg(request_json: string): string;

/**
 * Lists document template ids and descriptions as JSON.
 */
export function template_catalog(): string;

/**
 * Renders a document template and returns geometry plus metadata as JSON.
 */
export function template_meta(template: string, request_json: string): string;

/**
 * Renders a document template to a vector PDF document.
 */
export function template_pdf(template: string, request_json: string): Uint8Array;

/**
 * Renders a document template to PNG bytes.
 */
export function template_png(template: string, request_json: string): Uint8Array;

/**
 * Library version string.
 */
export function version(): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_modulematrix_free: (a: number, b: number) => void;
    readonly art_qr_meta: (a: number, b: number, c: number) => void;
    readonly art_qr_png: (a: number, b: number, c: number) => void;
    readonly encode_json: (a: number, b: number, c: number) => void;
    readonly list_symbologies: (a: number) => void;
    readonly mark_catalog: (a: number) => void;
    readonly mark_meta: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly mark_pdf: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly mark_png: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly module_matrix: (a: number, b: number, c: number) => void;
    readonly modulematrix_height: (a: number) => number;
    readonly modulematrix_modules: (a: number, b: number) => void;
    readonly modulematrix_width: (a: number) => number;
    readonly payload_apply_fix: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly payload_build: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly payload_expected: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly payload_parse: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly payload_profiles: (a: number) => void;
    readonly payload_validate: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly render_png: (a: number, b: number, c: number) => void;
    readonly render_rgba: (a: number, b: number, c: number) => void;
    readonly render_svg: (a: number, b: number, c: number) => void;
    readonly template_catalog: (a: number) => void;
    readonly template_meta: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly template_pdf: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly template_png: (a: number, b: number, c: number, d: number, e: number) => void;
    readonly version: (a: number) => void;
    readonly __wbindgen_export: (a: number, b: number) => number;
    readonly __wbindgen_export2: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_export3: (a: number, b: number, c: number) => void;
    readonly __wbindgen_export4: (a: number) => void;
    readonly __wbindgen_export5: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_add_to_stack_pointer: (a: number) => number;
    readonly __wbindgen_export6: (a: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
