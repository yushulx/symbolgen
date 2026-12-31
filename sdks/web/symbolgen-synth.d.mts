/*
 * TypeScript declarations for the SymbolGen Synth ESM API (browser and Node.js).
 */

export type Bytes = Uint8Array | ArrayBuffer | ArrayBufferView;

export interface BackgroundInput {
  name: string;
  bytes: Bytes;
}

export interface BarcodeSessionOptions {
  /** Base URL (browser) or local directory path / file URL (Node.js) of `<name>.webp` backgrounds. */
  backgroundsBaseUrl?: string;
  /** Set to false to skip preloading `backgroundsBaseUrl` (default true). */
  preloadBackgrounds?: boolean;
  /** Explicit background artwork bytes, used when `backgroundsBaseUrl` is not given. */
  backgrounds?: BackgroundInput[];
  /** Restrict the background name list used when none is specified in the spec. */
  backgroundNames?: string[];
  /** Browser worker count: number, `'auto'` (default) or `0` for the main thread. Ignored in Node.js. */
  workers?: number | 'auto' | boolean | 'none';
}

export interface BarcodeSample {
  meta: Record<string, unknown>;
  png: Uint8Array;
  blob: Blob;
}

export interface BarcodeSession {
  count(): number;
  readonly workers: number;
  generateAllAsync(onProgress?: (done: number, total: number) => void): Promise<BarcodeSample[]>;
  buildZipAsync(onProgress?: (done: number, total: number) => void): Promise<Uint8Array>;
  seedInfo(): Record<string, unknown>;
  sampleMeta(index: number): Record<string, unknown>;
  samplePng(index: number): Uint8Array;
  sample(index: number): BarcodeSample;
  annotations(): Record<string, unknown>;
  buildZip(): Uint8Array;
  dispose(): void;
}

export interface MrzSession {
  count(): number;
  seedInfo(): Record<string, unknown>;
  plan(index: number): Record<string, unknown>;
  renderSample(
    index: number,
    rgba: Bytes,
    width: number,
    height: number,
    mrzRect?: Record<string, unknown>,
  ): Record<string, unknown>;
  samplePng(index: number): Uint8Array;
  annotations(): Record<string, unknown>;
  buildZip(): Uint8Array;
  dispose(): void;
}

export interface SynthRenderResult {
  png: Uint8Array;
  meta: Record<string, unknown>;
}

export interface SymbolGenSynthApi {
  /** Loads the synth glue and wasm on first call; safe to call repeatedly. */
  ready(): Promise<unknown>;
  version(): Promise<string>;
  barcodeBackgroundNames(): Promise<string[]>;
  openBarcodeSession(spec: Record<string, unknown>, options?: BarcodeSessionOptions): Promise<BarcodeSession>;
  openMrzSession(spec: Record<string, unknown>): Promise<MrzSession>;
  taxStampRender(request: Record<string, unknown>, backgroundBytes: Bytes, symbolPngBytes: Bytes): Promise<SynthRenderResult>;
}

export declare const SymbolGenSynth: SymbolGenSynthApi;
export default SymbolGenSynth;
