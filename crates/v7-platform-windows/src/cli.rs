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
/// Whether standard output is a console, not a file or pipe (Ghostty's
/// `isTty`).
#[must_use]
pub fn stdout_is_console() -> bool {
    let mut mode = 0;
    // SAFETY: Borrowed process handle; mode is writable.
    unsafe { GetConsoleMode(GetStdHandle(STD_OUTPUT_HANDLE), &raw mut mode) != 0 }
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
    editor_launch(command, path, true)
}
/// Launch the editor without suspending the GUI message loop.
/// # Errors
/// Returns a process creation failure.
pub fn editor_detached(command: &str, path: &str) -> Result<(), u32> {
    editor_launch(command, path, false)
}
fn editor_launch(command: &str, path: &str, wait: bool) -> Result<(), u32> {
    let text: String = if path.is_empty() {
        command.into()
    } else {
        alloc::format!("{command} \"{path}\"")
    };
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
        if wait {
            WaitForSingleObject(process.hProcess, INFINITE);
        }
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    Ok(())
}

// Ctrl+C is handled cooperatively so Drop restores all console state.
static ANIMATION_STOP: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
unsafe extern "system" fn animation_control(event: u32) -> i32 {
    if event <= 1 {
        ANIMATION_STOP.store(true, core::sync::atomic::Ordering::Relaxed);
        1
    } else {
        0
    }
}

