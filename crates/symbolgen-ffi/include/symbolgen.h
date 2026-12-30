#ifndef SYMBOLGEN_H
#define SYMBOLGEN_H

#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>

typedef struct SymbolGenBuffer {
  uint8_t *data;
  uintptr_t len;
} SymbolGenBuffer;

typedef struct SymbolGenRgba {
  uint32_t width;
  uint32_t height;
  uint8_t *data;
  uintptr_t len;
} SymbolGenRgba;

/**
 * Returns the thread-local error message from the last failed call (free with `symbolgen_free_string`).
 */
char *symbolgen_last_error(void);

/**
 * Frees a string allocated by any SymbolGen text function.
 */
void symbolgen_free_string(char *ptr);

/**
 * Frees a binary buffer returned by `symbolgen_render_png`.
 */
void symbolgen_free_buffer(struct SymbolGenBuffer buf);

/**
 * Frees an RGBA buffer returned by `symbolgen_render_rgba`.
 */
void symbolgen_free_rgba(struct SymbolGenRgba img);

/**
 * Returns the SymbolGen library version string.
 */
char *symbolgen_version(void);

/**
 * Returns the supported symbology names as a JSON array.
 */
char *symbolgen_list_symbologies(void);

/**
 * Encodes a flat JSON request and returns the structure-annotated `Symbol` as JSON.
 */
char *symbolgen_encode_json(const char *req_json);

/**
 * Encodes and renders a flat JSON request to an SVG document string.
 */
char *symbolgen_render_svg(const char *req_json);

/**
 * Encodes a flat JSON request and returns its core module matrix as JSON `{width,height,modules}`.
 */
char *symbolgen_module_matrix_json(const char *req_json);

/**
 * Encodes and renders a flat JSON request to PNG bytes.
 */
int32_t symbolgen_render_png(const char *req_json, struct SymbolGenBuffer *out);

/**
 * Encodes and renders a flat JSON request to an RGBA8 pixel buffer.
 */
int32_t symbolgen_render_rgba(const char *req_json, struct SymbolGenRgba *out);

/**
 * Validates structured payload fields for a profile; returns JSON ValidationResult.
 */
char *symbolgen_payload_validate(const char *profile, const char *fields_json);

/**
 * Builds the canonical payload string for a profile.
 */
char *symbolgen_payload_build(const char *profile, const char *fields_json);

/**
 * Parses raw payload text for a profile (or `auto`); returns JSON ParseResult.
 */
char *symbolgen_payload_parse(const char *profile, const char *raw_text);

/**
 * Applies a structured fix descriptor to a fields object; returns updated fields JSON.
 */
char *symbolgen_payload_apply_fix(const char *fields_json, const char *fix_json);

/**
 * Returns the ground-truth expected fields for a profile as JSON.
 */
char *symbolgen_payload_expected(const char *profile, const char *fields_json);

/**
 * Lists payload profiles as JSON.
 */
char *symbolgen_payload_profiles(void);


