//! Native line editing overlays its changed cells over the ordered VT surface.
use core::ffi::c_void;
use v7_hook::transport::Error;
use windows_sys::Win32::{
    Foundation::{GetLastError, HANDLE, SetLastError, WAIT_OBJECT_0},
    Storage::FileSystem::ReadFile,
    System::{
        Console::{
            CONSOLE_READCONSOLE_CONTROL, CONSOLE_SCREEN_BUFFER_INFO, COORD, ENABLE_LINE_INPUT,
            GetConsoleMode, GetConsoleScreenBufferInfo, GetStdHandle, INPUT_RECORD, KEY_EVENT,
            PeekConsoleInputW, ReadConsoleA, ReadConsoleInputA, ReadConsoleInputW, ReadConsoleW,
            STD_OUTPUT_HANDLE, SetConsoleCursorPosition,
        },
        IO::OVERLAPPED,
        Threading::{INFINITE, WaitForSingleObject},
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
/// Which native read a raw read is split into.
#[derive(Clone, Copy)]
enum Api {
    File,
    Narrow,
    Wide,
}
/// A raw console read, issued one unit per native call (see `v7_hook::raw_read`).
struct Raw {
    handle: HANDLE,
    api: Api,
    control: *const CONSOLE_READCONSOLE_CONTROL,
}
impl v7_hook::raw_read::Console for Raw {
    fn read_unit(&mut self, scratch: &mut [u8; v7_hook::raw_read::SCRATCH]) -> Result<usize, u32> {
        let mut count = 0;
        // SAFETY: One unit fits the scratch array; conhost's stray byte stays inside it too.
        let result = unsafe {
            match self.api {
                Api::File => ReadFile(
                    self.handle,
                    scratch.as_mut_ptr(),
                    1,
                    &raw mut count,
                    core::ptr::null_mut(),
                ),
                Api::Narrow => ReadConsoleA(
                    self.handle,
                    scratch.as_mut_ptr().cast(),
                    1,
                    &raw mut count,
                    self.control,
                ),
                Api::Wide => ReadConsoleW(
                    self.handle,
                    scratch.as_mut_ptr().cast(),
                    1,
                    &raw mut count,
                    self.control,
                ),
            }
        };
        if result == 0 {
            // SAFETY: LastError is thread-local and was just set by the failed read.
            return Err(unsafe { GetLastError() });
        }
        let size = if matches!(self.api, Api::Wide) { 2 } else { 1 };
        Ok(count as usize * size)
    }
    fn peek(
        &mut self,
        events: &mut [Option<v7_hook::raw_read::Key>; v7_hook::raw_read::PEEK],
    ) -> Option<usize> {
        // SAFETY: INPUT_RECORD is plain data; the peek writes at most the array's length.
        let mut records: [INPUT_RECORD; v7_hook::raw_read::PEEK] = unsafe { core::mem::zeroed() };
        let mut count = 0;
        let length = u32::try_from(records.len()).ok()?;
        // SAFETY: The array holds `length` records; the native API validates the handle.
        if unsafe { PeekConsoleInputW(self.handle, records.as_mut_ptr(), length, &raw mut count) }
            == 0
        {
            return None;
        }
        let records = records.get(..count as usize)?;
        for (slot, record) in events.iter_mut().zip(records) {
            *slot = key(record);
        }
        Some(records.len())
    }
    fn discard(&mut self, count: usize) -> bool {
        // SAFETY: INPUT_RECORD is plain data; the read writes at most the array's length.
        let mut records: [INPUT_RECORD; v7_hook::raw_read::PEEK] = unsafe { core::mem::zeroed() };
        let Some(wanted) = (1..=records.len())
            .contains(&count)
            .then(|| u32::try_from(count).ok())
            .flatten()
        else {
            return false;
        };
        let mut read = 0;
        // SAFETY: At most `wanted` records, which fit the array; the events were just peeked,
        // so the read returns at once.
        unsafe {
            ReadConsoleInputW(self.handle, records.as_mut_ptr(), wanted, &raw mut read) != 0
                && read == wanted
        }
    }
    fn wait(&mut self) -> bool {
        // SAFETY: A console input handle is signaled while its queue holds events.
        unsafe { WaitForSingleObject(self.handle, INFINITE) == WAIT_OBJECT_0 }
    }
}
fn key(record: &INPUT_RECORD) -> Option<v7_hook::raw_read::Key> {
    (u32::from(record.EventType) == KEY_EVENT).then(|| {
        // SAFETY: The KEY_EVENT tag selects this union member.
        let key = unsafe { record.Event.KeyEvent };
        v7_hook::raw_read::Key {
            down: key.bKeyDown != 0,
            virtual_key: key.wVirtualKeyCode,
            // SAFETY: Both union members are the same 16-bit storage.
            character: unsafe { key.uChar.UnicodeChar },
            state: key.dwControlKeyState,
        }
    })
}
/// Read a raw-mode console one unit at a time; None leaves the call to the native API.
/// Win7 conhost corrupts a raw read that finds two or more characters already queued, and
/// drops the typed Esc key from it.
fn raw(
    handle: HANDLE,
    api: Api,
    buffer: *mut c_void,
    count: u32,
    read: *mut u32,
    control: *const CONSOLE_READCONSOLE_CONTROL,
) -> Option<i32> {
    let mut mode = 0;
    // SAFETY: The native API validates the handle; non-console handles fail here.
    if count == 0
        || buffer.is_null()
        || read.is_null()
        || unsafe { GetConsoleMode(handle, &raw mut mode) } == 0
        || mode & ENABLE_LINE_INPUT != 0
    {
        return None;
    }
    let unit = if matches!(api, Api::Wide) { 2 } else { 1 };
    let length = usize::try_from(count).ok()?.checked_mul(unit)?;
    // SAFETY: The caller promises `count` units of writable memory at `buffer`.
    let bytes = unsafe { core::slice::from_raw_parts_mut(buffer.cast::<u8>(), length) };
    let mut console = Raw {
        handle,
        api,
        control,
    };
    Some(match v7_hook::raw_read::read(&mut console, bytes, unit) {
        Ok(total) => {
            // SAFETY: Checked non-null above; the caller owns this output.
            unsafe {
                *read = u32::try_from(total / unit).unwrap_or(u32::MAX);
            }
            1
        }
        Err(error) => {
            // SAFETY: LastError is thread-local.
            unsafe {
                SetLastError(error);
            }
            0
        }
    })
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
            || {
                raw(handle, Api::Wide, buffer, count, read, control)
                    .unwrap_or_else(|| ReadConsoleW(handle, buffer, count, read, control))
            },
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
            || {
                raw(handle, Api::Narrow, buffer, count, read, control)
                    .unwrap_or_else(|| ReadConsoleA(handle, buffer, count, read, control))
            },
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
            || {
                if overlapped.is_null()
                    && let Some(result) = raw(
                        handle,
                        Api::File,
                        buffer.cast(),
                        count,
                        read,
                        core::ptr::null(),
                    )
                {
                    return result;
                }
                ReadFile(handle, buffer, count, read, overlapped)
            },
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
