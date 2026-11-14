//! Native line editing overlays its changed cells over the ordered VT surface.
use core::ffi::c_void;
use v7_hook::transport::Error;
use windows_sys::Win32::{
    Foundation::{GetLastError, HANDLE, SetLastError},
    Storage::FileSystem::ReadFile,
    System::{
        Console::{
            CONSOLE_READCONSOLE_CONTROL, CONSOLE_SCREEN_BUFFER_INFO, COORD, GetConsoleMode,
            GetConsoleScreenBufferInfo, GetStdHandle, INPUT_RECORD, ReadConsoleA,
            ReadConsoleInputA, ReadConsoleInputW, ReadConsoleW, STD_OUTPUT_HANDLE,
            SetConsoleCursorPosition,
        },
        IO::OVERLAPPED,
    },
};
fn error(error: Error) -> u32 {
    match error {
        Error::OperatingSystem(code) => code,
        Error::Timeout => 1460,
        _ => 109,
    }
}
fn begin(handle: HANDLE) -> Result<Option<(u64, bool)>, u32> {
    crate::runtime::access(|runtime| {
        if !runtime.active
            || !runtime
                .handle(handle)
                .is_some_and(crate::runtime::Handle::input)
        {
            return Ok(None);
        }
        // SAFETY: The native API validates this input handle and writes the mode.
        let mut mode = 0;
        if unsafe { GetConsoleMode(handle, &raw mut mode) } == 0 {
            return Ok(None);
        }
        // SAFETY: Borrow the current process's output for echo; it is validated below.
        let console = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        let Some(entry) = runtime.handle(console).filter(|entry| entry.output()) else {
            return Ok(None);
        };
        if !runtime.endpoint.as_ref().ok_or(109_u32)?.integrated() {
            return Ok(None);
        }
        crate::directory::publish_reader(runtime);
        if mode & 6 != 6 {
            return Ok(None);
        }
        if !entry.vt {
            let endpoint = runtime.endpoint.as_mut().ok_or(109_u32)?;
            if !endpoint.legacy_credit() {
                return Ok(None);
            }
            endpoint
                .control_call(entry.buffer, |_| Ok(()))
                .map_err(error)?;
            return Ok(Some((entry.buffer, false)));
        }
        runtime
            .endpoint
            .as_mut()
            .ok_or(109_u32)?
            .begin_echo(entry.buffer, |position| move_cursor(console, position))
            .map_err(error)?;
        Ok(Some((entry.buffer, true)))
    })
    .unwrap_or(Ok(None))
}
fn move_cursor(console: HANDLE, position: u64) -> Result<(), Error> {
    // SAFETY: Initialized native metadata output; native calls validate handle access.
    unsafe {
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = core::mem::zeroed();
        if GetConsoleScreenBufferInfo(console, &raw mut info) == 0 {
            return Err(Error::OperatingSystem(GetLastError()));
        }
        let x = i16::try_from(position & 0xffff).map_err(|_| Error::OperatingSystem(13))?;
        let y = i16::try_from((position >> 16) & 0xffff).map_err(|_| Error::OperatingSystem(13))?;
        if x > info.srWindow.Right - info.srWindow.Left
            || y > info.srWindow.Bottom - info.srWindow.Top
        {
            return Err(Error::OperatingSystem(1237));
        }
        let point = COORD {
            X: info.srWindow.Left + x,
            Y: info.srWindow.Top + y,
        };
        if SetConsoleCursorPosition(console, point) == 0 {
            return Err(Error::OperatingSystem(GetLastError()));
        }
    }
    Ok(())
}
fn invoke(handle: HANDLE, observable: bool, native: impl FnOnce() -> i32) -> i32 {
    let observation = if observable { begin(handle) } else { Ok(None) };
    let buffer = match observation {
        Ok(buffer) => buffer,
        Err(error) => {
            // SAFETY: LastError is thread-local.
            unsafe {
                SetLastError(error);
            }
            return 0;
        }
    };
    let result = native();
    // SAFETY: Preserve native read result/error around the acquisition barrier.
    let saved = unsafe { GetLastError() };
    if let Some((buffer, vt)) = buffer {
        let completed = crate::runtime::access(|runtime| {
            let endpoint = runtime.endpoint.as_mut().ok_or(109_u32)?;
            if vt {
                endpoint.end_echo(buffer).map_err(error)
            } else {
                endpoint
                    .control_call(buffer, |endpoint| {
                        endpoint.notify_notice(v7_hook::protocol::Notice {
                            buffer,
                            kind: v7_hook::protocol::Kind::Dirty,
                            line_feeds: 0,
                            // SAFETY: The caller is live throughout this native read completion.
                            process: unsafe {
                                windows_sys::Win32::System::Threading::GetCurrentProcessId()
                            },
                        })?;
                        Ok(())
                    })
                    .map_err(error)
            }
        })
        .unwrap_or(Err(109));
        if result != 0
            && let Err(error) = completed
        {
            unsafe {
                SetLastError(error);
            }
            return 0;
        }
    }
    unsafe {
        SetLastError(saved);
    }
    result
}
pub unsafe extern "system" fn wide(
    handle: HANDLE,
    buffer: *mut c_void,
    count: u32,
    read: *mut u32,
    control: *const CONSOLE_READCONSOLE_CONTROL,
) -> i32 {
    // SAFETY: The original native read validates buffers and optional control data.
    unsafe {
        invoke(
            handle,
            count != 0 && !buffer.is_null() && !read.is_null(),
            || ReadConsoleW(handle, buffer, count, read, control),
        )
    }
}
pub unsafe extern "system" fn narrow(
    handle: HANDLE,
    buffer: *mut c_void,
    count: u32,
    read: *mut u32,
    control: *const CONSOLE_READCONSOLE_CONTROL,
) -> i32 {
    // SAFETY: The original native read retains code-page conversion and pointer validation.
    unsafe {
        invoke(
            handle,
            count != 0 && !buffer.is_null() && !read.is_null(),
            || ReadConsoleA(handle, buffer, count, read, control),
        )
    }
}
pub unsafe extern "system" fn file(
    handle: HANDLE,
    buffer: *mut u8,
    count: u32,
    read: *mut u32,
    overlapped: *mut OVERLAPPED,
) -> i32 {
    // SAFETY: Async/file reads remain native; observation only applies to synchronous console input.
    unsafe {
        invoke(
            handle,
            overlapped.is_null() && count != 0 && !buffer.is_null() && !read.is_null(),
            || ReadFile(handle, buffer, count, read, overlapped),
        )
    }
}

