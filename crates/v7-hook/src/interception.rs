//! Explicit initialization, module IAT coverage, resolver interception and loader rescans.
use core::{
    ffi::c_void,
    mem::size_of,
    ptr::null_mut,
    sync::atomic::{AtomicU32, Ordering},
};
use v7_hook::{
    imports,
    protocol::Kind,
    transport::{Endpoint, Names},
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, FreeLibrary, GetLastError, HANDLE, HMODULE, INVALID_HANDLE_VALUE, SetLastError,
    },
    System::{
        Console::{COORD, SetConsoleScreenBufferSize},
        Diagnostics::Debug::ReadProcessMemory,
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW,
            TH32CS_SNAPMODULE,
        },
        LibraryLoader::{
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GetModuleHandleExW, GetModuleHandleW,
            GetProcAddress, LoadLibraryA, LoadLibraryExA, LoadLibraryExW, LoadLibraryW,
        },
        Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree,
            VirtualProtect,
        },
        Threading::{
            CreateMutexW, GetCurrentProcess, GetCurrentProcessId, ReleaseMutex, WaitForSingleObject,
        },
    },
};

use v7_hook::initialization::Initialization;
static INITIALIZED: AtomicU32 = AtomicU32::new(0);
static LOCK: core::sync::atomic::AtomicPtr<c_void> = core::sync::atomic::AtomicPtr::new(null_mut());

/// Called after `LoadLibrary` completes, never from `DllMain`.
/// # Safety
/// Argument points to a writable Initialization in this process for the call duration.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Voyager7HookInitialize(argument: *mut Initialization) -> u32 {
    if argument.is_null() {
        return 2;
    }
    // SAFETY: The remote caller supplies the documented writable argument layout.
    let config = unsafe { &mut *argument };
    config.status = 2;
    if config.version != v7_hook::initialization::VERSION
        || INITIALIZED
            .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
    {
        return 2;
    }
    let mut names = config.names.iter();
    let borrowed = Names {
        mapping: names.next().map_or(&[], |n| terminated(n)),
        mutex: names.next().map_or(&[], |n| terminated(n)),
        data: names.next().map_or(&[], |n| terminated(n)),
        capacity: names.next().map_or(&[], |n| terminated(n)),
    };
    let Ok(endpoint) = Endpoint::open(&borrowed, config.listener_pid) else {
        return 2;
    };
    // SAFETY: A private unnamed mutex needs no external security descriptor.
    let lock = unsafe { CreateMutexW(core::ptr::null(), 0, core::ptr::null()) };
    if lock.is_null() {
        return 2;
    }
    // SAFETY: Initialization is single-use, before publication of any hook.
    unsafe {
        if crate::runtime::install(endpoint, config).is_err() {
            CloseHandle(lock);
            return 2;
        }
    }
    LOCK.store(lock, Ordering::Release);
    if !crate::propagation::initialize() {
        return 2;
    }
    crate::runtime::access(crate::runtime::Runtime::inherit);
    #[cfg(feature = "loader-experiment")]
    let _ = crate::loader::register();
    let report = patch_modules();
    config.modules = report.0;
    config.slots = report.1;
    config.failures = report.2;
    config.status = if report.2 == 0 && report.1 > 0 {
        v7_hook::initialization::READY
    } else {
        2
    };
    crate::runtime::access(|runtime| runtime.active = config.ready());
    config.status
}
fn terminated(name: &[u16]) -> &[u16] {
    name.iter()
        .position(|unit| *unit == 0)
        .and_then(|end| name.get(..=end))
        .unwrap_or(&[])
}

