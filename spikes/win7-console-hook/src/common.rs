extern crate alloc;
use alloc::{string::String, vec::Vec};
use core::{
    alloc::{GlobalAlloc, Layout},
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::{
    Foundation::*,
    Storage::FileSystem::*,
    System::{
        Console::*,
        Diagnostics::{Debug::*, ToolHelp::*},
        Environment::*,
        LibraryLoader::*,
        Memory::*,
        Performance::*,
        Threading::*,
    },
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
    let mut x = 0;
    QueryPerformanceCounter(&mut x);
    x
}
unsafe fn env(s: &str) -> String {
    let mut b = [0u16; 1024];
    let n = GetEnvironmentVariableW(w(s).as_ptr(), b.as_mut_ptr(), 1024);
    String::from_utf16_lossy(&b[..(n as usize).min(1023)])
}
const SLOTS: usize = 1024;
const PAYLOAD: usize = 4096;
#[repr(C)]
struct Record {
    seq: u64,
    pid: u32,
    kind: u32,
    len: u32,
    lf: u32,
    data: [u8; PAYLOAD],
}
#[repr(C)]
struct Ring {
    lock: AtomicU64,
    head: AtomicU64,
    tail: AtomicU64,
    drops: AtomicU64,
    loads: AtomicU64,
    skips: AtomicU64,
    inject_fail: AtomicU64,
    records: [core::cell::UnsafeCell<Record>; SLOTS],
}
static mut MAPPING: HANDLE = null_mut();
static mut RING: *mut Ring = null_mut();
static mut EVENT: HANDLE = null_mut();
static mut PIPE: HANDLE = null_mut();
static PIPE_LOCK: AtomicU64 = AtomicU64::new(0);
static PIPE_SEQ: AtomicU64 = AtomicU64::new(0);
unsafe fn transport(create: bool) {
    let name = w("Local\\Voyager7S8Ring");
    let h = if create {
        CreateFileMappingW(
            INVALID_HANDLE_VALUE,
            null(),
            PAGE_READWRITE,
            0,
            size_of::<Ring>() as u32,
            name.as_ptr(),
        )
    } else {
        OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, name.as_ptr())
    };
    if !h.is_null() {
        RING = MapViewOfFile(h, FILE_MAP_ALL_ACCESS, 0, 0, 0).Value.cast();
        MAPPING = h;
    }
    EVENT = CreateEventW(null(), 0, 0, w("Local\\Voyager7S8Wake").as_ptr());
    if !create && env("S8_TRANSPORT") == "pipe" {
        PIPE = CreateFileW(
            w("\\\\.\\pipe\\Voyager7S8").as_ptr(),
            GENERIC_WRITE,
            0,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        );
    }
}
unsafe fn emit(kind: u32, b: &[u8], lf: u32) {
    if RING.is_null() {
        return;
    }
    let r = &*RING;
    if !PIPE.is_null() && PIPE != INVALID_HANDLE_VALUE {
        let mut rec: Record = zeroed();
        rec.pid = GetCurrentProcessId();
        rec.kind = kind;
        rec.lf = lf;
        rec.len = b.len().min(PAYLOAD) as u32;
        rec.data[..rec.len as usize].copy_from_slice(&b[..rec.len as usize]);
        while PIPE_LOCK
            .compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            Sleep(0);
        }
        rec.seq = PIPE_SEQ.fetch_add(1, Ordering::Relaxed);
        let mut n = 0;
        let ok = WriteFile(
            PIPE,
            (&rec as *const Record).cast(),
            (24 + rec.len) as u32,
            &mut n,
            null_mut(),
        );
        if ok == 0 || n != 24 + rec.len {
            r.drops.fetch_add(1, Ordering::Relaxed);
        }
        PIPE_LOCK.store(0, Ordering::Release);
        return;
    }
    loop {
        while r
            .lock
            .compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop()
        }
        let head = r.head.load(Ordering::Relaxed);
        let tail = r.tail.load(Ordering::Acquire);
        if head - tail == SLOTS as u64 {
            r.lock.store(0, Ordering::Release);
            Sleep(0);
            continue;
        } else {
            let rec = &mut *(*RING).records[head as usize % SLOTS].get();
            rec.seq = head;
            rec.pid = GetCurrentProcessId();
            rec.kind = kind;
            rec.len = b.len().min(PAYLOAD) as u32;
            rec.lf = lf;
            rec.data[..rec.len as usize].copy_from_slice(&b[..rec.len as usize]);
            r.head.store(head + 1, Ordering::Release);
            if head == tail {
                SetEvent(EVENT);
            }
        }
        r.lock.store(0, Ordering::Release);
        break;
    }
}
// Resolve the address in the target rather than assuming identical ASLR bases.
unsafe fn remote_load_address(pid: u32) -> usize {
    let local = GetProcAddress(
        GetModuleHandleW(w("kernel32.dll").as_ptr()),
        c"LoadLibraryW".as_ptr().cast(),
    )
    .unwrap() as usize;
    let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, pid);
    let ours = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, GetCurrentProcessId());
    let mut a: MODULEENTRY32W = zeroed();
    a.dwSize = size_of::<MODULEENTRY32W>() as u32;
    let mut base = 0;
    let mut module = Vec::new();
    if Module32FirstW(ours, &mut a) != 0 {
        loop {
            if local >= a.modBaseAddr as usize
                && local < a.modBaseAddr as usize + a.modBaseSize as usize
            {
                base = a.modBaseAddr as usize;
                module = a.szModule.to_vec();
                break;
            }
            if Module32NextW(ours, &mut a) == 0 {
                break;
            }
        }
    }
    CloseHandle(ours);
    let mut found = 0;
    if Module32FirstW(snap, &mut a) != 0 {
        loop {
            if a.szModule.as_slice() == module.as_slice() {
                found = a.modBaseAddr as usize + local - base;
                break;
            }
            if Module32NextW(snap, &mut a) == 0 {
                break;
            }
        }
    }
    CloseHandle(snap);
    if found == 0 {
        local
    } else {
        found
    }
}
unsafe fn inject(pi: &PROCESS_INFORMATION) -> u32 {
    let mut wow = 0;
    if IsWow64Process(pi.hProcess, &mut wow) == 0 {
        return 2;
    }
    if wow != 0 {
        if !RING.is_null() {
            (*RING).skips.fetch_add(1, Ordering::Relaxed);
        }
        return 1;
    }
    let dll = w("C:\\v7\\s8\\s8hook.dll");
    let bytes = dll.len() * 2;
    let p = VirtualAllocEx(
        pi.hProcess,
        null(),
        bytes,
        MEM_COMMIT | MEM_RESERVE,
        PAGE_READWRITE,
    );
    if p.is_null() {
        return 2;
    }
    let address = remote_load_address(pi.dwProcessId);
    let mut written = 0;
    if address == 0
        || WriteProcessMemory(pi.hProcess, p, dll.as_ptr().cast(), bytes, &mut written) == 0
    {
        VirtualFreeEx(pi.hProcess, p, 0, MEM_RELEASE);
        return 2;
    }
    let t = CreateRemoteThread(
        pi.hProcess,
        null(),
        0,
        Some(core::mem::transmute::<
            usize,
            unsafe extern "system" fn(*mut core::ffi::c_void) -> u32,
        >(address)),
        p,
        0,
        null_mut(),
    );
    if t.is_null() {
        VirtualFreeEx(pi.hProcess, p, 0, MEM_RELEASE);
        return 2;
    }
    let wait = WaitForSingleObject(t, 10000);
    let mut code = 0;
    GetExitCodeThread(t, &mut code);
    CloseHandle(t);
    if wait == WAIT_OBJECT_0 {
        VirtualFreeEx(pi.hProcess, p, 0, MEM_RELEASE);
        if code != 0 {
            0
        } else {
            2
        }
    } else {
        3
    }
}
#[no_mangle]
pub extern "C" fn rust_eh_personality() {
    unsafe { ExitProcess(98) }
}
#[no_mangle]
pub extern "C" fn _Unwind_Resume() -> ! {
    unsafe { ExitProcess(97) }
}
