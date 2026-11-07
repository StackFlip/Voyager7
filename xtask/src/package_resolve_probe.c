/* Twin .exe/.com probes report the suffix actually selected by each shell. */
#include <windows.h>
void mainCRTStartup(void) {
    WCHAR path[512]; char bytes[2048]; DWORD written;
    DWORD length = GetModuleFileNameW(NULL, path, 512);
    int count = WideCharToMultiByte(CP_UTF8, 0, path, (int)length, bytes, 2046, NULL, NULL);
    if (!count) ExitProcess(1);
    bytes[count++] = '\n';
    ExitProcess(WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), bytes, (DWORD)count, &written, NULL) ? 0 : 1);
}