/// Scoped console animation state; pipes receive one finite cycle without delay.
#[derive(Debug)]
pub struct Animation {
    handle: HANDLE,
    original: HANDLE,
    viewport: Option<(i16, i16, i16, i16)>,
    alternate: bool,
    origin: (i16, i16),
    console: bool,
    mode: u32,
    vt: bool,
    cursor: (u32, i32),
    attributes: u16,
    timer: Option<TimerResolution>,
}
impl Animation {
    /// # Errors
    /// Returns 87 when the console viewport is smaller than the artwork.
    pub fn new() -> Result<Self, u32> {
        use windows_sys::Win32::System::Console::{
            CONSOLE_CURSOR_INFO, DISABLE_NEWLINE_AUTO_RETURN, ENABLE_VIRTUAL_TERMINAL_PROCESSING,
            GetConsoleCursorInfo, GetConsoleScreenBufferInfo, SetConsoleCtrlHandler,
            SetConsoleCursorInfo, SetConsoleMode,
        };
        // GUI children can inherit console handles without being attached to it.
        // Preserve redirected streams, but attach before deciding console versus pipe.
        attach_parent();
        // SAFETY: Console APIs receive writable output structs and borrowed handles.
        unsafe {
            let handle = GetStdHandle(STD_OUTPUT_HANDLE);
            let mut info = core::mem::zeroed();
            let console = GetConsoleScreenBufferInfo(handle, &raw mut info) != 0;
            if console
                && (info.srWindow.Right - info.srWindow.Left + 1 < 100
                    || info.srWindow.Bottom - info.srWindow.Top + 1 < 41)
            {
                return Err(87);
            }
            let mut result = Self {
                handle,
                original: handle,
                viewport: None,
                alternate: false,
                origin: (info.dwCursorPosition.X, info.dwCursorPosition.Y),
                console,
                mode: 0,
                vt: false,
                cursor: (0, 0),
                attributes: info.wAttributes,
                timer: None,
            };
            if console {
                let mut cursor = core::mem::zeroed();
                if GetConsoleCursorInfo(handle, &raw mut cursor) == 0
                    || GetConsoleMode(handle, &raw mut result.mode) == 0
                {
                    return Err(GetLastError());
                }
                result.cursor = (cursor.dwSize, cursor.bVisible);
                ANIMATION_STOP.store(false, core::sync::atomic::Ordering::Relaxed);
                if SetConsoleCtrlHandler(Some(animation_control), 1) == 0 {
                    return Err(GetLastError());
                }
                let hidden = CONSOLE_CURSOR_INFO {
                    dwSize: cursor.dwSize,
                    bVisible: 0,
                };

                result.timer = TimerResolution::new();
                result.vt = SetConsoleMode(
                    handle,
                    result.mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING | DISABLE_NEWLINE_AUTO_RETURN,
                ) != 0;
                if !result.vt {
                    return Err(50);
                }
                result.enter_screen(&info)?;
                SetConsoleCursorInfo(result.handle, &raw const hidden);
            }
            Ok(result)
        }
    }
    fn enter_screen(
        &mut self,
        info: &windows_sys::Win32::System::Console::CONSOLE_SCREEN_BUFFER_INFO,
    ) -> Result<(), u32> {
        // SAFETY: Console handles are owned by the guard; Drop unwinds partial setup.
        unsafe {
            if self.vt {
                // Mark first so a partial write still attempts to leave the screen.
                self.alternate = true;
                write_units(
                    self.handle,
                    &"\x1b[?1049h".encode_utf16().collect::<Vec<_>>(),
                )?;
            } else {
                use windows_sys::Win32::System::Console::{
                    CONSOLE_TEXTMODE_BUFFER, CreateConsoleScreenBuffer,
                    SetConsoleActiveScreenBuffer, SetConsoleScreenBufferSize, SetConsoleWindowInfo,
                };
                let buffer = CreateConsoleScreenBuffer(
                    0xc000_0000,
                    3,
                    core::ptr::null(),
                    CONSOLE_TEXTMODE_BUFFER,
                    core::ptr::null(),
                );
                if buffer == INVALID_HANDLE_VALUE {
                    return Err(GetLastError());
                }
                self.handle = buffer;
                if SetConsoleScreenBufferSize(buffer, info.dwSize) == 0
                    || SetConsoleWindowInfo(buffer, 1, &raw const info.srWindow) == 0
                    || SetConsoleActiveScreenBuffer(buffer) == 0
                {
                    return Err(GetLastError());
                }
                self.alternate = true;
            }
        }
        Ok(())
    }
    #[must_use]
    pub fn interactive(&self) -> bool {
        self.console
    }
    #[must_use]
    pub fn stopped(&self) -> bool {
        use windows_sys::Win32::System::Console::{
            GetNumberOfConsoleInputEvents, INPUT_RECORD, KEY_EVENT, ReadConsoleInputW,
        };

        if !self.console {
            return false;
        }
        if ANIMATION_STOP.load(core::sync::atomic::Ordering::Relaxed) {
            return true;
        }
        // SAFETY: Read only available records from our attached console input.
        unsafe {
            let input = GetStdHandle(STD_INPUT_HANDLE);
            let mut count = 0;
            if GetNumberOfConsoleInputEvents(input, &raw mut count) == 0 || count == 0 {
                return false;
            }
            let mut records: [INPUT_RECORD; 32] = core::mem::zeroed();
            let mut read = 0;
            if ReadConsoleInputW(input, records.as_mut_ptr(), count.min(32), &raw mut read) == 0 {
                return false;
            }
            records.iter().take(read as usize).any(|record| {
                u32::from(record.EventType) == KEY_EVENT
                    && record.Event.KeyEvent.bKeyDown != 0
                    && record.Event.KeyEvent.wVirtualKeyCode == 0x1b
            })
        }
    }
    /// Write one complete frame, preserving compact outline markers only on consoles.
    /// # Errors
    /// Returns the console or redirected-output error.
    pub fn frame(&mut self, frame: &str) -> Result<(), u32> {
        use windows_sys::Win32::System::Console::{
            COORD, FillConsoleOutputAttribute, FillConsoleOutputCharacterW,
            GetConsoleScreenBufferInfo,
        };
        if !self.console {
            return output_handle(self.handle, &frame.replace(['\x01', '\x02'], ""));
        }
        // SAFETY: Owned/borrowed console handle and writable output structure.
        let mut info = unsafe { core::mem::zeroed() };
        if unsafe { GetConsoleScreenBufferInfo(self.handle, &raw mut info) } == 0 {
            return Err(unsafe { GetLastError() });
        }
        let window = info.srWindow;
        let width = window.Right - window.Left + 1;
        let height = window.Bottom - window.Top + 1;
        let viewport = (window.Left, window.Top, width, height);
        let changed = self.viewport != Some(viewport);
        self.viewport = Some(viewport);
        let small = width < 100 || height < 41;
        let x = window.Left + (width - 100).max(0) / 2;
        let y = window.Top + (height - 41).max(0) / 2;
        if self.vt {
            use core::fmt::Write;
            let mut text = String::from("\x1b[?2026h");
            if changed {
                text.push_str("\x1b[2J");
            }
            if small {
                text.push_str("\x1b[HResize to 100x41");
            } else {
                // CUP is relative to the visible viewport. Explicit row placement
                // avoids scrolling even when the art touches the bottom margin.
                for (row, line) in frame.lines().enumerate() {
                    let _ = write!(
                        text,
                        "\x1b[{};{}H{}",
                        y - window.Top + 1 + i16::try_from(row).unwrap_or(0),
                        x - window.Left + 1,
                        line.replace('\x01', "\x1b[34m").replace('\x02', "\x1b[39m")
                    );
                }
            }
            text.push_str("\x1b[0m\x1b[?2026l");
            return write_units(self.handle, &text.encode_utf16().collect::<Vec<_>>());
        }
        if changed {
            let count =
                u32::try_from(i32::from(info.dwSize.X) * i32::from(info.dwSize.Y)).unwrap_or(0);
            let mut written = 0;
            // SAFETY: Clear only our private screen buffer after a viewport change.
            unsafe {
                if FillConsoleOutputCharacterW(
                    self.handle,
                    32,
                    count,
                    COORD { X: 0, Y: 0 },
                    &raw mut written,
                ) == 0
                    || FillConsoleOutputAttribute(
                        self.handle,
                        self.attributes,
                        count,
                        COORD { X: 0, Y: 0 },
                        &raw mut written,
                    ) == 0
                {
                    return Err(GetLastError());
                }
            }
        }
        if small {
            return Ok(());
        }
        self.legacy_frame(frame, x, y)
    }
    fn legacy_frame(&self, frame: &str, x: i16, y: i16) -> Result<(), u32> {
        use windows_sys::Win32::System::Console::{
            CHAR_INFO, CHAR_INFO_0, COORD, SMALL_RECT, WriteConsoleOutputW,
        };
        // Win7: one rectangular write; Windows blue is bit 0 (VT index 4).
        let mut cells = Vec::with_capacity(4100);
        let mut color = self.attributes;
        for unit in frame.encode_utf16() {
            match unit {
                1 => color = (self.attributes & !15) | 1,
                2 => color = self.attributes,
                10 | 13 => {}
                _ => cells.push(CHAR_INFO {
                    Char: CHAR_INFO_0 { UnicodeChar: unit },
                    Attributes: color,
                }),
            }
        }
        if cells.len() != 4100 {
            return Err(87);
        }
        let mut rect = SMALL_RECT {
            Left: x,
            Top: y,
            Right: x + 99,
            Bottom: y + 40,
        };
        // SAFETY: The rectangle and source buffer both contain exactly 100x41 cells.
        if unsafe {
            WriteConsoleOutputW(
                self.handle,
                cells.as_ptr(),
                COORD { X: 100, Y: 41 },
                COORD { X: 0, Y: 0 },
                &raw mut rect,
            )
        } == 0
        {
            return Err(unsafe { GetLastError() });
        }
        Ok(())
    }
}
impl Drop for Animation {
    fn drop(&mut self) {
        if self.console {
            // SAFETY: Restore this console's saved cursor, mode and attributes.
            unsafe {
                use windows_sys::Win32::System::Console::{
                    CONSOLE_CURSOR_INFO, COORD, SetConsoleCtrlHandler, SetConsoleCursorInfo,
                    SetConsoleCursorPosition, SetConsoleMode, SetConsoleTextAttribute,
                };
                if self.alternate && self.vt {
                    let _ = write_units(
                        self.handle,
                        &"\x1b[?2026l\x1b[?1049l".encode_utf16().collect::<Vec<_>>(),
                    );
                }
                if self.handle != self.original {
                    use windows_sys::Win32::System::Console::SetConsoleActiveScreenBuffer;
                    SetConsoleActiveScreenBuffer(self.original);
                    CloseHandle(self.handle);
                    self.handle = self.original;
                }
                SetConsoleMode(self.handle, self.mode);
                SetConsoleTextAttribute(self.handle, self.attributes);
                SetConsoleCursorPosition(
                    self.handle,
                    COORD {
                        X: self.origin.0,
                        Y: self.origin.1,
                    },
                );
                let cursor = CONSOLE_CURSOR_INFO {
                    dwSize: self.cursor.0,
                    bVisible: self.cursor.1,
                };
                SetConsoleCursorInfo(self.handle, &raw const cursor);
                SetConsoleCtrlHandler(Some(animation_control), 0);
            }
        }
    }
}

