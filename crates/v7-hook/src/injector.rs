//! Suspended x64 process injection. The caller retains ownership and suspension policy.
use core::{
    ffi::c_void,
    mem::{size_of, size_of_val, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
    System::{
        Diagnostics::{
            Debug::{FlushInstructionCache, ReadProcessMemory, WriteProcessMemory},
            ToolHelp::{
                CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW,
                TH32CS_SNAPMODULE,
            },
        },
        LibraryLoader::{GetModuleHandleW, GetProcAddress},
        Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_READWRITE,
            VirtualAllocEx, VirtualFreeEx, VirtualProtectEx,
        },
        Threading::{CreateRemoteThread, IsWow64Process, WaitForSingleObject},
    },
};

pub mod apc;

/// Injection must be followed by the target's initialization/coverage handshake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Loaded {
    /// Target loader returned; this does not mean hook coverage is ready.
    AwaitingAcknowledgment,
    /// Target explicitly acknowledged complete interception coverage.
    Acknowledged,
    /// x86 targets remain wholly on the scraper path.
    Wow64Skipped,
}

/// Failures leave the main thread's suspension count unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    OperatingSystem(u32),
    Timeout,
    InvalidImage,
    MissingExport,
    InvalidPath,
    Coverage {
        modules: u32,
        slots: u32,
        failures: u32,
        status: u32,
    },
}

/// Load an absolute UTF-16 DLL path into a same-session suspended child.
/// # Safety
/// `process` must be a live x64 process handle with VM/query/thread rights. The
/// caller must keep its main thread suspended until acknowledgment or fallback.
/// # Errors
/// Returns OS/PE/timeout errors. On timeout remote memory is deliberately retained
/// because a live thread can still reference it; process teardown reclaims it.
pub unsafe fn load(process: HANDLE, process_id: u32, path: &[u16]) -> Result<Loaded, Error> {
    validate_path(path)?;
    let mut wow = 0;
    // SAFETY: Caller supplies a query-capable live process handle.
    if unsafe { IsWow64Process(process, &raw mut wow) } == 0 {
        return Err(os_error());
    }
    if wow != 0 {
        return Ok(Loaded::Wow64Skipped);
    }
    // SAFETY: The helper runs only in the caller-owned suspended target.
    unsafe {
        let loader_started = crate::perf::ticks();
        initialize_loader(process)?;
        crate::perf::injection(0, crate::perf::ticks().saturating_sub(loader_started));
    }
    // SAFETY: Snapshot and reads refer to that same target.
    let address =
        unsafe { remote_export(process, process_id, "kernel32.dll", b"LoadLibraryW", 0)? };
    let bytes = path.len() * 2;
    // SAFETY: The source slice is initialized; target allocation is private.
    let allocation = unsafe { remote_copy(process, path.as_ptr().cast(), bytes, PAGE_READWRITE)? };
    // SAFETY: Export resolution validated an address in the target image.
    let result = unsafe { run_thread(process, address, allocation) };
    if result != Err(Error::Timeout) {
        // SAFETY: No target thread still reads this allocation.
        unsafe {
            VirtualFreeEx(process, allocation, 0, MEM_RELEASE);
        }
    }
    result.map(|()| Loaded::AwaitingAcknowledgment)
}

/// Load an absolute UTF-16 DLL path (NUL-terminated) into a running,
/// same-session x64 process with a remote `LoadLibraryW` thread, and return
/// the module's base address there (`file` is the DLL's file name). `None`:
/// a WOW64 process, which is never loaded into. The default-terminal watcher
/// uses this for Explorer (ADR 0015); `DllMain` of such a DLL must do nothing.
/// # Safety
/// `process` must be a live process handle with create-thread, VM and query
/// rights, and `process_id` its id.
/// # Errors
/// Returns OS/PE/timeout errors. On timeout the path's remote copy is kept
/// because the loader thread may still read it.
pub unsafe fn load_running(
    process: HANDLE,
    process_id: u32,
    path: &[u16],
    file: &str,
) -> Result<Option<usize>, Error> {
    validate_path(path)?;
    let mut wow = 0;
    // SAFETY: Caller supplies a query-capable live process handle.
    if unsafe { IsWow64Process(process, &raw mut wow) } == 0 {
        return Err(os_error());
    }
    if wow != 0 {
        return Ok(None);
    }
    // SAFETY: Snapshot and checked reads of the caller's target.
    let address =
        unsafe { remote_export(process, process_id, "kernel32.dll", b"LoadLibraryW", 0)? };
    // SAFETY: The path is readable for its length; the copy is owned here.
    let allocation = unsafe {
        remote_copy(
            process,
            path.as_ptr().cast(),
            size_of_val(path),
            PAGE_READWRITE,
        )?
    };
    // SAFETY: LoadLibraryW has the thread entry ABI; its argument is the copy.
    let result = unsafe { run_thread(process, address, allocation) };
    if result != Err(Error::Timeout) {
        // SAFETY: The finished loader thread no longer reads the path.
        unsafe {
            VirtualFreeEx(process, allocation, 0, MEM_RELEASE);
        }
    }
    result?;
    // SAFETY: Snapshot of the same target.
    unsafe { module(process_id, file) }.map(Some)
}

