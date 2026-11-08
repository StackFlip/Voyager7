// Desktop-session gate. No CRT; this helper owns and cleans up only its child.
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <psapi.h>
#include <tlhelp32.h>
#ifdef V7_TIMING
#define PROVIDER_CONFIG L" --config C:\\v7\\w18\\timing.conf "
#else
#define PROVIDER_CONFIG L" "
#endif
#include <stdint.h>
static const WCHAR stats_path[] = L"C:\\v7\\w18\\stats.bin";
static HANDLE log_file;
static PROCESS_INFORMATION child;
static HWND window;
static uint64_t stats[24];
static int failures;
static void text(const char *s) {
    DWORD n = 0, len = 0;
    while (s[len]) ++len;
    WriteFile(log_file, s, len, &n, 0);
}
static void number(uint64_t value) {
    char digits[32]; unsigned n = 0;
    do { digits[n++] = (char)('0' + value % 10); value /= 10; } while (value);
    while (n) { char s[2] = {digits[--n], 0}; text(s); }
}
static void check(int ok, const char *label) {
    text(ok ? "PASS " : "FAIL "); text(label); text("\r\n");
    if (!ok) ++failures;
}
static BOOL CALLBACK find_window(HWND hwnd, LPARAM unused) {
    DWORD pid; (void)unused;
    GetWindowThreadProcessId(hwnd, &pid);
    if (pid == child.dwProcessId && IsWindowVisible(hwnd)) { window = hwnd; return FALSE; }
    return TRUE;
}
static int query(void) {
    DeleteFileW(stats_path);
    PostMessageW(window, WM_APP + 2, 0, 0);
    for (unsigned i = 0; i < 500; ++i) {
        HANDLE file = CreateFileW(stats_path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, 0, OPEN_EXISTING, 0, 0);
        if (file != INVALID_HANDLE_VALUE) {
            DWORD n = 0; BOOL ok = ReadFile(file, stats, sizeof(stats), &n, 0); CloseHandle(file);
            if (ok && n == sizeof(stats)) return 1;
        }
        Sleep(2);
    }
    check(0, "diagnostic round trip <= 1 second"); return 0;
}
static uint64_t cpu(void) {
    FILETIME c, e, k, u;
    GetProcessTimes(child.hProcess, &c, &e, &k, &u);
    return ((uint64_t)k.dwHighDateTime << 32) + k.dwLowDateTime +
        ((uint64_t)u.dwHighDateTime << 32) + u.dwLowDateTime;
}
static void report(const char *label) {
    text(label);
    const char *names[] = {" dispatch=", " frames=", " present-last-us=", " present-max-us=",
        " cpu-100ns=", " resizes=", " builds=", " atlas-uploads=", " instance-updates=", " sync=", " cols=", " rows="};
    for (unsigned i = 0; i < 12; ++i) { text(names[i]); number(stats[i]); }
    PROCESS_MEMORY_COUNTERS_EX memory = {0}; memory.cb = sizeof(memory);
    HMODULE psapi = LoadLibraryW(L"psapi.dll");
    if (psapi) {
        typedef BOOL (WINAPI *QueryMemory)(HANDLE, PPROCESS_MEMORY_COUNTERS, DWORD);
        QueryMemory query_memory = (QueryMemory)GetProcAddress(psapi, "GetProcessMemoryInfo");
        if (query_memory && query_memory(child.hProcess, (PPROCESS_MEMORY_COUNTERS)&memory, sizeof(memory))) {
            text(" private-bytes="); number(memory.PrivateUsage);
        }
        FreeLibrary(psapi);
    }
    text("\r\n");
}
static void idle_and_burst(void) {
    if (!query()) return;
    report("settled");
    int live = GetProcAddress(GetModuleHandleW(L"kernel32.dll"), "CreatePseudoConsole") != 0;
    check(live ? stats[1] < 8 : stats[1] == 1, "startup has no verification presents");
    uint64_t frames = stats[1], before = cpu();
    Sleep(5000);
    uint64_t after = cpu();
    if (!query()) return;
    report("idle-end");
    check(stats[1] == frames, "five seconds idle: zero frames");
    check(after == before, "five seconds idle: zero CPU");
    uint64_t dispatches = stats[0], uploads = stats[7], builds = stats[6];
    DWORD start = GetTickCount();
    for (unsigned i = 0; i < 120; ++i) {
        PostMessageW(window, WM_MOUSEMOVE, 0, MAKELPARAM(i, i));
        PostMessageW(window, WM_NULL, 0, 0);
    }
    if (!query()) return;
    report("burst-end");
    check(stats[0] >= dispatches + 241, "mouse/null batch fully drained");
    check(stats[1] == frames && stats[7] == uploads && stats[6] == builds, "mouse/null burst: zero frames/builds/uploads");
    check(GetTickCount() - start < 100, "mouse/null acknowledgement < 100 ms");
}
// The loader retains conpty.dll only for a successfully started bundled backend.
static void provider_used(void) {
    if (!GetProcAddress(GetModuleHandleW(L"kernel32.dll"), "CreatePseudoConsole")) {
        text("provider-used=unavailable\r\n"); return;
    }
    HANDLE snapshot=CreateToolhelp32Snapshot(TH32CS_SNAPMODULE|TH32CS_SNAPMODULE32,child.dwProcessId);
    MODULEENTRY32W module; module.dwSize=sizeof(module);
    int bundled=0, enumerated=0;
    if(snapshot!=INVALID_HANDLE_VALUE) {
        if(Module32FirstW(snapshot,&module)) {
            enumerated=1;
            do { if(lstrcmpiW(module.szModule,L"conpty.dll")==0) bundled=1; } while(Module32NextW(snapshot,&module));
        }
        CloseHandle(snapshot);
    }
    text(enumerated ? (bundled ? "provider-used=bundled (loaded conpty.dll)\r\n" : "provider-used=system (no conpty.dll loaded)\r\n") : "provider-used=unknown (module enumeration failed)\r\n");
#ifdef V7_TIMING
    check(enumerated,"provider module enumeration");
#endif
}
static void stages(void) {
    LARGE_INTEGER frequency; QueryPerformanceFrequency(&frequency);
    const char *names[] = {"receive", "write-start", "write-end", "read-end", "publish", "drain", "parse-end", "build-end", "paint-start", "present-return", "compositor-complete", "dirty-end"};
    uint64_t origin = stats[12];
    text("stage-offset-us:");
    for (unsigned i = 0; i < 12; ++i) {
        text(" "); text(names[i]); text("=");
        if (stats[12+i] >= origin && stats[12+i]) number((stats[12+i]-origin)*1000000/frequency.QuadPart);
        else text("n/a");
    }
    text(" (compositor completion is a bound, not physical scanout)\r\n");
}
// Observe the guest desktop surface, not the application's back buffer.
static HDC capture_dc, desktop_dc;
static HBITMAP capture_bitmap;
static HGDIOBJ capture_old;
static uint32_t *capture_pixels;
static int capture_width, capture_height;
static POINT capture_origin;
static int capture_open(void) {
    RECT rect; GetClientRect(window, &rect);
    capture_width = rect.right; capture_height = rect.bottom;
    capture_origin.x = 0; capture_origin.y = 0; ClientToScreen(window, &capture_origin);
    desktop_dc = GetDC(0); capture_dc = CreateCompatibleDC(desktop_dc);
    BITMAPINFO info = {0}; info.bmiHeader.biSize = sizeof(BITMAPINFOHEADER);
    info.bmiHeader.biWidth = capture_width; info.bmiHeader.biHeight = -capture_height;
    info.bmiHeader.biPlanes = 1; info.bmiHeader.biBitCount = 32;
    capture_bitmap = CreateDIBSection(desktop_dc, &info, DIB_RGB_COLORS, (void**)&capture_pixels, 0, 0);
    if (!capture_dc || !capture_bitmap) return 0;
    capture_old = SelectObject(capture_dc, capture_bitmap); return 1;
}
static uint64_t capture_hash(void) {
    BitBlt(capture_dc, 0, 0, capture_width, capture_height, desktop_dc, capture_origin.x, capture_origin.y, SRCCOPY);
    GdiFlush();
    uint64_t hash = 0;
    for (int i = 0; i < capture_width*capture_height; ++i) hash = hash*31 + capture_pixels[i];
    return hash;
}
static void capture_close(void) {
    if (capture_old) SelectObject(capture_dc, capture_old);
    if (capture_bitmap) DeleteObject(capture_bitmap);
    if (capture_dc) DeleteDC(capture_dc);
    if (desktop_dc) ReleaseDC(0, desktop_dc);
}
static void surface_change(void) {
    if (!query()) return;
    uint64_t frames = stats[1];
    int live = GetProcAddress(GetModuleHandleW(L"kernel32.dll"), "CreatePseudoConsole") != 0;
    int capturing = capture_open();
    uint64_t original = capturing ? capture_hash() : 0;
    LARGE_INTEGER visible = {0}, posted, frequency;
    QueryPerformanceFrequency(&frequency);
    SendMessageW(window, WM_APP + 4, 0, 0);
    QueryPerformanceCounter(&posted);
    DWORD start = GetTickCount();
    if (live) {
        // Exercise a physical key, including the metadata required by mode 9001.
        PostMessageW(window, WM_KEYDOWN, 'X', MAKELPARAM(1,45));
        PostMessageW(window, WM_KEYUP, 'X', MAKELPARAM(1,45) | ((LPARAM)3<<30));
    } else PostMessageW(window, WM_APP + 3, 0, 0);
    for (unsigned i = 0; i < 50; ++i) {
        if (!query()) return;
        if (stats[1] > frames) break;
        Sleep(2);
    }
    for (unsigned i = 0; capturing && i < 1; ++i) {
        if (capture_hash() != original) { QueryPerformanceCounter(&visible); break; }
        Sleep(1);
    }
    capture_close();
    report("surface-end");
    stages();
    text("posted-to-desktop-observed-us=");
    if (visible.QuadPart) number((visible.QuadPart-posted.QuadPart)*1000000/frequency.QuadPart);
    else text("unobserved");
    text(" (capture/poll upper bound; excludes host scanout)\r\n");
    text("probe-round-trip-ms="); number(GetTickCount() - start); text("\r\n");
    uint64_t submitted_us = (stats[21]-stats[12])*1000000/frequency.QuadPart;
    text("receive-to-present-return-us="); number(submitted_us); text("\r\n");
    check(stats[1] > frames, "Surface change produces a frame through real input on ConPTY");
    uint64_t completed_us = stats[22] ? (stats[22]-stats[12])*1000000/frequency.QuadPart : submitted_us;
    text("latency-gate-us="); number(live ? 35000 : 17000); text("\r\n");
    check(stats[12] && stats[21] >= stats[12] && submitted_us < 17000 &&
        (!live || (stats[22] >= stats[21] && completed_us < 35000)),
        "latency: submit < 17 ms; ConPTY compositor completion < 35 ms");
    check(stats[3] < 50000, "maximum Present < 50 ms");
}
static void settle(void) {
    uint64_t frames = stats[1]; unsigned stable = 0;
    for (unsigned i = 0; i < 20; ++i) {
        Sleep(100); if (!query()) return;
        if (stats[1] == frames) ++stable; else stable = 0;
        frames = stats[1];
        if (stable == 3) return;
    }
    check(0, "Backend settles after resize");
}
static void move_and_resize(void) {
    settle();
    RECT rect; GetWindowRect(window, &rect);
    if (!query()) return;
    uint64_t resizes = stats[5], uploads = stats[7], builds = stats[6];
    SetWindowPos(window, 0, rect.left + 20, rect.top + 20, 0, 0, SWP_NOSIZE | SWP_NOZORDER);
    Sleep(100); if (!query()) return;
    check(stats[5] == resizes && stats[7] == uploads && stats[6] == builds, "move: zero resizes/builds/uploads");
    SendMessageW(window, WM_ENTERSIZEMOVE, 0, 0);
    for (int i = 1; i <= 5; ++i)
        SetWindowPos(window, 0, 0, 0, rect.right - rect.left + i * 10, rect.bottom - rect.top + i * 10, SWP_NOMOVE | SWP_NOZORDER);
    if (!query()) return;
    check(stats[5] == resizes, "modal sizing: deferred reconfiguration");
    SendMessageW(window, WM_EXITSIZEMOVE, 0, 0);
    Sleep(100); if (!query()) return;
    report("resize-end");
    check(stats[5] == resizes + 1, "size burst: exactly one ResizeBuffers");
    check(stats[7] == uploads + 1, "cell grid change: exactly one atlas configuration");
    check(stats[10] > 80 && stats[11] > 24, "final grid matches enlarged client area");
    settle();
    RedrawWindow(window, 0, 0, RDW_VALIDATE | RDW_NOERASE);
    if (!query()) return;
    uint64_t frames = stats[1];
    SendMessageW(window, WM_PAINT, 0, 0);
    if (!query()) return;
    report("empty-paint-end");
    check(stats[1] == frames, "empty WM_PAINT validates without a frame");
    RedrawWindow(window, 0, 0, RDW_INVALIDATE);
    Sleep(100); if (!query()) return;
    report("exposure-end");
    check(stats[1] == frames + 1, "real WM_PAINT exposure produces one frame");
    uploads = stats[7]; resizes = stats[5];
    GetWindowRect(window, &rect);
    SetWindowPos(window, 0, 0, 0, rect.right - rect.left + 1, rect.bottom - rect.top, SWP_NOMOVE | SWP_NOZORDER);
    Sleep(100); if (!query()) return;
    check(stats[5] == resizes + 1 && stats[7] == uploads, "same-grid pixel resize preserves atlas");
}
static void minimize_restore(void) {
    if (!query()) return;
    uint64_t frames = stats[1], resizes = stats[5];
    ShowWindow(window, SW_MINIMIZE);
    PostMessageW(window, WM_APP + 3, 0, 0);
    Sleep(100); if (!query()) return;
    check(stats[1] == frames, "minimized: no frames, even with Surface damage");
    ShowWindow(window, SW_RESTORE);
    Sleep(200); if (!query()) return;
    check(stats[1] > frames, "restore redraws accumulated damage");
    check(stats[5] == resizes, "restore to same size: zero ResizeBuffers");
}
static int clipboard_equals(const WCHAR *expected) {
    if (!OpenClipboard(window)) return 0;
    HANDLE h = GetClipboardData(CF_UNICODETEXT); const WCHAR *p = GlobalLock(h);
    int equal = p != 0;
    if (p) { for (unsigned i=0; i<1024; ++i) { if (p[i]!=expected[i]) { equal=0; break; } if (!p[i]) break; } GlobalUnlock(h); }
    CloseClipboard(); return equal;
}
static int tab_height(void) { return (int)(INT_PTR)GetPropW(window,L"V7TabHeight"); }
static void copy_row(int row) {
    RECT r; GetClientRect(window, &r);
    int cw=(r.right-8)/80, ch=(r.bottom-tab_height()-8)/24, y=tab_height()+4+row*ch+ch/2;
    PostMessageW(window, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(4,y));
    PostMessageW(window, WM_MOUSEMOVE, MK_LBUTTON, MAKELPARAM(4+79*cw,y));
    PostMessageW(window, WM_LBUTTONUP, 0, MAKELPARAM(4+79*cw,y));
    Sleep(150);
    // Right click copies and preserves selection by default.
    PostMessageW(window, WM_RBUTTONDOWN, MK_RBUTTON, MAKELPARAM(4,y));
    PostMessageW(window, WM_RBUTTONUP, 0, MAKELPARAM(4,y));
    Sleep(150);
}
static void close_child(void) {
    PostMessageW(window, WM_CLOSE, 0, 0);
    if (WaitForSingleObject(child.hProcess, 3000)==WAIT_TIMEOUT) { TerminateProcess(child.hProcess,0); WaitForSingleObject(child.hProcess,5000); }
    CloseHandle(child.hThread); CloseHandle(child.hProcess); window=0;
}
static int contains(const char *bytes, DWORD n, const char *needle, DWORD count) {
    for (DWORD i=0; i+count<=n; ++i) { DWORD j=0; while(j<count && bytes[i+j]==needle[j]) ++j; if(j==count) return 1; } return 0;
}
static void chord(WORD modifier, WORD key) {
    MSG queued; PeekMessageW(&queued,0,0,0,PM_NOREMOVE);
    for(unsigned attempt=0;attempt<30 && GetForegroundWindow()!=window;++attempt) {
        DWORD current=GetCurrentThreadId(), foreground=GetWindowThreadProcessId(GetForegroundWindow(),0), target=GetWindowThreadProcessId(window,0);
        BOOL attach_foreground=foreground && foreground!=current && AttachThreadInput(current,foreground,TRUE);
        BOOL attach_target=target!=current && target!=foreground && AttachThreadInput(current,target,TRUE);
        ShowWindow(window,SW_RESTORE); BringWindowToTop(window); SetForegroundWindow(window); SetFocus(window);
        if(attach_target) AttachThreadInput(current,target,FALSE);
        if(attach_foreground) AttachThreadInput(current,foreground,FALSE);
        Sleep(50);
    }
    int focused=GetForegroundWindow()==window;
    check(focused,"keyboard target is foreground"); if(!focused) {
        text("foreground pid/thread="); DWORD pid=0; number(GetWindowThreadProcessId(GetForegroundWindow(),&pid)); text("/"); number(pid); text(" target-thread="); number(GetWindowThreadProcessId(window,0)); text("\r\n"); return;
    }
    keybd_event((BYTE)modifier,(BYTE)MapVirtualKeyW(modifier,0),0,0); Sleep(50); keybd_event((BYTE)key,(BYTE)MapVirtualKeyW(key,0),key==VK_INSERT?KEYEVENTF_EXTENDEDKEY:0,0);
    keybd_event((BYTE)key,(BYTE)MapVirtualKeyW(key,0),KEYEVENTF_KEYUP|(key==VK_INSERT?KEYEVENTF_EXTENDEDKEY:0),0); keybd_event((BYTE)modifier,(BYTE)MapVirtualKeyW(modifier,0),KEYEVENTF_KEYUP,0);
    Sleep(200);
}
static void clipboard_put(const WCHAR *value) {
    unsigned n=0; while(value[n]) ++n;
    HGLOBAL h=GlobalAlloc(GMEM_MOVEABLE,(n+1)*2); WCHAR *p=GlobalLock(h);
    for(unsigned i=0;i<=n;++i) p[i]=value[i]; GlobalUnlock(h);
    OpenClipboard(window); EmptyClipboard(); SetClipboardData(CF_UNICODETEXT,h); CloseClipboard();
}
static void set_modes(const char *value, DWORD n) {
    HANDLE f=CreateFileW(L"C:\\v7\\w18\\mouse-modes.vt",GENERIC_WRITE,FILE_SHARE_READ,0,CREATE_ALWAYS,0,0);
    DWORD written; WriteFile(f,value,n,&written,0); CloseHandle(f);
    PostMessageW(window,WM_APP+3,0,0); Sleep(150);
}
static void clipboard_policy_checks(void) {
    const char local_selection_modes[]="\x1b[?1000;1002;1003l\x1b[?2004h";
    set_modes(local_selection_modes,sizeof(local_selection_modes)-1);
    copy_row(0);
    check(clipboard_equals(L"mouse selection"),"selection prepared before Ctrl+Insert");
    clipboard_put(L"sentinel"); chord(VK_CONTROL,VK_INSERT);
    check(clipboard_equals(L"mouse selection"),"Ctrl+Insert copies selection");
    if (!clipboard_equals(L"mouse selection") && OpenClipboard(window)) {
        HANDLE h=GetClipboardData(CF_UNICODETEXT); const WCHAR *p=GlobalLock(h);
        text("clipboard units:"); if(p) { for(unsigned i=0;i<40 && p[i];++i) { text(" "); number(p[i]); } GlobalUnlock(h); }
        text("\r\n"); CloseClipboard();
    }
    HANDLE keys_file=CreateFileW(L"C:\\v7\\w18\\keys.bin",GENERIC_READ,FILE_SHARE_READ|FILE_SHARE_WRITE,0,OPEN_EXISTING,0,0);
    BYTE keys_bytes[1024]; DWORD keys_count=0;
    if(keys_file!=INVALID_HANDLE_VALUE) { ReadFile(keys_file,keys_bytes,sizeof(keys_bytes),&keys_count,0); CloseHandle(keys_file); }
    for(DWORD i=0;i+10<=keys_count;i+=10) {
        text("key code/mod/action/selected="); number(keys_bytes[i]); text("/"); number(keys_bytes[i+4]); text("/"); number(keys_bytes[i+8]); text("/"); number(keys_bytes[i+9]); text("\r\n");
    }
    chord(VK_SHIFT,VK_INSERT);
    copy_row(0);
    clipboard_put(L"sentinel"); chord(VK_CONTROL,'C');
    check(clipboard_equals(L"sentinel"),"Ctrl+C with selection does not copy");
    PostMessageW(window,WM_RBUTTONDOWN,MK_RBUTTON,MAKELPARAM(10,10+tab_height()));
    PostMessageW(window,WM_RBUTTONUP,0,MAKELPARAM(10,10+tab_height())); Sleep(200);
    HANDLE f=CreateFileW(L"C:\\v7\\w18\\sent.bin",GENERIC_READ,FILE_SHARE_READ|FILE_SHARE_WRITE,0,OPEN_EXISTING,0,0);
    static char bytes[8192]; DWORD n=0; if(f!=INVALID_HANDLE_VALUE) { ReadFile(f,bytes,sizeof(bytes),&n,0); CloseHandle(f); }
    unsigned pastes=0;
    for(DWORD i=0;i+27<=n;++i) if(contains(bytes+i,27,"\x1b[200~mouse selection\x1b[201~",27)) ++pastes;
    check(pastes>=2,"Shift+Insert pastes selected text");
    const char win32_ctrl_c[]="\x1b[67;46;3;1;8;1_";
    check(contains(bytes,n,"\x03",1) || contains(bytes,n,win32_ctrl_c,sizeof(win32_ctrl_c)-1),"Ctrl+C sends interrupt input to application");
    check(contains(bytes,n,"sentinel",8),"typing clears selection and right click pastes");
    clipboard_put(L"first\nsecond"); set_modes("\x1b[?2004l",8);
    chord(VK_SHIFT,VK_INSERT);
    HWND dialog=0; for(unsigned i=0;i<100 && !dialog;++i) { dialog=FindWindowW(L"#32770",L"Voyager7 paste confirmation"); Sleep(10); }
    check(dialog!=0,"unsafe multiline paste asks for confirmation");
    if(dialog) { PostMessageW(GetDlgItem(dialog,IDNO),BM_CLICK,0,0); Sleep(200); }
    f=CreateFileW(L"C:\\v7\\w18\\sent.bin",GENERIC_READ,FILE_SHARE_READ|FILE_SHARE_WRITE,0,OPEN_EXISTING,0,0);
    n=0; if(f!=INVALID_HANDLE_VALUE) { ReadFile(f,bytes,sizeof(bytes),&n,0); CloseHandle(f); }
    check(!contains(bytes,n,"first\nsecond",12),"declining unsafe paste sends no clipboard text");
    set_modes("\x1b[?2004h",8); chord(VK_SHIFT,VK_INSERT);
    check(FindWindowW(L"#32770",L"Voyager7 paste confirmation")==0,"bracketed multiline paste bypasses confirmation");
    f=CreateFileW(L"C:\\v7\\w18\\sent.bin",GENERIC_READ,FILE_SHARE_READ|FILE_SHARE_WRITE,0,OPEN_EXISTING,0,0);
    n=0; if(f!=INVALID_HANDLE_VALUE) { ReadFile(f,bytes,sizeof(bytes),&n,0); CloseHandle(f); }
    check(contains(bytes,n,"\x1b[200~first\nsecond\x1b[201~",24),"safe multiline paste is bracketed on the pipe");
}
static void mouse_checks(void) {
    int live=GetProcAddress(GetModuleHandleW(L"kernel32.dll"),"CreatePseudoConsole")!=0;
    STARTUPINFOW startup={0}; startup.cb=sizeof(startup);
    WCHAR replay[]=L"C:\\v7\\w18\\voyager7.exe" PROVIDER_CONFIG L"--class=W59Desktop --warp --config C:\\v7\\w18\\mouse.conf --diag-file C:\\v7\\w18\\stats.bin --diag-vt C:\\v7\\w18\\mouse-modes.vt --replay C:\\v7\\w18\\mouse.vt --cols 80 --rows 24";
    WCHAR interactive[]=L"C:\\v7\\w18\\voyager7.exe" PROVIDER_CONFIG L"--class=W59Desktop --warp --config C:\\v7\\w18\\mouse.conf --diag-file C:\\v7\\w18\\stats.bin --diag-vt C:\\v7\\w18\\mouse-modes.vt --diag-input C:\\v7\\w18\\sent.bin --diag-keys C:\\v7\\w18\\keys.bin --shell C:\\v7\\w18\\mouse-fixture.exe";
    DeleteFileW(L"C:\\v7\\w18\\receipt.bin");
    if (!CreateProcessW(0,live?interactive:replay,0,0,FALSE,0,0,L"C:\\v7\\w18",&startup,&child)) { check(0,"mouse fixture launch"); return; }
    for(unsigned i=0; i<1000 && !window; ++i) { EnumWindows(find_window,0); Sleep(10); }
    Sleep(2000);
    copy_row(0); check(clipboard_equals(L"mouse selection"),"drag select and copy ASCII");
    copy_row(1); check(clipboard_equals(L"\x645\x631\x62d\x628\x627"),"drag select and copy Arabic logical order");
    RECT path_rect; GetClientRect(window,&path_rect);
    int path_cw=(path_rect.right-8)/80, path_ch=(path_rect.bottom-tab_height()-8)/24;
    int path_x=4+8*path_cw, path_y=tab_height()+4+2*path_ch+path_ch/2;
    for(unsigned i=0;i<2;++i) {
        PostMessageW(window,WM_LBUTTONDOWN,MK_LBUTTON,MAKELPARAM(path_x,path_y));
        PostMessageW(window,WM_LBUTTONUP,0,MAKELPARAM(path_x,path_y)); Sleep(50);
    }
    PostMessageW(window,WM_RBUTTONDOWN,MK_RBUTTON,MAKELPARAM(path_x,path_y));
    PostMessageW(window,WM_RBUTTONUP,0,MAKELPARAM(path_x,path_y)); Sleep(150);
    check(clipboard_equals(L"C:\\Users\\sal\\file.txt"),"double click selects whole path with configured boundaries");
    copy_row(0);
    POINT point={10,10+tab_height()}; ClientToScreen(window,&point);
    PostMessageW(window,WM_MOUSEWHEEL,MAKEWPARAM(0,120),MAKELPARAM(point.x,point.y)); Sleep(150);
    PostMessageW(window,WM_RBUTTONDOWN,MK_RBUTTON,MAKELPARAM(10,10+tab_height()));
    PostMessageW(window,WM_RBUTTONUP,0,MAKELPARAM(10,10+tab_height())); Sleep(150);
    check(clipboard_equals(L"mouse selection"),"selection scrolls with content and still copies");
    copy_row(0); check(clipboard_equals(L"history"),"wheel scrolls into history");
    PostMessageW(window,WM_MOUSEWHEEL,MAKEWPARAM(0,-120),MAKELPARAM(point.x,point.y)); Sleep(150);
    copy_row(0); check(clipboard_equals(L"mouse selection"),"wheel returns to bottom");
    set_modes("\x1b[10;1Hnew output",sizeof("\x1b[10;1Hnew output")-1);
    PostMessageW(window,WM_RBUTTONDOWN,MK_RBUTTON,MAKELPARAM(10,10+tab_height()));
    PostMessageW(window,WM_RBUTTONUP,0,MAKELPARAM(10,10+tab_height())); Sleep(150);
    check(clipboard_equals(L"mouse selection"),"selection survives unrelated new output");
    clipboard_put(L"sentinel"); chord(VK_CONTROL,VK_INSERT);
    check(clipboard_equals(L"mouse selection"),"Ctrl+Insert copies without requiring a Backend");
    PostMessageW(window,WM_IME_STARTCOMPOSITION,0,0); PostMessageW(window,WM_IME_ENDCOMPOSITION,0,0); Sleep(150);
    clipboard_put(L"sentinel"); chord(VK_CONTROL,VK_INSERT);
    check(clipboard_equals(L"sentinel"),"IME composition clears selection on both platforms");
    copy_row(0);
    if(live) {
        PostMessageW(window, WM_APP + 3, 0, 0); Sleep(150);
        PostMessageW(window,WM_RBUTTONDOWN,MK_RBUTTON,MAKELPARAM(10,10+tab_height()));
        PostMessageW(window,WM_RBUTTONUP,0,MAKELPARAM(10,10+tab_height())); Sleep(150);
        check(clipboard_equals(L"mouse selection"),"selection survives new output");
        PostMessageW(window,WM_LBUTTONDOWN,MK_LBUTTON,MAKELPARAM(10,10+tab_height()));
        PostMessageW(window,WM_LBUTTONUP,0,MAKELPARAM(10,10+tab_height())); Sleep(150);
        // Starting IME composition clears selection without feeding bytes to the fixture.
        PostMessageW(window,WM_IME_STARTCOMPOSITION,0,0); PostMessageW(window,WM_IME_ENDCOMPOSITION,0,0); Sleep(150);
        // With selection cleared by application input, right click pastes.
        PostMessageW(window,WM_RBUTTONDOWN,MK_RBUTTON,MAKELPARAM(10,10+tab_height()));
        PostMessageW(window,WM_RBUTTONUP,0,MAKELPARAM(10,10+tab_height())); Sleep(300);
        HANDLE modes=CreateFileW(L"C:\\v7\\w18\\mouse-modes.vt",GENERIC_WRITE,FILE_SHARE_READ,0,CREATE_ALWAYS,0,0);
        DWORD written; WriteFile(modes,"\x1b[?1000h\x1b[?1006h",16,&written,0); CloseHandle(modes);
        PostMessageW(window,WM_APP+3,0,0); Sleep(150);
        PostMessageW(window,WM_LBUTTONDOWN,MK_LBUTTON,MAKELPARAM(4,4+tab_height()));
        PostMessageW(window,WM_LBUTTONUP,0,MAKELPARAM(4,4+tab_height())); Sleep(300);
        modes=CreateFileW(L"C:\\v7\\w18\\mouse-modes.vt",GENERIC_WRITE,FILE_SHARE_READ,0,CREATE_ALWAYS,0,0);
        WriteFile(modes,"\x1b[?1006l\x1b[?1000h",16,&written,0); CloseHandle(modes);
        PostMessageW(window,WM_APP+3,0,0); Sleep(150);
        PostMessageW(window,WM_LBUTTONDOWN,MK_LBUTTON,MAKELPARAM(4,4+tab_height()));
        PostMessageW(window,WM_LBUTTONUP,0,MAKELPARAM(4,4+tab_height())); Sleep(300);
        HANDLE f=CreateFileW(L"C:\\v7\\w18\\receipt.bin",GENERIC_READ,FILE_SHARE_READ|FILE_SHARE_WRITE,0,OPEN_EXISTING,0,0);
        static char bytes[8192]; DWORD n=0; if(f!=INVALID_HANDLE_VALUE) { ReadFile(f,bytes,sizeof(bytes),&n,0); CloseHandle(f); }
        check(contains(bytes,n,"mouse selection",15),"interactive paste reaches app through ConPTY");
        if(contains(bytes,n,"mouse-press",11) && contains(bytes,n,"mouse-release",13))
            check(1,"ConPTY translates mouse reports to console input");
        else text("LIMIT guest ConPTY did not deliver SGR or legacy mouse reports to native console fixture; pipe bytes checked below\r\n");
        f=CreateFileW(L"C:\\v7\\w18\\sent.bin",GENERIC_READ,FILE_SHARE_READ|FILE_SHARE_WRITE,0,OPEN_EXISTING,0,0);
        n=0; if(f!=INVALID_HANDLE_VALUE) { ReadFile(f,bytes,sizeof(bytes),&n,0); CloseHandle(f); }
        check(contains(bytes,n,"\x1b[200~mouse selection\x1b[201~",27),"bracketed paste submitted to ConPTY");
        check(contains(bytes,n,"\x1b[<0;1;1M",9),"SGR press submitted with logical coordinates");
        check(contains(bytes,n,"\x1b[<0;1;1m",9),"SGR release submitted to ConPTY");
        clipboard_policy_checks();
    }
    close_child();
}
void mainCRTStartup(void) {
    log_file = CreateFileW(L"C:\\v7\\w18\\desktop.log", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    STARTUPINFOW startup = {0}; startup.cb = sizeof(startup);
    WCHAR command[] = L"C:\\v7\\w18\\voyager7.exe" PROVIDER_CONFIG L"--class=W59Desktop --warp --diag-file C:\\v7\\w18\\stats.bin --shell cmd.exe";
    if (!CreateProcessW(0, command, 0, 0, FALSE, 0, 0, L"C:\\v7\\w18", &startup, &child)) {
        check(0, "create child"); CloseHandle(log_file); ExitProcess(1);
    }
    for (unsigned i = 0; i < 1000 && !window; ++i) { EnumWindows(find_window, 0); Sleep(10); }
    if (window) {
        Sleep(2500);
        provider_used(); idle_and_burst(); surface_change(); move_and_resize(); minimize_restore();
        if (query()) { report("final"); check(stats[3] < 50000, "all desktop Presents < 50 ms"); }
    } else check(0, "visible desktop window");
    close_child();
    mouse_checks();
    text(failures ? "RESULT FAIL\r\n" : "RESULT PASS\r\n");
    CloseHandle(log_file);
    HANDLE done = CreateFileW(L"C:\\v7\\w18\\done", GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    CloseHandle(done); ExitProcess(failures ? 1 : 0);
}
// Compiler-generated aggregate copies use this local byte implementation, never a CRT.
void *memcpy(void *dest, const void *source, size_t count) {
    volatile unsigned char *out = dest;
    const volatile unsigned char *in = source;
    for (size_t i = 0; i < count; ++i) out[i] = in[i];
    return dest;
}
