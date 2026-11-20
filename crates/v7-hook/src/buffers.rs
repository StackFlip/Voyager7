//! Identity follows documented creation, duplication, inheritance and active-buffer APIs.
use crate::runtime;
use core::ffi::c_void;
use windows_sys::Win32::{
    Foundation::{GetLastError, HANDLE, INVALID_HANDLE_VALUE, SetLastError},
    Security::SECURITY_ATTRIBUTES,
    Storage::FileSystem::{CreateFileA, CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE},
    System::Console::{CreateConsoleScreenBuffer, SetConsoleActiveScreenBuffer},
};

pub unsafe extern "system" fn create(
    access: u32,
    share: u32,
    security: *const SECURITY_ATTRIBUTES,
    flags: u32,
    reserved: *const c_void,
) -> HANDLE {
    // The agent follows the active buffer by opening CONOUT$, which a buffer
    // created without sharing refuses once activated. Only a later CONOUT$ open
    // of the same buffer, which now succeeds, can tell the difference.
    let share = share | FILE_SHARE_READ | FILE_SHARE_WRITE;
    // SAFETY: Native creation validates arguments; only a successful new object receives an identity.
    unsafe {
        let handle = CreateConsoleScreenBuffer(access, share, security, flags, reserved);
        let error = GetLastError();
        if handle != INVALID_HANDLE_VALUE && !handle.is_null() {
            runtime::access(|runtime| {
                if let Some(identity) = runtime
                    .endpoint
                    .as_ref()
                    .and_then(v7_hook::transport::Endpoint::allocate_buffer)
                {
                    runtime.register_buffer(handle, identity);
                }
            });
        }
        SetLastError(error);
        handle
    }
}
pub unsafe extern "system" fn activate(handle: HANDLE) -> i32 {
    // SAFETY: OS validates that the caller owns a suitable console buffer handle.
    unsafe {
        runtime::access(|runtime| {
            let result = SetConsoleActiveScreenBuffer(handle);
            let error = GetLastError();
            if result != 0 {
                let identity = runtime.handle(handle).map_or(0, |entry| entry.buffer);
                if let Some(endpoint) = &runtime.endpoint {
                    let _ = endpoint.set_active_buffer(identity);
                }
                runtime.notice(v7_hook::protocol::Kind::Dirty, handle, 0);
            }
            SetLastError(error);
            result
        })
        .unwrap_or_else(|| SetConsoleActiveScreenBuffer(handle))
    }
}
fn opened(handle: HANDLE, console_output: bool) -> HANDLE {
    // SAFETY: Preserve the native creation result/error through bounded identity bookkeeping.
    unsafe {
        let error = GetLastError();
        if console_output && handle != INVALID_HANDLE_VALUE && !handle.is_null() {
            runtime::access(|runtime| {
                if let Some(identity) = runtime
                    .endpoint
                    .as_ref()
                    .and_then(v7_hook::transport::Endpoint::active_buffer)
                {
                    runtime.register_buffer(handle, identity);
                }
            });
        }
        SetLastError(error);
    }
    handle
}
unsafe fn output_name<T: Copy + Into<u32>>(name: *const T, access: u32) -> bool {
    if name.is_null() {
        return false;
    }
    // Device names are short ASCII: copy at most one unit past "CONOUT$".
    let mut units = [0_u16; 8];
    // SAFETY: Caller follows the CreateFile terminated-string contract. Stop on the first NUL.
    unsafe {
        for (index, slot) in units.iter_mut().enumerate() {
            let unit: u32 = (*name.add(index)).into();
            if unit == 0 {
                return v7_hook::device::opens_output(
                    units.get(..index).unwrap_or_default(),
                    access,
                );
            }
            *slot = u16::try_from(unit).unwrap_or(u16::MAX);
        }
    }
    false
}
pub unsafe extern "system" fn file_w(
    name: *const u16,
    access: u32,
    share: u32,
    security: *const SECURITY_ATTRIBUTES,
    disposition: u32,
    attributes: u32,
    template: HANDLE,
) -> HANDLE {
    // SAFETY: Original file arguments are forwarded unchanged, including errors and sharing behavior.
    unsafe {
        let output = output_name(name, access);
        opened(
            CreateFileW(
                name,
                access,
                share,
                security,
                disposition,
                attributes,
                template,
            ),
            output,
        )
    }
}
pub unsafe extern "system" fn file_a(
    name: *const u8,
    access: u32,
    share: u32,
    security: *const SECURITY_ATTRIBUTES,
    disposition: u32,
    attributes: u32,
    template: HANDLE,
) -> HANDLE {
    // SAFETY: ASCII device-name recognition does not reinterpret other code-page paths.
    unsafe {
        let output = output_name(name, access);
        opened(
            CreateFileA(
                name,
                access,
                share,
                security,
                disposition,
                attributes,
                template,
            ),
            output,
        )
    }
}
