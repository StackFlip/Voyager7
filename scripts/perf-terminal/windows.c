/* Build with zig cc -target x86_64-windows-gnu -municode ... .
   The controller runs only in the interactive account's scheduled task.
   The fixture runs inside the terminal's fresh, private console. */
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <psapi.h>
#include <shellapi.h>
#include <tlhelp32.h>
#include <stdio.h>
#include <stdlib.h>
#include <wchar.h>

#define BASE L"C:\\v7\\sol-perf"
#define WORK BASE L"\\work"
#define FIXTURE BASE L"\\fixture.exe"
#define VT_OUTPUT 4
#define BUFFER_UNITS 8192

static LONGLONG now(void) {
    LARGE_INTEGER counter;
    QueryPerformanceCounter(&counter);
    return counter.QuadPart;
}

static double elapsed(LONGLONG start, LONGLONG finish) {
    LARGE_INTEGER frequency;
    QueryPerformanceFrequency(&frequency);
    return 1000.0 * (double)(finish - start) / (double)frequency.QuadPart;
}

static int exists(const wchar_t *name) {
    return GetFileAttributesW(name) != INVALID_FILE_ATTRIBUTES;
}

static void signal_file(const wchar_t *name) {
    FILE *file = _wfopen(name, L"wb");
    if (file) fclose(file);
}

static int wait_file(const wchar_t *name, unsigned timeout_ms) {
    LONGLONG start = now();
    do {
        if (exists(name)) return 1;
        if (exists(WORK L"\\stop")) return 0;
        Sleep(10);
    } while (elapsed(start, now()) < timeout_ms);
    return 0;
}

static int write_console(HANDLE out, const wchar_t *buffer, DWORD length) {
    while (length) {
        DWORD written;
        if (!WriteConsoleW(out, buffer, length, &written, NULL) || !written) return 0;
        buffer += written;
        length -= written;
    }
    return 1;
}

static int print_workload(HANDLE out, const wchar_t *filename, unsigned limit, int count_rows) {
    FILE *file = _wfopen(filename, L"rb");
    if (!file) return 0;
    wchar_t buffer[BUFFER_UNITS];
    unsigned rows = 0;
    int ok = 1;
    while (rows < limit) {
        size_t size = fread(buffer, sizeof(*buffer), BUFFER_UNITS, file);
        if (!size) {
            if (ferror(file) || exists(WORK L"\\stop") || fseek(file, 0, SEEK_SET)) {
                ok = 0;
                break;
            }
            continue;
        }
        if (count_rows) {
            for (size_t i = 0; i < size; i++) {
                if (buffer[i] == L'\n' && ++rows == limit) {
                    size = i + 1;
                    break;
                }
            }
        } else {
            if (size > limit - rows) size = limit - rows;
            rows += (unsigned)size;
        }
        if (!write_console(out, buffer, (DWORD)size) || exists(WORK L"\\stop")) {
            ok = 0;
            break;
        }
    }
    fclose(file);
    return ok;
}

static const BYTE native_colors[] = {13, 10, 12, 9, 14, 11};
static const BYTE colors[][3] = {
    {241, 21, 181}, {26, 222, 154}, {213, 64, 25}, {89, 182, 219},
    {217, 170, 71}, {57, 207, 231},
};

static int mark(HANDLE out, int vt, int stage) {
    wchar_t line[128];
    if (vt) {
        swprintf(line, 128, L"\x1b[48;2;%u;%u;%um        \x1b[0m  perf> ",
                 colors[stage][0], colors[stage][1], colors[stage][2]);
        return write_console(out, line, (DWORD)wcslen(line));
    }
    CONSOLE_SCREEN_BUFFER_INFO screen;
    if (!GetConsoleScreenBufferInfo(out, &screen)) return 0;
    if (!SetConsoleTextAttribute(out, (WORD)(native_colors[stage] << 4))) return 0;
    int ok = write_console(out, L"        ", 8);
    SetConsoleTextAttribute(out, screen.wAttributes);
    return ok && write_console(out, L"  perf> ", 8);
}

