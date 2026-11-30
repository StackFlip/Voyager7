/* kgtool: kitty keyboard and graphics protocol probes for Voyager7 tests.
 *
 * Own code, kernel32 and shell32 only, no CRT, so the same binary runs on
 * Windows 7 SP1 and Windows 10. Build with tests/kitty/build.sh.
 *
 *   kgtool kbd LOG [SECONDS]      keyboard: query, push, set, pop, then log keys
 *   kgtool gquery LOG             graphics: a=q for every medium, fenced by DA1
 *   kgtool rquery LOG [x]         the console records an a=q (x: XTVERSION) reply becomes
 *   kgtool show MEDIUM FMT W H FILE [KEYS] [HOLD_MS]
 *                                 transmit and display FILE; MEDIUM is d (direct,
 *                                 base64 chunks), f (file), t (temporary file)
 *                                 or s (shared memory: a named file mapping);
 *                                 FMT is 24, 32 or 100 (PNG); KEYS are extra
 *                                 control keys such as c=10,r=4,z=-1,o=z
 *   kgtool cat FILE [HOLD_MS]     write FILE's bytes to the console unchanged
 *   kgtool hold MS                sleep
 */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <shellapi.h>

void *memset(void *d, int c, size_t n) {
    unsigned char *p = d;
    while (n--) *p++ = (unsigned char)c;
    return d;
}
void *memcpy(void *d, const void *s, size_t n) {
    unsigned char *p = d;
    const unsigned char *q = s;
    while (n--) *p++ = *q++;
    return d;
}

static HANDLE out, in, logfile = INVALID_HANDLE_VALUE;
static char buf[1 << 16];

