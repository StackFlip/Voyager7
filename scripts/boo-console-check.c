// Own headless console only. Guest agent runs this in session 0.
#include <windows.h>
static BOOL WINAPI ignore_ctrl(DWORD event) { return event <= CTRL_BREAK_EVENT; }
static void fail(DWORD code) { ExitProcess(code); }
void mainCRTStartup(void) {
    FreeConsole();
    if (!AllocConsole()) fail(10);
    HANDLE out=GetStdHandle(STD_OUTPUT_HANDLE), in=GetStdHandle(STD_INPUT_HANDLE);
    COORD size={110,50}, origin={5,5}; SMALL_RECT window={0,0,99,44};
    SMALL_RECT tiny={0,0,0,0};
    if (!SetConsoleWindowInfo(out,TRUE,&tiny) || !SetConsoleScreenBufferSize(out,size) || !SetConsoleWindowInfo(out,TRUE,&window)) fail(11);
    CONSOLE_CURSOR_INFO cursor={35,TRUE};
    SetConsoleCursorInfo(out,&cursor); SetConsoleCursorPosition(out,origin); SetConsoleTextAttribute(out,7);
    DWORD mode; GetConsoleMode(out,&mode);
    SetConsoleCtrlHandler(ignore_ctrl,TRUE);
    for(int escape=0;escape<2;escape++) {
        STARTUPINFOW si={0}; PROCESS_INFORMATION pi={0}; si.cb=sizeof(si);
        wchar_t command[]=L"C:\\v7\\boo-after.exe +boo";
        if(!CreateProcessW(NULL,command,NULL,NULL,FALSE,0,NULL,NULL,&si,&pi)) fail(12);
        Sleep(600);
        CONSOLE_CURSOR_INFO playing;
        if(!GetConsoleCursorInfo(out,&playing) || playing.bVisible) fail(13);
        static CHAR_INFO cell[4100]; COORD area={100,41},zero={0,0}; SMALL_RECT rect={0,0,99,40};
        if(!ReadConsoleOutputW(out,cell,area,zero,&rect)) fail(14);
        int blue=0;
        for(int i=0;i<4100;i++) if((cell[i].Attributes & 15)==1) blue++;
        if(!blue) fail(15);
        if(escape) {
            INPUT_RECORD key={0}; key.EventType=KEY_EVENT; key.Event.KeyEvent.bKeyDown=TRUE; key.Event.KeyEvent.wVirtualKeyCode=VK_ESCAPE; key.Event.KeyEvent.uChar.UnicodeChar=27;
            DWORD written; WriteConsoleInputW(in,&key,1,&written);
        } else if(!GenerateConsoleCtrlEvent(CTRL_C_EVENT,0)) fail(16);
        if(WaitForSingleObject(pi.hProcess,4000)!=WAIT_OBJECT_0) { TerminateProcess(pi.hProcess,17); WaitForSingleObject(pi.hProcess,1000); fail(17); }
        DWORD code; GetExitCodeProcess(pi.hProcess,&code); if(code) fail(18);
        CONSOLE_SCREEN_BUFFER_INFO info; GetConsoleScreenBufferInfo(out,&info);
        GetConsoleCursorInfo(out,&playing);
        DWORD restored; GetConsoleMode(out,&restored);
        if(!playing.bVisible || playing.dwSize!=35 || info.dwCursorPosition.X!=5 || info.dwCursorPosition.Y!=5 || info.wAttributes!=7 || restored!=mode) fail(19);
        CloseHandle(pi.hProcess); CloseHandle(pi.hThread);
    }
    ExitProcess(0);
}