/// The base address of the module named `file` in a process, if loaded.
/// # Safety
/// `process_id` names a process the caller may snapshot.
#[must_use]
pub unsafe fn module_base(process_id: u32, file: &str) -> Option<usize> {
    // SAFETY: Forwarded caller contract.
    unsafe { module(process_id, file) }.ok()
}

/// Run the function at `address` in the process on a new thread, with a copy
/// of `data` as its argument (or none), and return the thread's exit code.
/// # Safety
/// `address` must be a thread entry point (`extern "system" fn(*mut c_void)
/// -> u32`) in that process, and `process` a handle with thread and VM rights.
/// # Errors
/// Returns OS errors, or `Timeout` when the thread runs over 10 s (its copy of
/// `data` is then kept).
pub unsafe fn call(process: HANDLE, address: usize, data: &[u8]) -> Result<u32, Error> {
    if data.is_empty() {
        // SAFETY: Forwarded caller contract.
        return unsafe { run_thread_code(process, address, null_mut()) };
    }
    // SAFETY: The data is readable for its length; the copy is owned here.
    let allocation =
        unsafe { remote_copy(process, data.as_ptr().cast(), data.len(), PAGE_READWRITE)? };
    // SAFETY: Forwarded caller contract; the argument is the copy.
    let result = unsafe { run_thread_code(process, address, allocation) };
    if result != Err(Error::Timeout) {
        // SAFETY: The finished thread no longer reads the copy.
        unsafe {
            VirtualFreeEx(process, allocation, 0, MEM_RELEASE);
        }
    }
    result
}

fn validate_path(path: &[u16]) -> Result<(), Error> {
    if path.last() != Some(&0) || path.len() > 32768 || path.len() < 4 {
        return Err(Error::InvalidPath);
    }
    let body = path.get(..path.len() - 1).ok_or(Error::InvalidPath)?;
    let drive = path.get(1) == Some(&u16::from(b':')) && path.get(2) == Some(&u16::from(b'\\'));
    let unc = path.first() == Some(&u16::from(b'\\')) && path.get(1) == Some(&u16::from(b'\\'));
    if body.contains(&0) || !(drive || unc) {
        return Err(Error::InvalidPath);
    }
    Ok(())
}

fn os_error() -> Error {
    // SAFETY: Reading thread-local LastError requires no precondition.
    Error::OperatingSystem(unsafe { GetLastError() })
}

unsafe fn initialize_loader(process: HANDLE) -> Result<(), Error> {
    // Own x64 ThreadProc: xor eax,eax; ret. No imports, arguments, or stack frame.
    let code = [0x31u8, 0xc0, 0xc3];
    // SAFETY: All source bytes are readable and the target allocation is owned here.
    let allocation =
        unsafe { remote_copy(process, code.as_ptr().cast(), code.len(), PAGE_EXECUTE_READ)? };
    // SAFETY: The bytes implement the Windows x64 thread entry ABI.
    let result = unsafe { run_thread(process, allocation as usize, null_mut()) };
    if result != Err(Error::Timeout) {
        // SAFETY: A completed/failed creation cannot access the allocation.
        unsafe {
            VirtualFreeEx(process, allocation, 0, MEM_RELEASE);
        }
    }
    result
}

