#![no_std]
#![allow(static_mut_refs, non_snake_case, dead_code, function_casts_as_integer)]
include!("common.rs");
use core::sync::atomic::AtomicUsize;
static MODE_HANDLE: AtomicUsize = AtomicUsize::new(0);
static MODE: AtomicU64 = AtomicU64::new(0);
static CURSOR: AtomicU64 = AtomicU64::new(0);
// Serialize cache lifetime operations and WriteFile, including close/reuse races.
// Coverage is the same eager main-image IAT boundary as the rest of this spike.
static CACHE_LOCK: AtomicU64 = AtomicU64::new(0);
static mut CACHE: [(usize, bool); 64] = [(0, false); 64];
unsafe fn cache_lock() {
    while CACHE_LOCK
        .compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        Sleep(0);
    }
}
unsafe fn invalidate(h: HANDLE) {
    for e in &mut CACHE {
        if e.0 == h as usize {
            e.0 = 0;
        }
    }
    if MODE_HANDLE.load(Ordering::Relaxed) == h as usize {
        MODE_HANDLE.store(0, Ordering::Relaxed);
        MODE.store(0, Ordering::Relaxed);
    }
}
unsafe fn console(h: HANDLE) -> bool {
    let saved = GetLastError();
    let slot = (h as usize >> 2) % 64;
    if CACHE[slot].0 != h as usize || h.is_null() {
        let mut m = 0;
        CACHE[slot] = (h as usize, GetConsoleMode(h, &mut m) != 0);
    }
    SetLastError(saved);
    CACHE[slot].1
}
unsafe extern "system" fn close(h: HANDLE) -> i32 {
    cache_lock();
    invalidate(h);
    let ok = CloseHandle(h);
    let e = GetLastError();
    CACHE_LOCK.store(0, Ordering::Release);
    SetLastError(e);
    ok
}
unsafe extern "system" fn stdhandle(id: u32, h: HANDLE) -> i32 {
    cache_lock();
    invalidate(GetStdHandle(id));
    invalidate(h);
    let ok = SetStdHandle(id, h);
    let e = GetLastError();
    CACHE_LOCK.store(0, Ordering::Release);
    SetLastError(e);
    ok
}
unsafe fn invalidate_all() {
    CACHE = [(0, false); 64];
    MODE_HANDLE.store(0, Ordering::Relaxed);
    MODE.store(0, Ordering::Relaxed);
}
unsafe extern "system" fn freeconsole() -> i32 {
    cache_lock();
    invalidate_all();
    let ok = FreeConsole();
    let e = GetLastError();
    CACHE_LOCK.store(0, Ordering::Release);
    SetLastError(e);
    ok
}
unsafe extern "system" fn attachconsole(pid: u32) -> i32 {
    cache_lock();
    invalidate_all();
    let ok = AttachConsole(pid);
    let e = GetLastError();
    CACHE_LOCK.store(0, Ordering::Release);
    SetLastError(e);
    ok
}
unsafe extern "system" fn allocconsole() -> i32 {
    cache_lock();
    invalidate_all();
    let ok = AllocConsole();
    let e = GetLastError();
    CACHE_LOCK.store(0, Ordering::Release);
    SetLastError(e);
    ok
}
unsafe extern "system" fn duplicate(
    a: HANDLE,
    h: HANDLE,
    b: HANDLE,
    out: *mut HANDLE,
    access: u32,
    inherit: i32,
    options: u32,
) -> i32 {
    cache_lock();
    // Conservative invalidation also covers DUPLICATE_CLOSE_SOURCE failure semantics.
    if options & DUPLICATE_CLOSE_SOURCE != 0 {
        invalidate(h);
    }
    let ok = DuplicateHandle(a, h, b, out, access, inherit, options);
    let e = GetLastError();
    if ok != 0 && !out.is_null() {
        invalidate(*out);
    }
    CACHE_LOCK.store(0, Ordering::Release);
    SetLastError(e);
    ok
}
unsafe extern "system" fn setmode(h: HANDLE, m: u32) -> i32 {
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = zeroed();
    let output = GetConsoleScreenBufferInfo(h, &mut info) != 0;
    let ok = SetConsoleMode(h, if output { m & !4 } else { m });
    if ok != 0 && output {
        MODE_HANDLE.store(h as usize, Ordering::Relaxed);
        MODE.store((m & 4) as u64, Ordering::Relaxed);
        CURSOR.store(
            ((info.dwCursorPosition.Y as u64) << 32) | info.dwCursorPosition.X as u64,
            Ordering::Relaxed,
        );
    }
    ok
}
unsafe extern "system" fn getmode(h: HANDLE, m: *mut u32) -> i32 {
    let ok = GetConsoleMode(h, m);
    if ok != 0 && MODE_HANDLE.load(Ordering::Relaxed) == h as usize {
        *m |= MODE.load(Ordering::Relaxed) as u32;
    }
    ok
}
unsafe fn vt(h: HANDLE) -> bool {
    MODE_HANDLE.load(Ordering::Relaxed) == h as usize && MODE.load(Ordering::Relaxed) != 0
}
unsafe fn write(
    h: HANDLE,
    p: *const u8,
    n: u32,
    out: *mut u32,
    wide: bool,
    file: bool,
    res: *mut core::ffi::c_void,
) -> i32 {
    if file && !console(h) {
        return WriteFile(h, p, n, out, res.cast());
    }
    let raw = core::slice::from_raw_parts(p, n as usize * if wide { 2 } else { 1 });
    if vt(h) {
        for b in raw.chunks(PAYLOAD) {
            emit(if wide { 2 } else { 1 }, b, 0)
        }
        if !out.is_null() {
            *out = n
        } // stream ownership: suppress conhost
          // Minimal cursor prototype: ASCII + CR/LF + SGR; not a terminal parser.
        let old = CURSOR.load(Ordering::Relaxed);
        let (mut x, mut y) = (old as u32, (old >> 32) as u32);
        let mut esc = false;
        for i in 0..n as usize {
            let c = raw[i * if wide { 2 } else { 1 }];
            if c == 27 {
                esc = true
            } else if esc {
                if c == b'm' {
                    esc = false
                }
            } else if c == 13 {
                x = 0
            } else if c == 10 {
                y += 1
            } else {
                x += 1
            }
        }
        CURSOR.store(((y as u64) << 32) | x as u64, Ordering::Relaxed);
        return 1;
    }
    let mut count = 0;
    let dest = if out.is_null() { &mut count } else { out };
    let ok = if file {
        WriteFile(h, p, n, dest, res.cast())
    } else if wide {
        WriteConsoleW(h, p.cast(), n, dest, res)
    } else {
        WriteConsoleA(h, p, n, dest, res)
    };
    let error = GetLastError();
    if ok != 0 {
        let accepted = (*dest).min(n);
        let exact = (0..accepted as usize)
            .filter(|i| {
                if wide {
                    raw[2 * i] == 10 && raw[2 * i + 1] == 0
                } else {
                    raw[*i] == 10
                }
            })
            .count() as u32;
        emit(3, &[], exact);
    }
    SetLastError(error);
    ok
}
unsafe extern "system" fn wcw(
    h: HANDLE,
    p: *const core::ffi::c_void,
    n: u32,
    o: *mut u32,
    r: *const core::ffi::c_void,
) -> i32 {
    write(h, p.cast(), n, o, true, false, r as _)
}
unsafe extern "system" fn wca(
    h: HANDLE,
    p: *const u8,
    n: u32,
    o: *mut u32,
    r: *const core::ffi::c_void,
) -> i32 {
    write(h, p, n, o, false, false, r as _)
}
unsafe extern "system" fn wf(
    h: HANDLE,
    p: *const u8,
    n: u32,
    o: *mut u32,
    r: *mut windows_sys::Win32::System::IO::OVERLAPPED,
) -> i32 {
    cache_lock();
    let ok = write(h, p, n, o, false, true, r.cast());
    let e = GetLastError();
    CACHE_LOCK.store(0, Ordering::Release);
    SetLastError(e);
    ok
}
unsafe extern "system" fn resize(h: HANDLE, c: COORD) -> i32 {
    let ok = SetConsoleScreenBufferSize(h, c);
    let e = GetLastError();
    if ok != 0 {
        emit(4, &[], 0)
    }
    SetLastError(e);
    ok
}
unsafe extern "system" fn info(h: HANDLE, p: *mut CONSOLE_SCREEN_BUFFER_INFO) -> i32 {
    let ok = GetConsoleScreenBufferInfo(h, p);
    if ok != 0 && vt(h) && env("S8_CURSOR") == "shadow" {
        let c = CURSOR.load(Ordering::Relaxed);
        (*p).dwCursorPosition = COORD {
            X: c as i16,
            Y: (c >> 32) as i16,
        }
    }
    ok
}
unsafe fn propagated(ok: i32, flags: u32, p: *mut PROCESS_INFORMATION) -> i32 {
    if ok != 0 {
        let e = GetLastError();
        let status = inject(&*p);
        if status >= 2 && !RING.is_null() {
            (*RING).inject_fail.fetch_add(1, Ordering::Relaxed);
        }
        if flags & CREATE_SUSPENDED == 0 {
            ResumeThread((*p).hThread);
        }
        SetLastError(e);
    }
    ok
}
unsafe extern "system" fn cpw(
    a: *const u16,
    b: *mut u16,
    c: *const windows_sys::Win32::Security::SECURITY_ATTRIBUTES,
    d: *const windows_sys::Win32::Security::SECURITY_ATTRIBUTES,
    e: i32,
    f: u32,
    g: *const core::ffi::c_void,
    h: *const u16,
    i: *const STARTUPINFOW,
    j: *mut PROCESS_INFORMATION,
) -> i32 {
    propagated(
        CreateProcessW(a, b, c, d, e, f | CREATE_SUSPENDED, g, h, i, j),
        f,
        j,
    )
}
unsafe extern "system" fn cpa(
    a: *const u8,
    b: *mut u8,
    c: *const windows_sys::Win32::Security::SECURITY_ATTRIBUTES,
    d: *const windows_sys::Win32::Security::SECURITY_ATTRIBUTES,
    e: i32,
    f: u32,
    g: *const core::ffi::c_void,
    h: *const u8,
    i: *const STARTUPINFOA,
    j: *mut PROCESS_INFORMATION,
) -> i32 {
    propagated(
        CreateProcessA(a, b, c, d, e, f | CREATE_SUSPENDED, g, h, i, j),
        f,
        j,
    )
}
unsafe fn patch(base: *mut u8) {
    if *(base as *const u16) != 0x5a4d {
        return;
    }
    let pe = base.add(*(base.add(0x3c) as *const u32) as usize);
    if *(pe as *const u32) != 0x4550 || *(pe.add(24) as *const u16) != 0x20b {
        return;
    }
    let rva = *(pe.add(24 + 120) as *const u32);
    if rva == 0 {
        return;
    }
    let mut desc = base.add(rva as usize);
    while *(desc.add(12) as *const u32) != 0 {
        let orig = *(desc as *const u32);
        let iat = *(desc.add(16) as *const u32);
        if orig != 0 {
            let mut n = 0;
            loop {
                let entry = *(base.add(orig as usize + n * 8) as *const u64);
                if entry == 0 {
                    break;
                }
                if entry >> 63 == 0 {
                    let p = base.add(entry as usize + 2);
                    let mut len = 0;
                    while *p.add(len) != 0 && len < 128 {
                        len += 1
                    }
                    let name = core::slice::from_raw_parts(p, len);
                    let addr = match name {
                        b"SetConsoleMode" => setmode as usize,
                        b"GetConsoleMode" => getmode as usize,
                        b"WriteConsoleW" => wcw as usize,
                        b"WriteConsoleA" => wca as usize,
                        b"WriteFile" => wf as usize,
                        b"CloseHandle" => close as usize,
                        b"SetStdHandle" => stdhandle as usize,
                        b"FreeConsole" => freeconsole as usize,
                        b"AttachConsole" => attachconsole as usize,
                        b"AllocConsole" => allocconsole as usize,
                        b"DuplicateHandle" => duplicate as usize,
                        b"SetConsoleScreenBufferSize" => resize as usize,
                        b"CreateProcessW" => cpw as usize,
                        b"CreateProcessA" => cpa as usize,
                        b"GetConsoleScreenBufferInfo" => info as usize,
                        _ => 0,
                    };
                    if addr != 0 {
                        let slot = base.add(iat as usize + n * 8) as *mut usize;
                        let mut old = 0;
                        if VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &mut old) != 0 {
                            core::ptr::write_volatile(slot, addr);
                            let mut tmp = 0;
                            VirtualProtect(slot.cast(), 8, old, &mut tmp);
                        }
                    }
                }
                n += 1;
            }
        }
        desc = desc.add(20);
    }
}
#[no_mangle]
pub unsafe extern "system" fn mainCRTStartup(
    _: HINSTANCE,
    reason: u32,
    _: *mut core::ffi::c_void,
) -> i32 {
    if reason == 1 {
        transport(false);
        if !RING.is_null() {
            (*RING).loads.fetch_add(1, Ordering::Relaxed);
        }
        patch(GetModuleHandleW(null()).cast());
        emit(5, &[], 0);
    }
    1
}
