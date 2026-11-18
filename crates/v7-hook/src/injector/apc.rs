//! Pre-start APC rendezvous. The caller gets the main thread back suspended.
use super::{
    Error, HANDLE, IsWow64Process, Loaded, MEM_RELEASE, PAGE_EXECUTE_READ, PAGE_READWRITE,
    VirtualFreeEx, WriteProcessMemory, c_void, null_mut, os_error, read, read_initialization,
    remote_copy, remote_export, shared_exports_with_free, size_of_val, validate_path,
};
use windows_sys::Win32::System::{
    SystemInformation::GetTickCount64,
    Threading::{QueueUserAPC, ResumeThread, Sleep, SuspendThread},
};
core::arch::global_asm!(include_str!("apc.s"));
unsafe extern "C" {
    static v7_apc_start: u8;
    static v7_apc_end: u8;
}

/// Initialize through the suspended main thread rather than creating a thread.
/// # Safety
/// The caller owns a newly created x64 child's process and primary thread, whose
/// suspension count is exactly one. They stay live throughout this call.
/// # Errors
/// Returns checked OS, path, timeout and coverage errors, restoring suspension.
/// On an uncertain callback lifetime, remote allocations remain until teardown.
pub unsafe fn initialize(
    process: HANDLE,
    thread: HANDLE,
    pid: u32,
    path: &[u16],
    configuration: &crate::initialization::Initialization,
) -> Result<Loaded, Error> {
    validate_path(path)?;
    // SAFETY: All operations use caller-owned handles and checked remote ranges.
    unsafe {
        let mut wow = 0;
        if IsWow64Process(process, &raw mut wow) == 0 {
            return Err(os_error());
        }
        if wow != 0 {
            return Ok(Loaded::Wow64Skipped);
        }
        let mut config = *configuration;
        if let Ok(security) = crate::security::UserSecurity::current() {
            config.security = security.wire();
        }
        let loader_started = crate::perf::ticks();
        let (code, state) = queue(process, thread)?;
        let mut allocations = [null_mut(); 3];
        let result = (|| {
            wait_stage(process, state, 1)?;
            crate::perf::injection(0, crate::perf::ticks().saturating_sub(loader_started));
            #[cfg(feature = "fault-tests")]
            fault_rendezvous(process, pid, state)?;
            exchange(process, pid, path, &config, state, code, &mut allocations)
        })();
        // The callback is held before returning to the application. Restore the
        // original suspension before allowing it to leave and reclaim its pages.
        if SuspendThread(thread) == u32::MAX {
            return Err(os_error());
        }
        command(process, state, 3)?;
        if result.is_ok() {
            for allocation in allocations {
                if !allocation.is_null() {
                    VirtualFreeEx(process, allocation, 0, MEM_RELEASE);
                }
            }
        }
        let report = result?;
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

unsafe fn queue(process: HANDLE, thread: HANDLE) -> Result<(*mut c_void, *mut c_void), Error> {
    // SAFETY: The caller owns the suspended child and retains its handles.
    unsafe {
        let begin = core::ptr::addr_of!(v7_apc_start);
        let length = (core::ptr::addr_of!(v7_apc_end) as usize).saturating_sub(begin as usize);
        if length == 0 || length > 4096 {
            return Err(Error::InvalidImage);
        }
        let code = remote_copy(process, begin.cast(), length, PAGE_EXECUTE_READ)?;
        let state = match remote_copy(process, [0_usize; 9].as_ptr().cast(), 72, PAGE_READWRITE) {
            Ok(state) => state,
            Err(error) => {
                VirtualFreeEx(process, code, 0, MEM_RELEASE);
                return Err(error);
            }
        };
        let callback = core::mem::transmute::<*mut c_void, unsafe extern "system" fn(usize)>(code);
        if QueueUserAPC(Some(callback), thread, state as usize) == 0 {
            let error = os_error();
            VirtualFreeEx(process, state, 0, MEM_RELEASE);
            VirtualFreeEx(process, code, 0, MEM_RELEASE);
            return Err(error);
        }
        // Once queued, never free callback storage from the parent: it can still
        // run if startup was delayed. Cancellation makes it skip initialization.
        if ResumeThread(thread) == u32::MAX {
            let error = os_error();
            let _ = command(process, state, 3);
            return Err(error);
        }
        Ok((code, state))
    }
}

unsafe fn exchange(
    process: HANDLE,
    pid: u32,
    path: &[u16],
    config: &crate::initialization::Initialization,
    state: *mut c_void,
    code: *mut c_void,
    allocations: &mut [*mut c_void; 3],
) -> Result<crate::initialization::Initialization, Error> {
    // SAFETY: The callback is held at stage one; allocations remain mapped until stage two.
    unsafe {
        let exports_started = crate::perf::ticks();
        let [load, get, free] = exports(process, pid)?;
        crate::perf::injection(1, crate::perf::ticks().saturating_sub(exports_started));
        let setup_started = crate::perf::ticks();
        let cleanup = [free, state as usize, code as usize];
        write(
            process,
            state.byte_add(48),
            cleanup.as_ptr().cast(),
            size_of_val(&cleanup),
        )?;
        let [path_slot, name_slot, config_slot] = allocations;
        *path_slot = remote_copy(
            process,
            path.as_ptr().cast(),
            size_of_val(path),
            PAGE_READWRITE,
        )?;
        let name = b"Voyager7HookInitialize\0";
        *name_slot = remote_copy(process, name.as_ptr().cast(), name.len(), PAGE_READWRITE)?;
        *config_slot = remote_copy(
            process,
            core::ptr::from_ref(config).cast(),
            size_of_val(config),
            PAGE_READWRITE,
        )?;
        let arguments = [
            load,
            get,
            *path_slot as usize,
            *name_slot as usize,
            *config_slot as usize,
        ];
        write(
            process,
            state.byte_add(8),
            arguments.as_ptr().cast(),
            size_of_val(&arguments),
        )?;
        crate::perf::injection(2, crate::perf::ticks().saturating_sub(setup_started));
        let thread_started = crate::perf::ticks();
        command(process, state, 1)?;
        wait_stage(process, state, 2)?;
        crate::perf::injection(3, crate::perf::ticks().saturating_sub(thread_started));
        let readback_started = crate::perf::ticks();
        let report = read_initialization(process, *config_slot);
        crate::perf::injection(4, crate::perf::ticks().saturating_sub(readback_started));
        report
    }
}

unsafe fn exports(process: HANDLE, pid: u32) -> Result<[usize; 3], Error> {
    // SAFETY: The callback has reached its loader-initialized rendezvous. Each
    // address is verified against the target image or resolved from its PE data.
    unsafe {
        match shared_exports_with_free(process) {
            Some((load, get, free)) => Ok([
                load,
                get,
                match free {
                    Some(free) => free,
                    None => remote_export(process, pid, "kernel32.dll", b"VirtualFree", 0)?,
                },
            ]),
            None => Ok([
                remote_export(process, pid, "kernel32.dll", b"LoadLibraryW", 0)?,
                remote_export(process, pid, "kernel32.dll", b"GetProcAddress", 0)?,
                remote_export(process, pid, "kernel32.dll", b"VirtualFree", 0)?,
            ]),
        }
    }
}

unsafe fn write(
    process: HANDLE,
    destination: *mut c_void,
    source: *const c_void,
    size: usize,
) -> Result<(), Error> {
    let mut written = 0;
    // SAFETY: Parent allocated the destination; kernel checks both ranges.
    if unsafe { WriteProcessMemory(process, destination, source, size, &raw mut written) } == 0
        || written != size
    {
        return Err(os_error());
    }
    Ok(())
}
unsafe fn command(process: HANDLE, state: *mut c_void, value: u32) -> Result<(), Error> {
    // SAFETY: State owns a naturally aligned 32-bit command at offset four.
    unsafe {
        write(
            process,
            state.byte_add(4),
            core::ptr::from_ref(&value).cast(),
            4,
        )
    }
}
unsafe fn wait_stage(process: HANDLE, state: *mut c_void, expected: u32) -> Result<(), Error> {
    // SAFETY: Timer and yielding do not mutate the caller's process state.
    let start = unsafe { GetTickCount64() };
    loop {
        // SAFETY: State stays allocated while the callback is held at its rendezvous.
        if u32::from_le_bytes(unsafe { read::<4>(process, state as usize)? }) == expected {
            return Ok(());
        }
        if unsafe { GetTickCount64() }.saturating_sub(start) >= 10000 {
            return Err(Error::Timeout);
        }
        unsafe {
            Sleep(0);
        }
    }
}

#[cfg(feature = "fault-tests")]
unsafe fn fault_rendezvous(process: HANDLE, pid: u32, state: *mut c_void) -> Result<(), Error> {
    let mut value = [0_u16; 2];
    // SAFETY: Bounded test-only lookup; target has reached its live rendezvous.
    unsafe {
        windows_sys::Win32::System::Environment::GetEnvironmentVariableW(
            windows_sys::w!("V7_APC_FAULT"),
            value.as_mut_ptr(),
            2,
        );
        match value.first().copied() {
            Some(49) => {
                wait_stage(process, state, 2)?;
                Err(Error::Timeout)
            }
            Some(50) => {
                use windows_sys::Win32::System::Threading::{
                    OpenProcess, PROCESS_QUERY_INFORMATION,
                };
                let restricted = OpenProcess(PROCESS_QUERY_INFORMATION, 0, pid);
                if restricted.is_null() {
                    return Err(os_error());
                }
                let result = read::<4>(restricted, state as usize);
                windows_sys::Win32::Foundation::CloseHandle(restricted);
                result?;
                Err(Error::InvalidImage) // An unexpectedly permitted read must fail the harness.
            }
            _ => Ok(()),
        }
    }
}