unsafe fn remote_copy(
    process: HANDLE,
    source: *const c_void,
    bytes: usize,
    protection: u32,
) -> Result<*mut c_void, Error> {
    // SAFETY: The process handle has VM rights and size is bounded by the caller.
    let allocation = unsafe {
        VirtualAllocEx(
            process,
            null(),
            bytes,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        )
    };
    if allocation.is_null() {
        return Err(os_error());
    }
    let mut written = 0;
    let mut previous = 0;
    // SAFETY: The destination is a newly allocated region of at least bytes length.
    let valid = unsafe {
        WriteProcessMemory(process, allocation, source, bytes, &raw mut written) != 0
            && written == bytes
            && (protection == PAGE_READWRITE
                || (VirtualProtectEx(process, allocation, bytes, protection, &raw mut previous)
                    != 0
                    && FlushInstructionCache(process, allocation, bytes) != 0))
    };
    if !valid {
        let error = os_error();
        // SAFETY: No thread has been started against this allocation.
        unsafe {
            VirtualFreeEx(process, allocation, 0, MEM_RELEASE);
        }
        return Err(error);
    }
    Ok(allocation)
}

unsafe fn run_thread(process: HANDLE, address: usize, parameter: *mut c_void) -> Result<(), Error> {
    // SAFETY: Forwarded caller contract.
    unsafe { run_thread_code(process, address, parameter) }.map(|_| ())
}

/// As `run_thread`, returning the thread's exit code.
unsafe fn run_thread_code(
    process: HANDLE,
    address: usize,
    parameter: *mut c_void,
) -> Result<u32, Error> {
    // SAFETY: Caller validated an x64 ThreadProc in the target address space.
    let entry = unsafe {
        core::mem::transmute::<usize, unsafe extern "system" fn(*mut c_void) -> u32>(address)
    };
    // SAFETY: Entry and parameter refer to target-owned executable/data allocations.
    let thread =
        unsafe { CreateRemoteThread(process, null(), 0, Some(entry), parameter, 0, null_mut()) };
    if thread.is_null() {
        return Err(os_error());
    }
    // SAFETY: thread is an owned live kernel handle.
    let wait = unsafe { WaitForSingleObject(thread, 10000) };
    let mut code = 0;
    // WAIT_FAILED also leaves completion unknown; retain remote allocations.
    // SAFETY: A finished thread's exit code into a local.
    let result = if wait == WAIT_OBJECT_0
        && unsafe {
            windows_sys::Win32::System::Threading::GetExitCodeThread(thread, &raw mut code)
        } != 0
    {
        Ok(code)
    } else {
        Err(Error::Timeout)
    };
    // SAFETY: Closing a handle does not terminate its running thread.
    unsafe {
        CloseHandle(thread);
    }
    result
}

unsafe fn module(process_id: u32, name: &str) -> Result<usize, Error> {
    // SAFETY: Snapshot queries the caller-selected child and does not mutate it.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, process_id) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(os_error());
    }
    // SAFETY: MODULEENTRY32W permits zero initialization followed by dwSize.
    let mut entry: MODULEENTRY32W = unsafe { zeroed() };
    entry.dwSize = u32::try_from(size_of::<MODULEENTRY32W>()).map_err(|_| Error::InvalidImage)?;
    let mut found = None;
    // SAFETY: entry has the correct size and snapshot is live.
    let mut valid = unsafe { Module32FirstW(snapshot, &raw mut entry) } != 0;
    for _ in 0..4096 {
        if !valid {
            break;
        }
        if module_name(&entry.szModule, name) {
            found = Some(entry.modBaseAddr as usize);
            break;
        }
        // SAFETY: entry and snapshot remain valid for enumeration.
        valid = unsafe { Module32NextW(snapshot, &raw mut entry) } != 0;
    }
    // SAFETY: This function owns snapshot.
    unsafe {
        CloseHandle(snapshot);
    }
    found.ok_or(Error::MissingExport)
}

fn module_name(wide: &[u16], name: &str) -> bool {
    let length = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    length == name.len()
        && wide
            .iter()
            .take(length)
            .zip(name.bytes())
            .all(|(&a, b)| u8::try_from(a).is_ok_and(|a| a.eq_ignore_ascii_case(&b)))
}

unsafe fn read<const N: usize>(process: HANDLE, address: usize) -> Result<[u8; N], Error> {
    let mut bytes = [0; N];
    let mut count = 0;
    // SAFETY: Local destination is exactly N bytes; kernel validates the remote source.
    if unsafe {
        ReadProcessMemory(
            process,
            address as _,
            bytes.as_mut_ptr().cast(),
            N,
            &raw mut count,
        )
    } == 0
        || count != N
    {
        return Err(os_error());
    }
    Ok(bytes)
}

unsafe fn number(process: HANDLE, address: usize) -> Result<usize, Error> {
    // SAFETY: Reads are checked by ReadProcessMemory.
    Ok(u32::from_le_bytes(unsafe { read(process, address)? }) as usize)
}

