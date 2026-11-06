/* Deterministic public-API regression probe; see ../README.md for format. */
#include <ghostty/vt.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef _WIN32
#include <fcntl.h>
#include <io.h>
/* MinGW routes standard streams through a UCRT helper even with legacy headers. */
__declspec(dllimport) FILE *__cdecl __iob_func(void);
#undef stdin
#undef stdout
#undef stderr
#define stdin (__iob_func() + 0)
#define stdout (__iob_func() + 1)
#define stderr (__iob_func() + 2)
#endif

static void fail(const char *message) {
    fprintf(stderr, "vt_harness: %s\n", message);
    exit(1);
}
static void check(GhosttyResult r, const char *call) {
    if (r != GHOSTTY_SUCCESS) {
        fprintf(stderr, "vt_harness: %s: API result %d\n", call, (int)r);
        exit(1);
    }
}
#define CHECK(call) check((call), #call)
#define GET(key, value) CHECK(ghostty_terminal_get(t, GHOSTTY_TERMINAL_DATA_##key, &(value)))
static void *alloc(size_t n) {
    void *p = malloc(n ? n : 1);
    if (!p) fail("out of memory");
    return p;
}
static void escaped(FILE *out, uint32_t c) {
    if (c >= 32 && c <= 126 && c != '\\' && c != '[' && c != ']' && c != '"')
        fputc((int)c, out);
    else fprintf(out, "\\u{%04X}", (unsigned)c);
}
static void color(char *buf, size_t n, GhosttyStyleColor c) {
    switch (c.tag) {
    case GHOSTTY_STYLE_COLOR_NONE: snprintf(buf, n, "default"); break;
    case GHOSTTY_STYLE_COLOR_PALETTE: snprintf(buf, n, "p%u", c.value.palette); break;
    case GHOSTTY_STYLE_COLOR_RGB:
        snprintf(buf, n, "#%02X%02X%02X", c.value.rgb.r, c.value.rgb.g, c.value.rgb.b); break;
    default: fail("unknown style color");
    }
}
static void style_key(char *buf, size_t n, const GhosttyStyle *s) {
    char fg[24], bg[24], ul[24];
    color(fg, sizeof fg, s->fg_color); color(bg, sizeof bg, s->bg_color);
    color(ul, sizeof ul, s->underline_color);
    snprintf(buf, n, "fg=%s bg=%s ul-color=%s bold=%d italic=%d faint=%d blink=%d reverse=%d invisible=%d strike=%d overline=%d underline=%d",
        fg, bg, ul, s->bold, s->italic, s->faint, s->blink, s->inverse,
        s->invisible, s->strikethrough, s->overline, s->underline);
}
static GhosttyGridRef ref_at(GhosttyTerminal t, GhosttyPointTag tag, uint16_t x, uint32_t y) {
    GhosttyGridRef ref = GHOSTTY_INIT_SIZED(GhosttyGridRef);
    GhosttyPoint pt = { .tag = tag,
        .value = { .coordinate = { .x = x, .y = y } } };
    CHECK(ghostty_terminal_grid_ref(t, pt, &ref));
    return ref;
}
static void dump_rows(GhosttyTerminal t, FILE *out, GhosttyPointTag tag,
                      uint16_t cols, uint32_t rows) {
    char key[384];
    for (uint32_t row = 0; row < rows; row++) {
        GhosttyGridRef first = ref_at(t, tag, 0, row);
        GhosttyRow r;
        bool wrap;
        CHECK(ghostty_grid_ref_row(&first, &r));
        CHECK(ghostty_row_get(r, GHOSTTY_ROW_DATA_WRAP, &wrap));
        fprintf(out, "row %u wrap=%d ", row, wrap);
        for (uint16_t col = 0; col < cols; col++) {
            GhosttyGridRef ref = ref_at(t, tag, col, row);
            GhosttyCell cell;
            GhosttyCellWide wide;
            uint32_t small[16], *points = small;
            size_t count = 0;
            CHECK(ghostty_grid_ref_cell(&ref, &cell));
            CHECK(ghostty_cell_get(cell, GHOSTTY_CELL_DATA_WIDE, &wide));
            GhosttyResult result = ghostty_grid_ref_graphemes(&ref, small, 16, &count);
            if (result == GHOSTTY_OUT_OF_SPACE) {
                if (count > SIZE_MAX / sizeof *points) fail("grapheme too large");
                points = alloc(count * sizeof *points);
                CHECK(ghostty_grid_ref_graphemes(&ref, points, count, &count));
            } else check(result, "ghostty_grid_ref_graphemes");
            fputc('[', out);
            for (size_t i = 0; i < count; i++) escaped(out, points[i]);
            fprintf(out, "]:%d", (int)wide);
            if (col + 1 < cols) fputc(' ', out);
            if (points != small) free(points);
        }
        fputc('\n', out);
        char previous[384] = "";
        uint16_t start = 0;
        for (uint16_t col = 0; col < cols; col++) {
            GhosttyGridRef ref = ref_at(t, tag, col, row);
            GhosttyStyle s = GHOSTTY_INIT_SIZED(GhosttyStyle);
            CHECK(ghostty_grid_ref_style(&ref, &s));
            /* Erased cells may store their background directly, outside style_id. */
            GhosttyCell cell;
            GhosttyCellContentTag tag;
            CHECK(ghostty_grid_ref_cell(&ref, &cell));
            CHECK(ghostty_cell_get(cell, GHOSTTY_CELL_DATA_CONTENT_TAG, &tag));
            if (tag == GHOSTTY_CELL_CONTENT_BG_COLOR_PALETTE) {
                s.bg_color.tag = GHOSTTY_STYLE_COLOR_PALETTE;
                CHECK(ghostty_cell_get(cell, GHOSTTY_CELL_DATA_COLOR_PALETTE, &s.bg_color.value.palette));
            } else if (tag == GHOSTTY_CELL_CONTENT_BG_COLOR_RGB) {
                s.bg_color.tag = GHOSTTY_STYLE_COLOR_RGB;
                CHECK(ghostty_cell_get(cell, GHOSTTY_CELL_DATA_COLOR_RGB, &s.bg_color.value.rgb));
            }
            style_key(key, sizeof key, &s);
            if (col && strcmp(previous, key)) {
                fprintf(out, "style %u %u..%u %s\n", row, start, col - 1, previous);
                start = col;
            }
            strcpy(previous, key);
        }
        fprintf(out, "style %u %u..%u %s\n", row, start, cols - 1, previous);
    }
}
static void dump(GhosttyTerminal t, FILE *out) {
    uint16_t cols, rows, x, y;
    bool pending, visible;
    GhosttyTerminalScreen screen;
    GhosttyString title;
    GhosttyStyle cursor = GHOSTTY_INIT_SIZED(GhosttyStyle);
    char key[384];
    GET(COLS, cols); GET(ROWS, rows); GET(CURSOR_X, x); GET(CURSOR_Y, y);
    GET(CURSOR_PENDING_WRAP, pending); GET(CURSOR_VISIBLE, visible);
    GET(ACTIVE_SCREEN, screen); GET(TITLE, title); GET(CURSOR_STYLE, cursor);
    fprintf(out, "VT-HARNESS 2\nsize %u %u\nscreen %d\ncursor %u %u pending-wrap=%d visible=%d\n", cols, rows, (int)screen, x, y, pending, visible);
    style_key(key, sizeof key, &cursor); fprintf(out, "cursor-style %s\n", key);
    fputs("title \"", out);
    for (size_t i = 0; i < title.len; i++) escaped(out, (unsigned char)title.ptr[i]);
    fputs("\"\n", out);
#define MODE(m) do { GhosttyTerminalModeConfig v = {0}; v.mode = m; \
    GET(MODE, v); fprintf(out, "mode %s %d\n", #m, v.value); } while (0);
#include "modes.inc"
#undef MODE
    dump_rows(t, out, GHOSTTY_POINT_TAG_ACTIVE, cols, rows);
    size_t history;
    GET(SCROLLBACK_ROWS, history);
    if (history > UINT32_MAX) fail("history exceeds public coordinate range");
    fprintf(out, "scrollback rows=%u\n", (unsigned)history);
    dump_rows(t, out, GHOSTTY_POINT_TAG_HISTORY, cols, (uint32_t)history);
    fputs("inactive-screen unavailable public-api\n"
          "saved-cursor unavailable public-api\n", out);
    if (ferror(out)) fail("dump write failed");
}
static uint16_t dimension(const char *s) {
    char *end;
    errno = 0;
    unsigned long n = strtoul(s, &end, 10);
    if (errno || !*s || *end || n < 1 || n > 65535 || *s == '-') fail("dimension must be 1..65535");
    return (uint16_t)n;
}
/* Optional fixture-side host operations, shared by native and VM runners.
 * These are deliberately outside the VT stream: CSI 8 t only requests resize. */
typedef struct {
    bool limit_lines, limit_bytes;
    size_t lines, bytes;
    uint16_t resize_cols, resize_rows;
} Options;
static Options options(const char *path) {
    Options o = {0};
    size_t n = strlen(path);
    char *name = alloc(n + sizeof ".options");
    memcpy(name, path, n);
    memcpy(name + n, ".options", sizeof ".options");
    FILE *f = fopen(name, "rb");
    free(name);
    if (!f) {
        if (errno != ENOENT) fail("cannot open fixture options");
        return o;
    }
    char line[128], key[64], value[64], extra;
    while (fgets(line, sizeof line, f)) {
        if (sscanf(line, "%63s %63s %c", key, value, &extra) != 2)
            fail("invalid fixture option");
        char *end;
        errno = 0;
        unsigned long long v = strtoull(value, &end, 10);
        if (errno || !*value || *end || *value == '-' || v > SIZE_MAX)
            fail("invalid fixture option value");
        if (!strcmp(key, "scrollback-max-lines")) { o.limit_lines = true; o.lines = (size_t)v; }
        else if (!strcmp(key, "scrollback-max-bytes")) { o.limit_bytes = true; o.bytes = (size_t)v; }
        else if (!strcmp(key, "resize-cols")) o.resize_cols = dimension(value);
        else if (!strcmp(key, "resize-rows")) o.resize_rows = dimension(value);
        else fail("unknown fixture option");
    }
    if (ferror(f) || fclose(f)) fail("fixture options read failed");
    if (!!o.resize_cols != !!o.resize_rows) fail("resize needs cols and rows");
    return o;
}
static void configure(GhosttyTerminal t, const Options *o) {
    if (o->limit_lines) CHECK(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES, &o->lines));
    if (o->limit_bytes) CHECK(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES, &o->bytes));
}
int main(int argc, char **argv) {
    uint16_t cols = 40, rows = 12;
    if (argc < 2) fail("usage: vt_harness <corpus-file> [--cols N --rows N]");
    for (int i = 2; i < argc; i += 2) {
        if (i + 1 == argc) fail("missing option value");
        if (!strcmp(argv[i], "--cols")) cols = dimension(argv[i + 1]);
        else if (!strcmp(argv[i], "--rows")) rows = dimension(argv[i + 1]);
        else fail("unknown option");
    }
#ifdef _WIN32
    if (_setmode(_fileno(stdout), _O_BINARY) == -1) fail("stdout binary mode failed");
#endif
    FILE *input = fopen(argv[1], "rb");
    if (!input) fail("cannot open corpus file");
    size_t len = 0, cap = 4096;
    uint8_t *data = alloc(cap);
    for (;;) {
        size_t n = fread(data + len, 1, cap - len, input);
        len += n;
        if (ferror(input)) fail("corpus read failed");
        if (feof(input)) break;
        if (cap > SIZE_MAX / 2) fail("corpus too large");
        cap *= 2;
        void *p = realloc(data, cap);
        if (!p) fail("out of memory");
        data = p;
    }
    if (fclose(input)) fail("corpus close failed");
    GhosttyTerminal whole = NULL, chunks = NULL;
    CHECK(ghostty_terminal_new(NULL, &whole, cols, rows));
    CHECK(ghostty_terminal_new(NULL, &chunks, cols, rows));
    Options o = options(argv[1]);
    configure(whole, &o); configure(chunks, &o);
    ghostty_terminal_vt_write(whole, data, len);
    uint32_t seed = UINT32_C(0x76543210);
    for (size_t pos = 0; pos < len;) {
        /* Explicit uint32_t wrap, independent of libc rand and word size. */
        seed ^= seed << 13; seed ^= seed >> 17; seed ^= seed << 5;
        size_t n = 1 + seed % 31;
        if (n > len - pos) n = len - pos;
        ghostty_terminal_vt_write(chunks, data + pos, n);
        pos += n;
    }
    free(data);
    if (o.resize_cols) {
        CHECK(ghostty_terminal_resize(whole, o.resize_cols, o.resize_rows, 8, 16));
        CHECK(ghostty_terminal_resize(chunks, o.resize_cols, o.resize_rows, 8, 16));
    }
    FILE *a = tmpfile(), *b = tmpfile();
    if (!a || !b) fail("cannot create dump temporary files");
    dump(whole, a); dump(chunks, b);
    ghostty_terminal_free(whole); ghostty_terminal_free(chunks);
    if (fflush(a) || fflush(b) || fseek(a, 0, SEEK_SET) || fseek(b, 0, SEEK_SET)) fail("dump rewind failed");
    int ca, cb;
    do {
        ca = fgetc(a); cb = fgetc(b);
        if (ca != cb) fail("chunked and one-shot state differ");
    } while (ca != EOF);
    if (ferror(a) || ferror(b)) fail("dump comparison read failed");
    if (fseek(a, 0, SEEK_SET)) fail("dump rewind failed");
    while ((ca = fgetc(a)) != EOF) if (fputc(ca, stdout) == EOF) fail("stdout write failed");
    if (ferror(a) || fclose(a) || fclose(b) || fflush(stdout)) fail("output I/O failed");
    return 0;
}
