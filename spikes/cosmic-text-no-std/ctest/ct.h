#include <stdint.h>
#include <stddef.h>
typedef struct Ctx Ctx;
typedef struct { uint16_t glyph_id; float x_advance; float x; float font_size; uint32_t cluster_start; } CtGlyph;
typedef struct { int32_t left, top; uint32_t width, height; uint8_t is_color; uint8_t* data; size_t len; } CtBitmap;
Ctx*   ct_create(const uint8_t* const* font_ptrs, const size_t* font_lens, size_t count);
void   ct_destroy(Ctx*);
size_t ct_shape_line(Ctx*, const uint8_t* utf8, size_t len, float font_size, CtGlyph* out, size_t cap);
int    ct_raster_glyph(Ctx*, const uint8_t* utf8, size_t len, float font_size, size_t idx, CtBitmap* out);
void   ct_free_bitmap(CtBitmap*);