unsafe fn remote_export(
    process: HANDLE,
    pid: u32,
    library: &str,
    name: &[u8],
    depth: u32,
) -> Result<usize, Error> {
    if depth > 4 {
        return Err(Error::InvalidImage);
    }
    // SAFETY: All target accesses below use checked ReadProcessMemory.
    unsafe {
        let base = module(pid, library)?;
        if read::<2>(process, base)? != *b"MZ" {
            return Err(Error::InvalidImage);
        }
        let pe = base + number(process, base + 0x3c)?;
        if read::<4>(process, pe)? != *b"PE\0\0" || read::<2>(process, pe + 24)? != [0x0b, 0x02] {
            return Err(Error::InvalidImage);
        }
        let image_end = base
            .checked_add(number(process, pe + 24 + 56)?)
            .ok_or(Error::InvalidImage)?;
        let rva = number(process, pe + 24 + 112)?;
        let size = number(process, pe + 24 + 116)?;
        if rva == 0 {
            return Err(Error::MissingExport);
        }
        let export = base + rva;
        let count = number(process, export + 24)?;
        if count > 65536 {
            return Err(Error::InvalidImage);
        }
        let functions = base + number(process, export + 28)?;
        let names = base + number(process, export + 32)?;
        let ordinals = base + number(process, export + 36)?;
        // The PE specification sorts export-name pointers lexically. A bounded
        // binary search avoids thousands of cross-process reads at every launch.
        let (mut lower, mut upper) = (0, count);
        for _ in 0..17 {
            if lower >= upper {
                break;
            }
            let index = lower + (upper - lower) / 2;
            let string = base
                .checked_add(number(process, names + index * 4)?)
                .ok_or(Error::InvalidImage)?;
            match remote_compare(process, string, name, image_end)? {
                core::cmp::Ordering::Less => {
                    lower = index + 1;
                    continue;
                }
                core::cmp::Ordering::Greater => {
                    upper = index;
                    continue;
                }
                core::cmp::Ordering::Equal => {}
            }
            let ordinal = u16::from_le_bytes(read(process, ordinals + index * 2)?) as usize;
            if ordinal >= number(process, export + 20)? {
                return Err(Error::InvalidImage);
            }
            let target = number(process, functions + ordinal * 4)?;
            if target >= rva && target - rva < size {
                return forwarder(process, pid, base + target, depth + 1);
            }
            return Ok(base + target);
        }
    }
    Err(Error::MissingExport)
}

unsafe fn remote_compare(
    process: HANDLE,
    address: usize,
    expected: &[u8],
    image_end: usize,
) -> Result<core::cmp::Ordering, Error> {
    let length =
        (expected.len() + 1).min(image_end.checked_sub(address).ok_or(Error::InvalidImage)?);
    let mut bytes = [0; 256];
    let output = bytes.get_mut(..length).ok_or(Error::InvalidImage)?;
    let mut count = 0;
    // SAFETY: The destination is bounded scratch and the source range stays inside the mapped image.
    if unsafe {
        ReadProcessMemory(
            process,
            address as *const c_void,
            output.as_mut_ptr().cast(),
            length,
            &raw mut count,
        )
    } == 0
        || count != length
    {
        return Err(os_error());
    }
    for (index, &byte) in expected.iter().enumerate() {
        match output.get(index).ok_or(Error::InvalidImage)?.cmp(&byte) {
            core::cmp::Ordering::Equal => {}
            result => return Ok(result),
        }
    }
    Ok(
        if *output.get(expected.len()).ok_or(Error::InvalidImage)? == 0 {
            core::cmp::Ordering::Equal
        } else {
            core::cmp::Ordering::Greater
        },
    )
}

unsafe fn forwarder(process: HANDLE, pid: u32, address: usize, depth: u32) -> Result<usize, Error> {
    let mut bytes = [0; 256];
    let mut length = 0;
    for (index, byte) in bytes.iter_mut().enumerate() {
        // SAFETY: Remote reads are individually checked.
        *byte = unsafe { read::<1>(process, address + index)? }[0];
        if *byte == 0 {
            length = index;
            break;
        }
    }
    assert!(length <= bytes.len());
    let forward = bytes.get(..length).ok_or(Error::InvalidImage)?;
    let split = forward
        .iter()
        .position(|&b| b == b'.')
        .ok_or(Error::InvalidImage)?;
    let mut library = [0; 260];
    let stem = forward.get(..split).ok_or(Error::InvalidImage)?;
    library
        .get_mut(..split)
        .ok_or(Error::InvalidImage)?
        .copy_from_slice(stem);
    library
        .get_mut(split..split + 4)
        .ok_or(Error::InvalidImage)?
        .copy_from_slice(b".dll");
    let library = core::str::from_utf8(library.get(..split + 4).ok_or(Error::InvalidImage)?)
        .map_err(|_| Error::InvalidImage)?;
    let name = forward.get(split + 1..).ok_or(Error::InvalidImage)?;
    // Ordinal forwarders fail closed; LoadLibraryW uses named forwards on supported guests.
    if name.first() == Some(&b'#') {
        return Err(Error::MissingExport);
    }
    // SAFETY: The recursion has an explicit depth cap and all reads remain checked.
    unsafe { remote_export(process, pid, library, name, depth) }
}