static size_t len(const char *s) {
    size_t n = 0;
    while (s[n]) n++;
    return n;
}
static void put(const char *s, size_t n) {
    DWORD done;
    while (n) {
        if (!WriteFile(out, s, (DWORD)(n > 8192 ? 8192 : n), &done, NULL) || !done) return;
        s += done;
        n -= done;
    }
}
static void puts0(const char *s) { put(s, len(s)); }
static void logs(const char *s) {
    DWORD done;
    if (logfile != INVALID_HANDLE_VALUE) WriteFile(logfile, s, (DWORD)len(s), &done, NULL);
}
static char *num(char *p, long long v) {
    char t[24];
    int n = 0;
    if (v < 0) {
        *p++ = '-';
        v = -v;
    }
    do t[n++] = (char)('0' + v % 10); while (v /= 10);
    while (n) *p++ = t[--n];
    *p = 0;
    return p;
}
static long long atoi_w(const WCHAR *s) {
    long long v = 0, sign = 1;
    if (*s == '-') {
        sign = -1;
        s++;
    }
    while (*s >= '0' && *s <= '9') v = v * 10 + (*s++ - '0');
    return v * sign;
}
static int utf8(const WCHAR *w, char *o, int cap) {
    int n = WideCharToMultiByte(CP_UTF8, 0, w, -1, o, cap, NULL, NULL);
    return n > 0 ? n - 1 : 0;
}
static const char b64[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
static size_t base64(const unsigned char *s, size_t n, char *o) {
    size_t k = 0, i = 0;
    for (; i + 2 < n; i += 3) {
        unsigned v = (unsigned)s[i] << 16 | (unsigned)s[i + 1] << 8 | s[i + 2];
        o[k++] = b64[v >> 18];
        o[k++] = b64[v >> 12 & 63];
        o[k++] = b64[v >> 6 & 63];
        o[k++] = b64[v & 63];
    }
    if (i < n) {
        unsigned v = (unsigned)s[i] << 16 | (i + 1 < n ? (unsigned)s[i + 1] << 8 : 0);
        o[k++] = b64[v >> 18];
        o[k++] = b64[v >> 12 & 63];
        o[k++] = i + 1 < n ? b64[v >> 6 & 63] : '=';
        o[k++] = '=';
    }
    o[k] = 0;
    return k;
}
static unsigned char *slurp(const WCHAR *path, DWORD *size) {
    HANDLE f = CreateFileW(path, GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (f == INVALID_HANDLE_VALUE) return NULL;
    *size = GetFileSize(f, NULL);
    unsigned char *data = VirtualAlloc(NULL, *size + 1, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    DWORD got = 0;
    if (data) ReadFile(f, data, *size, &got, NULL);
    CloseHandle(f);
    return data;
}
static void modes(void) {
    DWORD m;
    if (GetConsoleMode(out, &m)) SetConsoleMode(out, m | ENABLE_PROCESSED_OUTPUT | 0x4);
    if (GetConsoleMode(in, &m)) SetConsoleMode(in, (m & ~(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT)) | 0x200);
}
/* A reader thread logs every byte the console gives ReadFile: with VT
 * input on, that is the console host's own encoding of each key, and the
 * terminal's replies to our queries. */
static CRITICAL_SECTION lock;
static char rx[8192];
static volatile LONG rx_len;
static DWORD WINAPI reader(LPVOID unused) {
    (void)unused;
    char tmp[512];
    for (;;) {
        DWORD got = 0;
        if (!ReadFile(in, tmp, sizeof tmp, &got, NULL)) {
            Sleep(50);
            continue;
        }
        EnterCriticalSection(&lock);
        for (DWORD i = 0; i < got && rx_len < (LONG)sizeof rx - 1; i++) rx[rx_len++] = tmp[i];
        LeaveCriticalSection(&lock);
    }
}
static void start_reader(void) {
    InitializeCriticalSection(&lock);
    CreateThread(NULL, 0, reader, NULL, 0, NULL);
}
/* Wait until the buffer ends with `stop` (DA1 ends with c) or `ms` pass,
 * then move what arrived into `o`. */
static int replies(char *o, int cap, DWORD ms, char stop) {
    DWORD start = GetTickCount();
    for (;;) {
        EnterCriticalSection(&lock);
        int done = stop && rx_len > 2 && rx[rx_len - 1] == stop;
        LeaveCriticalSection(&lock);
        if (done || GetTickCount() - start >= ms) break;
        Sleep(10);
    }
    EnterCriticalSection(&lock);
    int n = rx_len < cap - 1 ? rx_len : cap - 1;
    memcpy(o, rx, (size_t)n);
    o[n] = 0;
    rx_len = 0;
    LeaveCriticalSection(&lock);
    return n;
}
static void escaped(const char *label, const char *s, int n) {
    char line[4096], *p = line;
    for (const char *q = label; *q; q++) *p++ = *q;
    *p++ = ':';
    *p++ = ' ';
    for (int i = 0; i < n && p < line + sizeof line - 8; i++) {
        unsigned char c = (unsigned char)s[i];
        if (c == 27) {
            *p++ = '\\';
            *p++ = 'e';
        } else if (c < 32 || c == 127) {
            *p++ = '^';
            *p++ = (char)(c ^ 64);
        } else
            *p++ = (char)c;
    }
    *p++ = '\r';
    *p++ = '\n';
    *p = 0;
    logs(line);
}
static void probe(const char *label, const char *send, char stop) {
    char r[1024];
    puts0(send);
    int n = replies(r, sizeof r, 2000, stop);
    escaped(label, r, n);
}
static HANDLE create_log(const WCHAR *path) {
    return CreateFileW(path, GENERIC_WRITE, FILE_SHARE_READ, NULL, CREATE_ALWAYS, 0, NULL);
}

static int kbd(const WCHAR *path, long long seconds) {
    logfile = create_log(path);
    modes();
    start_reader();
    DWORD m = 0;
    GetConsoleMode(in, &m);
    char line[64], *p = line;
    p = num(p, (long long)m);
    *p++ = '\r';
    *p++ = '\n';
    *p = 0;
    logs("input-mode: ");
    logs(line);
    probe("query-initial", "\x1b[?u\x1b[c", 'c');
    probe("push-1", "\x1b[>1u\x1b[?u\x1b[c", 'c');
    probe("set-5", "\x1b[=5;1u\x1b[?u\x1b[c", 'c');
    probe("or-8", "\x1b[=8;2u\x1b[?u\x1b[c", 'c');
    probe("not-4", "\x1b[=4;3u\x1b[?u\x1b[c", 'c');
    probe("push-31", "\x1b[>31u\x1b[?u\x1b[c", 'c');
    probe("pop-1", "\x1b[<u\x1b[?u\x1b[c", 'c');
    probe("pop-2", "\x1b[<2u\x1b[?u\x1b[c", 'c');
    probe("alt-screen", "\x1b[?1049h\x1b[?u\x1b[c", 'c');
    probe("alt-push-3", "\x1b[>3u\x1b[?u\x1b[c", 'c');
    probe("main-screen", "\x1b[?1049l\x1b[?u\x1b[c", 'c');
    puts0("\x1b[>31ukbd: type keys now (Esc twice, or wait) \r\n");
    DWORD start = GetTickCount(), limit = (DWORD)(seconds * 1000);
    while (GetTickCount() - start < limit) {
        char r[1024];
        int n = replies(r, sizeof r, 250, 0);
        if (n) escaped("key", r, n);
    }
    probe("pop-final", "\x1b[<u\x1b[?u\x1b[c", 'c');
    logs("done\r\n");
    CloseHandle(logfile);
    return 0;
}

static int gquery(const WCHAR *path) {
    logfile = create_log(path);
    modes();
    start_reader();
    probe("direct", "\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[c", 'c');
    probe("png-unsupported-check", "\x1b_Gi=32,a=q,t=d,f=100;iVBORw0KGgo=\x1b\\\x1b[c", 'c');
    WCHAR temp[MAX_PATH];
    char name[MAX_PATH * 3], b[MAX_PATH * 4], seq[MAX_PATH * 5];
    DWORD n = GetTempPathW(MAX_PATH, temp);
    if (n) {
        WCHAR file[MAX_PATH];
        lstrcpyW(file, temp);
        lstrcatW(file, L"tty-graphics-protocol-kgtool-query.rgb");
        HANDLE f = CreateFileW(file, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
        DWORD done;
        WriteFile(f, "\xff\x00\x00", 3, &done, NULL);
        CloseHandle(f);
        int k = utf8(file, name, sizeof name);
        base64((unsigned char *)name, (size_t)k, b);
        lstrcpyA(seq, "\x1b_Gi=33,s=1,v=1,a=q,t=f,f=24;");
        lstrcatA(seq, b);
        lstrcatA(seq, "\x1b\\\x1b[c");
        probe("file", seq, 'c');
        lstrcpyA(seq, "\x1b_Gi=34,s=1,v=1,a=q,t=t,f=24;");
        lstrcatA(seq, b);
        lstrcatA(seq, "\x1b\\\x1b[c");
        probe("temporary-file", seq, 'c');
        logs(GetFileAttributesW(file) == INVALID_FILE_ATTRIBUTES ? "temporary-file-deleted: yes\r\n" : "temporary-file-deleted: no\r\n");
        DeleteFileW(file);
    }
    HANDLE map = CreateFileMappingW(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, 4096, L"kgtool-query-shm");
    if (map) {
        unsigned char *view = MapViewOfFile(map, FILE_MAP_WRITE, 0, 0, 3);
        if (view) {
            view[0] = 255;
            view[1] = 0;
            view[2] = 0;
            UnmapViewOfFile(view);
        }
        base64((const unsigned char *)"kgtool-query-shm", 16, b);
        lstrcpyA(seq, "\x1b_Gi=35,s=1,v=1,a=q,t=s,f=24;");
        lstrcatA(seq, b);
        lstrcatA(seq, "\x1b\\\x1b[c");
        probe("shared-memory", seq, 'c');
        CloseHandle(map);
    }
    logs("done\r\n");
    CloseHandle(logfile);
    return 0;
}

/* What a program that reads console records (crossterm, .NET ReadKey)
 * receives when the terminal answers a kitty graphics query: one line per
 * key-down record, as virtual key, character and modifier state. */
static int rquery(const WCHAR *path, int xtversion) {
    logfile = create_log(path);
    DWORD m;
    if (GetConsoleMode(out, &m)) SetConsoleMode(out, m | ENABLE_PROCESSED_OUTPUT | 0x4);
    if (GetConsoleMode(in, &m)) SetConsoleMode(in, m & ~(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT | 0x200));
    FlushConsoleInputBuffer(in);
    /* XTVERSION's reply is a DCS string, also ended by ST. */
    puts0(xtversion ? "\x1b[>q\x1b[c" : "\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[c");
    DWORD start = GetTickCount();
    while (GetTickCount() - start < 2000) {
        if (WaitForSingleObject(in, 100) != WAIT_OBJECT_0) continue;
        INPUT_RECORD r[64];
        DWORD got = 0;
        if (!ReadConsoleInputW(in, r, 64, &got)) break;
        for (DWORD i = 0; i < got; i++) {
            if (r[i].EventType != KEY_EVENT || !r[i].Event.KeyEvent.bKeyDown) continue;
            char line[96], *p = line;
            lstrcpyA(p, "vk=");
            p = num(p + 3, r[i].Event.KeyEvent.wVirtualKeyCode);
            lstrcpyA(p, " ch=");
            p = num(p + 4, r[i].Event.KeyEvent.uChar.UnicodeChar);
            lstrcpyA(p, " state=");
            p = num(p + 7, (long long)r[i].Event.KeyEvent.dwControlKeyState);
            lstrcpyA(p, "\r\n");
            logs(line);
        }
    }
    logs("done\r\n");
    CloseHandle(logfile);
    return 0;
}

static int show(WCHAR **argv, int argc) {
    WCHAR medium = argv[2][0];
    const WCHAR *file = argv[6];
    char keys[512] = "", *p;
    if (argc > 7) utf8(argv[7], keys, sizeof keys);
    DWORD hold = argc > 8 ? (DWORD)atoi_w(argv[8]) : 3000;
    char head[1024];
    p = head;
    lstrcpyA(p, "\x1b_Ga=T,f=");
    p += len(p);
    p = num(p, atoi_w(argv[3]));
    lstrcpyA(p, ",s=");
    p += 3;
    p = num(p, atoi_w(argv[4]));
    lstrcpyA(p, ",v=");
    p += 3;
    p = num(p, atoi_w(argv[5]));
    if (keys[0]) {
        *p++ = ',';
        lstrcpyA(p, keys);
        p += len(p);
    }
    *p = 0;
    modes();
    if (medium == L'd') {
        DWORD size;
        unsigned char *data = slurp(file, &size);
        if (!data) return 2;
        char *text = VirtualAlloc(NULL, size / 3 * 4 + 8, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
        size_t total = base64(data, size, text);
        for (size_t at = 0; at < total || at == 0; at += 4096) {
            size_t chunk = total - at > 4096 ? 4096 : total - at;
            int more = at + chunk < total;
            if (at == 0) {
                puts0(head);
                puts0(more ? ",m=1;" : ";");
            } else
                puts0(more ? "\x1b_Gm=1;" : "\x1b_Gm=0;");
            put(text + at, chunk);
            puts0("\x1b\\");
            if (!total) break;
        }
    } else {
        WCHAR path[MAX_PATH], temp[MAX_PATH];
        char name[MAX_PATH * 3], b[MAX_PATH * 4];
        GetFullPathNameW(file, MAX_PATH, path, NULL);
        HANDLE map = NULL;
        if (medium == L't') {
            GetTempPathW(MAX_PATH, temp);
            wsprintfW(path, L"%stty-graphics-protocol-kgtool-%lu.bin", temp, GetTickCount());
            CopyFileW(file, path, FALSE);
        } else if (medium == L's') {
            DWORD size;
            unsigned char *data = slurp(file, &size);
            if (!data) return 2;
            wsprintfW(path, L"kgtool-%lu-%lu", GetCurrentProcessId(), GetTickCount());
            map = CreateFileMappingW(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, size, path);
            if (!map) return 3;
            unsigned char *view = MapViewOfFile(map, FILE_MAP_WRITE, 0, 0, size);
            if (!view) return 4;
            memcpy(view, data, size);
            UnmapViewOfFile(view);
            p = head + len(head);
            lstrcpyA(p, ",S=");
            p = num(p + 3, (long long)size);
        }
        int k = utf8(path, name, sizeof name);
        base64((unsigned char *)name, (size_t)k, b);
        puts0(head);
        puts0(medium == L'f' ? ",t=f;" : medium == L't' ? ",t=t;" : ",t=s;");
        puts0(b);
        puts0("\x1b\\");
        if (map) {
            Sleep(hold);
            CloseHandle(map);
            hold = 0;
        }
    }
    Sleep(hold);
    return 0;
}

static int cat(const WCHAR *file, DWORD hold) {
    DWORD size;
    unsigned char *data = slurp(file, &size);
    if (!data) return 2;
    modes();
    put((const char *)data, size);
    Sleep(hold);
    return 0;
}

void mainCRTStartup(void) {
    int argc = 0;
    WCHAR **argv = CommandLineToArgvW(GetCommandLineW(), &argc);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    in = GetStdHandle(STD_INPUT_HANDLE);
    int code = 1;
    if (argc >= 3 && !lstrcmpW(argv[1], L"kbd"))
        code = kbd(argv[2], argc > 3 ? atoi_w(argv[3]) : 20);
    else if (argc >= 3 && !lstrcmpW(argv[1], L"rquery"))
        code = rquery(argv[2], argc > 3 && argv[3][0] == L'x');
    else if (argc >= 3 && !lstrcmpW(argv[1], L"gquery"))
        code = gquery(argv[2]);
    else if (argc >= 7 && !lstrcmpW(argv[1], L"show"))
        code = show(argv, argc);
    else if (argc >= 3 && !lstrcmpW(argv[1], L"cat"))
        code = cat(argv[2], argc > 3 ? (DWORD)atoi_w(argv[3]) : 0);
    else if (argc >= 3 && !lstrcmpW(argv[1], L"hold")) {
        Sleep((DWORD)atoi_w(argv[2]));
        code = 0;
    } else
        puts0("usage: kgtool kbd|gquery|show|cat|hold ...\r\n");
    ExitProcess((UINT)code);
}