static void fixture_version(const wchar_t *exe) {
    wchar_t command[512];
    swprintf(command, 512, L"%ls +version --full", exe);
    SECURITY_ATTRIBUTES share = {sizeof(share), NULL, TRUE};
    HANDLE output = CreateFileW(WORK L"\\version.txt", GENERIC_WRITE, FILE_SHARE_READ,
                                &share, CREATE_ALWAYS, 0, NULL);
    if (output == INVALID_HANDLE_VALUE) return;
    STARTUPINFOW startup = {.cb = sizeof(startup)};
    PROCESS_INFORMATION process;
    startup.dwFlags = STARTF_USESTDHANDLES;
    startup.hStdOutput = startup.hStdError = output;
    startup.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
    if (CreateProcessW(exe, command, NULL, NULL, TRUE, CREATE_NO_WINDOW,
                       NULL, WORK, &startup, &process)) {
        WaitForSingleObject(process.hProcess, 8000);
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    CloseHandle(output);
}

static int single_workload(void) {
    if (exists(WORK L"\\history-only")) return 1;
    if (exists(WORK L"\\ascii-only")) return 3;
    if (exists(WORK L"\\burst-only")) return 2;
    return 0;
}

static int fixture(int force_plain, int main_window) {
    HANDLE output = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD mode, console_pid = 0;
    HWND console = GetConsoleWindow();
    GetWindowThreadProcessId(console, &console_pid);
    int vt = !force_plain && GetConsoleMode(output, &mode) &&
             SetConsoleMode(output, mode | VT_OUTPUT);
    wchar_t pidfile[MAX_PATH];
    swprintf(pidfile, MAX_PATH, WORK L"\\client-%lu.csv", (unsigned long)GetCurrentProcessId());
    FILE *client = _wfopen(pidfile, L"wb");
    if (!client) return 2;
    fprintf(client, "%lu,%lu,%llu,%d\n", (unsigned long)GetCurrentProcessId(),
            (unsigned long)console_pid, (unsigned long long)(UINT_PTR)console, vt);
    fclose(client);

    if (main_window) {
        const wchar_t *names[] = {L"ready", L"history", L"burst", L"ascii", L"cursor"};
        int requested = single_workload();
        for (int stage = 0; stage < (force_plain ? 4 : 5); stage++) {
            if (requested && stage != 0 && stage != requested) continue;
            LONGLONG begin = now();
            wchar_t data_path[MAX_PATH], go[MAX_PATH], done[MAX_PATH];
            swprintf(done, MAX_PATH, WORK L"\\%ls.done", names[stage]);
            if (stage) {
                swprintf(go, MAX_PATH, WORK L"\\%ls.go", names[stage]);
                if (!wait_file(go, 65000)) return 3;
                begin = now();
                const wchar_t *name = stage < 3 ? (force_plain ? L"plain" : L"vt") : names[stage];
                swprintf(data_path, MAX_PATH, BASE L"\\sample-%ls.utf16", name);
                const unsigned limits[] = {0, 100000, 673400, 10000000, 9998997};
                unsigned limit = limits[stage];
                if (!print_workload(output, data_path, limit, stage < 3)) {
                    FILE *failure = _wfopen(WORK L"\\fixture-error.txt", L"wb");
                    if (failure) {
                        fprintf(failure, "stage=%d win32=%lu\n", stage, (unsigned long)GetLastError());
                        fclose(failure);
                    }
                    return 4;
                }
            }
            int color = stage >= 3 ? stage + 1 : stage;
            if (!mark(output, vt, color)) return 5;
            LONGLONG finish = now();
            wchar_t temporary[MAX_PATH];
            swprintf(temporary, MAX_PATH, L"%ls.tmp", done);
            FILE *log = _wfopen(temporary, L"wb");
            if (!log) return 6;
            fprintf(log, "%lld,%lld\n", begin, finish);
            fclose(log);
            if (!MoveFileExW(temporary, done, MOVEFILE_REPLACE_EXISTING)) return 7;
        }
    } else {
        mark(output, vt, 0);
    }
    HANDLE input = GetStdHandle(STD_INPUT_HANDLE);
    LONGLONG waiting = now();
    while (!exists(WORK L"\\stop") && elapsed(waiting, now()) < 160000) {
        if (!main_window && exists(WORK L"\\close-tabs")) break;
        DWORD count;
        if (main_window && GetNumberOfConsoleInputEvents(input, &count) && count) {
            INPUT_RECORD events[16];
            if (ReadConsoleInputW(input, events, 16, &count)) {
                for (DWORD i = 0; i < count; i++) {
                    KEY_EVENT_RECORD *key = &events[i].Event.KeyEvent;
                    if (events[i].EventType == KEY_EVENT && key->bKeyDown &&
                        (key->uChar.UnicodeChar == L'x' || key->uChar.UnicodeChar == L'X')) {
                        write_console(output, L"\r", 1);
                        mark(output, vt, 3);
                        signal_file(WORK L"\\input.done");
                    }
                }
            }
        }
        Sleep(8);
    }
    return 0;
}

static int unlocked(void) {
    HDESK desktop = OpenInputDesktop(0, FALSE, DESKTOP_READOBJECTS);
    if (!desktop) return 0;
    wchar_t name[32] = L"";
    int ok = GetUserObjectInformationW(desktop, UOI_NAME, name, sizeof(name), NULL)
             && !wcscmp(name, L"Default");
    CloseDesktop(desktop);
    return ok;
}

static DWORD found_pid;
static HWND found_window;
static const wchar_t *required_class;
static DWORD prior_conhosts[512];
static unsigned prior_count;
static DWORD console_session;
static int legacy_hosts;

static BOOL CALLBACK own_window(HWND window, LPARAM pid) {
    DWORD actual = 0;
    GetWindowThreadProcessId(window, &actual);
    if (actual == (DWORD)pid && IsWindowVisible(window) && !GetWindow(window, GW_OWNER)) {
        if (required_class) {
            wchar_t name[96];
            if (!GetClassNameW(window, name, 96) || wcscmp(name, required_class)) return TRUE;
        }
        found_window = window;
        return FALSE;
    }
    return TRUE;
}

static HWND find_window(DWORD pid, const wchar_t *class_name) {
    found_window = NULL;
    required_class = class_name;
    if (pid) EnumWindows(own_window, (LPARAM)pid);
    return found_window;
}

static int verify_window(HWND window, DWORD expected) {
    DWORD actual = 0;
    return window && GetWindowThreadProcessId(window, &actual) && actual == expected;
}

static BOOL CALLBACK find_portable_window(HWND window, LPARAM file) {
    DWORD pid = 0;
    wchar_t image[MAX_PATH];
    DWORD length = MAX_PATH;
    if (!IsWindowVisible(window) || GetWindow(window, GW_OWNER)) return TRUE;
    GetWindowThreadProcessId(window, &pid);
    HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if (!process) return TRUE;
    int belongs = QueryFullProcessImageNameW(process, 0, image, &length)
                && !_wcsicmp(image, (const wchar_t *)file);
    CloseHandle(process);
    if (!belongs) return TRUE;
    found_window = window;
    found_pid = pid;
    return FALSE;
}

static HWND portable_window(const wchar_t *exe) {
    found_window = NULL;
    found_pid = 0;
    EnumWindows(find_portable_window, (LPARAM)exe);
    return found_window;
}

typedef struct {
    DWORD pid;
    DWORD console;
    HWND window;
    int vt;
} Client;

static int read_clients(Client *clients, int capacity) {
    WIN32_FIND_DATAW data;
    HANDLE files = FindFirstFileW(WORK L"\\client-*.csv", &data);
    if (files == INVALID_HANDLE_VALUE) return 0;
    int count = 0;
    do {
        wchar_t path[MAX_PATH];
        unsigned long pid, console;
        unsigned long long window;
        int vt;
        swprintf(path, MAX_PATH, WORK L"\\%ls", data.cFileName);
        FILE *file = _wfopen(path, L"rb");
        if (!file) continue;
        int parsed = fscanf(file, "%lu,%lu,%llu,%d", &pid, &console, &window, &vt);
        fclose(file);
        if (parsed == 4) {
            Client client = {(DWORD)pid, (DWORD)console, (HWND)(UINT_PTR)window, vt};
            clients[count++] = client;
        }
    } while (count < capacity && FindNextFileW(files, &data));
    FindClose(files);
    return count;
}

static int client_count(void) {
    Client clients[16];
    return read_clients(clients, 16);
}

static DWORD client_for(DWORD expected, int use_window, int *vt) {
    Client clients[16];
    int count = read_clients(clients, 16);
    for (int i = 0; i < count; i++) {
        if (expected && clients[i].pid != expected) continue;
        *vt = clients[i].vt;
        return use_window ? clients[i].console : clients[i].pid;
    }
    return 0;
}

static void log_clients(FILE *log) {
    Client clients[16];
    int count = read_clients(clients, 16);
    for (int i = 0; i < count; i++) {
        Client client = clients[i];
        fprintf(log, "client,%lu,%lu,%llu,%d\n", (unsigned long)client.pid,
                (unsigned long)client.console, (unsigned long long)(UINT_PTR)client.window, client.vt);
    }
}

static int attached_console(DWORD pid, const wchar_t *name, const Client *clients, int count) {
    if (_wcsicmp(name, L"conhost.exe") && _wcsicmp(name, L"OpenConsole.exe")
        && _wcsicmp(name, L"ConEmuC64.exe")) return 0;
    for (int i = 0; i < count; i++) {
        if (clients[i].console == pid && verify_window(clients[i].window, pid)) return 1;
    }
    return 0;
}

typedef struct {
    DWORD pid;
    DWORD parent;
    wchar_t name[MAX_PATH];
} Proc;

static int is_descendant(DWORD pid, DWORD root, const Proc *table, int count) {
    for (int depth = 0; depth < 16 && pid; depth++) {
        if (pid == root) return 1;
        DWORD parent = 0;
        for (int i = 0; i < count; i++) {
            if (table[i].pid == pid) {
                parent = table[i].parent;
                break;
            }
        }
        pid = parent;
    }
    return 0;
}

static int process_table(Proc *table, int capacity) {
    int count = 0;
    HANDLE snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snapshot == INVALID_HANDLE_VALUE) return 0;
    PROCESSENTRY32W entry = {.dwSize = sizeof(entry)};
    if (Process32FirstW(snapshot, &entry)) {
        do {
            table[count].pid = entry.th32ProcessID;
            table[count].parent = entry.th32ParentProcessID;
            wcscpy(table[count++].name, entry.szExeFile);
        } while (count < capacity && Process32NextW(snapshot, &entry));
    }
    CloseHandle(snapshot);
    return count;
}