pub(crate) fn attach_parent() {
    // SAFETY: Handles are borrowed. Save valid streams before AttachConsole can
    // replace them; invalid console handles must be replaced, not restored.
    unsafe {
        let saved = [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE].map(|kind| {
            let handle = GetStdHandle(kind);
            let kind_file = GetFileType(handle);
            let mut mode = 0;
            let usable = kind_file == 1
                || kind_file == 3
                || (kind_file == 2 && GetConsoleMode(handle, &raw mut mode) != 0);
            (kind, handle, usable)
        });
        AttachConsole(u32::MAX);
        for (kind, handle, usable) in saved {
            if usable {
                SetStdHandle(kind, handle);
            } else {
                attach_standard(kind);
            }
        }
    }
}

fn attach_standard(kind: u32) {
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    let name = if kind == STD_INPUT_HANDLE {
        windows_sys::core::w!("CONIN$")
    } else {
        windows_sys::core::w!("CONOUT$")
    };
    // SAFETY: Open this process's attached console. STARTF_USESTDHANDLES can leave
    // inherited console handles invalid even after AttachConsole succeeds on Win7.
    unsafe {
        let handle = CreateFileW(
            name,
            0xc000_0000,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            core::ptr::null(),
            OPEN_EXISTING,
            0,
            core::ptr::null_mut(),
        );
        if handle != INVALID_HANDLE_VALUE {
            SetStdHandle(kind, handle);
        }
    }
}