/// Load the DLL, invoke its initialization entry, and require complete coverage acknowledgment.
/// # Safety
/// The same live suspended process and VM/thread rights required by `load` apply.
/// # Errors
/// Returns load, remote-call, readback, or coverage errors. Partial initialization
/// is returned as `Error::Coverage`, never as successful production injection.
pub unsafe fn initialize(
    process: HANDLE,
    process_id: u32,
    path: &[u16],
    _module_name: &str,
    configuration: &crate::initialization::Initialization,
) -> Result<Loaded, Error> {
    validate_path(path)?;
    let mut wow = 0;
    // SAFETY: Caller retains the query-capable suspended target through this call.
    unsafe {
        if IsWow64Process(process, &raw mut wow) == 0 {
            return Err(os_error());
        }
        if wow != 0 {
            return Ok(Loaded::Wow64Skipped);
        }
        let loader_started = crate::perf::ticks();
        initialize_loader(process)?;
        crate::perf::injection(0, crate::perf::ticks().saturating_sub(loader_started));
        // The target is the same user: hand it our descriptor instead of a token query.
        let mut configuration = *configuration;
        if let Ok(security) = crate::security::UserSecurity::current() {
            configuration.security = security.wire();
        }
        let report = initialize_combined(process, process_id, path, &configuration)?;
        if !report.ready() {
            return Err(Error::Coverage {
                modules: report.modules,
                slots: report.slots,
                failures: report.failures,
                status: report.status,
            });
        }
        Ok(Loaded::Acknowledged)
    }
}

// Original x64 ThreadProc: retain the argument in RBX, reserve shadow space,
// LoadLibraryW(path), GetProcAddress(module, name), initialize(configuration).
// Both null results return without calling through an invalid address. The
// caller independently requires the complete coverage report after completion.
const INITIALIZE_CODE: [u8; 46] = [
    0x53, // push rbx
    0x48, 0x83, 0xec, 0x20, // sub rsp, 32
    0x48, 0x89, 0xcb, // mov rbx, rcx
    0x48, 0x8b, 0x4b, 0x10, // mov rcx, [rbx+16] (path)
    0xff, 0x13, // call [rbx] (LoadLibraryW)
    0x48, 0x85, 0xc0, // test rax, rax
    0x74, 0x15, // jz cleanup
    0x48, 0x89, 0xc1, // mov rcx, rax (module)
    0x48, 0x8b, 0x53, 0x18, // mov rdx, [rbx+24] (export name)
    0xff, 0x53, 0x08, // call [rbx+8] (GetProcAddress)
    0x48, 0x85, 0xc0, // test rax, rax
    0x74, 0x06, // jz cleanup
    0x48, 0x8b, 0x4b, 0x20, // mov rcx, [rbx+32] (configuration)
    0xff, 0xd0, // call rax
    0x48, 0x83, 0xc4, 0x20, // add rsp, 32
    0x5b, // pop rbx
    0xc3, // ret
];
unsafe fn initialize_combined(
    process: HANDLE,
    process_id: u32,
    path: &[u16],
    configuration: &crate::initialization::Initialization,
) -> Result<crate::initialization::Initialization, Error> {
    let mut allocations = [null_mut(); 5];
    let [path_slot, name_slot, config_slot, arguments_slot, code_slot] = &mut allocations;
    // SAFETY: All addresses come from this initialized suspended target. These
    // private allocations remain mapped until the remote thread completes.
    let result = unsafe {
        (|| {
            let exports_started = crate::perf::ticks();
            let (load, get) = match shared_exports(process) {
                Some(addresses) => addresses,
                None => (
                    remote_export(process, process_id, "kernel32.dll", b"LoadLibraryW", 0)?,
                    remote_export(process, process_id, "kernel32.dll", b"GetProcAddress", 0)?,
                ),
            };
            crate::perf::injection(1, crate::perf::ticks().saturating_sub(exports_started));
            let setup_started = crate::perf::ticks();
            *path_slot = remote_copy(
                process,
                path.as_ptr().cast(),
                path.len() * 2,
                PAGE_READWRITE,
            )?;
            let name = b"Voyager7HookInitialize\0";
            *name_slot = remote_copy(process, name.as_ptr().cast(), name.len(), PAGE_READWRITE)?;
            let bytes = size_of::<crate::initialization::Initialization>();
            *config_slot = remote_copy(
                process,
                core::ptr::from_ref(configuration).cast(),
                bytes,
                PAGE_READWRITE,
            )?;
            let arguments = [
                load,
                get,
                *path_slot as usize,
                *name_slot as usize,
                *config_slot as usize,
            ];
            *arguments_slot = remote_copy(
                process,
                arguments.as_ptr().cast(),
                size_of_val(&arguments),
                PAGE_READWRITE,
            )?;
            *code_slot = remote_copy(
                process,
                INITIALIZE_CODE.as_ptr().cast(),
                INITIALIZE_CODE.len(),
                PAGE_EXECUTE_READ,
            )?;
            crate::perf::injection(2, crate::perf::ticks().saturating_sub(setup_started));
            let thread_started = crate::perf::ticks();
            run_thread(process, *code_slot as usize, *arguments_slot)?;
            crate::perf::injection(3, crate::perf::ticks().saturating_sub(thread_started));
            let readback_started = crate::perf::ticks();
            let report = read_initialization(process, *config_slot)?;
            crate::perf::injection(4, crate::perf::ticks().saturating_sub(readback_started));
            Ok(report)
        })()
    };
    if result != Err(Error::Timeout) {
        for allocation in allocations {
            if !allocation.is_null() {
                // SAFETY: No live remote thread can access these private allocations.
                unsafe {
                    VirtualFreeEx(process, allocation, 0, MEM_RELEASE);
                }
            }
        }
    }
    result
}

