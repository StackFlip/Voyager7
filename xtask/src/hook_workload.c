/* Allocation-free S8b-sized call-cost and line-throughput workload. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
void *memset(void *pointer, int value, size_t bytes) {
    volatile unsigned char *target = pointer;
    for (size_t index = 0; index < bytes; ++index) target[index] = (unsigned char)value;
    return pointer;
}
static BOOL contains(const WCHAR *text, const WCHAR *needle) {
    for (DWORD index = 0; index < 32767 && text[index]; ++index) {
        DWORD offset = 0;
        while (needle[offset] && text[index + offset] == needle[offset]) ++offset;
        if (!needle[offset]) return TRUE;
    }
    return FALSE;
}
static void number(char *buffer, DWORD *length, unsigned long long value) {
    char digits[24]; DWORD count = 0;
    do { digits[count++] = (char)('0' + value % 10); value /= 10; } while (value);
    while (count) buffer[(*length)++] = digits[--count];
    buffer[(*length)++] = ',';
}
static WCHAR wide[4096];
static char bytes[4096];
void mainCRTStartup(void) {
    const WCHAR *command = GetCommandLineW();
    BOOL large = contains(command, L"4096");
    BOOL is_wide = contains(command, L"wc");
    BOOL lines = contains(command, L"lines");
    BOOL notices = contains(command, L"notice");
    DWORD units = large ? 4096 : 1;
    DWORD loops = large ? 100 : 2000;
    if (lines) { units = 30; loops = 25000; }
    if (notices) loops = 10000;
    for (DWORD index = 0; index < 4096; ++index) { wide[index] = L'x'; bytes[index] = 'x'; }
    static const char line[] = "small output line 0123456789\r\n";
    HANDLE output = GetStdHandle(STD_OUTPUT_HANDLE);
    typedef BOOL (WINAPI *NOTICE)(void);
    NOTICE notice = 0;
    if (notices) {
        HMODULE hook = GetModuleHandleW(L"v7-hook.dll");
        if (hook) notice = (NOTICE)GetProcAddress(hook, "Voyager7BenchNotice");
        if (!notice) ExitProcess(20);
    }
    LARGE_INTEGER start, finish, frequency;
    QueryPerformanceFrequency(&frequency);
    QueryPerformanceCounter(&start);
    DWORD error = 0;
    for (DWORD index = 0; index < loops; ++index) {
        DWORD accepted = 0; BOOL result;
        if (notices) result = notice();
        else if (is_wide) result = WriteConsoleW(output, wide, units, &accepted, 0);
        else result = WriteFile(output, lines ? line : bytes, units, &accepted, 0);
        if (!result || (!notices && accepted != units)) { error = GetLastError(); if (!error) error = 1; break; }
    }
    QueryPerformanceCounter(&finish);
    unsigned long long ns = (unsigned long long)(finish.QuadPart - start.QuadPart) * 1000000000ULL / (unsigned long long)frequency.QuadPart;
    char report[160]; DWORD length = 0;
    number(report, &length, ns); number(report, &length, loops);
    number(report, &length, notices ? 0 : (unsigned long long)loops * units); number(report, &length, error);
    report[length++] = '\r'; report[length++] = '\n';
    HANDLE file = CreateFileW(L"C:\\v7\\b8\\h8\\sample.csv", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    DWORD written = 0;
    if (file == INVALID_HANDLE_VALUE || !WriteFile(file, report, length, &written, 0) || written != length) ExitProcess(21);
    CloseHandle(file);
    ExitProcess(error ? 22 : 0);
}