fn foreground(handle: HANDLE) {
    crate::runtime::access(|runtime| {
        if runtime.active
            && runtime
                .handle(handle)
                .is_some_and(crate::runtime::Handle::input)
            && runtime
                .endpoint
                .as_ref()
                .is_some_and(v7_hook::transport::Endpoint::integrated)
        {
            crate::directory::publish_reader(runtime);
        }
    });
}
pub unsafe extern "system" fn input_wide(
    handle: HANDLE,
    buffer: *mut INPUT_RECORD,
    count: u32,
    read: *mut u32,
) -> i32 {
    // SAFETY: Preserve caller error state; the original API validates buffers and performs the blocking read.
    unsafe {
        let saved = GetLastError();
        if count != 0 && !buffer.is_null() && !read.is_null() {
            foreground(handle);
        }
        SetLastError(saved);
        ReadConsoleInputW(handle, buffer, count, read)
    }
}
pub unsafe extern "system" fn input_narrow(
    handle: HANDLE,
    buffer: *mut INPUT_RECORD,
    count: u32,
    read: *mut u32,
) -> i32 {
    // SAFETY: Keep the native input record encoding, pointer validation, and blocking semantics.
    unsafe {
        let saved = GetLastError();
        if count != 0 && !buffer.is_null() && !read.is_null() {
            foreground(handle);
        }
        SetLastError(saved);
        ReadConsoleInputA(handle, buffer, count, read)
    }
}
