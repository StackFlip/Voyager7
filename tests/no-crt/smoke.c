/* Public C API smoke test with our own entry point and no CRT startup. */
#define GHOSTTY_STATIC
#include <ghostty/vt.h>
__declspec(dllimport) void __stdcall ExitProcess(unsigned int);

static unsigned int probe(void) {
    GhosttyTerminal terminal = NULL;
    if (ghostty_terminal_new(NULL, &terminal, 40, 12) != GHOSTTY_SUCCESS) return 1;
    const uint8_t bytes[] = "Hello\x1b[31m!";
    ghostty_terminal_vt_write(terminal, bytes, sizeof bytes - 1);
    GhosttyGridRef ref = GHOSTTY_INIT_SIZED(GhosttyGridRef);
    GhosttyPoint point = { .tag = GHOSTTY_POINT_TAG_ACTIVE,
        .value = { .coordinate = { .x = 0, .y = 0 } } };
    unsigned int result = 2;
    if (ghostty_terminal_grid_ref(terminal, point, &ref) == GHOSTTY_SUCCESS) {
        GhosttyCell cell;
        uint32_t codepoint = 0;
        if (ghostty_grid_ref_cell(&ref, &cell) == GHOSTTY_SUCCESS &&
            ghostty_cell_get(cell, GHOSTTY_CELL_DATA_CODEPOINT, &codepoint) == GHOSTTY_SUCCESS &&
            codepoint == 'H') result = 0;
    }
    ghostty_terminal_free(terminal);
    return result;
}

void mainCRTStartup(void) { ExitProcess(probe()); }
