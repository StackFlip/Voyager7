/* Isolate the pinned libghostty-vt terminal's page accounting from the GUI. */
#define _POSIX_C_SOURCE 200809L
#include <ghostty/vt.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>

static void require(GhosttyResult result) {
    if (result != GHOSTTY_SUCCESS) {
        fprintf(stderr, "libghostty-vt returned %d\n", result);
        exit(2);
    }
}

static void report(GhosttyTerminal terminal, const char *phase) {
    GhosttyTerminalMemoryUsage usage = GHOSTTY_INIT_SIZED(GhosttyTerminalMemoryUsage);
    size_t rows = 0;
    require(ghostty_terminal_get(terminal, GHOSTTY_TERMINAL_DATA_MEMORY_USAGE, &usage));
    require(ghostty_terminal_get(terminal, GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS, &rows));
    printf("%s,%zu,%" PRIu64 ",%" PRIu64 ",%" PRIu64 ",%" PRIu64 ",%d\n",
           phase, rows, usage.primary_pages + usage.alternate_pages,
           usage.primary_virtual_bytes + usage.alternate_virtual_bytes,
           usage.primary_resident_bytes + usage.alternate_resident_bytes,
           usage.primary_compressed_pages + usage.alternate_compressed_pages,
           usage.compression_supported);
}

static void feed(GhosttyTerminal terminal, const char *path) {
    FILE *file = fopen(path, "rb");
    if (!file) {
        perror(path);
        exit(2);
    }
    uint8_t block[65536];
    size_t count;
    while ((count = fread(block, 1, sizeof(block), file)) != 0)
        ghostty_terminal_vt_write(terminal, block, count);
    if (ferror(file)) {
        perror(path);
        exit(2);
    }
    fclose(file);
}

static void compress(GhosttyTerminal terminal) {
    struct timespec begin, end;
    GhosttyTerminalCompressionResult result;
    clock_gettime(CLOCK_MONOTONIC, &begin);
    require(ghostty_terminal_compress(terminal, GHOSTTY_TERMINAL_COMPRESSION_MODE_FULL, &result));
    clock_gettime(CLOCK_MONOTONIC, &end);
    double ms = (double)(end.tv_sec - begin.tv_sec) * 1e3 +
                (double)(end.tv_nsec - begin.tv_nsec) / 1e6;
    fprintf(stderr, "compression result=%d full_pass_ms=%.1f\n", result, ms);
}

int main(int argc, char **argv) {
    if (argc != 4) return 2;
    size_t bytes = (size_t)strtoull(argv[1], NULL, 10);
    size_t lines = 100000;
    GhosttyTerminal terminal = NULL;
    require(ghostty_terminal_new(NULL, &terminal, 100, 30));
    require(ghostty_terminal_set(terminal, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES, &bytes));
    require(ghostty_terminal_set(terminal, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES, &lines));
    puts("phase,retained_rows,pages,virtual_bytes,resident_bytes,compressed_pages,compression_supported");
    report(terminal, "idle");
    feed(terminal, argv[2]);
    report(terminal, "history");
    compress(terminal);
    report(terminal, "history_compressed");
    feed(terminal, argv[3]);
    report(terminal, "burst");
    compress(terminal);
    report(terminal, "burst_compressed");
    ghostty_terminal_free(terminal);
    return 0;
}
