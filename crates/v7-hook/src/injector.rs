//! Suspended x64 process injection. The caller retains ownership and suspension policy.
use core::{
    ffi::c_void,
    mem::{size_of, zeroed},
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
        Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_READWRITE,
            VirtualAllocEx, VirtualFreeEx, VirtualProtectEx,
        },
        Threading::{CreateRemoteThread, IsWow64Process, WaitForSingleObject},
    },
};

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
    if path.last() != Some(&0) || path.len() > 32768 || path.len() < 4 {
        return Err(Error::InvalidPath);
    }
    let body = path.get(..path.len() - 1).ok_or(Error::InvalidPath)?;
    let drive = path.get(1) == Some(&u16::from(b':')) && path.get(2) == Some(&u16::from(b'\\'));
    let unc = path.first() == Some(&u16::from(b'\\')) && path.get(1) == Some(&u16::from(b'\\'));
    if body.contains(&0) || !(drive || unc) {
        return Err(Error::InvalidPath);
    }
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
        initialize_loader(process)?;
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
            && VirtualProtectEx(process, allocation, bytes, protection, &raw mut previous) != 0
            && FlushInstructionCache(process, allocation, bytes) != 0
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
    // WAIT_FAILED also leaves completion unknown; retain remote allocations.
    let result = if wait == WAIT_OBJECT_0 {
        Ok(())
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
        let rva = number(process, pe + 24 + 112)?;
        let size = number(process, pe + 24 + 116)?;
        if rva == 0 {
            return Err(Error::MissingExport);
        }
        let export = base + rva;
        let count = number(process, export + 24)?.min(65536);
        let functions = base + number(process, export + 28)?;
        let names = base + number(process, export + 32)?;
        let ordinals = base + number(process, export + 36)?;
        for index in 0..count {
            let string = base + number(process, names + index * 4)?;
            if !remote_name(process, string, name)? {
                continue;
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

unsafe fn remote_name(process: HANDLE, address: usize, expected: &[u8]) -> Result<bool, Error> {
    for (index, &byte) in expected.iter().chain(core::iter::once(&0)).enumerate() {
        // SAFETY: Remote reads are individually checked.
        if unsafe { read::<1>(process, address + index)? } != [byte] {
            return Ok(false);
        }
    }
    Ok(true)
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
    module_name: &str,
    configuration: crate::initialization::Initialization,
) -> Result<Loaded, Error> {
    // SAFETY: The caller supplies the same suspended target throughout initialization.
    unsafe {
        if load(process, process_id, path)? == Loaded::Wow64Skipped {
            return Ok(Loaded::Wow64Skipped);
        }
        let entry = remote_export(
            process,
            process_id,
            module_name,
            b"Voyager7HookInitialize",
            0,
        )?;
        let bytes = size_of::<crate::initialization::Initialization>();
        let remote = remote_copy(
            process,
            (&raw const configuration).cast(),
            bytes,
            PAGE_READWRITE,
        )?;
        let called = run_thread(process, entry, remote);
        if called == Err(Error::Timeout) {
            return called.map(|()| Loaded::AwaitingAcknowledgment);
        }
        let mut report = configuration;
        let mut read = 0;
        let copied = ReadProcessMemory(
            process,
            remote,
            (&raw mut report).cast(),
            bytes,
            &raw mut read,
        );
        let error = os_error();
        VirtualFreeEx(process, remote, 0, MEM_RELEASE);
        called?;
        if copied == 0 || read != bytes {
            return Err(error);
        }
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
