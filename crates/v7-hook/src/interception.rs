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
    Foundation::{CloseHandle, FreeLibrary, GetLastError, HANDLE, HMODULE, SetLastError},
    System::{
        Console::{
            CONSOLE_SCREEN_BUFFER_INFO, COORD, GetConsoleScreenBufferInfo, SMALL_RECT,
            SetConsoleScreenBufferSize, SetConsoleWindowInfo,
        },
        Diagnostics::Debug::ReadProcessMemory,
        LibraryLoader::{
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GetModuleHandleExW, GetModuleHandleW,
            GetProcAddress, LoadLibraryA, LoadLibraryExA, LoadLibraryExW, LoadLibraryW,
        },
        Memory::{PAGE_READWRITE, VirtualProtect},
        ProcessStatus::{K32EnumProcessModules, K32GetModuleInformation, MODULEINFO},
        Threading::{CreateMutexW, GetCurrentProcess, ReleaseMutex, WaitForSingleObject},
    },
};

use v7_hook::initialization::Initialization;
static INITIALIZED: AtomicU32 = AtomicU32::new(0);
/// Filled before the first patch; the patcher never resolves an export under LOCK.
static ORIGINALS: v7_hook::originals::Originals = v7_hook::originals::Originals::new();
static LOCK: core::sync::atomic::AtomicPtr<c_void> = core::sync::atomic::AtomicPtr::new(null_mut());

/// Measurement builds only: which wrappers stay unhooked for a decomposition run.
#[cfg(feature = "profiling")]
fn profiling_mask() {
    let mut text = [0_u16; 16];
    // SAFETY: Bounded writable buffer for a decimal diagnostic mask.
    let count = unsafe {
        windows_sys::Win32::System::Environment::GetEnvironmentVariableW(
            windows_sys::w!("V7_PROFILE_UNHOOK"),
            text.as_mut_ptr(),
            16,
        )
    } as usize;
    let mask = text.iter().take(count.min(15)).fold(0_u32, |value, unit| {
        value
            .wrapping_mul(10)
            .wrapping_add(u32::from(*unit).wrapping_sub(48))
    });
    UNHOOKED.store(mask, Ordering::Relaxed);
}
/// Records the initialisation stages; a no-op without the profiling feature.
fn profile_initialization(stamps: [u64; 5], modules: u32) {
    let [started, opened, installed, patch_started, finished] = stamps;
    crate::runtime::access(|runtime| {
        if let Some(endpoint) = &runtime.endpoint {
            use v7_hook::perf;
            endpoint.profile_add(perf::INIT_OPEN_TICKS, opened.saturating_sub(started));
            endpoint.profile_add(perf::INIT_INSTALL_TICKS, installed.saturating_sub(opened));
            endpoint.profile_add(
                perf::INIT_PATCH_TICKS,
                finished.saturating_sub(patch_started),
            );
            endpoint.profile_add(perf::INIT_TOTAL_TICKS, finished.saturating_sub(started));
            endpoint.profile_add(perf::INIT_SECURITY_TICKS, perf::security_snapshot());
            endpoint.profile_add(perf::INIT_MODULES, u64::from(modules));
        }
    });
}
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
    #[cfg(feature = "fault-tests")]
    let partial = prepare_fault(config);
    if config.version != v7_hook::initialization::VERSION
        || INITIALIZED
            .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
    {
        return 2;
    }
    // SAFETY: Resolved here, in the injected initialization thread, outside every hook
    // lock and before any slot points at a replacement.
    unsafe { resolve_originals() };
    crate::window::remember();
    let mut names = config.names.iter();
    let borrowed = Names {
        mapping: names.next().map_or(&[], |n| terminated(n)),
        mutex: names.next().map_or(&[], |n| terminated(n)),
        data: names.next().map_or(&[], |n| terminated(n)),
        capacity: names.next().map_or(&[], |n| terminated(n)),
    };
    let started = v7_hook::perf::ticks();
    #[cfg(feature = "profiling")]
    profiling_mask();
    let _ = v7_hook::security::UserSecurity::adopt(&config.security);
    let Ok(endpoint) = Endpoint::open(&borrowed, config.listener_pid) else {
        return 2;
    };
    let opened = v7_hook::perf::ticks();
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
    let installed = v7_hook::perf::ticks();
    if !crate::propagation::initialize() {
        return 2;
    }
    crate::runtime::access(crate::runtime::Runtime::inherit);
    #[cfg(feature = "loader-experiment")]
    let _ = crate::loader::register();
    let patch_started = v7_hook::perf::ticks();
    let report = patch_modules();
    let finished = v7_hook::perf::ticks();
    profile_initialization(
        [started, opened, installed, patch_started, finished],
        report.0,
    );
    config.modules = report.0;
    config.slots = report.1;
    config.failures = report.2;
    #[cfg(feature = "fault-tests")]
    if partial {
        config.failures = config.failures.saturating_add(1);
    }
    config.status = if config.failures == 0 && report.1 > 0 {
        v7_hook::initialization::READY
    } else {
        2
    };
    crate::runtime::access(|runtime| runtime.active = config.ready());
    config.status
}
#[cfg(feature = "fault-tests")]
fn prepare_fault(config: &mut Initialization) -> bool {
    let partial = config.version == 0xb901;
    if partial {
        config.version = v7_hook::initialization::VERSION;
    }
    if config.version == 0xb900 {
        // Test-only bounded initialization delay exercises the injector's timeout
        // after LoadLibrary returned, before any hooks or endpoint were installed.
        unsafe {
            windows_sys::Win32::System::Threading::Sleep(11_000);
        }
    }
    partial
}

