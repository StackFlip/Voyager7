// Desktop-session gate. No CRT; this helper owns and cleans up only its child.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <psapi.h>
#include <stdint.h>
static const WCHAR stats_path[] = L"C:\\v7\\w18\\stats.bin";
static HANDLE log_file;
static PROCESS_INFORMATION child;
static HWND window;
static uint64_t stats[23];
static int failures;
static void text(const char *s) {
    DWORD n = 0, len = 0;
    while (s[len]) ++len;
    WriteFile(log_file, s, len, &n, 0);
}
static void number(uint64_t value) {
    char digits[32]; unsigned n = 0;
    do { digits[n++] = (char)('0' + value % 10); value /= 10; } while (value);
    while (n) { char s[2] = {digits[--n], 0}; text(s); }
}
static void check(int ok, const char *label) {
    text(ok ? "PASS " : "FAIL "); text(label); text("\r\n");
    if (!ok) ++failures;
}
static BOOL CALLBACK find_window(HWND hwnd, LPARAM unused) {
    DWORD pid; (void)unused;
    GetWindowThreadProcessId(hwnd, &pid);
    if (pid == child.dwProcessId && IsWindowVisible(hwnd)) { window = hwnd; return FALSE; }
    return TRUE;
}
static int query(void) {
    DeleteFileW(stats_path);
    PostMessageW(window, WM_APP + 2, 0, 0);
    for (unsigned i = 0; i < 500; ++i) {
        HANDLE file = CreateFileW(stats_path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, 0, OPEN_EXISTING, 0, 0);
        if (file != INVALID_HANDLE_VALUE) {
            DWORD n = 0; BOOL ok = ReadFile(file, stats, sizeof(stats), &n, 0); CloseHandle(file);
            if (ok && n == sizeof(stats)) return 1;
        }
        Sleep(2);
    }
    check(0, "diagnostic round trip <= 1 second"); return 0;
}
static uint64_t cpu(void) {
    FILETIME c, e, k, u;
    GetProcessTimes(child.hProcess, &c, &e, &k, &u);
    return ((uint64_t)k.dwHighDateTime << 32) + k.dwLowDateTime +
        ((uint64_t)u.dwHighDateTime << 32) + u.dwLowDateTime;
}
static void report(const char *label) {
    text(label);
    const char *names[] = {" dispatch=", " frames=", " present-last-us=", " present-max-us=",
        " cpu-100ns=", " resizes=", " builds=", " atlas-uploads=", " instance-updates=", " sync=", " cols=", " rows="};
    for (unsigned i = 0; i < 12; ++i) { text(names[i]); number(stats[i]); }
    PROCESS_MEMORY_COUNTERS_EX memory = {0}; memory.cb = sizeof(memory);
    HMODULE psapi = LoadLibraryW(L"psapi.dll");
    if (psapi) {
        typedef BOOL (WINAPI *QueryMemory)(HANDLE, PPROCESS_MEMORY_COUNTERS, DWORD);
        QueryMemory query_memory = (QueryMemory)GetProcAddress(psapi, "GetProcessMemoryInfo");
        if (query_memory && query_memory(child.hProcess, (PPROCESS_MEMORY_COUNTERS)&memory, sizeof(memory))) {
            text(" private-bytes="); number(memory.PrivateUsage);
        }
        FreeLibrary(psapi);
    }
    text("\r\n");
}
static void idle_and_burst(void) {
    if (!query()) return;
    report("settled");
    int live = GetProcAddress(GetModuleHandleW(L"kernel32.dll"), "CreatePseudoConsole") != 0;
    check(live ? stats[1] < 8 : stats[1] == 1, "startup has no verification presents");
    uint64_t frames = stats[1], before = cpu();
    Sleep(5000);
    uint64_t after = cpu();
    if (!query()) return;
    report("idle-end");
    check(stats[1] == frames, "five seconds idle: zero frames");
    check(after == before, "five seconds idle: zero CPU");
    uint64_t dispatches = stats[0], uploads = stats[7], builds = stats[6];
    DWORD start = GetTickCount();
    for (unsigned i = 0; i < 120; ++i) {
        PostMessageW(window, WM_MOUSEMOVE, 0, MAKELPARAM(i, i));
        PostMessageW(window, WM_NULL, 0, 0);
    }
    if (!query()) return;
    report("burst-end");
    check(stats[0] >= dispatches + 241, "mouse/null batch fully drained");
    check(stats[1] == frames && stats[7] == uploads && stats[6] == builds, "mouse/null burst: zero frames/builds/uploads");
    check(GetTickCount() - start < 100, "mouse/null acknowledgement < 100 ms");
}
static void stages(void) {
    LARGE_INTEGER frequency; QueryPerformanceFrequency(&frequency);
    const char *names[] = {"receive", "write-start", "write-end", "read-end", "publish", "drain", "parse-end", "build-end", "paint-start", "present-return", "compositor-complete"};
    uint64_t origin = stats[12];
    text("stage-offset-us:");
    for (unsigned i = 0; i < 11; ++i) {
        text(" "); text(names[i]); text("=");
        if (stats[12+i] >= origin && stats[12+i]) number((stats[12+i]-origin)*1000000/frequency.QuadPart);
        else text("n/a");
    }
    text(" (compositor completion is a bound, not physical scanout)\r\n");
}
static void surface_change(void) {
    if (!query()) return;
    uint64_t frames = stats[1];
    int live = GetProcAddress(GetModuleHandleW(L"kernel32.dll"), "CreatePseudoConsole") != 0;
    SendMessageW(window, WM_APP + 4, 0, 0);
    DWORD start = GetTickCount();
    if (live) {
        const char *command = "x";
        for (unsigned i = 0; command[i]; ++i) PostMessageW(window, WM_CHAR, command[i], 1);
    } else PostMessageW(window, WM_APP + 3, 0, 0);
    for (unsigned i = 0; i < 50; ++i) {
        if (!query()) return;
        if (stats[1] > frames) break;
        Sleep(2);
    }
    report("surface-end");
    stages();
    text("surface-to-frame-ms="); number(GetTickCount() - start); text("\r\n");
    check(stats[1] > frames, "Surface change produces a frame through real input on ConPTY");
    check(GetTickCount() - start < 50, "Surface-to-frame < 50 ms");
    check(stats[3] < 50000, "maximum Present < 50 ms");
}
static void settle(void) {
    uint64_t frames = stats[1]; unsigned stable = 0;
    for (unsigned i = 0; i < 20; ++i) {
        Sleep(100); if (!query()) return;
        if (stats[1] == frames) ++stable; else stable = 0;
        frames = stats[1];
        if (stable == 3) return;
    }
    check(0, "Backend settles after resize");
}
static void move_and_resize(void) {
    settle();
    RECT rect; GetWindowRect(window, &rect);
    if (!query()) return;
    uint64_t resizes = stats[5], uploads = stats[7], builds = stats[6];
    SetWindowPos(window, 0, rect.left + 20, rect.top + 20, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
    Sleep(100); if (!query()) return;
    check(stats[5] == resizes && stats[7] == uploads && stats[6] == builds, "move: zero resizes/builds/uploads");
    SendMessageW(window, WM_ENTERSIZEMOVE, 0, 0);
    for (int i = 1; i <= 5; ++i)
        SetWindowPos(window, 0, 0, 0, rect.right - rect.left + i * 10, rect.bottom - rect.top + i * 10, SWP_NOMOVE | SWP_NOZORDER);
    if (!query()) return;
    check(stats[5] == resizes, "modal sizing: deferred reconfiguration");
    SendMessageW(window, WM_EXITSIZEMOVE, 0, 0);
    Sleep(100); if (!query()) return;
    report("resize-end");
    check(stats[5] == resizes + 1, "size burst: exactly one ResizeBuffers");
    check(stats[7] == uploads + 1, "cell grid change: exactly one atlas configuration");
    check(stats[10] > 80 && stats[11] > 24, "final grid matches enlarged client area");
    settle();
    RedrawWindow(window, 0, 0, RDW_VALIDATE | RDW_NOERASE);
    if (!query()) return;
    uint64_t frames = stats[1];
    SendMessageW(window, WM_PAINT, 0, 0);
    if (!query()) return;
    report("empty-paint-end");
    check(stats[1] == frames, "empty WM_PAINT validates without a frame");
    RedrawWindow(window, 0, 0, RDW_INVALIDATE);
    Sleep(100); if (!query()) return;
    report("exposure-end");
    check(stats[1] == frames + 1, "real WM_PAINT exposure produces one frame");
    uploads = stats[7]; resizes = stats[5];
    GetWindowRect(window, &rect);
    SetWindowPos(window, 0, 0, 0, rect.right - rect.left + 1, rect.bottom - rect.top, SWP_NOMOVE | SWP_NOZORDER);
    Sleep(100); if (!query()) return;
    check(stats[5] == resizes + 1 && stats[7] == uploads, "same-grid pixel resize preserves atlas");
}
static void minimize_restore(void) {
    if (!query()) return;
    uint64_t frames = stats[1], resizes = stats[5];
    ShowWindow(window, SW_MINIMIZE);
    PostMessageW(window, WM_APP + 3, 0, 0);
    Sleep(100); if (!query()) return;
    check(stats[1] == frames, "minimized: no frames, even with Surface damage");
    ShowWindow(window, SW_RESTORE);
    Sleep(200); if (!query()) return;
    check(stats[1] > frames, "restore redraws accumulated damage");
    check(stats[5] == resizes, "restore to same size: zero ResizeBuffers");
}
void mainCRTStartup(void) {
    log_file = CreateFileW(L"C:\\v7\\w18\\desktop.log", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    STARTUPINFOW startup = {0}; startup.cb = sizeof(startup);
    WCHAR command[] = L"C:\\v7\\w18\\voyager7.exe --warp --diag-file C:\\v7\\w18\\stats.bin --shell cmd.exe";
    if (!CreateProcessW(0, command, 0, 0, FALSE, 0, 0, L"C:\\v7\\w18", &startup, &child)) {
        check(0, "create child"); CloseHandle(log_file); ExitProcess(1);
    }
    for (unsigned i = 0; i < 1000 && !window; ++i) { EnumWindows(find_window, 0); Sleep(10); }
    if (window) {
        Sleep(2500);
        idle_and_burst(); surface_change(); move_and_resize(); minimize_restore();
        if (query()) { report("final"); check(stats[3] < 50000, "all desktop Presents < 50 ms"); }
    } else check(0, "visible desktop window");
    PostMessageW(window, WM_CLOSE, 0, 0);
    if (WaitForSingleObject(child.hProcess, 3000) == WAIT_TIMEOUT) {
        TerminateProcess(child.hProcess, 0); WaitForSingleObject(child.hProcess, 5000);
    }
    CloseHandle(child.hThread); CloseHandle(child.hProcess);
    text(failures ? "RESULT FAIL\r\n" : "RESULT PASS\r\n");
    CloseHandle(log_file);
    HANDLE done = CreateFileW(L"C:\\v7\\w18\\done", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    CloseHandle(done); ExitProcess(failures ? 1 : 0);
}
// Compiler-generated aggregate copies use this local byte implementation, never a CRT.
void *memcpy(void *dest, const void *source, size_t count) {
    volatile unsigned char *out = dest;
    const volatile unsigned char *in = source;
    for (size_t i = 0; i < count; ++i) out[i] = in[i];
    return dest;
}
