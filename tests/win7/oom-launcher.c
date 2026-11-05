#define _WIN32_WINNT 0x0601
#include <windows.h>
// Avoid linking a CRT: the launcher needs only Win7 kernel32 APIs.
void *memset(void *p, int c, size_t n) {
    unsigned char *b = p;
    for (size_t i = 0; i < n; ++i) b[i] = (unsigned char)c;
    return p;
}
static size_t length(const char *s) { size_t n = 0; while (s[n]) ++n; return n; }
static int contains(const char *s, const char *needle) {
    for (; *s; ++s) {
        size_t i = 0;
        while (needle[i] && s[i] == needle[i]) ++i;
        if (!needle[i]) return 1;
    }
    return 0;
}
static void print(const char *s) {
    DWORD wrote;
    if (!WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), s, (DWORD)length(s), &wrote, NULL)) ExitProcess(2);
}
static void number(DWORD n) {
    char b[11]; unsigned i = 10; b[i] = 0;
    do { b[--i] = '0' + n % 10; n /= 10; } while (n);
    print(b + i);
}

static void fail(const char *s) {
    DWORD error = GetLastError();
    print("FAIL "); print(s); print(" winerr="); number(error); print("\n");
    ExitProcess(2);
}
void mainCRTStartup(void) {
    SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    HANDLE job = CreateJobObjectA(NULL, NULL);
    if (!job) fail("CreateJobObject");
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION limit = {0};
    limit.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    limit.ProcessMemoryLimit = 64 * 1024 * 1024;
    if (!SetInformationJobObject(job, JobObjectExtendedLimitInformation, &limit, sizeof(limit))) fail("SetInformationJobObject");
    SECURITY_ATTRIBUTES sa = {sizeof(sa), NULL, TRUE};
    HANDLE log = CreateFileA("C:\\v7work\\oom\\child-stderr.log", GENERIC_WRITE, FILE_SHARE_READ, &sa, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (log == INVALID_HANDLE_VALUE) fail("stderr file");
    STARTUPINFOA si = {0};
    si.cb = sizeof(si);
    si.dwFlags = STARTF_USESTDHANDLES;
    si.hStdError = log;
    si.hStdOutput = log;
    si.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
    PROCESS_INFORMATION pi = {0};
    char command[] = "C:\\v7work\\oom\\oom-recommit.exe";
    if (!CreateProcessA(command, command, NULL, NULL, TRUE, CREATE_SUSPENDED, NULL, "C:\\v7work\\oom", &si, &pi)) fail("CreateProcess");
    if (!AssignProcessToJobObject(job, pi.hProcess)) {
        TerminateProcess(pi.hProcess, 2);
        fail("AssignProcessToJobObject");
    }
    DWORD start = GetTickCount();
    if (ResumeThread(pi.hThread) == (DWORD)-1) fail("ResumeThread");
    DWORD wait = WaitForSingleObject(pi.hProcess, 30000);
    int timed_out = wait != WAIT_OBJECT_0;
    if (timed_out) {
        TerminateJobObject(job, 2);
        if (WaitForSingleObject(pi.hProcess, 5000) != WAIT_OBJECT_0) fail("terminate timed out child");
    }
    DWORD code;
    if (!GetExitCodeProcess(pi.hProcess, &code)) fail("GetExitCodeProcess");
    print("child_exit="); number(code);
    print(" elapsed_ms="); number(GetTickCount()-start);
    print(" quota_bytes="); number((DWORD)limit.ProcessMemoryLimit); print("\n");
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    CloseHandle(log);
    CloseHandle(job);
    HANDLE input = CreateFileA("C:\\v7work\\oom\\child-stderr.log", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, FILE_ATTRIBUTE_NORMAL, NULL);
    if (input == INVALID_HANDLE_VALUE) fail("read stderr");
    static char captured[8 * 1024 * 1024];
    DWORD bytes;
    if (!ReadFile(input, captured, sizeof(captured)-1, &bytes, NULL)) fail("ReadFile");
    CloseHandle(input);
    if (bytes == sizeof(captured)-1) fail("stderr too large");
    captured[bytes] = 0;
    print(captured);
    int attempts = 0;
    for (char *p = captured; *p; ++p) {
        if ((p == captured || p[-1] == '\n') && p[0] == 'A' && p[1] == 'T') ++attempts;
    }
    if (timed_out || code != 0 || contains(captured, "panic") ||
        !contains(captured, "PASS zero decommit kept commit charge") ||
        !contains(captured, "PASS reserved MEM_COMMIT quota preflight") || !attempts ||
        contains(captured, "FAIL ") || contains(captured, "recursive panic")) {
        print(timed_out ? "FAIL child timeout/wait\n" : "FAIL unexpected child outcome\n");
        ExitProcess(1);
    }
    print("PASS quota zero decommit progress_lines="); number(attempts);
    print("; no panic, timeout or access violation\n");
    ExitProcess(0);
}
