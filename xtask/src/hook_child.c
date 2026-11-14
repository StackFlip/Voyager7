/* Own-code, CRT-free descendant fixture, never touches the owner's files. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
void *memset(void *pointer, int value, size_t bytes) {
    volatile unsigned char *target = pointer;
    for (size_t index = 0; index < bytes; ++index) target[index] = (unsigned char)value;
    return pointer;
}
void *memcpy(void *destination, const void *source, size_t bytes) {
    volatile unsigned char *target = destination;
    const volatile unsigned char *input = source;
    for (size_t index = 0; index < bytes; ++index) target[index] = input[index];
    return destination;
}
static BOOL contains(const WCHAR *text, const WCHAR *needle) {
    for (DWORD index = 0; index < 32767 && text[index]; ++index) {
        DWORD offset = 0;
        while (needle[offset] && text[index + offset] == needle[offset]) ++offset;
        if (!needle[offset]) return TRUE;
    }
    return FALSE;
}
void mainCRTStartup(void) {
    static const WCHAR marker[] = L"H8 descendant\n";
    DWORD accepted = 0;
    if (!WriteConsoleW(GetStdHandle(STD_OUTPUT_HANDLE), marker, 14, &accepted, 0) || accepted != 14) ExitProcess(10);
    if (contains(GetCommandLineW(), L"--resize")) {
        for (DWORD index = 0; index < 1000; ++index) {
            SMALL_RECT window = {0, 0, 79, 24};
            if (!SetConsoleWindowInfo(GetStdHandle(STD_OUTPUT_HANDLE), TRUE, &window)) ExitProcess(14);
            COORD size = {80, (SHORT)(1000 + index % 2)};
            if (!SetConsoleScreenBufferSize(GetStdHandle(STD_OUTPUT_HANDLE), size)) ExitProcess(15);
            if (!WriteConsoleW(GetStdHandle(STD_OUTPUT_HANDLE), marker, 14, &accepted, 0) || accepted != 14) ExitProcess(16);
        }
    }
    if (contains(GetCommandLineW(), L"--child")) {
        STARTUPINFOA startup;
        PROCESS_INFORMATION process;
        memset(&startup, 0, sizeof(startup));
        memset(&process, 0, sizeof(process));
        startup.cb = sizeof(startup);
        char command[] = "C:\\v7\\b8\\h8\\h8-child.exe --grandchild";
        if (!CreateProcessA(0, command, 0, 0, TRUE, 0, 0, 0, &startup, &process)) ExitProcess(11);
        if (WaitForSingleObject(process.hProcess, 30000) != WAIT_OBJECT_0) ExitProcess(12);
        DWORD code = 0;
        GetExitCodeProcess(process.hProcess, &code);
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
        if (code) ExitProcess(13);
    }
    ExitProcess(0);
}