static int new_native_host(DWORD pid, const wchar_t *name) {
    if (!legacy_hosts || _wcsicmp(name, L"conhost.exe")) return 0;
    DWORD session;
    if (!ProcessIdToSessionId(pid, &session) || session != console_session) return 0;
    for (unsigned i = 0; i < prior_count; i++) {
        if (prior_conhosts[i] == pid) return 0;
    }
    return 1;
}

static void remember_native_hosts(void) {
    prior_count = 0;
    if (!legacy_hosts || !ProcessIdToSessionId(GetCurrentProcessId(), &console_session)) return;
    HANDLE snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    if (snapshot == INVALID_HANDLE_VALUE) return;
    PROCESSENTRY32W entry = {.dwSize = sizeof(entry)};
    if (Process32FirstW(snapshot, &entry)) {
        do {
            if (new_native_host(entry.th32ProcessID, entry.szExeFile))
                prior_conhosts[prior_count++] = entry.th32ProcessID;
        } while (prior_count < sizeof(prior_conhosts) / sizeof(prior_conhosts[0])
                 && Process32NextW(snapshot, &entry));
    }
    CloseHandle(snapshot);
}

static int measured_image(const wchar_t *name) {
    static const wchar_t *const images[] = {
        L"voyager7.exe", L"conhost.exe", L"OpenConsole.exe", L"ConEmu64.exe", L"ConEmuC64.exe",
        L"ConEmuC.exe", L"WindowsTerminal.exe", L"alacritty.exe", L"wezterm-gui.exe", L"wezterm-mux-server.exe"
    };
    for (size_t i = 0; i < sizeof(images) / sizeof(images[0]); i++)
        if (!_wcsicmp(name, images[i])) return 1;
    return 0;
}

static double sample(FILE *log, const char *stage, DWORD root, DWORD console_pid) {
    const int capacity = 2048;
    Proc *table = calloc((size_t)capacity, sizeof(*table));
    if (!table) return 0;
    int count = process_table(table, capacity);
    Client clients[16];
    int client_total = read_clients(clients, 16), live_clients = 0, native_candidates = 0;
    if (legacy_hosts) {
        for (int i = 0; i < client_total; i++) {
            HANDLE process = OpenProcess(SYNCHRONIZE, FALSE, clients[i].pid);
            if (process) {
                live_clients += WaitForSingleObject(process, 0) == WAIT_TIMEOUT;
                CloseHandle(process);
            }
        }
        for (int i = 0; i < count; i++)
            native_candidates += new_native_host(table[i].pid, table[i].name);
    }
    int use_native = native_candidates != 0 && native_candidates == live_clients;
    double cpu = 0;
    for (int i = 0; i < count; i++) {
        DWORD pid = table[i].pid;
        if (!pid || !measured_image(table[i].name)) continue;
        if (pid != console_pid && !is_descendant(pid, root, table, count)
            && !attached_console(pid, table[i].name, clients, client_total)
            && !(use_native && new_native_host(pid, table[i].name))) continue;
        HANDLE process = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, FALSE, pid);
        if (!process) continue;
        PROCESS_MEMORY_COUNTERS_EX memory = {0};
        FILETIME start, exit, kernel, user;
        ULARGE_INTEGER k, u;
        double ms = 0;
        if (GetProcessTimes(process, &start, &exit, &kernel, &user)) {
            k.LowPart = kernel.dwLowDateTime;
            k.HighPart = kernel.dwHighDateTime;
            u.LowPart = user.dwLowDateTime;
            u.HighPart = user.dwHighDateTime;
            ms = (double)(k.QuadPart + u.QuadPart) / 10000.0;
        }
        if (GetProcessMemoryInfo(process, (PROCESS_MEMORY_COUNTERS *)&memory, sizeof(memory))) {
            fprintf(log, "proc,%s,%lu,%ls,%llu,%llu,%.3f\n", stage, (unsigned long)pid,
                    table[i].name, (unsigned long long)memory.PrivateUsage,
                    (unsigned long long)memory.WorkingSetSize, ms);
        }
        cpu += ms;
        CloseHandle(process);
    }
    fflush(log);
    free(table);
    return cpu;
}