/* Canonical symbology identifiers accepted by the `symbology` field. */
#define SYMBOLGEN_SYMBOLOGY_QRCODE "qrcode"
#define SYMBOLGEN_SYMBOLOGY_GS1QRCODE "gs1qrcode"
#define SYMBOLGEN_SYMBOLOGY_GS1DLQRCODE "gs1dlqrcode"
#define SYMBOLGEN_SYMBOLOGY_MICROQRCODE "microqrcode"
#define SYMBOLGEN_SYMBOLOGY_DATAMATRIX "datamatrix"
#define SYMBOLGEN_SYMBOLOGY_GS1DATAMATRIX "gs1datamatrix"
#define SYMBOLGEN_SYMBOLOGY_GS1DLDATAMATRIX "gs1dldatamatrix"
#define SYMBOLGEN_SYMBOLOGY_DATAMATRIXRECTANGULAR "datamatrixrectangular"
#define SYMBOLGEN_SYMBOLOGY_PDF417 "pdf417"
#define SYMBOLGEN_SYMBOLOGY_MICROPDF417 "micropdf417"
#define SYMBOLGEN_SYMBOLOGY_AZTECCODE "azteccode"
#define SYMBOLGEN_SYMBOLOGY_MAXICODE "maxicode"
#define SYMBOLGEN_SYMBOLOGY_DOTCODE "dotcode"
#define SYMBOLGEN_SYMBOLOGY_GS1DOTCODE "gs1dotcode"
#define SYMBOLGEN_SYMBOLOGY_EAN13 "ean13"
#define SYMBOLGEN_SYMBOLOGY_EAN8 "ean8"
#define SYMBOLGEN_SYMBOLOGY_UPCA "upca"
#define SYMBOLGEN_SYMBOLOGY_UPCE "upce"
#define SYMBOLGEN_SYMBOLOGY_CODE128 "code128"
#define SYMBOLGEN_SYMBOLOGY_CODE128A "code128a"
#define SYMBOLGEN_SYMBOLOGY_CODE128B "code128b"
#define SYMBOLGEN_SYMBOLOGY_CODE128C "code128c"
#define SYMBOLGEN_SYMBOLOGY_GS1_128 "gs1-128"
#define SYMBOLGEN_SYMBOLOGY_GS1_128COMPOSITE "gs1-128composite"
#define SYMBOLGEN_SYMBOLOGY_CODE39 "code39"
#define SYMBOLGEN_SYMBOLOGY_CODE93 "code93"
#define SYMBOLGEN_SYMBOLOGY_RATIONALIZEDCODABAR "rationalizedCodabar"
#define SYMBOLGEN_SYMBOLOGY_INTERLEAVED2OF5 "interleaved2of5"
#define SYMBOLGEN_SYMBOLOGY_ITF14 "itf14"
#define SYMBOLGEN_SYMBOLOGY_MSI "msi"
#define SYMBOLGEN_SYMBOLOGY_PHARMACODE "pharmacode"
#define SYMBOLGEN_SYMBOLOGY_DATABAROMNI "databaromni"
#define SYMBOLGEN_SYMBOLOGY_DATABARTRUNCATED "databartruncated"
#define SYMBOLGEN_SYMBOLOGY_DATABARSTACKED "databarstacked"
#define SYMBOLGEN_SYMBOLOGY_DATABARSTACKEDOMNI "databarstackedomni"
#define SYMBOLGEN_SYMBOLOGY_DATABARLIMITED "databarlimited"
#define SYMBOLGEN_SYMBOLOGY_DATABAREXPANDED "databarexpanded"
#define SYMBOLGEN_SYMBOLOGY_DATABAREXPANDEDSTACKED "databarexpandedstacked"
#define SYMBOLGEN_SYMBOLOGY_ROYALMAIL "royalmail"
#define SYMBOLGEN_SYMBOLOGY_CODE11 "code11"
#define SYMBOLGEN_SYMBOLOGY_INDUSTRIAL2OF5 "industrial2of5"
#define SYMBOLGEN_SYMBOLOGY_MATRIX2OF5 "matrix2of5"
#define SYMBOLGEN_SYMBOLOGY_CODE32 "code32"
#define SYMBOLGEN_SYMBOLOGY_POSTNET "postnet"
#define SYMBOLGEN_SYMBOLOGY_PLANET "planet"
#define SYMBOLGEN_SYMBOLOGY_ONECODE "onecode"
#define SYMBOLGEN_SYMBOLOGY_KIX "kix"
#define SYMBOLGEN_SYMBOLOGY_AUSPOST "auspost"
#define SYMBOLGEN_SYMBOLOGY_PATCH "patch"
#define SYMBOLGEN_SYMBOLOGY_COUNT 49
#endif  /* SYMBOLGEN_H */