fn terminated(name: &[u16]) -> &[u16] {
    name.iter()
        .position(|unit| *unit == 0)
        .and_then(|end| name.get(..=end))
        .unwrap_or(&[])
}

/// A console mutation; `native` learns whether VT owns the buffer it changes.
fn mutation(handle: HANDLE, mut native: impl FnMut(bool) -> i32) -> i32 {
    crate::runtime::access(|runtime| {
        let entry = runtime.handle(handle);
        let result = if runtime.active
            && entry.is_some_and(|entry| entry.output() && entry.buffer != 0)
            && runtime
                .endpoint
                .as_ref()
                .is_some_and(Endpoint::legacy_credit)
        {
            let buffer = entry.map_or(0, |entry| entry.buffer);
            let Some(endpoint) = runtime.endpoint.as_mut() else {
                return 0;
            };
            endpoint.control_call(buffer, |endpoint| {
                let result = native(endpoint.output_vt(buffer) == Some(true));
                // SAFETY: LastError is thread-local and captured immediately after the native API.
                Ok((result, unsafe { GetLastError() }))
            })
        } else {
            let result = native(false);
            // SAFETY: Preserve the original API error through activity publication.
            Ok((result, unsafe { GetLastError() }))
        };
        let (result, error) = match result {
            Ok(value) => value,
            Err(v7_hook::transport::Error::OperatingSystem(code)) => (0, code),
            Err(v7_hook::transport::Error::Timeout) => (0, 1460),
            Err(_) => (0, 109),
        };
        if result != 0 {
            runtime.notice(Kind::Dirty, handle, 0);
        }
        // SAFETY: LastError is thread-local.
        unsafe {
            SetLastError(error);
        }
        result
    })
    .unwrap_or_else(|| native(false))
}
/// The buffer's size and window, if it can be read.
fn console_info(handle: HANDLE) -> Option<CONSOLE_SCREEN_BUFFER_INFO> {
    // SAFETY: Zeroed plain-data output for a borrowed console handle.
    let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { core::mem::zeroed() };
    // SAFETY: As above; the native call validates the handle.
    (unsafe { GetConsoleScreenBufferInfo(handle, &raw mut info) } != 0).then_some(info)
}
unsafe extern "system" fn resize(handle: HANDLE, size: COORD) -> i32 {
    mutation(handle, |vt| {
        let size = match console_info(handle).filter(|_| vt) {
            Some(info) => {
                let (x, y) = v7_hook::device::terminal_buffer(
                    (info.dwSize.X, info.dwSize.Y),
                    (size.X, size.Y),
                );
                COORD { X: x, Y: y }
            }
            None => size,
        };
        // SAFETY: Native API validates the borrowed console and coordinates.
        unsafe { SetConsoleScreenBufferSize(handle, size) }
    })
}
unsafe extern "system" fn window(
    handle: HANDLE,
    absolute: i32,
    region: *const windows_sys::Win32::System::Console::SMALL_RECT,
) -> i32 {
    mutation(handle, |vt| {
        if !region.is_null()
            && let Some(info) = console_info(handle).filter(|_| vt)
        {
            // SAFETY: Non-null caller rectangle, read before the native call as conhost does.
            let r = unsafe { *region };
            let w = info.srWindow;
            let (left, top, right, bottom) = v7_hook::device::terminal_window(
                (w.Left, w.Top, w.Right, w.Bottom),
                (info.dwSize.X, info.dwSize.Y),
                (r.Left, r.Top, r.Right, r.Bottom),
                absolute != 0,
            );
            let window = SMALL_RECT {
                Left: left,
                Top: top,
                Right: right,
                Bottom: bottom,
            };
            // SAFETY: Live console handle; the rectangle is local and absolute.
            return unsafe { SetConsoleWindowInfo(handle, 1, &raw const window) };
        }
        // SAFETY: Native API retains all pointer and coordinate validation.
        unsafe { SetConsoleWindowInfo(handle, absolute, region) }
    })
}
unsafe extern "system" fn screen_info(
    handle: HANDLE,
    info: *const windows_sys::Win32::System::Console::CONSOLE_SCREEN_BUFFER_INFOEX,
) -> i32 {
    // SAFETY: Native API validates the caller's sized metadata structure.
    mutation(handle, |_| unsafe {
        windows_sys::Win32::System::Console::SetConsoleScreenBufferInfoEx(handle, info)
    })
}
/// Instrumented builds only: leave whole groups of APIs unpatched to attribute their cost.
#[cfg(feature = "profiling")]
static UNHOOKED: AtomicU32 = AtomicU32::new(0);
#[cfg(feature = "profiling")]
fn unhooked(name: &[u8]) -> bool {
    let mask = UNHOOKED.load(Ordering::Relaxed);
    let group = match name {
        b"ReadFile" | b"ReadConsoleW" | b"ReadConsoleA" | b"ReadConsoleInputW"
        | b"ReadConsoleInputA" => 1,
        b"GetConsoleMode" | b"SetConsoleMode" => 2,
        b"GetConsoleScreenBufferInfo" | b"GetConsoleScreenBufferInfoEx" => 4,
        b"CloseHandle" | b"DuplicateHandle" | b"SetStdHandle" => 8,
        b"CreateFileW" | b"CreateFileA" => 16,
        b"GetProcAddress" | b"LoadLibraryA" | b"LoadLibraryW" | b"LoadLibraryExA"
        | b"LoadLibraryExW" => 32,
        b"SetCurrentDirectoryW" | b"SetCurrentDirectoryA" => 64,
        b"SetConsoleCursorPosition" | b"SetConsoleCursorInfo" | b"SetConsoleTextAttribute" => 128,
        _ => 0,
    };
    mask & group != 0
}
pub(crate) fn replacement(name: &[u8]) -> usize {
    #[cfg(feature = "profiling")]
    if unhooked(name) {
        return 0;
    }
    match name {
        name if v7_hook::device::writes_native_cells(name)
            || v7_hook::device::reads_native_cells(name) =>
        {
            crate::cells::replacement(name)
        }
        b"SetConsoleWindowInfo" => window as *const () as usize,
        b"SetConsoleScreenBufferInfoEx" => screen_info as *const () as usize,
        b"ScrollConsoleScreenBufferW" => crate::scroll::wide as *const () as usize,
        b"ScrollConsoleScreenBufferA" => crate::scroll::narrow as *const () as usize,
        b"FillConsoleOutputCharacterW" => crate::grid::wide as *const () as usize,
        b"FillConsoleOutputCharacterA" => crate::grid::narrow as *const () as usize,
        b"FillConsoleOutputAttribute" => crate::grid::attributes as *const () as usize,
        b"SetConsoleCursorPosition" => crate::metadata::cursor as *const () as usize,
        b"SetConsoleCursorInfo" => crate::metadata::style as *const () as usize,
        b"SetConsoleTextAttribute" => crate::metadata::attributes as *const () as usize,
        b"GetConsoleScreenBufferInfo" => crate::query::info as *const () as usize,
        b"GetConsoleScreenBufferInfoEx" => crate::query::extended as *const () as usize,
        b"ReadConsoleW" => crate::reader::wide as *const () as usize,
        b"ReadConsoleA" => crate::reader::narrow as *const () as usize,
        b"ReadConsoleInputW" => crate::reader::input_wide as *const () as usize,
        b"ReadConsoleInputA" => crate::reader::input_narrow as *const () as usize,
        b"ReadFile" => crate::reader::file as *const () as usize,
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
        b"ShowWindow" => crate::window::show as *const () as usize,
        b"ShowWindowAsync" => crate::window::show_async as *const () as usize,
        b"SetWindowPos" => crate::window::position as *const () as usize,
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
                && ORIGINALS.is_original(bytes, original.map_or(0, |f| f as *const () as usize))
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
            resolve_user32();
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

/// One loaded image, as the process module list reports it.
struct Module {
    handle: HMODULE,
    base: *mut u8,
    size: u32,
}
fn patch_modules() -> (u32, u32, u32) {
    // The module list is read directly: a toolhelp snapshot of the same list costs
    // most of a millisecond in every injected process.
    const MODULES_MAX: usize = 512;
    // SAFETY: Bounded caller-owned arrays; every module is pinned before inspection.
    unsafe {
        let process = GetCurrentProcess();
        let mut handles: [HMODULE; MODULES_MAX] = [null_mut(); MODULES_MAX];
        let mut bytes = 0;
        if K32EnumProcessModules(
            process,
            handles.as_mut_ptr(),
            u32::try_from(size_of_val(&handles)).unwrap_or(0),
            &raw mut bytes,
        ) == 0
        {
            return (0, 0, 1);
        }
        let count = bytes as usize / size_of::<HMODULE>();
        let mut report = (0, 0, 0);
        if count > MODULES_MAX {
            report.2 += 1;
        }
        for handle in handles.iter().take(count) {
            let mut information: MODULEINFO = core::mem::zeroed();
            if K32GetModuleInformation(
                process,
                *handle,
                &raw mut information,
                u32::try_from(size_of::<MODULEINFO>()).unwrap_or(0),
            ) == 0
            {
                // Unloaded between the two calls: nothing left to patch.
                continue;
            }
            let result = patch_entry(&Module {
                handle: *handle,
                base: information.lpBaseOfDll.cast(),
                size: information.SizeOfImage,
            });
            report.0 += u32::from(result.0 > 0);
            report.1 += result.0;
            report.2 += result.1;
        }
        report
    }
}
unsafe fn patch_entry(entry: &Module) -> (u32, u32) {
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
        if excluded.contains(&entry.handle) {
            return (0, 0);
        }
        let mut pinned = null_mut();
        if GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
            entry.base.cast(),
            &raw mut pinned,
        ) == 0
        {
            return (0, 1);
        }
        let result = if pinned == entry.handle {
            patch_image(entry)
        } else {
            (0, 1)
        };
        FreeLibrary(pinned);
        result
    }
}