static int frame(HWND window, DWORD pid, int stage, int vt, const wchar_t *evidence) {
    RECT rect;
    if (!verify_window(window, pid) || !GetWindowRect(window, &rect)) return 0;
    LONG width = rect.right - rect.left, height = rect.bottom - rect.top;
    if (width <= 0 || height <= 0 || width > 4096 || height > 2160) return 0;
    BITMAPINFO info = {0};
    BITMAPINFOHEADER *header = &info.bmiHeader;
    header->biSize = sizeof(*header);
    header->biWidth = width;
    header->biHeight = -height;
    header->biPlanes = 1;
    header->biBitCount = 32;
    DWORD *pixels = NULL;
    HDC target = CreateCompatibleDC(NULL);
    HBITMAP bitmap = CreateDIBSection(target, &info, DIB_RGB_COLORS, (void **)&pixels, NULL, 0);
    if (!bitmap) {
        DeleteDC(target);
        return 0;
    }
    HGDIOBJ previous = SelectObject(target, bitmap);
    int matched = 0;
    if (PrintWindow(window, target, 2) || PrintWindow(window, target, 0)) {
        int r = colors[stage][0], g = colors[stage][1], b = colors[stage][2];
        if (!vt) {
            r = native_colors[stage] & 4 ? 255 : 0;
            g = native_colors[stage] & 2 ? 255 : 0;
            b = native_colors[stage] & 1 ? 255 : 0;
        }
        for (LONG y = 0; y < height && !matched; y += 2) {
            int stride = 0;
            for (LONG x = 0; x < width; x++) {
                DWORD pixel = pixels[y * width + x];
                int red = (pixel >> 16) & 255, green = (pixel >> 8) & 255, blue = pixel & 255;
                int close = abs(red - r) <= 25 && abs(green - g) <= 25 && abs(blue - b) <= 25;
                // Default legacy console palettes vary across Windows releases.
                if (!vt) close = (r ? red > 175 : red < 150)
                              && (g ? green > 175 : green < 150) && (b ? blue > 175 : blue < 150);
                stride = close ? stride + 1 : 0;
                if (stride >= 35) {
                    matched = 1;
                    break;
                }
            }
        }
        if (evidence) {
            FILE *output = _wfopen(evidence, L"wb");
            if (output) {
                DWORD size = (DWORD)(width * height * sizeof(DWORD));
                BITMAPFILEHEADER file = {0x4d42, sizeof(file) + sizeof(*header) + size,
                                         0, 0, sizeof(file) + sizeof(*header)};
                fwrite(&file, sizeof(file), 1, output);
                fwrite(header, sizeof(*header), 1, output);
                fwrite(pixels, size, 1, output);
                fclose(output);
            }
        }
    }
    SelectObject(target, previous);
    DeleteObject(bitmap);
    DeleteDC(target);
    return matched;
}

static int launch(const wchar_t *exe, const wchar_t *args, DWORD flags,
                  PROCESS_INFORMATION *process) {
    wchar_t command[4096];
    swprintf(command, 4096, L"\"%ls\" %ls", exe, args);
    STARTUPINFOW startup = {.cb = sizeof(startup)};
    startup.dwFlags = STARTF_USESHOWWINDOW;
    startup.wShowWindow = SW_SHOWNOACTIVATE;
    return CreateProcessW(exe, command, NULL, NULL, FALSE, flags,
                          NULL, WORK, &startup, process);
}

static const wchar_t nu_image[] = L"C:\\v7\\nushell-fork\\nu.exe";
static const wchar_t nu_args[] = L"--no-config-file --no-history";

static int send_console_line(DWORD child, const wchar_t *line) {
    DWORD ids[32];
    DWORD count = GetConsoleProcessList(ids, sizeof(ids) / sizeof(ids[0]));
    if (count > sizeof(ids) / sizeof(ids[0])) return 0;
    int attached = 0;
    for (DWORD i = 0; i < count; i++) attached |= ids[i] == child;
    if (!attached || !unlocked()) return 0;

    INPUT_RECORD records[256] = {0};
    size_t length = wcslen(line);
    if (length * 2 > sizeof(records) / sizeof(records[0])) return 0;
    for (size_t i = 0; i < length; i++) {
        SHORT binding = VkKeyScanW(line[i]);
        WORD key = line[i] == L'\r' ? VK_RETURN : (WORD)(binding & 0xff);
        DWORD shifted = ((binding >> 8) & 1) ? SHIFT_PRESSED : 0;
        KEY_EVENT_RECORD event = {
            .bKeyDown = TRUE, .wRepeatCount = 1, .wVirtualKeyCode = key,
            .wVirtualScanCode = (WORD)MapVirtualKeyW(key, MAPVK_VK_TO_VSC),
            .uChar.UnicodeChar = line[i], .dwControlKeyState = shifted
        };
        records[i * 2].EventType = records[i * 2 + 1].EventType = KEY_EVENT;
        records[i * 2].Event.KeyEvent = event;
        event.bKeyDown = FALSE;
        records[i * 2 + 1].Event.KeyEvent = event;
    }
    DWORD written = 0;
    DWORD events = (DWORD)(length * 2);
    HANDLE input = CreateFileW(L"CONIN$", GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE,
                              NULL, OPEN_EXISTING, 0, NULL);
    if (input == INVALID_HANDLE_VALUE) return 0;
    int result = WriteConsoleInputW(input, records, events, &written) && written == events;
    CloseHandle(input);
    return result;
}

static DWORD find_nushell(DWORD root, const FILETIME *launched) {
    const int capacity = 2048;
    Proc *table = calloc((size_t)capacity, sizeof(*table));
    if (!table) return 0;
    int count = process_table(table, capacity);
    DWORD shell = 0;
    for (int i = 0; i < count; i++) {
        if (_wcsicmp(table[i].name, L"nu.exe") || !is_descendant(table[i].pid, root, table, count))
            continue;
        HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | SYNCHRONIZE, FALSE, table[i].pid);
        if (!process) continue;
        wchar_t image[MAX_PATH];
        DWORD length = MAX_PATH;
        FILETIME start, exit, kernel, user;
        int valid = QueryFullProcessImageNameW(process, 0, image, &length)
                  && !_wcsicmp(image, nu_image)
                  && GetProcessTimes(process, &start, &exit, &kernel, &user)
                  && CompareFileTime(&start, launched) >= 0
                  && WaitForSingleObject(process, 0) == WAIT_TIMEOUT;
        CloseHandle(process);
        if (valid) {
            // There should only be one newly launched shell under this terminal.
            if (shell) {
                shell = 0;
                break;
            }
            shell = table[i].pid;
        }
    }
    free(table);
    return shell;
}

static int launch_logged(const wchar_t *exe, const wchar_t *args, PROCESS_INFORMATION *process) {
    wchar_t command[4096];
    swprintf(command, 4096, L"\"%ls\" %ls", exe, args);
    SECURITY_ATTRIBUTES share = {sizeof(share), NULL, TRUE};
    HANDLE output = CreateFileW(WORK L"\\app.log", GENERIC_WRITE, FILE_SHARE_READ,
                                &share, CREATE_ALWAYS, 0, NULL);
    if (output == INVALID_HANDLE_VALUE) return 0;
    STARTUPINFOW startup = {.cb = sizeof(startup)};
    startup.dwFlags = STARTF_USESHOWWINDOW | STARTF_USESTDHANDLES;
    startup.wShowWindow = SW_SHOWNOACTIVATE;
    startup.hStdOutput = startup.hStdError = output;
    startup.hStdInput = GetStdHandle(STD_INPUT_HANDLE);
    int result = CreateProcessW(exe, command, NULL, NULL, TRUE, 0, NULL, WORK, &startup, process);
    CloseHandle(output);
    return result;
}