unsafe extern "system" fn resize(h: HANDLE, size: COORD) -> i32 {
    // SAFETY: The OS validates the caller's console handle and dimensions.
    unsafe {
        let result = SetConsoleScreenBufferSize(h, size);
        let error = GetLastError();
        if result != 0 {
            crate::runtime::access(|runtime| runtime.notice(Kind::Dirty, h, 0));
        }
        SetLastError(error);
        result
    }
}
pub(crate) fn replacement(name: &[u8]) -> usize {
    match name {
        b"WriteConsoleW" => crate::writer::wide as *const () as usize,
        b"WriteConsoleA" => crate::writer::narrow as *const () as usize,
        b"SetCurrentDirectoryW" => crate::directory::wide as *const () as usize,
        b"SetCurrentDirectoryA" => crate::directory::narrow as *const () as usize,
        b"CreateConsoleScreenBuffer" => crate::buffers::create as *const () as usize,
        b"SetConsoleActiveScreenBuffer" => crate::buffers::activate as *const () as usize,
        b"CreateFileW" => crate::buffers::file_w as *const () as usize,
        b"CreateFileA" => crate::buffers::file_a as *const () as usize,
        b"CreateProcessW" => crate::propagation::wide as *const () as usize,
        b"CreateProcessA" => crate::propagation::narrow as *const () as usize,
        b"SetConsoleMode" => crate::writer::set_mode as *const () as usize,
        b"GetConsoleMode" => crate::writer::get_mode as *const () as usize,
        b"WriteFile" => crate::writer::file as *const () as usize,
        b"CloseHandle" => crate::lifetime::close as *const () as usize,
        b"SetStdHandle" => crate::lifetime::standard as *const () as usize,
        b"FreeConsole" => crate::lifetime::free as *const () as usize,
        b"AttachConsole" => crate::lifetime::attach as *const () as usize,
        b"AllocConsole" => crate::lifetime::allocate as *const () as usize,
        b"DuplicateHandle" => crate::lifetime::duplicate as *const () as usize,
        b"SetConsoleScreenBufferSize" => resize as *const () as usize,
        b"GetProcAddress" => resolve as *const () as usize,
        b"LoadLibraryA" => load_a as *const () as usize,
        b"LoadLibraryW" => load_w as *const () as usize,
        b"LoadLibraryExA" => load_ex_a as *const () as usize,
        b"LoadLibraryExW" => load_ex_w as *const () as usize,
        _ => 0,
    }
}
unsafe extern "system" fn resolve(
    module: HMODULE,
    name: *const u8,
) -> Option<unsafe extern "system" fn() -> isize> {
    // SAFETY: GetProcAddress validates ordinals/modules; names are documented NUL-terminated pointers.
    unsafe {
        let original = GetProcAddress(module, name);
        let error = GetLastError();
        if name as usize > 65535 && original.is_some() {
            let mut length = 0;
            while length < 256 && *name.add(length) != 0 {
                length += 1;
            }
            let bytes = core::slice::from_raw_parts(name, length);
            let address = replacement(bytes);
            // Replace only the actual kernel32 API, never an unrelated DLL's same-named export.
            if address != 0
                && native_addresses(name).contains(&original.map_or(0, |f| f as *const () as usize))
            {
                SetLastError(error);
                return Some(core::mem::transmute::<
                    usize,
                    unsafe extern "system" fn() -> isize,
                >(address));
            }
        }
        SetLastError(error);
        original
    }
}
fn loaded(module: HMODULE) -> HMODULE {
    // SAFETY: Preserve the loader's LastError across module enumeration/patching.
    unsafe {
        let error = GetLastError();
        if !module.is_null() && (module as usize).is_multiple_of(4) {
            let _ = patch_modules();
        }
        SetLastError(error);
    }
    module
}
unsafe extern "system" fn load_a(name: *const u8) -> HMODULE {
    // SAFETY: Original loader validates the caller's arguments.
    loaded(unsafe { LoadLibraryA(name) })
}
unsafe extern "system" fn load_w(name: *const u16) -> HMODULE {
    // SAFETY: Original loader validates the caller's arguments.
    loaded(unsafe { LoadLibraryW(name) })
}
unsafe extern "system" fn load_ex_a(name: *const u8, file: HANDLE, flags: u32) -> HMODULE {
    // SAFETY: Original loader validates the caller's arguments.
    loaded(unsafe { LoadLibraryExA(name, file, flags) })
}
unsafe extern "system" fn load_ex_w(name: *const u16, file: HANDLE, flags: u32) -> HMODULE {
    // SAFETY: Original loader validates the caller's arguments.
    loaded(unsafe { LoadLibraryExW(name, file, flags) })
}

