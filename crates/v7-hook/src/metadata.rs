//! Ordered native cursor and pen changes inside a virtual VT output stream.
use v7_hook::{
    protocol::{Kind, Record},
    transport::Error,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, HANDLE, SetLastError},
    System::Console::{
        CONSOLE_CURSOR_INFO, CONSOLE_SCREEN_BUFFER_INFO, COORD, GetConsoleScreenBufferInfo,
        SetConsoleCursorInfo, SetConsoleCursorPosition, SetConsoleTextAttribute,
    },
};
fn observe(handle: HANDLE, kind: Kind, mut native: impl FnMut() -> (i32, u64)) -> i32 {
    crate::runtime::access(|runtime| {
        let entry = runtime.handle(handle);
        if !runtime.active
            || !entry.is_some_and(|entry| {
                entry.output()
                    && entry.buffer != 0
                    && (entry.vt
                        || runtime
                            .endpoint
                            .as_ref()
                            .is_some_and(v7_hook::transport::Endpoint::legacy_credit))
            })
            || !runtime
                .endpoint
                .as_ref()
                .is_some_and(v7_hook::transport::Endpoint::integrated)
        {
            return native().0;
        }
        let buffer = entry.map_or(0, |entry| entry.buffer);
        let Some(endpoint) = runtime.endpoint.as_mut() else {
            return 0;
        };
        let result = endpoint.control_call(buffer, |endpoint| {
            let (result, value) = native();
            // SAFETY: LastError is thread-local; preserve it across publication.
            let saved = unsafe { GetLastError() };
            if result != 0 && endpoint.output_vt(buffer) == Some(true) {
                let mut record = Record::empty(kind);
                record.buffer = buffer;
                // SAFETY: The current process is live for this callback.
                record.process =
                    unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() };
                record.length = 8;
                record
                    .data
                    .get_mut(..8)
                    .ok_or(Error::OperatingSystem(13))?
                    .copy_from_slice(&value.to_le_bytes());
                endpoint.send(record)?;
            } else if result != 0 {
                endpoint.notify_notice(v7_hook::protocol::Notice {
                    buffer,
                    process: unsafe {
                        windows_sys::Win32::System::Threading::GetCurrentProcessId()
                    },
                    kind: Kind::Dirty,
                    line_feeds: 0,
                })?;
            }
            Ok((result, saved))
        });
        let (result, error) = match result {
            Ok(value) => value,
            Err(Error::Timeout) => (0, 1460),
            Err(Error::OperatingSystem(code)) => (0, code),
            Err(_) => (0, 109),
        };
        // SAFETY: Preserve the native error, or report an explicit observation failure.
        unsafe {
            SetLastError(error);
        }
        result
    })
    .unwrap_or_else(|| native().0)
}
pub unsafe extern "system" fn cursor(handle: HANDLE, point: COORD) -> i32 {
    // SAFETY: Original API validates the borrowed handle and coordinates.
    unsafe {
        observe(handle, Kind::NativeCursor, || {
            let result = SetConsoleCursorPosition(handle, point);
            let saved = GetLastError();
            let mut info: CONSOLE_SCREEN_BUFFER_INFO = core::mem::zeroed();
            if result != 0 && GetConsoleScreenBufferInfo(handle, &raw mut info) == 0 {
                return (0, 0);
            }
            let x = u16::try_from(point.X - info.srWindow.Left).unwrap_or(0);
            let y = u16::try_from(point.Y - info.srWindow.Top).unwrap_or(0);
            SetLastError(saved);
            (result, u64::from(x) | (u64::from(y) << 16))
        })
    }
}
pub unsafe extern "system" fn style(handle: HANDLE, info: *const CONSOLE_CURSOR_INFO) -> i32 {
    // SAFETY: Only inspect caller data after the native API validates it successfully.
    unsafe {
        observe(handle, Kind::NativeCursorStyle, || {
            let result = SetConsoleCursorInfo(handle, info);
            let value = if result != 0 {
                u64::from((*info).dwSize) | (u64::from((*info).bVisible != 0) << 32)
            } else {
                0
            };
            (result, value)
        })
    }
}
pub unsafe extern "system" fn attributes(handle: HANDLE, value: u16) -> i32 {
    // SAFETY: Native API validates the handle and attributes before publication.
    unsafe {
        observe(handle, Kind::NativeAttributes, || {
            (SetConsoleTextAttribute(handle, value), u64::from(value))
        })
    }
}