/// Import tables read through a few cached pages of the pinned module. Copies keep
/// Rust references off the IAT while it is written, and `ReadProcessMemory` turns an
/// unreadable page into a reported failure rather than a fault in the host process.
struct Mapped {
    base: usize,
    size: usize,
    pages: [[u8; Mapped::PAGE]; Mapped::CACHED],
    offsets: [usize; Mapped::CACHED],
    next: usize,
}
impl Mapped {
    const PAGE: usize = 4096;
    const CACHED: usize = 6;
    fn page(&mut self, offset: usize) -> Result<&[u8; Self::PAGE], imports::Error> {
        if let Some(index) = self.offsets.iter().position(|cached| *cached == offset) {
            return self.pages.get(index).ok_or(imports::Error::InvalidImage);
        }
        let index = self.next;
        self.next = (self.next + 1) % Self::CACHED;
        let bytes = Self::PAGE.min(self.size.saturating_sub(offset));
        let page = self
            .pages
            .get_mut(index)
            .ok_or(imports::Error::InvalidImage)?;
        let slot = self
            .offsets
            .get_mut(index)
            .ok_or(imports::Error::InvalidImage)?;
        *slot = usize::MAX;
        let mut read = 0;
        // SAFETY: The destination page is private and at least `bytes` long; the OS validates the source.
        if bytes == 0
            || unsafe {
                ReadProcessMemory(
                    GetCurrentProcess(),
                    (self.base + offset) as *const c_void,
                    page.as_mut_ptr().cast(),
                    bytes,
                    &raw mut read,
                )
            } == 0
            || read != bytes
        {
            return Err(imports::Error::InvalidImage);
        }
        *slot = offset;
        Ok(page)
    }
}
impl imports::Image for Mapped {
    fn copy(&mut self, offset: usize, output: &mut [u8]) -> Result<(), imports::Error> {
        let end = offset
            .checked_add(output.len())
            .filter(|end| *end <= self.size)
            .ok_or(imports::Error::InvalidImage)?;
        let mut position = offset;
        let mut written = 0;
        while position < end {
            let within = position % Self::PAGE;
            let count = (Self::PAGE - within).min(end - position);
            let page = self.page(position - within)?;
            output
                .get_mut(written..written + count)
                .ok_or(imports::Error::InvalidImage)?
                .copy_from_slice(
                    page.get(within..within + count)
                        .ok_or(imports::Error::InvalidImage)?,
                );
            position += count;
            written += count;
        }
        Ok(())
    }
    fn len(&self) -> usize {
        self.size
    }
}
unsafe fn patch_image(entry: &Module) -> (u32, u32) {
    const IMAGE_BYTES_MAX: u32 = 128 * 1024 * 1024;
    if entry.size == 0 || entry.size > IMAGE_BYTES_MAX {
        return (0, 1);
    }
    // 24 KiB of page copies on the stack of the injected thread, which has the
    // default 1 MiB reserve; the DLL has no allocator to put them elsewhere.
    #[allow(clippy::large_stack_arrays)]
    let mut image = Mapped {
        base: entry.base as usize,
        size: entry.size as usize,
        pages: [[0; Mapped::PAGE]; Mapped::CACHED],
        offsets: [usize::MAX; Mapped::CACHED],
        next: 0,
    };
    // SAFETY: The caller pinned this module for the whole walk.
    unsafe { apply_imports(entry, &mut image) }
}
unsafe fn apply_imports(entry: &Module, image: &mut Mapped) -> (u32, u32) {
    let mut slots = 0;
    let mut failures = 0;
    let lock = LOCK.load(Ordering::Acquire);
    // SAFETY: One patcher owns page protections and slot replacement until all
    // original protections have been restored. Native exports bypass our IAT.
    if !matches!(unsafe { WaitForSingleObject(lock, 10000) }, 0 | 0x80) {
        return (0, 1);
    }
    let Some(page_size) = (unsafe { native_page_size() }) else {
        unsafe {
            ReleaseMutex(lock);
        }
        return (0, 1);
    };
    let mut page: Option<Protected> = None;
    // SAFETY: Import data is copied out before each slot write; the module stays pinned throughout.
    // Nothing below may take the loader lock (GetModuleHandle, GetProcAddress): a thread
    // that holds it waits for LOCK when a DLL's initialization calls LoadLibrary.
    let result = imports::visit(image, |name, offset| unsafe {
        let address = replacement(name);
        if address == 0 {
            return;
        }
        let Some(originals) = ORIGINALS.get(name) else {
            // A replacement missing from v7_hook::originals::REPLACED.
            failures += 1;
            return;
        };
        let slot = (entry.base as usize + offset) as *mut u8;
        let current = v7_hook::slot::load(slot);
        if current == address {
            slots += 1;
            return;
        }
        // Same-named exports belonging to third-party libraries are outside this hook's scope.
        if !originals.contains(&current) || current == 0 {
            return;
        }
        if !protect_page(&mut page, page_size, slot as usize) {
            failures += 1;
            return;
        }
        if v7_hook::slot::exchange(slot, current, address).is_err() {
            failures += 1;
        } else {
            slots += 1;
        }
    });
    // SAFETY: Every modified slot lies in this one range; its original
    // protection was obtained before the first write to it.
    unsafe {
        if !restore_page(page) {
            failures += 1;
        }
        ReleaseMutex(lock);
    }
    if result.is_err() {
        failures += 1;
    }
    (slots, failures)
}

