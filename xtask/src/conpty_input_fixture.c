// Native receiver for our protocol implementation; no CRT or copied terminal code.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
static void output(HANDLE h, const char *s, DWORD size) { DWORD n; WriteFile(h,s,size,&n,0); }
void mainCRTStartup(void) {
    HANDLE in=GetStdHandle(STD_INPUT_HANDLE), out=GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD mode=0,n=0;
    GetConsoleMode(out,&mode); SetConsoleMode(out,mode|4);
    SetConsoleMode(in,ENABLE_WINDOW_INPUT|ENABLE_MOUSE_INPUT|ENABLE_EXTENDED_FLAGS);
    output(out,"\x1b[?1000h\x1b[?1006hREADY",21);
    // vk, scan, UTF-16 unit, control state, down, repeat
    const WORD expected[4][6]={{65,30,65,16,1,3},{65,30,0,0,0,1},{69,18,8364,9,1,1},{222,40,0,0,1,1}};
    unsigned keys=0, mouse=0, bad=0;
    for(unsigned tick=0; tick<300; ++tick) {
        DWORD available=0;
        GetNumberOfConsoleInputEvents(in,&available);
        for(DWORD i=0;i<available && i<256;++i) {
            INPUT_RECORD r;
            if(!ReadConsoleInputW(in,&r,1,&n)||!n) { bad=1; break; }
            if(r.EventType==KEY_EVENT) {
                KEY_EVENT_RECORD k=r.Event.KeyEvent;
                if(keys>=4) { bad=1; continue; }
                const WORD *e=expected[keys++];
                if(k.wVirtualKeyCode!=e[0]||k.wVirtualScanCode!=e[1]||k.uChar.UnicodeChar!=e[2]||k.dwControlKeyState!=e[3]||k.bKeyDown!=e[4]||k.wRepeatCount!=e[5]) bad=1;
            } else if(r.EventType==MOUSE_EVENT) ++mouse;
        }
        Sleep(10);
    }
    HANDLE file=CreateFileW(L"C:\\v7\\tui-native.txt",GENERIC_WRITE,FILE_SHARE_READ,0,CREATE_ALWAYS,0,0);
    if(keys==4 && !bad) output(file,"KEYS exact PASS\r\n",17);
    else output(file,"KEYS FAIL\r\n",11);
    if(mouse) output(file,"MOUSE received\r\n",16);
    else output(file,"MOUSE absent\r\n",14);
    CloseHandle(file); ExitProcess(keys==4 && !bad ? 0 : 1);
}
