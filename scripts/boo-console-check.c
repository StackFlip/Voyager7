// Own headless console only. Guest agent runs this in session 0.
#include <windows.h>
static BOOL WINAPI ignore_ctrl(DWORD event) { return event <= CTRL_BREAK_EVENT; }
static void fail(DWORD code) { ExitProcess(code); }
void mainCRTStartup(void) {
    FreeConsole();
    if (!AllocConsole()) fail(10);
    HANDLE out=GetStdHandle(STD_OUTPUT_HANDLE), in=GetStdHandle(STD_INPUT_HANDLE);
    CONSOLE_FONT_INFOEX font={0}; font.cbSize=sizeof(font); font.dwFontSize.X=4; font.dwFontSize.Y=8; font.FontFamily=FF_DONTCARE; font.FontWeight=FW_NORMAL;
    SetCurrentConsoleFontEx(out,FALSE,&font);
    COORD size={120,50}, origin={5,5}; SMALL_RECT window={0,0,119,48};
    SMALL_RECT tiny={0,0,0,0};
    if (!SetConsoleWindowInfo(out,TRUE,&tiny) || !SetConsoleScreenBufferSize(out,size) || !SetConsoleWindowInfo(out,TRUE,&window)) fail(11);
    CONSOLE_CURSOR_INFO cursor={35,TRUE};
    SetConsoleCursorInfo(out,&cursor); SetConsoleCursorPosition(out,origin); SetConsoleTextAttribute(out,7);
    DWORD mode; GetConsoleMode(out,&mode);
    SetConsoleCtrlHandler(ignore_ctrl,TRUE);
    static CHAR_INFO before[6000], after[6000];
    COORD whole={120,50}, zero={0,0}; SMALL_RECT all={0,0,119,49};
    DWORD written;
    FillConsoleOutputCharacterW(out,L'P',6000,zero,&written);
    ReadConsoleOutputW(out,before,whole,zero,&all);
    for(int escape=0;escape<3;escape++) {
        STARTUPINFOW si={0}; PROCESS_INFORMATION pi={0}; si.cb=sizeof(si);
        wchar_t command[]=L"C:\\v7\\boo-after.exe +boo";
        if(!CreateProcessW(NULL,command,NULL,NULL,FALSE,0,NULL,NULL,&si,&pi)) fail(12);
        Sleep(600);
        CONSOLE_CURSOR_INFO playing;
        for(int resized=0;resized<3;resized++) {
            HANDLE active=CreateFileW(L"CONOUT$",GENERIC_READ|GENERIC_WRITE,FILE_SHARE_READ|FILE_SHARE_WRITE,NULL,OPEN_EXISTING,0,NULL);
            if(active==INVALID_HANDLE_VALUE) fail(20);
            if(resized) {
                SMALL_RECT r={0,0,resized==1?109:119,resized==1?44:48};
                if(!SetConsoleWindowInfo(active,TRUE,&r)) fail(21);
                Sleep(200);
            }
            if(!GetConsoleCursorInfo(active,&playing) || playing.bVisible) fail(13);
            CONSOLE_SCREEN_BUFFER_INFO current; GetConsoleScreenBufferInfo(active,&current);
            int w=current.srWindow.Right-current.srWindow.Left+1,h=current.srWindow.Bottom-current.srWindow.Top+1;
            int x=current.srWindow.Left+(w-100)/2,y=current.srWindow.Top+(h-41)/2;
            static CHAR_INFO cell[6000]; SMALL_RECT rect={0,0,119,49};
            if(!ReadConsoleOutputW(active,cell,whole,zero,&rect)) fail(14);
            int blue=0;
            for(int row=current.srWindow.Top;row<=current.srWindow.Bottom;row++) for(int col=current.srWindow.Left;col<=current.srWindow.Right;col++) {
                CHAR_INFO c=cell[row*120+col];
                if(row<y || row>=y+41 || col<x || col>=x+100) {
                    if(c.Char.UnicodeChar!=L' ' && c.Char.UnicodeChar!=0) fail(22);
                } else if((c.Attributes & 15)==1) blue++;
            }
            if(!blue) fail(15);
            CloseHandle(active);
        }
        if(escape==1) {
            INPUT_RECORD key={0}; key.EventType=KEY_EVENT; key.Event.KeyEvent.bKeyDown=TRUE; key.Event.KeyEvent.wVirtualKeyCode=VK_ESCAPE; key.Event.KeyEvent.uChar.UnicodeChar=27;
            DWORD written; WriteConsoleInputW(in,&key,1,&written);
        } else if(!GenerateConsoleCtrlEvent(escape==2?CTRL_BREAK_EVENT:CTRL_C_EVENT,0)) fail(16);
        if(WaitForSingleObject(pi.hProcess,4000)!=WAIT_OBJECT_0) { TerminateProcess(pi.hProcess,17); WaitForSingleObject(pi.hProcess,1000); fail(17); }
        DWORD code; GetExitCodeProcess(pi.hProcess,&code); if(code) fail(18);
        CONSOLE_SCREEN_BUFFER_INFO info; GetConsoleScreenBufferInfo(out,&info);
        GetConsoleCursorInfo(out,&playing);
        DWORD restored; GetConsoleMode(out,&restored);
        if(!playing.bVisible || playing.dwSize!=35 || info.dwCursorPosition.X!=5 || info.dwCursorPosition.Y!=5 || info.wAttributes!=7 || restored!=mode) fail(19);
        all.Left=0; all.Top=0; all.Right=119; all.Bottom=49;
        if(!ReadConsoleOutputW(out,after,whole,zero,&all)) fail(23);
        for(int i=0;i<6000;i++) if(before[i].Char.UnicodeChar!=after[i].Char.UnicodeChar || before[i].Attributes!=after[i].Attributes) fail(24);
        CloseHandle(pi.hProcess); CloseHandle(pi.hThread);
    }
    ExitProcess(0);
}