pub(crate) fn write_units(handle: HANDLE, units: &[u16]) -> Result<(), u32> {
    let mut offset = 0;
    while offset < units.len() {
        let mut written = 0;
        // SAFETY: The remaining UTF-16 slice is readable; retry short writes.
        if unsafe {
            WriteConsoleW(
                handle,
                units.as_ptr().add(offset).cast(),
                u32::try_from(units.len() - offset).unwrap_or(0),
                &raw mut written,
                core::ptr::null(),
            )
        } == 0
            || written == 0
        {
            // SAFETY: Capture the immediately preceding write failure.
            return Err(unsafe { GetLastError() });
        }
        offset += written as usize;
    }
    Ok(())
}

/// Improve Sleep granularity only for interactive playback and balance every request.
#[derive(Debug)]
struct TimerResolution {
    module: windows_sys::Win32::Foundation::HMODULE,
    end: unsafe extern "system" fn(u32) -> u32,
}
impl TimerResolution {
    fn new() -> Option<Self> {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        // SAFETY: Load the OS library by absolute System32 path; exports have the
        // documented WinMM signatures on every supported Windows version.
        unsafe {
            let mut path = [0_u16; 300];
            let length = windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(
                path.as_mut_ptr(),
                280,
            ) as usize;
            if length == 0 || length >= 280 {
                return None;
            }
            let suffix: Vec<u16> = "\\winmm.dll\0".encode_utf16().collect();
            path.get_mut(length..length + suffix.len())?
                .copy_from_slice(&suffix);
            let module = LoadLibraryW(path.as_ptr());
            if module.is_null() {
                return None;
            }
            let begin = GetProcAddress(module, c"timeBeginPeriod".as_ptr().cast());
            let end = GetProcAddress(module, c"timeEndPeriod".as_ptr().cast());
            if let (Some(begin), Some(end)) = (begin, end) {
                let begin: unsafe extern "system" fn(u32) -> u32 = core::mem::transmute(begin);
                let end: unsafe extern "system" fn(u32) -> u32 = core::mem::transmute(end);
                if begin(1) == 0 {
                    return Some(Self { module, end });
                }
            }
            windows_sys::Win32::Foundation::FreeLibrary(module);
            None
        }
    }
}
impl Drop for TimerResolution {
    fn drop(&mut self) {
        // SAFETY: Balance the successful 1ms request before unloading its library.
        unsafe {
            (self.end)(1);
            windows_sys::Win32::Foundation::FreeLibrary(self.module);
        }
    }
}

/// Surface an action failure when a GUI launch has no writable error stream.
pub fn error_dialog(message: &str) {
    let text: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
    // SAFETY: Terminated strings live through the synchronous dialog.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW(
            core::ptr::null_mut(),
            text.as_ptr(),
            windows_sys::core::w!("Voyager7"),
            windows_sys::Win32::UI::WindowsAndMessaging::MB_OK
                | windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONERROR,
        );
    }
}
/// Open a file with its associated program (`ShellExecuteW` "open"), as the
/// `write_*_file:open` actions do.
/// # Errors
/// Returns the `ShellExecuteW` result when it is 32 or less.
pub fn open_file(path: &str) -> Result<(), u32> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    // SAFETY: Both strings are NUL-terminated and live across the call.
    let result = unsafe {
        ShellExecuteW(
            core::ptr::null_mut(),
            windows_sys::w!("open"),
            wide.as_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result as usize;
    if code <= 32 {
        return Err(u32::try_from(code).unwrap_or(0));
    }
    Ok(())
}
