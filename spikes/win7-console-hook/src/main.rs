#![no_std]
#![no_main]
#![allow(static_mut_refs, dead_code)]
include!("common.rs");
use alloc::{format, vec};
use windows_sys::Win32::{System::Pipes::*, UI::WindowsAndMessaging::*};
static SCROLL: AtomicU64 = AtomicU64::new(0);
static REG: AtomicU64 = AtomicU64::new(0);
static mut LOG: HANDLE = null_mut();
static RECEIVED: AtomicU64 = AtomicU64::new(0);
static LFS: AtomicU64 = AtomicU64::new(0);
static BADSEQ: AtomicU64 = AtomicU64::new(0);
unsafe fn log(s: String) {
    let mut n = 0;
    WriteFile(LOG, s.as_ptr(), s.len() as u32, &mut n, null_mut());
}
unsafe fn accept(rec: &Record) {
    RECEIVED.fetch_add(1, Ordering::Relaxed);
    LFS.fetch_add(rec.lf as u64, Ordering::Relaxed);
    if rec.kind == 1 || rec.kind == 2 {
        log(format!(
            "VT,{},{},{:02x?}\n",
            rec.pid,
            rec.kind,
            &rec.data[..rec.len as usize]
        ));
    }
}
unsafe extern "system" fn callback(
    _: windows_sys::Win32::UI::Accessibility::HWINEVENTHOOK,
    e: u32,
    _: HWND,
    _: i32,
    c: i32,
    _: u32,
    _: u32,
) {
    if e == 0x4004 && c == -1 {
        SCROLL.fetch_add(1, Ordering::Relaxed);
    }
}
unsafe extern "system" fn reader(_: *mut core::ffi::c_void) -> u32 {
    let mut hook = null_mut();
    loop {
        if REG.load(Ordering::Acquire) == 1 {
            hook = windows_sys::Win32::UI::Accessibility::SetWinEventHook(
                0x4001,
                0x4007,
                null_mut(),
                Some(callback),
                0,
                0,
                0,
            );
            REG.store(2, Ordering::Release);
        }
        if REG.load(Ordering::Acquire) == 3 {
            windows_sys::Win32::UI::Accessibility::UnhookWinEvent(hook);
            REG.store(0, Ordering::Release);
        }
        let mut msg: MSG = zeroed();
        while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
            DispatchMessageW(&msg);
        }
        WaitForSingleObject(EVENT, 1);
        let r = &*RING;
        loop {
            let t = r.tail.load(Ordering::Relaxed);
            if t == r.head.load(Ordering::Acquire) {
                break;
            }
            let rec = &*r.records[t as usize % SLOTS].get();
            if rec.seq != t {
                BADSEQ.fetch_add(1, Ordering::Relaxed);
            }
            accept(rec);
            r.tail.store(t + 1, Ordering::Release);
        }
    }
}
unsafe extern "system" fn pipes(_: *mut core::ffi::c_void) -> u32 {
    loop {
        let h = CreateNamedPipeW(
            w("\\\\.\\pipe\\Voyager7S8").as_ptr(),
            PIPE_ACCESS_INBOUND,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            255,
            65536,
            65536,
            0,
            null(),
        );
        ConnectNamedPipe(h, null_mut());
        CreateThread(null(), 0, Some(pipe_client), h, 0, null_mut());
    }
}
unsafe extern "system" fn pipe_client(h: *mut core::ffi::c_void) -> u32 {
    let mut sequence = 0;
    loop {
        let mut rec: Record = zeroed();
        // Byte pipe: read a fixed header, validate length, then read its payload.
        for (offset, length) in [(0usize, 24usize), (24, 0)] {
            let length = if offset == 24 {
                rec.len as usize
            } else {
                length
            };
            if length > PAYLOAD {
                CloseHandle(h);
                return 1;
            }
            let mut pos = 0;
            while pos < length {
                let mut n = 0;
                if ReadFile(
                    h,
                    (&mut rec as *mut Record as *mut u8).add(offset + pos),
                    (length - pos) as u32,
                    &mut n,
                    null_mut(),
                ) == 0
                    || n == 0
                {
                    CloseHandle(h);
                    return 0;
                }
                pos += n as usize;
            }
        }
        if rec.seq != sequence {
            BADSEQ.fetch_add(1, Ordering::Relaxed);
        }
        sequence += 1;
        accept(&rec)
    }
}
static mut LAST_CPU: u64 = 0;
unsafe fn cpu(h: HANDLE) -> u64 {
    let (mut c, mut e, mut k, mut u): (FILETIME, FILETIME, FILETIME, FILETIME) =
        (zeroed(), zeroed(), zeroed(), zeroed());
    if GetProcessTimes(h, &mut c, &mut e, &mut k, &mut u) == 0 {
        ExitProcess(93);
    }
    ((k.dwHighDateTime as u64) << 32 | k.dwLowDateTime as u64)
        + ((u.dwHighDateTime as u64) << 32 | u.dwLowDateTime as u64)
}
unsafe fn conhosts() -> Vec<u32> {
    let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    let mut p: PROCESSENTRY32W = zeroed();
    p.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut ids = Vec::new();
    if Process32FirstW(h, &mut p) != 0 {
        loop {
            if String::from_utf16_lossy(&p.szExeFile).starts_with("conhost.exe") {
                ids.push(p.th32ProcessID);
            }
            if Process32NextW(h, &mut p) == 0 {
                break;
            }
        }
    }
    CloseHandle(h);
    ids
}
unsafe fn start(cmd: &str, mode: &str) -> (u32, u32, i64, i64) {
    if mode != "inherit" {
        SetEnvironmentVariableW(w("S8_TRANSPORT").as_ptr(), w(mode).as_ptr());
    }
    let mut si: STARTUPINFOW = zeroed();
    si.cb = size_of::<STARTUPINFOW>() as u32;
    si.dwFlags = STARTF_USESHOWWINDOW;
    si.wShowWindow = 0;
    let mut pi: PROCESS_INFORMATION = zeroed();
    let t = q();
    let ok = CreateProcessW(
        null(),
        w(cmd).as_mut_ptr(),
        null(),
        null(),
        0,
        CREATE_SUSPENDED,
        null(),
        w("C:\\v7\\s8").as_ptr(),
        &si,
        &mut pi,
    );
    if ok == 0 {
        return (4, GetLastError(), 0, q() - t);
    }
    let a = q();
    let inj = if mode == "off" || mode == "inherit" || mode == "event" {
        0
    } else {
        inject(&pi)
    };
    let cost = q() - a;
    ResumeThread(pi.hThread);
    let wait = WaitForSingleObject(pi.hProcess, 600000);
    let mut code = 0;
    GetExitCodeProcess(pi.hProcess, &mut code);
    if wait != WAIT_OBJECT_0 {
        TerminateProcess(pi.hProcess, 88);
    }
    LAST_CPU = cpu(pi.hProcess);
    CloseHandle(pi.hThread);
    CloseHandle(pi.hProcess);
    (
        if wait == WAIT_OBJECT_0 { inj } else { 3 },
        code,
        cost,
        q() - t,
    )
}
unsafe fn helper(args: &str) {
    AttachConsole(ATTACH_PARENT_PROCESS);
    let h = CreateFileW(
        w("CONOUT$").as_ptr(),
        GENERIC_READ | GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        null(),
        OPEN_EXISTING,
        0,
        null_mut(),
    );
    let path = format!("C:\\v7\\s8\\helper-{}-{}.csv", GetCurrentProcessId(), q());
    LOG = CreateFileW(
        w(&path).as_ptr(),
        GENERIC_WRITE,
        FILE_SHARE_READ,
        null(),
        CREATE_ALWAYS,
        0,
        null_mut(),
    );
    let mut freq = 0;
    QueryPerformanceFrequency(&mut freq);
    log(format!(
        "HELPER,{},{},{}\n",
        GetCurrentProcessId(),
        env("S8_TRANSPORT"),
        args
    ));

    if args.contains("--scenario") {
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = zeroed();
        GetConsoleScreenBufferInfo(h, &mut info);
        let mut n = 0;
        let ok = if args.contains("wrap") {
            let chars = vec![b'x' as u16; info.dwSize.X as usize + 1];
            WriteConsoleW(h, chars.as_ptr().cast(), chars.len() as u32, &mut n, null())
        } else if args.contains("grid") {
            let cells = [CHAR_INFO {
                Char: CHAR_INFO_0 { UnicodeChar: 65 },
                Attributes: 7,
            }; 80];
            let mut rect = SMALL_RECT {
                Left: 0,
                Top: 1,
                Right: 79,
                Bottom: 1,
            };
            WriteConsoleOutputW(
                h,
                cells.as_ptr(),
                COORD { X: 80, Y: 1 },
                COORD { X: 0, Y: 0 },
                &mut rect,
            )
        } else if args.contains("scroll") {
            let rect = SMALL_RECT {
                Left: 0,
                Top: 1,
                Right: 79,
                Bottom: info.dwSize.Y - 1,
            };
            let fill = CHAR_INFO {
                Char: CHAR_INFO_0 { UnicodeChar: 32 },
                Attributes: 7,
            };
            ScrollConsoleScreenBufferW(h, &rect, null(), COORD { X: 0, Y: 0 }, &fill)
        } else if args.contains("resize") {
            SetConsoleScreenBufferSize(
                h,
                COORD {
                    X: info.dwSize.X,
                    Y: if info.dwSize.Y == 1000 { 1100 } else { 1000 },
                },
            )
        } else {
            SetConsoleCursorPosition(
                h,
                COORD {
                    X: 0,
                    Y: info.dwSize.Y - 2,
                },
            )
        };
        log(format!("API,{ok},{}\n", GetLastError()));
    } else if args.contains("--transport") {
        transport(false);
        let t = q();
        for _ in 0..10000 {
            emit(3, &[], 1)
        }
        let dt = q() - t;
        log(format!(
            "TRANSPORT,{dt},{freq},{},{}\n",
            env("S8_TRANSPORT"),
            env("S8_REP")
        ));
    } else if args.contains("--vt") {
        SetConsoleCursorPosition(h, COORD { X: 0, Y: 0 });
        let mut m = 0;
        GetConsoleMode(h, &mut m);
        let ok = SetConsoleMode(h, m | 4);
        let mut got = 0;
        GetConsoleMode(h, &mut got);
        let mut n = 0;
        let bytes = b"\x1b[38;5;196mRED\x1b[38;2;12;34;56mRGB\x1b[0m\r\n";
        WriteFile(h, bytes.as_ptr(), bytes.len() as u32, &mut n, null_mut());
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = zeroed();
        GetConsoleScreenBufferInfo(h, &mut info);
        log(format!(
            "CURSOR,{ok},{got},{n},{},{}\n",
            info.dwCursorPosition.X, info.dwCursorPosition.Y
        ));
    } else if args.contains("--cache") {
        let mut n = 0;
        SetLastError(1234);
        WriteFile(h, b"x".as_ptr(), 1, &mut n, null_mut());
        let old = h;
        CloseHandle(h);
        let f = CreateFileW(
            w("C:\\v7\\s8\\reuse.txt").as_ptr(),
            GENERIC_WRITE,
            0,
            null(),
            CREATE_ALWAYS,
            0,
            null_mut(),
        );
        let saved = GetStdHandle(STD_OUTPUT_HANDLE);
        SetStdHandle(STD_OUTPUT_HANDLE, f);
        let ok = WriteFile(
            GetStdHandle(STD_OUTPUT_HANDLE),
            b"file\n".as_ptr(),
            5,
            &mut n,
            null_mut(),
        );
        SetStdHandle(STD_OUTPUT_HANDLE, saved);
        log(format!("CACHE,{},{},{ok},{n}\n", old as usize, f as usize));
        CloseHandle(f);
        // Reopen console repeatedly: Win7 console handles reuse their own namespace.
        for _ in 0..100 {
            let c = CreateFileW(
                w("CONOUT$").as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                null(),
                OPEN_EXISTING,
                0,
                null_mut(),
            );
            if WriteFile(c, b"c\n".as_ptr(), 2, &mut n, null_mut()) == 0 {
                ExitProcess(90);
            }
            CloseHandle(c);
        }
    } else if args.contains("--lines") {
        let line = b"small output line 0123456789\r\n";
        let mut n = 0;
        for _ in 0..25000 {
            if WriteFile(h, line.as_ptr(), line.len() as u32, &mut n, null_mut()) == 0
                || n != line.len() as u32
            {
                ExitProcess(91);
            }
        }
    } else if args.contains("--micro") {
        let wide = args.contains("wide");
        let len = if args.contains("large") { 4096 } else { 1 };
        let bytes = vec![b'x'; len];
        let chars = vec![b'x' as u16; len];
        let loops = if len == 1 { 2000 } else { 100 };
        let mut n = 0;
        let t = q();
        for _ in 0..loops {
            if wide {
                WriteConsoleW(h, chars.as_ptr().cast(), len as u32, &mut n, null());
            } else {
                WriteFile(h, bytes.as_ptr(), len as u32, &mut n, null_mut());
            }
        }
        let dt = q() - t;
        log(format!(
            "MICRO,{wide},{len},{loops},{dt},{freq},{},{}\n",
            env("S8_TRANSPORT"),
            env("S8_REP")
        ));
    } else if args.contains("--lf-unicode") {
        let mut n = 0;
        WriteConsoleW(
            h,
            [0x010au16, 0x020a, 10].as_ptr().cast(),
            3,
            &mut n,
            null(),
        );
        log(format!("UNICODE,{n}\n"));
    } else if args.contains("--lf") {
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = zeroed();
        GetConsoleScreenBufferInfo(h, &mut info);
        SetConsoleCursorPosition(
            h,
            COORD {
                X: 0,
                Y: info.dwSize.Y - 1,
            },
        );
        for _ in 0..50 {
            let mut n = 0;
            WriteConsoleW(h, [13u16, 10].as_ptr().cast(), 2, &mut n, null());
        }
        GetConsoleScreenBufferInfo(h, &mut info);
        log(format!(
            "LF,50,{},{}\n",
            info.dwCursorPosition.X, info.dwCursorPosition.Y
        ));
    } else if args.contains("--chain") {
        let r = start(
            "C:\\Windows\\System32\\cmd.exe /d /c C:\\v7\\s8\\s8probe.exe --vt",
            "inherit",
        );
        log(format!("CHAIN,{r:?}\n"));
    }
    ExitProcess(0)
}
#[no_mangle]
pub unsafe extern "system" fn mainCRTStartup() -> ! {
    let p = GetCommandLineW();
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1
    }
    let args = String::from_utf16_lossy(core::slice::from_raw_parts(p, n));
    if args.contains("--lines")
        || args.contains("--cache")
        || args.contains("--scenario")
        || args.contains("--transport")
        || args.contains("--micro")
        || args.contains("--vt")
        || args.contains("--lf")
        || args.contains("--empty")
        || args.contains("--chain")
    {
        helper(&args)
    }
    let previous = conhosts();
    AllocConsole();
    Sleep(100);
    let new_hosts: Vec<u32> = conhosts()
        .into_iter()
        .filter(|p| !previous.contains(p))
        .collect();
    if new_hosts.len() != 1 {
        ExitProcess(92);
    }
    let conhost = OpenProcess(PROCESS_QUERY_INFORMATION, 0, new_hosts[0]);
    ShowWindow(GetConsoleWindow(), SW_HIDE);
    LOG = CreateFileW(
        w("C:\\v7\\s8\\results.csv").as_ptr(),
        GENERIC_WRITE,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
        null(),
        CREATE_ALWAYS,
        0,
        null_mut(),
    );
    transport(true);
    let mut freq = 0;
    QueryPerformanceFrequency(&mut freq);
    log(format!(
        "META,{freq},{},conhost,{}\n",
        GetCurrentProcessId(),
        new_hosts[0]
    ));
    CreateThread(null(), 0, Some(reader), null(), 0, null_mut());
    CreateThread(null(), 0, Some(pipes), null(), 0, null_mut());
    Sleep(100);

    if args.contains("scenarios") {
        for rep in 0..21 {
            for mode in ["ring", "pipe"] {
                for scenario in [
                    "--lf-unicode",
                    "--lf",
                    "--scenario-wrap",
                    "--scenario-grid",
                    "--scenario-scroll",
                    "--scenario-resize",
                    "--scenario-move",
                ] {
                    let h = CreateFileW(
                        w("CONOUT$").as_ptr(),
                        GENERIC_READ | GENERIC_WRITE,
                        FILE_SHARE_READ | FILE_SHARE_WRITE,
                        null(),
                        OPEN_EXISTING,
                        0,
                        null_mut(),
                    );
                    let mut info: CONSOLE_SCREEN_BUFFER_INFO = zeroed();
                    GetConsoleScreenBufferInfo(h, &mut info);
                    SetConsoleCursorPosition(
                        h,
                        COORD {
                            X: 0,
                            Y: info.dwSize.Y - 1,
                        },
                    );
                    CloseHandle(h);
                    Sleep(30);
                    SCROLL.store(0, Ordering::Relaxed);
                    REG.store(1, Ordering::Release);
                    while REG.load(Ordering::Acquire) != 2 {
                        Sleep(1)
                    }
                    let before = LFS.load(Ordering::Relaxed);
                    let r = start(&format!("C:\\v7\\s8\\s8probe.exe {scenario}"), mode);
                    Sleep(100);
                    REG.store(3, Ordering::Release);
                    while REG.load(Ordering::Acquire) != 0 {
                        Sleep(1)
                    }
                    log(format!(
                        "ACCURACY,{rep},{mode},{scenario},{},{},{},{}\n",
                        r.0,
                        r.1,
                        LFS.load(Ordering::Relaxed) - before,
                        SCROLL.load(Ordering::Relaxed)
                    ));
                }
            }
        }
        CloseHandle(LOG);
        ExitProcess(0)
    }
    if args.contains("throughput") {
        let f = CreateFileW(
            w("C:\\v7\\s8\\text25.txt").as_ptr(),
            GENERIC_WRITE,
            0,
            null(),
            CREATE_ALWAYS,
            0,
            null_mut(),
        );
        let mut chunk = vec![b'x'; 1000];
        chunk[998] = 13;
        chunk[999] = 10;
        let mut wrote = 0;
        for _ in 0..2500 {
            WriteFile(f, chunk.as_ptr(), 1000, &mut wrote, null_mut());
        }
        CloseHandle(f);
        for rep in 0..if args.contains("pilot") { 1 } else { 21 } {
            for workload in ["type", "dir", "lines"] {
                for k in 0..3 {
                    let mode = ["off", "ring", "pipe"][(k + rep) % 3];
                    let cmd = match workload {
                        "type" => "cmd.exe /d /c type C:\\v7\\s8\\text25.txt",
                        "dir" => "cmd.exe /d /c dir /s C:\\v7\\s7\\tree",
                        _ => "C:\\v7\\s8\\s8probe.exe --lines",
                    };
                    let count = RECEIVED.load(Ordering::Relaxed);
                    let before_cpu = cpu(conhost);
                    let r = start(cmd, mode);
                    let host_cpu = cpu(conhost) - before_cpu;
                    Sleep(30); // Drain transport outside the timing window.
                    log(format!(
                        "THROUGHPUT,{rep},{workload},{mode},{},{},{},{},{},{},{},{}\n",
                        r.0,
                        r.1,
                        r.2,
                        r.3,
                        LAST_CPU,
                        host_cpu,
                        RECEIVED.load(Ordering::Relaxed) - count,
                        LFS.load(Ordering::Relaxed)
                    ));
                }
            }
        }
        log(format!(
            "TOTAL,{},{},{}\n",
            RECEIVED.load(Ordering::Relaxed),
            (*RING).drops.load(Ordering::Relaxed),
            BADSEQ.load(Ordering::Relaxed)
        ));
        CloseHandle(LOG);
        ExitProcess(0)
    }
    let quick = args.contains("quick");
    for rep in 0..if quick { 1 } else { 21 } {
        SetEnvironmentVariableW(w("S8_REP").as_ptr(), w(&format!("{rep}")).as_ptr());
        for workload in [
            "--cache",
            "--transport",
            "--micro wide small",
            "--micro wide large",
            "--micro file small",
            "--micro file large",
            "--empty",
            "cmd",
            "powershell",
            "wow",
            "--lf-unicode",
            "--lf",
            "--vt",
            "--chain",
        ] {
            for step in 0..3 {
                let mode = ["off", "ring", "pipe"][(step + rep) % 3];
                let cmd=match workload{"cmd"=>"C:\\Windows\\System32\\cmd.exe /d /c exit 0".into(),"powershell"=>"C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe -NoProfile -Command exit".into(),"wow"=>"C:\\Windows\\SysWOW64\\cmd.exe /d /c exit 0".into(),_=>format!("C:\\v7\\s8\\s8probe.exe {workload}")};
                let before = LFS.load(Ordering::Relaxed);
                let loads = (*RING).loads.load(Ordering::Relaxed);
                let r = start(&cmd, mode);
                Sleep(10);
                log(format!(
                    "RUN,{rep},{workload},{mode},{},{},{},{},{},{}\n",
                    r.0,
                    r.1,
                    r.2,
                    r.3,
                    LFS.load(Ordering::Relaxed) - before,
                    (*RING).loads.load(Ordering::Relaxed) - loads
                ));
            }
        }
    }
    if !quick && !args.contains("cost") {
        for rep in 0..1000 {
            let r = start("C:\\v7\\s8\\s8probe.exe --empty", "ring");
            log(format!(
                "RELIABILITY,{rep},{},{},{},{}\n",
                r.0, r.1, r.2, r.3
            ));
        }
    }
    for shadow in ["native", "shadow"] {
        SetEnvironmentVariableW(w("S8_CURSOR").as_ptr(), w(shadow).as_ptr());
        let r = start("C:\\v7\\s8\\s8probe.exe --vt", "ring");
        log(format!("SHADOW,{shadow},{r:?}\n"));
    }
    log(format!(
        "TOTAL,{},{},{},{},{},{}\n",
        RECEIVED.load(Ordering::Relaxed),
        (*RING).drops.load(Ordering::Relaxed),
        BADSEQ.load(Ordering::Relaxed),
        (*RING).loads.load(Ordering::Relaxed),
        (*RING).skips.load(Ordering::Relaxed),
        (*RING).inject_fail.load(Ordering::Relaxed)
    ));
    CloseHandle(LOG);
    ExitProcess(0)
}
