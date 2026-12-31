/*
 * TypeScript declarations for the high-level SymbolGen ESM API (browser and Node.js).
 */

export type RenderRequest = {
  symbology: string;
  text: string;
  [option: string]: unknown;
};

export type RenderOptions = Record<string, unknown>;

export type WasmSource = string | URL | ArrayBuffer | ArrayBufferView | WebAssembly.Module;

export interface SymbolGenInitOptions {
  /**
   * Location/content of `symbolgen_bg.wasm`.
   *
   * Browser: URL or path fetched by the wasm-bindgen glue (defaults to
   * `new URL('symbolgen_bg.wasm', import.meta.url)`).
   *
   * Node.js: filesystem path, `file:` URL, `http(s)` URL, raw bytes or a compiled
   * `WebAssembly.Module` (defaults to the packaged `symbolgen_bg.wasm` next to this module).
   */
  wasmUrl?: WasmSource;
  /** Node.js alias for a filesystem path or URL of `symbolgen_bg.wasm`. */
  wasmPath?: string | URL;
}

export interface ModuleMatrix {
  width: number;
  height: number;
  modules: Uint8Array;
}

export interface RgbaImage {
  width: number;
  height: number;
  data: Uint8Array;
}

export interface SymbolGeometry {
  kind?: string;
  width: number;
  height: number;
  [key: string]: unknown;
}

export interface SymbolMeta {
  symbology: string;
  hri?: string;
  ecLevel?: string;
  [key: string]: unknown;
}

export interface SymbolStructure {
  symbology: string;
  geometry: SymbolGeometry;
  segments?: unknown[];
  codewords?: unknown;
  meta: SymbolMeta;
  [key: string]: unknown;
}

export interface PayloadProfile {
  id: string;
  description: string;
  symbologies?: string[];
  [key: string]: unknown;
}

export interface ValidationIssue {
  code?: string;
  message?: string;
  fix?: unknown;
  [key: string]: unknown;
}

export interface ValidationResult {
  ok: boolean;
  issues: ValidationIssue[];
  normalizedFields?: Record<string, unknown>;
  canonicalPayload?: string;
  [key: string]: unknown;
}

export interface ParseResult {
  profile?: string;
  fields?: Record<string, unknown>;
  checksums?: unknown;
  [key: string]: unknown;
}

export interface CatalogEntry {
  id: string;
  description: string;
  [key: string]: unknown;
}

export type PngResult = Record<string, unknown> & { png: Uint8Array };

export class SymbolGenSymbol {
  constructor(request: RenderRequest);
  readonly request: RenderRequest;
  readonly freed: boolean;
  structure(): SymbolStructure;
  renderRgba(renderOptions?: RenderOptions): RgbaImage;
  toPng(renderOptions?: RenderOptions): Uint8Array;
  toSvg(renderOptions?: RenderOptions): string;
  matrix(renderOptions?: RenderOptions): ModuleMatrix;
  free(): void;
}

export class SymbolGen {
  static init(options?: SymbolGenInitOptions): Promise<SymbolGen>;
  readonly version: string;
  listSymbologies(): string[];
  encode(request: RenderRequest): SymbolGenSymbol;
  toPng(request: RenderRequest): Uint8Array;
  toRgba(request: RenderRequest): RgbaImage;
  toSvg(request: RenderRequest): string;
  matrix(request: RenderRequest): ModuleMatrix;
  payloadProfiles(): PayloadProfile[];
  validatePayload(profile: string, fields: Record<string, unknown>): ValidationResult;
  buildPayload(profile: string, fields: Record<string, unknown>): string;
  parsePayload(profile: string, rawText: string): ParseResult;
  applyFix(fields: Record<string, unknown>, fix: Record<string, unknown>): Record<string, unknown>;
  expectedFields(profile: string, fields: Record<string, unknown>): Record<string, unknown>;
  templateCatalog(): CatalogEntry[];
  markCatalog(): CatalogEntry[];
  renderTemplate(template: string, request?: Record<string, unknown>): PngResult;
  renderMark(kind: string, request?: Record<string, unknown>): PngResult;
  renderArtQr(request?: Record<string, unknown>): PngResult;
}

export default SymbolGen;