/// A system library normally has one base per boot in every same-architecture
/// process. This is verified, never assumed: the target must map byte-identical
/// kernel32 headers at our base, and both entry points must lie inside that image.
/// Anything else returns None and the caller walks the target's export table.
unsafe fn shared_exports(process: HANDLE) -> Option<(usize, usize)> {
    // SAFETY: Same verified target-header contract as the shared cleanup export.
    unsafe { shared_exports_with_free(process).map(|(load, get, _)| (load, get)) }
}

unsafe fn shared_exports_with_free(process: HANDLE) -> Option<(usize, usize, Option<usize>)> {
    const HEADER_BYTES: usize = 1024;
    // SAFETY: kernel32 is a resident module of this process; all remote access is checked.
    unsafe {
        let module = GetModuleHandleW(windows_sys::w!("kernel32.dll"));
        if module.is_null() {
            return None;
        }
        let base = module as usize;
        let remote = read::<HEADER_BYTES>(process, base).ok()?;
        let local = core::slice::from_raw_parts(base as *const u8, HEADER_BYTES);
        if remote != *local {
            return None;
        }
        let pe = u32::from_le_bytes(local.get(0x3c..0x40)?.try_into().ok()?) as usize;
        let size = u32::from_le_bytes(local.get(pe + 80..pe + 84)?.try_into().ok()?) as usize;
        let inside = |name: &core::ffi::CStr| {
            GetProcAddress(module, name.as_ptr().cast())
                .map(|function| function as usize)
                .filter(|address| *address > base && *address - base < size)
        };
        Some((
            inside(c"LoadLibraryW")?,
            inside(c"GetProcAddress")?,
            inside(c"VirtualFree"),
        ))
    }
}

unsafe fn read_initialization(
    process: HANDLE,
    remote: *const c_void,
) -> Result<crate::initialization::Initialization, Error> {
    // SAFETY: Initialization contains integer fields and fixed integer arrays only.
    let mut report: crate::initialization::Initialization = unsafe { zeroed() };
    let mut read = 0;
    let bytes = size_of_val(&report);
    // SAFETY: The local destination has the stated size; the OS checks the remote range.
    if unsafe {
        ReadProcessMemory(
            process,
            remote,
            (&raw mut report).cast(),
            bytes,
            &raw mut read,
        )
    } == 0
        || read != bytes
    {
        return Err(os_error());
    }
    Ok(report)
}
