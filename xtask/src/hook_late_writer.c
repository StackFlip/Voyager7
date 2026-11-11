/* Coverage oracle: import resolution and DllMain run before LoadLibrary returns.
 * No CRT, dependencies, or interception code from external projects. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>

__declspec(dllexport) DWORD WINAPI AfterLoad(void) {
    static const WCHAR text[] = { 'L', '\n' };
    DWORD accepted = 0;
    return WriteConsoleW(GetStdHandle(STD_OUTPUT_HANDLE), text, 2, &accepted, 0);
}
BOOL WINAPI mainCRTStartup(HINSTANCE instance, DWORD reason, LPVOID reserved) {
    (void)instance;
    (void)reserved;
    if (reason == DLL_PROCESS_ATTACH) {
        AfterLoad();
    }
    return TRUE;
}
