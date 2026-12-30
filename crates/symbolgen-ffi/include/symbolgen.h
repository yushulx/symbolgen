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

#endif  /* SYMBOLGEN_H */
