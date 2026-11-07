/* Check that a GUI child has no console without changing the desktop shell. */
#include <windows.h>
void mainCRTStartup(void) {
    const WCHAR *line = GetCommandLineW();
    DWORD pid = 0;
    BOOL quoted = FALSE, arguments = FALSE;
    for (unsigned i = 0; i < 32767 && line[i]; ++i) {
        WCHAR c = line[i];
        if (!arguments) {
            if (c == '"') quoted = !quoted;
            if (!quoted && c == ' ') arguments = TRUE;
        } else if (c >= '0' && c <= '9') {
            if (pid > 100000000) ExitProcess(87);
            pid = pid * 10 + (DWORD)(c - '0');
        }
    }
    if (!pid) ExitProcess(87);
    HANDLE process = OpenProcess(SYNCHRONIZE, FALSE, pid);
    if (!process) ExitProcess(3);
    DWORD state = WaitForSingleObject(process, 0);
    CloseHandle(process);
    if (state != WAIT_TIMEOUT) ExitProcess(87);
    FreeConsole();
    if (AttachConsole(pid)) ExitProcess(1);
    DWORD error = GetLastError();
    /* Win7 reports GEN_FAILURE for a live DETACHED_PROCESS; Win10 uses
       INVALID_HANDLE. A live process that accepts attachment fails this probe. */
    ExitProcess(error == ERROR_INVALID_HANDLE || error == ERROR_GEN_FAILURE ? 0 : error);
}