static int phase(FILE *log, HWND window, DWORD pid, int stage, int vt, LONGLONG started) {
    const char *names[] = {"startup", "history", "burst", "ascii", "cursor"};
    const wchar_t *paths[] = {
        WORK L"\\ready.done", WORK L"\\history.done", WORK L"\\burst.done",
        WORK L"\\ascii.done", WORK L"\\cursor.done"
    };
    unsigned timeout = stage == 2 ? 85000 : stage == 1 ? 42000 : 15000;
    if (stage && single_workload()) timeout = stage == 2 ? 128000 : stage == 1 ? 105000 : 50000;
    if (!wait_file(paths[stage], timeout)) {
        fprintf(log, "error,%s timeout\n", names[stage]);
        FILE *failure = _wfopen(WORK L"\\fixture-error.txt", L"rb");
        if (failure) {
            char reason[128];
            if (fgets(reason, sizeof(reason), failure)) fprintf(log, "fixture_error,%s", reason);
            fclose(failure);
        }
        return 0;
    }
    LONGLONG begin, end;
    FILE *file = _wfopen(paths[stage], L"rb");
    if (!file) return 0;
    int parsed = fscanf(file, "%lld,%lld", &begin, &end);
    fclose(file);
    if (parsed != 2) return 0;
    LONGLONG observed = now();
    while (elapsed(observed, now()) < 900 && unlocked()) {
        if (frame(window, pid, stage >= 3 ? stage + 1 : stage, vt, NULL)) {
            fprintf(log, "metric,%s_present_ms,%.3f\n", names[stage], elapsed(started, now()));
            break;
        }
        Sleep(21);
    }
    fprintf(log, "metric,%s_console_ms,%.3f\n", names[stage],
            elapsed(stage ? begin : started, end));
    fprintf(log, "metric,%s_ack_poll_ms,%.3f\n", names[stage], elapsed(end, observed));
    fflush(log);
    return 1;
}

static int start_surface(const wchar_t *app, HWND window, DWORD pid, int plain, int split) {
    if (!unlocked() || !verify_window(window, pid)) return 0;
    if (!wcscmp(app, L"voyager7"))
        return PostMessageW(window, WM_COMMAND, split ? 0x4079 : 0x4009, 0);
    // A key posted to the PID-matched application window never targets the foreground window.
    if (!wcscmp(app, L"wezterm") || !wcscmp(app, L"wt")) {
        UINT key = split ? VK_F9 : VK_F8;
        LPARAM down = 1 | (MapVirtualKeyW(key, MAPVK_VK_TO_VSC) << 16);
        return PostMessageW(window, WM_KEYDOWN, key, down)
            && PostMessageW(window, WM_KEYUP, key, down | 0xc0000000);
    }
    if (!wcscmp(app, L"conemu")) {
        wchar_t args[512];
        swprintf(args, 512, L"-GuiMacro:%lu Shell(\"%ls\",@\"%ls\",\"%ls tab\")",
                 (unsigned long)pid, split ? L"new_console:s50Hn" : L"new_console:n",
                 FIXTURE, plain ? L"plain" : L"vt");
        PROCESS_INFORMATION child = {0};
        if (!launch(BASE L"\\conemu\\ConEmu\\ConEmuC64.exe", args, CREATE_NO_WINDOW, &child))
            return 0;
        DWORD outcome = WaitForSingleObject(child.hProcess, 2000);
        CloseHandle(child.hProcess);
        CloseHandle(child.hThread);
        return outcome == WAIT_OBJECT_0;
    }
    return 0;
}

static void measure_split(FILE *log, const wchar_t *app, HWND window, DWORD owner,
                          DWORD root, DWORD console, int plain) {
    Client original[2];
    if (read_clients(original, 2) != 1 || !start_surface(app, window, owner, plain, 1)) return;
    Client clients[2];
    LONGLONG begin = now();
    int count;
    do {
        count = read_clients(clients, 2);
        if (count == 2) break;
        Sleep(30);
    } while (elapsed(begin, now()) < 2500 && unlocked());
    if (count != 2) return;
    Client split = clients[0].pid == original[0].pid ? clients[1] : clients[0];
    Sleep(750);
    sample(log, "split2", root, console);
    signal_file(WORK L"\\close-tabs");
    HANDLE child = OpenProcess(SYNCHRONIZE, FALSE, split.pid);
    if (child) {
        WaitForSingleObject(child, 2300);
        CloseHandle(child);
    }
    fprintf(log, "client,%lu,%lu,%llu,%d\n", (unsigned long)split.pid,
            (unsigned long)split.console, (unsigned long long)(UINT_PTR)split.window, split.vt);
    wchar_t record[MAX_PATH];
    swprintf(record, MAX_PATH, WORK L"\\client-%lu.csv", (unsigned long)split.pid);
    DeleteFileW(record);
    DeleteFileW(WORK L"\\close-tabs");
    Sleep(300);
}

static void input_latency(FILE *log, HWND window, DWORD pid, int vt) {
    if (!unlocked() || !verify_window(window, pid)) return;
    LPARAM down = 1 | (MapVirtualKeyW('X', MAPVK_VK_TO_VSC) << 16);
    LONGLONG begin = now();
    if (!PostMessageW(window, WM_KEYDOWN, 'X', down)
        || !PostMessageW(window, WM_KEYUP, 'X', down | 0xc0000000)) return;
    if (!wait_file(WORK L"\\input.done", 400)) return;
    fprintf(log, "metric,input_to_fixture_ms,%.3f\n", elapsed(begin, now()));
    while (elapsed(begin, now()) < 750 && unlocked()) {
        if (frame(window, pid, 3, vt, NULL)) {
            fprintf(log, "metric,input_to_frame_ms,%.3f\n", elapsed(begin, now()));
            return;
        }
        Sleep(12);
    }
}

static void diagnostic_snapshot(HWND window, DWORD pid, const wchar_t *target) {
    if (!unlocked() || !verify_window(window, pid)) return;
    const wchar_t *path = WORK L"\\v7-diag.memory.txt";
    DeleteFileW(path);
    if (PostMessageW(window, WM_APP + 2, 0, 0) && wait_file(path, 450)) {
        Sleep(70);
        CopyFileW(path, target, FALSE);
    }
}

