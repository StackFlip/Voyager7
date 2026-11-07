//! Console I/O for GUI-subsystem command actions. Never allocates a console.
use alloc::{string::String, vec::Vec};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{GetFileType, WriteFile},
    System::{
        Console::{
            AttachConsole, GetConsoleMode, GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE,
            STD_OUTPUT_HANDLE, SetStdHandle, WriteConsoleW,
        },
        Threading::{
            CreateProcessW, INFINITE, PROCESS_INFORMATION, STARTUPINFOW, WaitForSingleObject,
        },
    },
};
/// Prefer inherited output (including mintty pipes); attach only without it.
pub fn attach() {
    // SAFETY: APIs inspect borrowed process handles without taking ownership.
    unsafe {
        for kind in [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
            let handle = GetStdHandle(kind);
            if !handle.is_null() && handle != INVALID_HANDLE_VALUE && GetFileType(handle) != 0 {
                return;
            }
        }
        attach_parent();
    }
}
/// Write UTF-8 to pipes and UTF-16 to consoles.
/// # Errors
/// Returns the Windows error when output fails.
pub fn output(message: &str, error: bool) -> Result<(), u32> {
    // SAFETY: GetStdHandle returns a borrowed process-owned handle.
    let handle = unsafe {
        GetStdHandle(if error {
            STD_ERROR_HANDLE
        } else {
            STD_OUTPUT_HANDLE
        })
    };
    match output_handle(handle, message) {
        Err(6) => {
            // A GUI child may inherit an unusable console handle alongside a
            // valid stderr pipe. Attach only after this stream rejects it.
            attach_parent();
            // SAFETY: Read the newly attached process-owned standard handle.
            let handle = unsafe {
                GetStdHandle(if error {
                    STD_ERROR_HANDLE
                } else {
                    STD_OUTPUT_HANDLE
                })
            };
            output_handle(handle, message)
        }
        result => result,
    }
}
fn output_handle(handle: HANDLE, message: &str) -> Result<(), u32> {
    let mut mode = 0;
    // SAFETY: mode is writable. A failure identifies redirected byte output.
    if unsafe { GetConsoleMode(handle, &raw mut mode) } != 0 {
        let units: Vec<u16> = message.replace('\n', "\r\n").encode_utf16().collect();
        for chunk in units.chunks(4096) {
            let mut written = 0;
            // SAFETY: The UTF-16 slice is readable for the specified length.
            if unsafe {
                WriteConsoleW(
                    handle,
                    chunk.as_ptr().cast(),
                    u32::try_from(chunk.len()).unwrap_or(0),
                    &raw mut written,
                    core::ptr::null(),
                )
            } == 0
            {
                // SAFETY: Immediately follows the failed API call.
                return Err(unsafe { GetLastError() });
            }
        }
        return Ok(());
    }
    write_bytes(handle, message.as_bytes())
}
fn write_bytes(handle: HANDLE, bytes: &[u8]) -> Result<(), u32> {
    let mut remaining = bytes;
    for _ in 0..bytes.len() {
        if remaining.is_empty() {
            return Ok(());
        }
        let mut written = 0;
        // SAFETY: The slice is readable; WriteFile is synchronous on inherited handles.
        if unsafe {
            WriteFile(
                handle,
                remaining.as_ptr(),
                u32::try_from(remaining.len()).unwrap_or(0),
                &raw mut written,
                core::ptr::null_mut(),
            )
        } == 0
            || written == 0
        {
            // SAFETY: Immediately follows the failed API call.
            return Err(unsafe { GetLastError() });
        }
        remaining = remaining.get(written as usize..).ok_or(87_u32)?;
    }
    if remaining.is_empty() {
        Ok(())
    } else {
        Err(29)
    }
}
/// Launch an editor directly (no terminal or shell), retaining quoted EDITOR flags.
/// # Errors
/// Returns the Windows error when launching fails.
pub fn editor(command: &str, path: &str) -> Result<(), u32> {
    let text: String = alloc::format!("{command} \"{path}\"");
    let mut wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    // SAFETY: Both C structs permit zero initialization; cb is filled before use.
    let mut startup: STARTUPINFOW = unsafe { core::mem::zeroed() };
    startup.cb = u32::try_from(core::mem::size_of::<STARTUPINFOW>()).unwrap_or(0);
    // SAFETY: Output-only C struct permits zero initialization.
    let mut process: PROCESS_INFORMATION = unsafe { core::mem::zeroed() };
    // SAFETY: Command line is mutable, terminated and alive; other pointers are null.
    if unsafe {
        CreateProcessW(
            core::ptr::null(),
            wide.as_mut_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            0,
            0,
            core::ptr::null(),
            core::ptr::null(),
            &raw const startup,
            &raw mut process,
        )
    } == 0
    {
        // SAFETY: Immediately follows the failed API call.
        return Err(unsafe { GetLastError() });
    }
    // SAFETY: Both handles were returned by CreateProcessW and are owned here.
    unsafe {
        WaitForSingleObject(process.hProcess, INFINITE);
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    Ok(())
}

/// Scoped console animation state; pipes receive one finite cycle without delay.
#[derive(Debug)]
pub struct Animation {
    handle: HANDLE,
    origin: (i16, i16),
    console: bool,
}
impl Animation {
    /// # Errors
    /// Returns 87 when the console buffer is smaller than the artwork.
    pub fn new() -> Result<Self, u32> {
        use windows_sys::Win32::System::Console::GetConsoleScreenBufferInfo;
        // SAFETY: This C output struct permits zero initialization.
        let mut info = unsafe { core::mem::zeroed() };
        // SAFETY: Standard output is borrowed and info is writable.
        let (handle, console) = unsafe {
            let handle = GetStdHandle(STD_OUTPUT_HANDLE);
            (
                handle,
                GetConsoleScreenBufferInfo(handle, &raw mut info) != 0,
            )
        };
        if console
            && (info.srWindow.Right - info.srWindow.Left + 1 < 100
                || info.srWindow.Bottom - info.srWindow.Top + 1 < 41)
        {
            return Err(87);
        }
        Ok(Self {
            handle,
            origin: (info.dwCursorPosition.X, info.dwCursorPosition.Y),
            console,
        })
    }
    #[must_use]
    pub fn interactive(&self) -> bool {
        self.console
    }
    #[must_use]
    pub fn stopped(&self) -> bool {
        // SAFETY: Virtual key polling has no pointer arguments.
        self.console
            && unsafe {
                use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
                GetAsyncKeyState(0x1b) < 0
                    || (GetAsyncKeyState(0x11) < 0 && GetAsyncKeyState(0x43) < 0)
            }
    }
    pub fn home(&self) {
        if self.console {
            // SAFETY: Borrowed console handle; coordinate is within the buffer.
            unsafe {
                windows_sys::Win32::System::Console::SetConsoleCursorPosition(
                    self.handle,
                    windows_sys::Win32::System::Console::COORD { X: 0, Y: 0 },
                );
            }
        }
    }
}
impl Drop for Animation {
    fn drop(&mut self) {
        if self.console {
            // SAFETY: Restores the cursor saved from this console at initialization.
            unsafe {
                windows_sys::Win32::System::Console::SetConsoleCursorPosition(
                    self.handle,
                    windows_sys::Win32::System::Console::COORD {
                        X: self.origin.0,
                        Y: self.origin.1,
                    },
                );
            }
        }
    }
}

fn attach_parent() {
    // SAFETY: Handles are borrowed. Save valid streams before AttachConsole can
    // replace them; invalid console handles must be replaced, not restored.
    unsafe {
        let saved = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|kind| {
            let handle = GetStdHandle(kind);
            let kind_file = GetFileType(handle);
            let mut mode = 0;
            let mut written = 0;
            let usable = kind_file == 1
                || kind_file == 3
                || (kind_file == 2
                    && (GetConsoleMode(handle, &raw mut mode) != 0
                        || WriteFile(
                            handle,
                            b"".as_ptr(),
                            0,
                            &raw mut written,
                            core::ptr::null_mut(),
                        ) != 0));
            (kind, handle, usable)
        });
        AttachConsole(u32::MAX);
        for (kind, handle, usable) in saved {
            if usable {
                SetStdHandle(kind, handle);
            }
        }
    }
}