// Page protection is shared by neighboring IAT slots. The caller owns LOCK
// throughout selection and restoration. A slot is 4-byte aligned at least, so it
// may straddle two pages of the same section (imports::slot_pages).
#[derive(Clone, Copy)]
struct Protected {
    base: usize,
    length: usize,
    previous: u32,
}
unsafe fn native_page_size() -> Option<usize> {
    let mut system: windows_sys::Win32::System::SystemInformation::SYSTEM_INFO =
        unsafe { core::mem::zeroed() };
    unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemInfo(&raw mut system);
    }
    let size = system.dwPageSize as usize;
    (size.is_power_of_two() && size >= 8).then_some(size)
}
unsafe fn restore_page(page: Option<Protected>) -> bool {
    page.is_none_or(|range| {
        let mut ignored = 0;
        // SAFETY: The caller retains this pinned image range and its original protection.
        unsafe {
            VirtualProtect(
                range.base as *mut c_void,
                range.length,
                range.previous,
                &raw mut ignored,
            ) != 0
        }
    })
}
unsafe fn protect_page(page: &mut Option<Protected>, size: usize, slot: usize) -> bool {
    let (base, length) = imports::slot_pages(slot, size);
    if page.is_some_and(|range| range.base <= base && base + length <= range.base + range.length) {
        return true;
    }
    // SAFETY: The caller exclusively owns page protection changes under LOCK.
    if !unsafe { restore_page(*page) } {
        return false;
    }
    *page = None;
    let mut previous = 0;
    // SAFETY: The slot's pages lie wholly inside one section of a pinned image, so
    // they share one protection, which `previous` restores.
    if unsafe {
        VirtualProtect(
            base as *mut c_void,
            length,
            PAGE_READWRITE,
            &raw mut previous,
        )
    } == 0
    {
        return false;
    }
    *page = Some(Protected {
        base,
        length,
        previous,
    });
    true
}