static void resize_and_scroll(FILE *log, HWND window, DWORD pid, int vt) {
    if (!unlocked() || !verify_window(window, pid)) return;
    RECT rect;
    if (!GetWindowRect(window, &rect)) return;
    POINT point = {31, 150};
    if (!ClientToScreen(window, &point)) return;
    LONGLONG before = now();
    PostMessageW(window, WM_MOUSEWHEEL, MAKEWPARAM(0, 480), MAKELPARAM(point.x, point.y));
    Sleep(120);
    int marker_after_scroll = frame(window, pid, 2, vt, NULL);
    if (!unlocked() || !verify_window(window, pid)) return;
    SetWindowPos(window, NULL, 0, 0, rect.right - rect.left + 100, rect.bottom - rect.top + 65,
                 SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    Sleep(180);
    RECT resized;
    int changed = GetWindowRect(window, &resized) && resized.right != rect.right;
    if (unlocked() && verify_window(window, pid))
        SetWindowPos(window, NULL, 0, 0, rect.right - rect.left, rect.bottom - rect.top,
                     SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    fprintf(log, "interaction,scroll_and_resize,marker_after_scroll=%d,width_changed=%d,%.1f\n",
            marker_after_scroll, changed, elapsed(before, now()));
}

static int nushell_screenshot(FILE *log, HWND window, DWORD pid, const wchar_t *label) {
    if (!unlocked() || !verify_window(window, pid)) return 0;
    wchar_t path[MAX_PATH];
    swprintf(path, MAX_PATH, WORK L"\\nu-%ls.bmp", label);
    frame(window, pid, 0, 0, path);
    fprintf(log, "capture,%ls,%d\n", label, exists(path));
    return exists(path);
}

static int nushell_command(FILE *log, HWND window, DWORD owner, DWORD shell,
                           const wchar_t *label, const wchar_t *line) {
    if (!unlocked() || !verify_window(window, owner)) return 0;
    int accepted = 0;
    if (AttachConsole(shell)) {
        accepted = send_console_line(shell, line);
        FreeConsole();
    }
    fprintf(log, "nushell_input,%ls,%d\n", label, accepted);
    return accepted;
}

static int nushell_compare(FILE *log, HWND window, DWORD pid, DWORD shell) {
    HANDLE child = OpenProcess(SYNCHRONIZE, FALSE, shell);
    if (!child) return 0;
    fprintf(log, "nu,%lu,%ls,%ls\n", (unsigned long)shell, nu_image, nu_args);
    fflush(log);
    RECT before, after;
    POINT point = {45, 150};
    int complete = 0;
    if (!unlocked() || !verify_window(window, pid)) goto done;
    SetWindowPos(window, NULL, 0, 0, 920, 644, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    Sleep(2200);
    if (!unlocked() || !verify_window(window, pid) || !GetWindowRect(window, &before)
        || !ClientToScreen(window, &point)) goto done;
    fprintf(log, "nushell_rect,initial,%ld,%ld\n", before.right-before.left, before.bottom-before.top);
    nushell_screenshot(log, window, pid, L"start");
    int listed = nushell_command(log, window, pid, shell, L"list", L"ls -a C:\\Windows\\System32 | first 300\r");
    Sleep(9000);
    nushell_screenshot(log, window, pid, L"list");
    if (!unlocked() || !verify_window(window, pid)) goto done;
    int wheel = PostMessageW(window, WM_MOUSEWHEEL, MAKEWPARAM(0, 960), MAKELPARAM(point.x, point.y));
    fprintf(log, "nushell_wheel,posted_up,%d\n", wheel);
    Sleep(500);
    nushell_screenshot(log, window, pid, L"scrolled");
    if (!unlocked() || !verify_window(window, pid)) goto done;
    PostMessageW(window, WM_MOUSEWHEEL, MAKEWPARAM(0, (WORD)-960), MAKELPARAM(point.x, point.y));
    Sleep(350);
    int helped = nushell_command(log, window, pid, shell, L"help", L"help commands\r");
    Sleep(21000);
    nushell_screenshot(log, window, pid, L"help");
    if (!unlocked() || !verify_window(window, pid)) goto done;
    SetWindowPos(window, NULL, 0, 0, 760, 470, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    Sleep(900);
    if (GetWindowRect(window, &after))
        fprintf(log, "nushell_rect,resized,%ld,%ld\n", after.right-after.left, after.bottom-after.top);
    nushell_screenshot(log, window, pid, L"resized");
    int prompted = nushell_command(log, window, pid, shell, L"prompt", L"print 'SOL_PROMPT_AFTER_RESIZE'\r");
    Sleep(1000);
    nushell_screenshot(log, window, pid, L"prompt");
    nushell_command(log, window, pid, shell, L"exit", L"exit\r");
    complete = listed && helped && prompted;
done:
    fprintf(log, "nushell_exited,%d\n", WaitForSingleObject(child, 2500) == WAIT_OBJECT_0);
    CloseHandle(child);
    return complete;
}

static int measure(FILE *log, const wchar_t *app, int plain, int tabs, int diagnostics,
                   int layout, int startup_group, int tabs_only, int nushell) {
    wchar_t exe[MAX_PATH], args[2048], fixture_args[256], config[MAX_PATH];
    if (nushell) swprintf(fixture_args, 256, L"%ls %ls", nu_image, nu_args);
    else swprintf(fixture_args, 256, L"%ls %ls main", FIXTURE, plain ? L"plain" : L"vt");
    swprintf(config, MAX_PATH, BASE L"\\voyager7-%ls.config", plain ? L"plain" : L"vt");
    int conhost = !wcscmp(app, L"conhost");
    int native_console = conhost && plain;
    int voyager = !wcscmp(app, L"voyager7");
    if (voyager) {
        wcscpy(exe, BASE L"\\voyager7\\voyager7.exe");
        swprintf(args, 2048, L"--class=Voyager7.sol-perf --config %ls %ls %ls -e %ls",
                 config, plain ? L"--warp" : L"", diagnostics ? L"--diag-file " WORK L"\\v7-diag" : L"", fixture_args);
    } else if (conhost) {
        if (native_console) {
            wcscpy(exe, FIXTURE);
            wcscpy(args, L"plain main");
        } else {
            UINT length = GetSystemDirectoryW(exe, MAX_PATH);
            if (!length || length + 13 >= MAX_PATH) return 2;
            wcscat(exe, L"\\conhost.exe");
            wcscpy(args, FIXTURE L" vt main");
        }
    } else if (!wcscmp(app, L"conemu")) {
        wcscpy(exe, BASE L"\\conemu\\ConEmu64.exe");
        swprintf(args, 2048, L"-LoadCfgFile " BASE L"\\ConEmu.xml -Basic -NoSingle -NoDefTerm -NoKeyHooks -NoCloseConfirm -run %ls -cur_console:n",
                 fixture_args);
    } else if (!wcscmp(app, L"wt")) {
        wcscpy(exe, BASE L"\\wt\\WindowsTerminal.exe");
        swprintf(args, 2048, L"-w new new-tab %ls", fixture_args);
        if (startup_group) {
            const wchar_t *command = startup_group == 2 ? L" ; split-pane -V " : L" ; new-tab ";
            for (int i = 1; i < startup_group; i++) {
                wcscat(args, command);
                wcscat(args, FIXTURE L" vt tab");
            }
        }
    } else if (!wcscmp(app, L"alacritty")) {
        wcscpy(exe, BASE L"\\alacritty.exe");
        swprintf(args, 2048, L"-vv --config-file " BASE L"\\alacritty.toml -e %ls", fixture_args);
    } else if (!wcscmp(app, L"wezterm")) {
        wcscpy(exe, BASE L"\\wezterm\\wezterm-gui.exe");
        swprintf(args, 2048, L"--config-file " BASE L"\\wezterm.lua start --always-new-process -- %ls",
                 fixture_args);
    } else {
        return 2;
    }
    if (!unlocked() || !exists(exe) || (nushell && !exists(nu_image))) {
        fprintf(log, "error,locked desktop or missing executable\n");
        return 2;
    }
    if (!conhost && portable_window(exe)) {
        fprintf(log, "error,existing staged-portable window\n");
        return 2;
    }
    if (!wcscmp(app, L"wt") && !exists(BASE L"\\wt\\.portable")) {
        fprintf(log, "error,Windows Terminal portable marker absent\n");
        return 2;
    }
    if (voyager && !exists(WORK L"\\version.txt"))
        fixture_version(BASE L"\\voyager7\\voyager7.com");
    if (!unlocked()) return 2;
    legacy_hosts = plain;
    remember_native_hosts();
    PROCESS_INFORMATION process = {0};
    FILETIME launched;
    GetSystemTimeAsFileTime(&launched);
    LONGLONG started = now();
    int started_ok = (!wcscmp(app, L"wezterm") || !wcscmp(app, L"alacritty"))
        ? launch_logged(exe, args, &process)
        : launch(exe, args, native_console ? CREATE_NEW_CONSOLE : 0, &process);
    if (!started_ok) {
        fprintf(log, "error,CreateProcess,%lu\n", (unsigned long)GetLastError());
        return 2;
    }
    DWORD root = process.dwProcessId;
    fprintf(log, "launch,%lu,%ls,%ls\n", (unsigned long)root, exe, args);
    fflush(log);
    int vt = 0, complete = 0;
    DWORD console = 0, shell = 0;
    HWND window = NULL;
    while (elapsed(started, now()) < 13000 && unlocked()) {
        if (conhost) console = client_for(native_console ? root : 0, 1, &vt);
        else client_for(0, 0, &vt);
        window = find_window(conhost ? console : root, voyager ? L"Voyager7Window" :
                             conhost ? L"ConsoleWindowClass" : NULL);
        if (!window && !conhost && !voyager) {
            window = portable_window(exe);
            if (window) root = found_pid;
        }
        if (window && nushell) {
            shell = find_nushell(root, &launched);
            if (shell) break;
        } else if (window && exists(WORK L"\\ready.done")) {
            break;
        }
        if (WaitForSingleObject(process.hProcess, 0) == WAIT_OBJECT_0 && !window) {
            DWORD code;
            if (GetExitCodeProcess(process.hProcess, &code))
                fprintf(log, "exitcode,%lu,0x%08lx\n", (unsigned long)code, (unsigned long)code);
            break;
        }
        Sleep(23);
    }
    DWORD owner = conhost ? console : root;
    if (conhost && window) {
        wchar_t class_name[64];
        if (!GetClassNameW(window, class_name, 64) || wcscmp(class_name, L"ConsoleWindowClass")) {
            fprintf(log, "error,console window is not native conhost\n");
            window = NULL;
        }
    }
    if (!window || !unlocked()) {
        fprintf(log, "error,no verified window on unlocked desktop\n");
        goto done;
    }
    if (nushell) {
        if (shell) complete = nushell_compare(log, window, owner, shell);
        else fprintf(log, "error,no verified Nushell descendant\n");
        goto done;
    }
    if (startup_group) {
        LONGLONG wait = now();
        while (client_count() < startup_group && elapsed(wait, now()) < 12000 && unlocked())
            Sleep(30);
        if (client_count() == startup_group) {
            Sleep(750);
            const char *stage = startup_group == 2 ? "split2" : startup_group == 5 ? "tabs5" : "tabs10";
            sample(log, stage, root, console);
            signal_file(WORK L"\\close-tabs");
            Sleep(1600);
            sample(log, "tabs_closed", root, console);
            complete = 1;
        }
        goto done;
    }
    if (!vt && !plain) fprintf(log, "warning,requested VT output mode unavailable\n");
    if (!phase(log, window, owner, 0, vt, started)) {
        wchar_t title[200] = L"";
        if (verify_window(window, owner)) {
            GetWindowTextW(window, title, 200);
            fprintf(log, "diagnostic,own_window=%ls\n", title);
        }
        goto done;
    }
    if (!verify_window(window, owner)) goto done;
    RECT rect;
    if (GetWindowRect(window, &rect))
        fprintf(log, "window,%lu,%d,%ld,%ld\n", (unsigned long)owner, vt,
                rect.right - rect.left, rect.bottom - rect.top);
    if (diagnostics) frame(window, owner, 0, vt, WORK L"\\ready.bmp");
    Sleep(750);
    double cpu = sample(log, "idle", root, console);
    Sleep(5000);
    fprintf(log, "metric,idle_cpu_ms_over_5s,%.3f\n", sample(log, "idle_end", root, console) - cpu);

    if (voyager && diagnostics) diagnostic_snapshot(window, owner, WORK L"\\idle.memory.txt");
    int requested = single_workload();
    if (requested) {
        const wchar_t *triggers[] = {WORK L"\\history.go", WORK L"\\burst.go", WORK L"\\ascii.go"};
        const char *labels[] = {"history", "burst", "ascii"};
        const char *end_labels[] = {"history_end", "burst_end", "ascii_end"};
        cpu = sample(log, "pre_isolated", root, console);
        LONGLONG begin = now();
        signal_file(triggers[requested - 1]);
        if (phase(log, window, owner, requested, vt, begin)) {
            double finish_cpu = sample(log, end_labels[requested - 1], root, console);
            fprintf(log, "metric,%s_cpu_ms,%.3f\n", labels[requested - 1], finish_cpu - cpu);
            Sleep(750);
            sample(log, labels[requested - 1], root, console);
            complete = 1;
        }
        goto done;
    }
    if (layout) {
        if (tabs) measure_split(log, app, window, owner, root, console, plain);
        complete = 1;
        goto done;
    }
    if (tabs && unlocked()) {
        // The tab role is propagated by each app's private default profile.
        for (int count = 1; count < 10; count++) {
            if (!start_surface(app, window, owner, plain, 0)) break;
            LONGLONG tab_start = now();
            while (client_count() <= count && elapsed(tab_start, now()) < 2500 && unlocked())
                Sleep(30);
            if (client_count() <= count) break;
            if (count == 4) {
                Sleep(500);
                sample(log, "tabs5", root, console);
            }
        }
        fprintf(log, "metric,tabs_opened,%d\n", client_count());
        if (client_count() == 10) {
            Sleep(750);
            sample(log, "tabs10", root, console);
            if (voyager && diagnostics) diagnostic_snapshot(window, owner, WORK L"\\tabs10.memory.txt");
        }
        signal_file(WORK L"\\close-tabs");
        Sleep(1600);
        sample(log, "tabs_closed", root, console);
        if (voyager && diagnostics) diagnostic_snapshot(window, owner, WORK L"\\tabs-closed.memory.txt");
    }

    if (tabs_only) {
        complete = client_count() == 10;
        goto done;
    }
    const wchar_t *signals[] = {WORK L"\\history.go", WORK L"\\burst.go"};
    const char *stages[] = {"history", "burst"};
    for (int i = 0; i < 2; i++) {
        if (!unlocked()) goto done;
        cpu = sample(log, i ? "pre_burst" : "pre_history", root, console);
        LONGLONG begin = now();
        signal_file(signals[i]);
        if (!phase(log, window, owner, i + 1, vt, begin)) goto done;
        double finish_cpu = sample(log, i ? "burst_end" : "history_end", root, console);
        fprintf(log, "metric,%s_cpu_ms,%.3f\n", stages[i], finish_cpu - cpu);
        Sleep(750);
        sample(log, stages[i], root, console);
        if (voyager && diagnostics) {
            const wchar_t *path = i ? WORK L"\\burst.memory.txt" : WORK L"\\history.memory.txt";
            diagnostic_snapshot(window, owner, path);
        }
    }
    if (diagnostics) frame(window, owner, 2, vt, WORK L"\\burst.bmp");
    resize_and_scroll(log, window, owner, vt);
    if (unlocked() && verify_window(window, owner)) {
        POINT point = {31, 150};
        ClientToScreen(window, &point);
        PostMessageW(window, WM_MOUSEWHEEL, MAKEWPARAM(0, (WORD)-960), MAKELPARAM(point.x, point.y));
        Sleep(120);
    }
    const wchar_t *suite[] = {WORK L"\\ascii.go", WORK L"\\cursor.go"};
    for (int i = 0; i < (plain ? 1 : 2); i++) {
        if (!unlocked()) goto done;
        LONGLONG begin = now();
        signal_file(suite[i]);
        if (!phase(log, window, owner, 3 + i, vt, begin)) goto done;
    }
    input_latency(log, window, owner, vt);
    complete = 1;

done:
    log_clients(log);
    signal_file(WORK L"\\stop");
    LONGLONG closing = now();
    while (verify_window(window, owner) && elapsed(closing, now()) < 4500) Sleep(60);
    if (unlocked() && verify_window(window, owner)) PostMessageW(window, WM_CLOSE, 0, 0);
    WaitForSingleObject(process.hProcess, 2500);
    fprintf(log, "cleanup,launcher_exited=%d,owned_window_closed=%d\n",
            WaitForSingleObject(process.hProcess, 0) == WAIT_OBJECT_0, !verify_window(window, owner));
    CloseHandle(process.hProcess);
    CloseHandle(process.hThread);
    return complete ? 0 : 3;
}

static int controller(wchar_t **argv) {
    SetEnvironmentVariableW(L"APPDATA", BASE L"\\roaming");
    SetEnvironmentVariableW(L"LOCALAPPDATA", BASE L"\\local");
    SetEnvironmentVariableW(L"USERPROFILE", BASE L"\\home");
    SetEnvironmentVariableW(L"HOME", BASE L"\\home");
    SetEnvironmentVariableW(L"XDG_CONFIG_HOME", BASE L"\\roaming");
    SetEnvironmentVariableW(L"TEMP", BASE L"\\temp");
    SetEnvironmentVariableW(L"TMP", BASE L"\\temp");
    int nushell = !_wcsicmp(argv[4], L"nushell");
    if (nushell && !_wcsicmp(argv[1], L"voyager7")) {
        SetEnvironmentVariableW(L"V7_SCRAPER_DIAGNOSTIC", WORK L"\\nu-backend.txt");
        SetEnvironmentVariableW(L"V7_SCRAPER_HOOK_TRACE", WORK L"\\nu-hook-trace.txt");
    }

    FILE *log = _wfopen(WORK L"\\result.tmp", L"wb");
    if (!log) return 2;
    fprintf(log, "controller,%lu\n", (unsigned long)GetCurrentProcessId());
    if (!_wcsicmp(argv[4], L"history-only")) signal_file(WORK L"\\history-only");
    if (!_wcsicmp(argv[4], L"ascii-only")) signal_file(WORK L"\\ascii-only");
    if (!_wcsicmp(argv[4], L"burst-only")) signal_file(WORK L"\\burst-only");
    int startup_group = !_wcsicmp(argv[4], L"group2") ? 2 : !_wcsicmp(argv[4], L"group5") ? 5
                      : !_wcsicmp(argv[4], L"group10") ? 10 : 0;
    int result = measure(log, argv[1], !_wcsicmp(argv[2], L"plain"),
                         !_wcsicmp(argv[3], L"tabs"), !_wcsicmp(argv[4], L"details"),
                         !_wcsicmp(argv[4], L"layout"), startup_group,
                         !_wcsicmp(argv[4], L"tabs-only"), nushell);
    fprintf(log, "status,%d\n", result);
    fclose(log);
    MoveFileExW(WORK L"\\result.tmp", WORK L"\\result.csv", MOVEFILE_REPLACE_EXISTING);
    return result;
}

int wmain(int argc, wchar_t **argv) {
    if (argc == 5) return controller(argv);
    if (argc != 3) return 2;
    return fixture(!_wcsicmp(argv[1], L"plain"), !_wcsicmp(argv[2], L"main"));
}
