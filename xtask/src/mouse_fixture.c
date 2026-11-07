// ConPTY paste and console-mouse acceptance fixture; exact VT is traced at the pipe boundary.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
void mainCRTStartup(void) {
    HANDLE out = GetStdHandle(STD_OUTPUT_HANDLE), in = GetStdHandle(STD_INPUT_HANDLE);
    DWORD mode = 0, n = 0;
    GetConsoleMode(out, &mode); SetConsoleMode(out, mode | 4);
    GetConsoleMode(in, &mode); SetConsoleMode(in, 0x210);
    SetConsoleOutputCP(65001); SetConsoleCP(65001);
    HANDLE file = CreateFileW(L"C:\\v7\\w18\\mouse.vt", GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    static char data[8192];
    if (file != INVALID_HANDLE_VALUE) { ReadFile(file, data, sizeof(data), &n, 0); CloseHandle(file); WriteFile(out, data, n, &n, 0); }
    const char bracket[] = "\x1b[?2004h"; WriteFile(out, bracket, sizeof(bracket)-1, &n, 0);
    HANDLE receipt = CreateFileW(L"C:\\v7\\w18\\receipt.bin", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE, 0, CREATE_ALWAYS, 0, 0);
    // Focus notifications can arrive before paste with modern ConPTY. Wait for
    // the actual paste payload before changing the fixture's console input mode.
    BOOL pasted = FALSE;
    for (unsigned attempt=0; attempt<256 && !pasted; ++attempt) {
        if (!ReadFile(in, data, sizeof(data), &n, 0) || !n) break;
        DWORD written; WriteFile(receipt, data, n, &written, 0); FlushFileBuffers(receipt);
        const char expected[]="mouse selection";
        for (DWORD i=0; i+sizeof(expected)-1<=n; ++i) {
            unsigned j=0; while(j<sizeof(expected)-1 && data[i+j]==expected[j]) ++j;
            if(j==sizeof(expected)-1) pasted=TRUE;
        }
    }
    if (pasted) {
        DWORD written;
        const char enable[] = "\x1b[?1000h\x1b[?1006h";
        WriteFile(out, enable, sizeof(enable)-1, &written, 0);
        SetConsoleMode(in, 0x90);
        for (unsigned i=0; i<256; ++i) {
            INPUT_RECORD event;
            if(!ReadConsoleInputW(in,&event,1,&n) || !n) break;
            if(event.EventType==MOUSE_EVENT && event.Event.MouseEvent.dwEventFlags==0 && event.Event.MouseEvent.dwMousePosition.X==0 && event.Event.MouseEvent.dwMousePosition.Y==0) {
                const char *marker=event.Event.MouseEvent.dwButtonState & 1 ? "mouse-press" : "mouse-release";
                DWORD len=event.Event.MouseEvent.dwButtonState & 1 ? 11 : 13;
                WriteFile(receipt,marker,len,&written,0); FlushFileBuffers(receipt);
            }
        }
    }
    CloseHandle(receipt); ExitProcess(0);
}
