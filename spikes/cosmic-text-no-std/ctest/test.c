#include <string.h>
#include <stdio.h>
#include <stdlib.h>
#include "ct.h"
static unsigned char* slurp(const char* path, size_t* n) {
    FILE* f = fopen(path, "rb"); if (!f) { perror(path); exit(1); }
    fseek(f, 0, SEEK_END); long sz = ftell(f); fseek(f, 0, SEEK_SET);
    unsigned char* b = malloc(sz); fread(b, 1, sz, f); fclose(f); *n = sz; return b;
}
static void shape(Ctx* c, const char* label, const char* s) {
    CtGlyph g[64]; size_t n = ct_shape_line(c, (const uint8_t*)s, strlen(s), 16.0f, g, 64);
    printf("%s: %zu glyphs:", label, n);
    for (size_t i = 0; i < n && i < 64; i++) printf(" [gid=%u adv=%.2f x=%.2f cl=%u]", g[i].glyph_id, g[i].x_advance, g[i].x, g[i].cluster_start);
    printf("\n");
}
int main(int argc, char** argv) {
    if (argc < 2) { fprintf(stderr, "usage: test font.ttf [font2.ttf]\n"); return 2; }
    const uint8_t* ptrs[2]; size_t lens[2]; size_t cnt = 0;
    for (int i = 1; i < argc && cnt < 2; i++) { ptrs[cnt] = slurp(argv[i], &lens[cnt]); cnt++; }
    Ctx* c = ct_create(ptrs, lens, cnt);
    if (!c) { fprintf(stderr, "ct_create failed\n"); return 1; }
    const char* hello = "Hello";
    const char* arabic = "\xd8\xa7\xd9\x84\xd8\xb3\xd9\x84\xd8\xa7\xd9\x85 \xd8\xb9\xd9\x84\xd9\x8a\xd9\x83\xd9\x85"; /* السلام عليكم */
    shape(c, "Hello ", hello);
    shape(c, "Arabic", arabic);
    CtBitmap bm; int rc = ct_raster_glyph(c, (const uint8_t*)hello, 5, 16.0f, 0, &bm);
    if (rc == 0) {
        printf("raster 'H': %ux%u left=%d top=%d color=%u bytes=%zu\n", bm.width, bm.height, bm.left, bm.top, bm.is_color, bm.len);
        for (uint32_t y = 0; y < bm.height; y++) { for (uint32_t x = 0; x < bm.width; x++) putchar(bm.data[y*bm.width+x] > 127 ? '#' : (bm.data[y*bm.width+x] ? '+' : '.')); putchar('\n'); }
        ct_free_bitmap(&bm);
    } else printf("raster failed rc=%d\n", rc);
    ct_destroy(c);
    return 0;
}