fn patch_modules() -> (u32, u32, u32) {
    // SAFETY: Snapshot entries are sized, iteration bounded, and modules pinned before inspection.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, GetCurrentProcessId());
        if snapshot == INVALID_HANDLE_VALUE {
            return (0, 0, 1);
        }
        let mut entry: MODULEENTRY32W = core::mem::zeroed();
        entry.dwSize = u32::try_from(size_of::<MODULEENTRY32W>()).unwrap_or(0);
        let mut valid = Module32FirstW(snapshot, &raw mut entry) != 0;
        let mut report = (0, 0, 0);
        for _ in 0..4096 {
            if !valid {
                break;
            }
            let result = patch_entry(&entry);
            report.0 += u32::from(result.0 > 0);
            report.1 += result.0;
            report.2 += result.1;
            valid = Module32NextW(snapshot, &raw mut entry) != 0;
        }
        if valid {
            report.2 += 1;
        }
        CloseHandle(snapshot);
        report
    }
}
unsafe fn patch_entry(entry: &MODULEENTRY32W) -> (u32, u32) {
    // SAFETY: OS module handles and FROM_ADDRESS lookup are valid for this process.
    unsafe {
        let mut own = null_mut();
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | 2,
            (crate::writer::wide as *const ()).cast::<u16>(),
            &raw mut own,
        );
        let excluded = [
            own,
            GetModuleHandleW(windows_sys::w!("kernel32.dll")),
            GetModuleHandleW(windows_sys::w!("kernelbase.dll")),
            GetModuleHandleW(windows_sys::w!("ntdll.dll")),
        ];
        if excluded.contains(&entry.hModule) {
            return (0, 0);
        }
        let mut pinned = null_mut();
        if GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
            entry.modBaseAddr.cast(),
            &raw mut pinned,
        ) == 0
        {
            return (0, 1);
        }
        let result = if pinned == entry.hModule {
            patch_image(entry)
        } else {
            (0, 1)
        };
        FreeLibrary(pinned);
        result
    }
}

/// Snapshot into private storage: no Rust shared slice aliases the IAT while it is written.
unsafe fn patch_image(entry: &MODULEENTRY32W) -> (u32, u32) {
    const IMAGE_BYTES_MAX: u32 = 128 * 1024 * 1024;
    if entry.modBaseSize == 0 || entry.modBaseSize > IMAGE_BYTES_MAX {
        return (0, 1);
    }
    // SAFETY: Private staging allocation; failed reads are reported, never parsed.
    unsafe {
        let size = entry.modBaseSize as usize;
        let copy = VirtualAlloc(
            core::ptr::null(),
            size,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        );
        if copy.is_null() {
            return (0, 1);
        }
        let mut read = 0;
        let mut result = (0, 1);
        if ReadProcessMemory(
            GetCurrentProcess(),
            entry.modBaseAddr.cast(),
            copy,
            size,
            &raw mut read,
        ) != 0
            && read == size
        {
            result = apply_imports(entry, core::slice::from_raw_parts(copy.cast::<u8>(), size));
        }
        VirtualFree(copy, 0, MEM_RELEASE);
        result
    }
}
unsafe fn apply_imports(entry: &MODULEENTRY32W, image: &[u8]) -> (u32, u32) {
    let mut slots = 0;
    let mut failures = 0;
    // SAFETY: Image is a private snapshot and the target module remains pinned throughout.
    let result = imports::visit(image, |name, offset| unsafe {
        let address = replacement(name);
        if address == 0 {
            return;
        }
        let mut terminated = [0; 257];
        let Some(destination) = terminated.get_mut(..name.len()) else {
            failures += 1;
            return;
        };
        destination.copy_from_slice(name);
        let originals = native_addresses(terminated.as_ptr());
        let slot = (entry.modBaseAddr as usize + offset) as *mut core::sync::atomic::AtomicUsize;
        let current = (*slot).load(Ordering::Acquire);
        if current == address {
            slots += 1;
            return;
        }
        // Same-named exports belonging to third-party libraries are outside this hook's scope.
        if !originals.contains(&current) || current == 0 {
            return;
        }
        let lock = LOCK.load(Ordering::Acquire);
        if !matches!(WaitForSingleObject(lock, 10000), 0 | 0x80) {
            failures += 1;
            return;
        }
        let mut previous = 0;
        if VirtualProtect(slot.cast(), 8, PAGE_READWRITE, &raw mut previous) == 0 {
            failures += 1;
            ReleaseMutex(lock);
            return;
        }
        if (*slot)
            .compare_exchange(current, address, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            failures += 1;
        } else {
            slots += 1;
        }
        let mut ignored = 0;
        if VirtualProtect(slot.cast(), 8, previous, &raw mut ignored) == 0 {
            failures += 1;
        }
        ReleaseMutex(lock);
    });
    if result.is_err() {
        failures += 1;
    }
    (slots, failures)
}

unsafe fn native_addresses(name: *const u8) -> [usize; 2] {
    // SAFETY: Both libraries are already resident system modules. The caller supplies a terminated export name.
    unsafe {
        let mut addresses = [0; 2];
        for (destination, library) in addresses.iter_mut().zip([
            windows_sys::w!("kernel32.dll"),
            windows_sys::w!("kernelbase.dll"),
        ]) {
            let module = GetModuleHandleW(library);
            if !module.is_null() {
                *destination = GetProcAddress(module, name).map_or(0, |f| f as *const () as usize);
            }
        }
        addresses
    }
}
