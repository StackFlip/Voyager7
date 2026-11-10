#![no_std]
#![no_main]
#![allow(static_mut_refs)]
extern crate alloc;
use alloc::{format, string::String, vec, vec::Vec};
use core::{
    alloc::{GlobalAlloc, Layout},
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{
        Console::*, Environment::*, Memory::*, Performance::*, SystemInformation::*, Threading::*,
    },
    UI::{Accessibility::*, WindowsAndMessaging::*},
};
#[path = "../../../crates/v7-platform-windows/src/memory.rs"]
mod memory;
struct Heap;
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        HeapAlloc(GetProcessHeap(), 0, l.size()).cast()
    }
    unsafe fn dealloc(&self, p: *mut u8, _: Layout) {
        HeapFree(GetProcessHeap(), 0, p.cast());
    }
}
#[global_allocator]
static HEAP: Heap = Heap;
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { ExitProcess(99) }
}
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
unsafe fn q() -> i64 {
    let mut n = 0;
    QueryPerformanceCounter(&mut n);
    n
}
static mut LOG: HANDLE = null_mut();
static mut OUT: HANDLE = null_mut();
static mut HOOKS: [HWINEVENTHOOK; 3] = [null_mut(); 3];
static mut STAGE: u32 = 0;
static mut SOURCE_PID: u32 = 0;
static mut CAUSE: i64 = 0;
static mut READ: bool = false;
static mut READ_COUNT: u32 = 0;
static mut QUIET: bool = false;
static mut CELLS: Vec<CHAR_INFO> = Vec::new();
unsafe fn log(s: String) {
    let mut n = 0;
    WriteFile(LOG, s.as_ptr(), s.len() as u32, &mut n, null_mut());
}
unsafe extern "system" fn callback(
    h: HWINEVENTHOOK,
    e: u32,
    hw: HWND,
    o: i32,
    c: i32,
    t: u32,
    ms: u32,
) {
    let now = q();
    if SOURCE_PID == 0 {
        let thread = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, 0, t);
        if !thread.is_null() {
            SOURCE_PID = GetProcessIdOfThread(thread);
            CloseHandle(thread);
        }
    }

    let index = HOOKS.iter().position(|x| *x == h).unwrap_or(9);
    if !QUIET {
        log(format!(
            "E,{},{},{},{},{},{},{},{},{},{}\n",
            STAGE,
            index,
            now,
            now - CAUSE,
            e,
            hw as usize,
            o,
            c,
            t,
            ms
        ));
    }
    if READ && index == 0 && READ_COUNT < 200 {
        READ_COUNT += 1;
        reads(true);
    }
}
unsafe fn pump(ms: u32) {
    let end = GetTickCount64() + ms as u64;
    let mut m: MSG = zeroed();
    while GetTickCount64() < end {
        while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        Sleep(1);
    }
}
unsafe fn mark(n: u32) {
    pump(150);
    STAGE = n;
    CAUSE = q();
    log(format!("CAUSE,{n},{CAUSE}\n"));
}
unsafe fn open(s: &str) -> HANDLE {
    CreateFileW(
        w(s).as_ptr(),
        GENERIC_READ | GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        null(),
        OPEN_EXISTING,
        0,
        null_mut(),
    )
}
unsafe fn start(cmd: &str, new: bool, show: u16) -> PROCESS_INFORMATION {
    let mut si: STARTUPINFOW = zeroed();
    si.cb = size_of::<STARTUPINFOW>() as u32;
    si.dwFlags = STARTF_USESHOWWINDOW;
    si.wShowWindow = show;
    let mut pi = zeroed();
    let ok = CreateProcessW(
        null(),
        w(cmd).as_mut_ptr(),
        null(),
        null(),
        0,
        if new { CREATE_NEW_CONSOLE } else { 0 },
        null(),
        w("C:\\v7\\s7").as_ptr(),
        &si,
        &mut pi,
    );
    log(format!(
        "START,{ok},{},{}\n",
        pi.dwProcessId,
        GetLastError()
    ));
    pi
}
unsafe fn keys(s: &str) {
    let h = open("CONIN$");
    for ch in s.encode_utf16() {
        let mut r: INPUT_RECORD = zeroed();
        r.EventType = KEY_EVENT as u16;
        r.Event.KeyEvent = KEY_EVENT_RECORD {
            bKeyDown: 1,
            wRepeatCount: 1,
            wVirtualKeyCode: match ch {
                13 => 13,
                27 => 27,
                _ => 0,
            },
            wVirtualScanCode: 0,
            uChar: KEY_EVENT_RECORD_0 { UnicodeChar: ch },
            dwControlKeyState: 0,
        };
        let mut n = 0;
        let ok = WriteConsoleInputW(h, &r, 1, &mut n);
        if ok == 0 {
            log(format!("INPUT_FAIL,{}\n", GetLastError()));
        }
        r.Event.KeyEvent.bKeyDown = 0;
        WriteConsoleInputW(h, &r, 1, &mut n);
    }
    CloseHandle(h);
}
unsafe fn hooks(cmd: u32, host: u32, flags: u32) {
    for (i, p) in [0, cmd, host].iter().enumerate() {
        HOOKS[i] = SetWinEventHook(0x4001, 0x4007, null_mut(), Some(callback), *p, 0, flags);
        log(format!(
            "HOOK,{i},{p},{flags},{},{}\n",
            HOOKS[i] as usize,
            GetLastError()
        ));
    }
}
unsafe fn unhook() {
    for h in &mut HOOKS {
        if !h.is_null() {
            UnhookWinEvent(*h);
            *h = null_mut();
        }
    }
}
unsafe fn reads(callback: bool) {
    let mut info = zeroed();
    if GetConsoleScreenBufferInfo(OUT, &mut info) == 0 {
        return;
    }
    for rows in [25, 100, 102, 103, 150, 160, 163, 164, 200, 500, 1000] {
        let x = info.dwSize.X;
        let y = info.dwSize.Y.min(rows);
        if x <= 0 || y <= 0 {
            continue;
        }
        let count = x as usize * y as usize;
        if count > CELLS.len() {
            continue;
        }
        let mut rect = SMALL_RECT {
            Left: 0,
            Top: 0,
            Right: x - 1,
            Bottom: y - 1,
        };
        let begin = q();
        let ok = ReadConsoleOutputW(
            OUT,
            CELLS.as_mut_ptr(),
            COORD { X: x, Y: y },
            COORD { X: 0, Y: 0 },
            &mut rect,
        );
        let err = GetLastError();
        log(format!(
            "READ,{},{},{},{},{},{},{},{},{},{}\n",
            STAGE,
            callback as u8,
            x,
            y,
            ok,
            err,
            q() - begin,
            rect.Right,
            rect.Bottom,
            begin
        ));
    }
}
unsafe fn helper() {
    let attached = AttachConsole(ATTACH_PARENT_PROCESS);
    log(format!("HELPER_ATTACH,{attached},{}\n", GetLastError()));
    OUT = open("CONOUT$");
    pump(200);
    mark(101);
    let cell = CHAR_INFO {
        Char: CHAR_INFO_0 { UnicodeChar: 65 },
        Attributes: 7,
    };
    let cells = [cell; 80];
    let mut rect = SMALL_RECT {
        Left: 0,
        Top: 1,
        Right: 79,
        Bottom: 1,
    };
    let ok = WriteConsoleOutputW(
        OUT,
        cells.as_ptr(),
        COORD { X: 80, Y: 1 },
        COORD { X: 0, Y: 0 },
        &mut rect,
    );
    log(format!("API,WriteConsoleOutput,{ok},{}\n", GetLastError()));
    pump(300);
    mark(102);
    let r = SMALL_RECT {
        Left: 0,
        Top: 1,
        Right: 79,
        Bottom: 20,
    };
    let ok = ScrollConsoleScreenBufferW(OUT, &r, null(), COORD { X: 0, Y: 0 }, &cell);
    log(format!(
        "API,ScrollConsoleScreenBuffer,{ok},{}\n",
        GetLastError()
    ));
    pump(300);
    mark(103);
    let ok = SetConsoleScreenBufferSize(OUT, COORD { X: 80, Y: 1100 });
    log(format!(
        "API,SetConsoleScreenBufferSize,{ok},{}\n",
        GetLastError()
    ));
    pump(300);
    mark(104);
    let alt = CreateConsoleScreenBuffer(
        GENERIC_READ | GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        null(),
        CONSOLE_TEXTMODE_BUFFER,
        null(),
    );
    let ok = SetConsoleActiveScreenBuffer(alt);
    log(format!(
        "API,SetConsoleActiveScreenBuffer,{ok},{}\n",
        GetLastError()
    ));
    pump(300);
    SetConsoleActiveScreenBuffer(OUT);
    CloseHandle(alt);
    pump(300);
    let mut i = zeroed();
    GetConsoleScreenBufferInfo(OUT, &mut i);
    SetConsoleCursorPosition(
        OUT,
        COORD {
            X: 0,
            Y: i.dwSize.Y - 1,
        },
    );
    pump(150);
    mark(105);
    let mut n = 0;
    for _ in 0..50 {
        WriteConsoleW(OUT, w("\r\n").as_ptr().cast(), 2, &mut n, null());
        Sleep(5);
    }
    log(format!("LF,50,{}\n", q()));
    pump(300);
    mark(106);
    let r = SMALL_RECT {
        Left: 0,
        Top: 0,
        Right: 79,
        Bottom: 29,
    };
    let ok = SetConsoleWindowInfo(OUT, 1, &r);
    log(format!(
        "API,SetConsoleWindowInfo,{ok},{}\n",
        GetLastError()
    ));
    pump(300);
    CloseHandle(OUT);
}
unsafe fn bench(visible: bool, on: bool, scope: u32, cmd: u32, host: u32, rep: u32) {
    unhook();
    QUIET = true;
    if on {
        if scope == 0 {
            hooks(cmd, host, 0)
        } else {
            HOOKS[0] = SetWinEventHook(
                0x4001,
                0x4007,
                null_mut(),
                Some(callback),
                if scope == 1 { cmd } else { host },
                0,
                0,
            );
        }
    }
    let begin = q();
    let pi = start(
        "cmd.exe /d /c dir /s C:\\v7\\s7\\tree",
        true,
        if visible { 4 } else { 0 },
    );
    while WaitForSingleObject(pi.hProcess, 0) == WAIT_TIMEOUT {
        pump(1);
    }
    let elapsed = q() - begin;
    let mut exit = 0;
    GetExitCodeProcess(pi.hProcess, &mut exit);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    log(format!(
        "BENCH,{visible},{on},{scope},{rep},{elapsed},{exit}\n"
    ));
    pump(150);
    unhook();
    QUIET = false;
}
unsafe fn target_bench(on: bool, scope: u32, cmd: u32, host: u32, rep: u32) {
    unhook();
    QUIET = true;
    if on {
        HOOKS[0] = SetWinEventHook(
            0x4001,
            0x4007,
            null_mut(),
            Some(callback),
            match scope {
                0 => 0,
                1 => cmd,
                _ => host,
            },
            0,
            0,
        );
    }
    let file = w("C:\\v7\\s7\\finished.txt");
    DeleteFileW(file.as_ptr());
    let begin = q();
    keys("dir /s C:\\v7\\s7\\tree & echo done>C:\\v7\\s7\\finished.txt\r");
    let deadline = GetTickCount64() + 30000;
    while GetFileAttributesW(file.as_ptr()) == INVALID_FILE_ATTRIBUTES
        && GetTickCount64() < deadline
    {
        pump(1);
    }
    let ok = GetFileAttributesW(file.as_ptr()) != INVALID_FILE_ATTRIBUTES;
    log(format!("TARGET,{on},{scope},{rep},{},{ok}\n", q() - begin));
    pump(150);
    unhook();
    QUIET = false;
}
#[no_mangle]
pub unsafe extern "system" fn mainCRTStartup() -> ! {
    let raw = GetCommandLineW();
    let mut len = 0;
    while *raw.add(len) != 0 {
        len += 1
    }
    let args = String::from_utf16_lossy(core::slice::from_raw_parts(raw, len));
    let help = args.contains("--helper");
    let followup = args.contains("--followup");
    let cost = args.contains("--cost");
    let focused = args.contains("--focused") || cost;
    LOG = CreateFileW(
        w(if help {
            "C:\\v7\\s7\\helper.csv"
        } else {
            "C:\\v7\\s7\\events.csv"
        })
        .as_ptr(),
        GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        null(),
        CREATE_ALWAYS,
        0,
        null_mut(),
    );
    let mut freq = 0;
    QueryPerformanceFrequency(&mut freq);
    log(format!(
        "META,freq,{freq},pid,{},tick,{},qpc,{}\n",
        GetCurrentProcessId(),
        GetTickCount64(),
        q()
    ));
    log(format!("ARGS,{args}\n"));
    if help {
        helper();
        CloseHandle(LOG);
        ExitProcess(0)
    }
    CELLS = vec![zeroed(); 80 * 1000];
    FreeConsole();
    let pi = start("cmd.exe /d /q", true, 0);
    Sleep(700);
    let ok = AttachConsole(pi.dwProcessId);
    OUT = open("CONOUT$");
    let hwnd = GetConsoleWindow();
    let mut host = 0;
    GetWindowThreadProcessId(hwnd, &mut host);
    log(format!(
        "CONSOLE,{ok},{},{host},{},visible,{}\n",
        pi.dwProcessId,
        hwnd as usize,
        IsWindowVisible(hwnd)
    ));
    let viewport = SMALL_RECT {
        Left: 0,
        Top: 0,
        Right: 79,
        Bottom: 24,
    };
    SetConsoleWindowInfo(OUT, 1, &viewport);
    SetConsoleScreenBufferSize(OUT, COORD { X: 80, Y: 1000 });
    hooks(pi.dwProcessId, host, 0);
    mark(99);
    keys(" \u{1b}");
    pump(200);
    if SOURCE_PID != 0 {
        host = SOURCE_PID;
    }
    let proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, host);
    let mut path = [0u16; 512];
    let mut len = 512;
    let ok = QueryFullProcessImageNameW(proc, 0, path.as_mut_ptr(), &mut len);
    log(format!(
        "SOURCE,{host},{ok},{}\n",
        String::from_utf16_lossy(&path[..len.min(512) as usize])
    ));
    CloseHandle(proc);
    unhook();
    if cost {
        for rep in 0..3 {
            for scope in 0..3 {
                for on in if rep % 2 == 0 {
                    [false, true]
                } else {
                    [true, false]
                } {
                    target_bench(on, scope, pi.dwProcessId, host, rep);
                }
            }
        }
    } else if !followup {
        hooks(pi.dwProcessId, host, 0);
        pump(300);
        mark(1);
        keys("abc");
        pump(300);
        mark(2);
        keys("\r");
        pump(300);
        mark(3);
        keys("abc");
        pump(200);
        mark(4);
        keys("\u{1b}");
        pump(300);
        mark(5);
        keys("cls\r");
        pump(300);
        mark(6);
        READ = true;
        let finished = w("C:\\v7\\s7\\finished.txt");
        DeleteFileW(finished.as_ptr());
        keys("dir /s C:\\v7\\s7\\tree & echo done>C:\\v7\\s7\\finished.txt\r");
        let deadline = GetTickCount64() + 30000;
        while GetFileAttributesW(finished.as_ptr()) == INVALID_FILE_ATTRIBUTES
            && GetTickCount64() < deadline
        {
            pump(5);
        }
        READ = false;
        reads(false);
        mark(7);
        keys("C:\\v7\\s7\\probe.exe --helper\r");
        pump(5000);
        // Visibility and skip-own-process controls. SW_SHOWNOACTIVATE never steals focus.
        for variant in 0..3 {
            unhook();
            if variant == 1 {
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    -20000,
                    -20000,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
            if variant == 2 {
                ShowWindow(hwnd, SW_HIDE);
            }
            hooks(
                pi.dwProcessId,
                host,
                if variant == 2 {
                    WINEVENT_SKIPOWNPROCESS
                } else {
                    0
                },
            );
            mark(20 + variant);
            keys("echo variant\r");
            pump(400);
        }
        unhook();
        ShowWindow(hwnd, SW_HIDE);
        for rep in 0..if focused { 0 } else { 7 } {
            for visible in [false, true] {
                for scope in 0..3 {
                    if rep % 2 == 0 {
                        bench(visible, false, scope, pi.dwProcessId, host, rep);
                        bench(visible, true, scope, pi.dwProcessId, host, rep)
                    } else {
                        bench(visible, true, scope, pi.dwProcessId, host, rep);
                        bench(visible, false, scope, pi.dwProcessId, host, rep)
                    }
                }
            }
        }
    } else {
        hooks(pi.dwProcessId, host, 0);
        mark(30);
        READ = true;
        keys("dir /s C:\\v7\\s7\\tree\r");
        let deadline = GetTickCount64() + 3000;
        while GetTickCount64() < deadline {
            reads(false);
            pump(20);
        }
        READ = false;
        mark(31);
        keys("C:\\v7\\s7\\probe.exe --helper\r");
        pump(4000);
        for rep in 0..7 {
            for scope in 0..3 {
                for on in if rep % 2 == 0 {
                    [false, true]
                } else {
                    [true, false]
                } {
                    target_bench(on, scope, pi.dwProcessId, host, rep);
                }
            }
        }
        unhook();
    }
    for rep in 0..if focused { 0 } else { 5 } {
        for scope in 0..3 {
            for on in if rep % 2 == 0 {
                [false, true]
            } else {
                [true, false]
            } {
                target_bench(on, scope, pi.dwProcessId, host, rep);
            }
        }
    }
    keys("exit\r");
    WaitForSingleObject(pi.hProcess, 2000);
    TerminateProcess(pi.hProcess, 0);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    CloseHandle(OUT);
    FreeConsole();
    log(format!("DONE,{}\n", q()));
    CloseHandle(LOG);
    ExitProcess(0)
}
// Alloc's prebuilt unwind references cannot run in this panic=abort binary.
#[no_mangle]
pub extern "C" fn rust_eh_personality() {
    unsafe { ExitProcess(98) }
}
#[no_mangle]
pub extern "C" fn _Unwind_Resume() -> ! {
    unsafe { ExitProcess(97) }
}
