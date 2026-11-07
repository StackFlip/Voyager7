// Reuse the project's desktop diagnostics and interactive child lifecycle.
#define mainCRTStartup unused_latency_entry
#include "desktop_probe.c"
#undef mainCRTStartup
void mainCRTStartup(void) {
    log_file = CreateFileW(L"C:\\v7\\w18\\desktop.log", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    DEVMODEW original = {0}; original.dmSize = sizeof(original);
    EnumDisplaySettingsW(0, ENUM_CURRENT_SETTINGS, &original);
    int changed_mode = 0;
    for (DWORD i = 0; i < 256; ++i) {
        DEVMODEW mode = {0}; mode.dmSize = sizeof(mode);
        if (!EnumDisplaySettingsW(0, i, &mode)) break;
        if (mode.dmPelsHeight >= 1440 && mode.dmPelsWidth >= 1600 && mode.dmPelsWidth <= 2560) {
            changed_mode = ChangeDisplaySettingsW(&mode, 0) == DISP_CHANGE_SUCCESSFUL;
            if (changed_mode) break;
        }
    }
    STARTUPINFOW startup = {0}; startup.cb = sizeof(startup);
    WCHAR command[] = L"C:\\v7\\w18\\voyager7.exe --warp --diag-file C:\\v7\\w18\\stats.bin --diag-vt C:\\v7\\w18\\emoji.vt --shell cmd.exe";
    if (!CreateProcessW(0, command, 0, 0, FALSE, 0, 0, L"C:\\v7\\w18", &startup, &child)) {
        if (changed_mode) ChangeDisplaySettingsW(&original, 0);
        check(0, "create child"); CloseHandle(log_file); ExitProcess(1);
    }
    for (unsigned i = 0; i < 1000 && !window; ++i) { EnumWindows(find_window, 0); Sleep(10); }
    if (window) {
        Sleep(3000);
        if (query()) {
            report("idle");
            Sleep(100);
            CopyFileW(L"C:\\v7\\w18\\stats.bin.memory.txt", L"C:\\v7\\w18\\memory-idle.txt", FALSE);
        }
        PostMessageW(window, WM_APP + 3, 0, 0);
        Sleep(3000);
        if (query()) {
            report("emoji");
            Sleep(100);
            CopyFileW(L"C:\\v7\\w18\\stats.bin.memory.txt", L"C:\\v7\\w18\\memory-emoji.txt", FALSE);
        }
        // Guest DPI gives a 23-pixel row pitch; an oversized OS window exercises row 78.
        RECT rect = {0, 0, 1928, 1800};
        AdjustWindowRect(&rect, (DWORD)GetWindowLongPtrW(window, GWL_STYLE), FALSE);
        SetWindowPos(window, 0, 0, 0, rect.right-rect.left, rect.bottom-rect.top, SWP_NOMOVE|SWP_NOZORDER);
        Sleep(1000);
        GetClientRect(window, &rect);
        text("client-width="); number(rect.right); text(" client-height="); number(rect.bottom); text("\r\n");
        if (query()) {
            report("tall"); check(stats[11] > 64, "1800-pixel client renders beyond row 64");
            Sleep(100);
            CopyFileW(L"C:\\v7\\w18\\stats.bin.memory.txt", L"C:\\v7\\w18\\memory-tall.txt", FALSE);
        }
    } else check(0, "visible desktop window");
    PostMessageW(window, WM_CLOSE, 0, 0);
    if (WaitForSingleObject(child.hProcess, 3000) == WAIT_TIMEOUT) {
        TerminateProcess(child.hProcess, 0); WaitForSingleObject(child.hProcess, 5000);
    }
    CloseHandle(child.hThread); CloseHandle(child.hProcess);
    if (changed_mode) check(ChangeDisplaySettingsW(&original, 0) == DISP_CHANGE_SUCCESSFUL, "original display mode restored");
    text(failures ? "RESULT FAIL\r\n" : "RESULT PASS\r\n"); CloseHandle(log_file);
    HANDLE done = CreateFileW(L"C:\\v7\\w18\\done", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    CloseHandle(done); ExitProcess(failures ? 1 : 0);
}
void *memset(void *target, int value, size_t count) {
    volatile unsigned char *bytes = target;
    for (size_t i = 0; i < count; ++i) bytes[i] = (unsigned char)value;
    return target;
}