/// Whether user32's originals are resolved; it may load after the hook starts.
static USER32_RESOLVED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
fn export(module: HMODULE, name: &[u8]) -> usize {
    if module.is_null() {
        return 0;
    }
    // SAFETY: A resident module and a NUL-terminated name.
    unsafe { GetProcAddress(module, name.as_ptr()) }.map_or(0, |f| f as *const () as usize)
}
/// Look up every replaced API's kernel32, kernelbase and (when loaded) user32 export once.
/// # Safety
/// Call before the first patch, holding no hook lock: the lookups take the loader lock.
unsafe fn resolve_originals() {
    // SAFETY: Resident system modules only (GetModuleHandle never loads); names arrive terminated.
    unsafe {
        let modules = [
            GetModuleHandleW(windows_sys::w!("kernel32.dll")),
            GetModuleHandleW(windows_sys::w!("kernelbase.dll")),
            GetModuleHandleW(windows_sys::w!("user32.dll")),
        ];
        ORIGINALS.fill(|library, name| {
            modules
                .get(library)
                .map_or(0, |module| export(*module, name))
        });
        let resolved = modules
            .get(v7_hook::originals::USER32)
            .is_some_and(|module| !module.is_null());
        USER32_RESOLVED.store(resolved, Ordering::Release);
    }
}
/// user32's own export of a replaced window API, or 0 while user32 is unresolved.
pub(crate) fn user32(name: &[u8]) -> usize {
    ORIGINALS
        .get(name)
        .and_then(|originals| originals.get(v7_hook::originals::USER32).copied())
        .unwrap_or(0)
}
/// Resolve user32's originals once it has loaded, before the rescan that patches the
/// window APIs. Runs after `LoadLibrary` returned and before LOCK is taken, so the
/// loader lock is never requested under LOCK.
fn resolve_user32() {
    if USER32_RESOLVED.load(Ordering::Acquire) {
        return;
    }
    // SAFETY: GetModuleHandle reports a resident module and never loads one.
    let module = unsafe { GetModuleHandleW(windows_sys::w!("user32.dll")) };
    if module.is_null() {
        return;
    }
    ORIGINALS.fill_library(v7_hook::originals::USER32, |name| export(module, name));
    USER32_RESOLVED.store(true, Ordering::Release);
}
