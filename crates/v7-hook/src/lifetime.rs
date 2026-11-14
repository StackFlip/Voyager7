//! Invalidate cached handle classifications under the same lock as writes.
use crate::runtime;
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, DUPLICATE_CLOSE_SOURCE, DuplicateHandle, GetLastError, HANDLE, SetLastError,
    },
    System::Console::{AllocConsole, AttachConsole, FreeConsole, GetStdHandle, SetStdHandle},
};

pub unsafe extern "system" fn close(handle: HANDLE) -> i32 {
    // SAFETY: OS validates the handle. Invalidation precedes numeric-handle reuse.
    unsafe {
        runtime::access(|runtime| {
            runtime.invalidate(handle);
            let result = CloseHandle(handle);
            let error = GetLastError();
            if result != 0 {
                runtime.close(handle);
            }
            SetLastError(error);
            result
        })
        .unwrap_or_else(|| CloseHandle(handle))
    }
}
pub unsafe extern "system" fn standard(kind: u32, handle: HANDLE) -> i32 {
    // SAFETY: OS validates the standard-handle selector; both cache endpoints are invalidated.
    unsafe {
        runtime::access(|runtime| {
            runtime.invalidate(GetStdHandle(kind));
            runtime.invalidate(handle);
            SetStdHandle(kind, handle)
        })
        .unwrap_or_else(|| SetStdHandle(kind, handle))
    }
}
pub unsafe extern "system" fn free() -> i32 {
    // SAFETY: This changes only the calling process's console attachment.
    unsafe {
        runtime::access(|runtime| transitioned(runtime, FreeConsole()))
            .unwrap_or_else(|| FreeConsole())
    }
}
pub unsafe extern "system" fn attach(process: u32) -> i32 {
    // SAFETY: OS validates the target process and attachment eligibility.
    unsafe {
        runtime::access(|runtime| {
            let result = AttachConsole(process);
            let error = GetLastError();
            if result != 0 && same_console(runtime.configuration.listener_pid) {
                // GUI children begin detached. Attaching to this session's listener
                // changes local handles, but does not change the console identity.
                runtime.invalidate_all();
                runtime.inherit();
                SetLastError(error);
                return result;
            }
            SetLastError(error);
            transitioned(runtime, result)
        })
        .unwrap_or_else(|| AttachConsole(process))
    }
}
pub unsafe extern "system" fn allocate() -> i32 {
    // SAFETY: This allocates only the calling process's new console.
    unsafe {
        runtime::access(|runtime| transitioned(runtime, AllocConsole()))
            .unwrap_or_else(|| AllocConsole())
    }
}
pub unsafe extern "system" fn duplicate(
    source_process: HANDLE,
    source: HANDLE,
    target_process: HANDLE,
    destination: *mut HANDLE,
    access: u32,
    inherit: i32,
    options: u32,
) -> i32 {
    // SAFETY: Original DuplicateHandle arguments are forwarded unchanged; dereference only on success.
    unsafe {
        runtime::access(|runtime| {
            let source_local = local_process(source_process);
            let target_local = local_process(target_process);
            let original = if source_local {
                runtime.handle(source)
            } else {
                None
            };
            if source_local && options & DUPLICATE_CLOSE_SOURCE != 0 {
                runtime.close(source);
            }
            let result = DuplicateHandle(
                source_process,
                source,
                target_process,
                destination,
                access,
                inherit,
                options,
            );
            let error = GetLastError();
            if result != 0 && target_local && !destination.is_null() {
                runtime.invalidate(*destination);
                if let Some(original) = original
                    && original.output()
                {
                    runtime.alias(original, *destination);
                }
            }
            SetLastError(error);
            result
        })
        .unwrap_or_else(|| {
            DuplicateHandle(
                source_process,
                source,
                target_process,
                destination,
                access,
                inherit,
                options,
            )
        })
    }
}

unsafe fn local_process(process: HANDLE) -> bool {
    // SAFETY: GetProcessId validates real handles; the current-process pseudo-handle is recognized directly.
    unsafe {
        let error = GetLastError();
        let current = windows_sys::Win32::System::Threading::GetCurrentProcess();
        let result = process == current
            || windows_sys::Win32::System::Threading::GetProcessId(process)
                == windows_sys::Win32::System::Threading::GetCurrentProcessId();
        SetLastError(error);
        result
    }
}

unsafe fn transitioned(runtime: &mut crate::runtime::Runtime, result: i32) -> i32 {
    // SAFETY: Keep the native result/error while discarding state for a successful console transition.
    unsafe {
        let error = GetLastError();
        if result != 0 {
            runtime.invalidate_all();
            runtime.endpoint = None;
            runtime.active = false;
        }
        SetLastError(error);
        result
    }
}

fn same_console(listener: u32) -> bool {
    let mut processes = [0_u32; 256];
    // SAFETY: The API writes at most the supplied capacity, and reports required capacity on overflow.
    let count = unsafe {
        windows_sys::Win32::System::Console::GetConsoleProcessList(processes.as_mut_ptr(), 256)
    };
    count != 0
        && processes
            .get(..count as usize)
            .is_some_and(|ids| ids.contains(&listener))
}
