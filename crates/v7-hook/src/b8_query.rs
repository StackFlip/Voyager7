//! Real multi-process VT cursor seam, launched inside the scraper's private console.
#![cfg_attr(windows, no_std)]
#![cfg_attr(windows, no_main)]
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../../v7-platform-windows/src/memory.rs"]
mod memory;
#[cfg(windows)]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // SAFETY: This diagnostic owns only its process.
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(99) }
}
#[cfg(windows)]
fn check(output: windows_sys::Win32::Foundation::HANDLE, column: i16, row: i16) -> Result<(), u32> {
    use windows_sys::Win32::System::Console::{
        CONSOLE_SCREEN_BUFFER_INFO, CONSOLE_SCREEN_BUFFER_INFOEX, GetConsoleScreenBufferInfo,
        GetConsoleScreenBufferInfoEx,
    };
    // SAFETY: Initialized writable console query structures, live standard output.
    unsafe {
        let mut basic: CONSOLE_SCREEN_BUFFER_INFO = core::mem::zeroed();
        if GetConsoleScreenBufferInfo(output, &raw mut basic) == 0 {
            return Err(windows_sys::Win32::Foundation::GetLastError());
        }
        if basic.dwCursorPosition.X != basic.srWindow.Left + column
            || basic.dwCursorPosition.Y != basic.srWindow.Top + row
        {
            return Err(1001);
        }
        let mut extended: CONSOLE_SCREEN_BUFFER_INFOEX = core::mem::zeroed();
        extended.cbSize = u32::try_from(core::mem::size_of_val(&extended)).map_err(|_| 87_u32)?;
        if GetConsoleScreenBufferInfoEx(output, &raw mut extended) == 0 {
            return Err(windows_sys::Win32::Foundation::GetLastError());
        }
        if extended.dwCursorPosition.X != extended.srWindow.Left + column
            || extended.dwCursorPosition.Y != extended.srWindow.Top + row
        {
            return Err(1002);
        }
    }
    Ok(())
}
#[cfg(windows)]
fn run() -> Result<(), u32> {
    use windows_sys::Win32::{
        Foundation::GetLastError,
        System::Console::{GetConsoleMode, GetStdHandle, STD_OUTPUT_HANDLE, SetConsoleMode},
    };
    // SAFETY: The harness launches this helper within its own private console.
    unsafe {
        windows_sys::Win32::System::Console::AttachConsole(u32::MAX);
        let output = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0;
        if GetConsoleMode(output, &raw mut mode) == 0 || SetConsoleMode(output, mode | 0x000c) == 0
        {
            return Err(GetLastError());
        }
        let cmd = windows_sys::Win32::System::Environment::GetCommandLineW();
        let mut length = 0;
        while *cmd.add(length) != 0 {
            length += 1;
        }
        let child = core::slice::from_raw_parts(cmd, length)
            .windows(6)
            .any(|s| s == [47, 99, 104, 105, 108, 100]);
        let bytes: &[u8] = if child {
            b"CHILD\r\n"
        } else {
            b"\x1b[2J\x1b[H\x1b[38;5;196mRED \x1b[38;2;12;34;56mRGB\x1b[0m\r\n"
        };
        let mut accepted = 0;
        if windows_sys::Win32::Storage::FileSystem::WriteFile(
            output,
            bytes.as_ptr(),
            u32::try_from(bytes.len()).map_err(|_| 87_u32)?,
            &raw mut accepted,
            core::ptr::null_mut(),
        ) == 0
        {
            return Err(GetLastError());
        }
        check(output, 0, if child { 2 } else { 1 })?;
        if !child {
            launch_child()?;
            check(output, 0, 2)?;
            metadata_edges(output, mode)?;
            if SetConsoleMode(output, mode) == 0 {
                return Err(GetLastError());
            }
        }
    }
    Ok(())
}
#[cfg(windows)]
fn metadata_edges(output: windows_sys::Win32::Foundation::HANDLE, mode: u32) -> Result<(), u32> {
    use windows_sys::Win32::{
        Foundation::GetLastError,
        System::Console::{
            CONSOLE_SCREEN_BUFFER_INFO, COORD, GetConsoleScreenBufferInfo,
            SetConsoleCursorPosition, SetConsoleMode, SetConsoleTextAttribute,
        },
    };
    // SAFETY: This helper owns its console writes and validated metadata outputs.
    unsafe {
        for (flags, text, x, y) in [
            (4, b"\x1b[5;6HX\n".as_slice(), 0, 5),
            (12, b"\x1b[7;6HX\n".as_slice(), 6, 7),
        ] {
            if SetConsoleMode(output, (mode & !0x000c) | flags) == 0 {
                return Err(GetLastError());
            }
            let mut accepted = 0;
            if windows_sys::Win32::Storage::FileSystem::WriteFile(
                output,
                text.as_ptr(),
                u32::try_from(text.len()).map_err(|_| 87_u32)?,
                &raw mut accepted,
                core::ptr::null_mut(),
            ) == 0
            {
                return Err(GetLastError());
            }
            check(output, x, y)?;
        }
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = core::mem::zeroed();
        if GetConsoleScreenBufferInfo(output, &raw mut info) == 0 {
            return Err(GetLastError());
        }
        if SetConsoleCursorPosition(
            output,
            COORD {
                X: info.srWindow.Left + 11,
                Y: info.srWindow.Top + 9,
            },
        ) == 0
            || SetConsoleTextAttribute(output, 0x1e) == 0
        {
            return Err(GetLastError());
        }
        check(output, 11, 9)?;
        if GetConsoleScreenBufferInfo(output, &raw mut info) == 0 {
            return Err(GetLastError());
        }
        native_scroll_edge(output)?;
        if info.wAttributes & 0xff != 0x1e {
            return Err(1004);
        }
    }
    Ok(())
}
#[cfg(windows)]
fn native_scroll_edge(output: windows_sys::Win32::Foundation::HANDLE) -> Result<(), u32> {
    use windows_sys::Win32::System::Console::{
        CHAR_INFO, CHAR_INFO_0, COORD, SMALL_RECT, ScrollConsoleScreenBufferW, WriteConsoleOutputW,
    };
    let mut cells = [CHAR_INFO {
        Char: CHAR_INFO_0 { UnicodeChar: 32 },
        Attributes: 0x1e,
    }; 5];
    for (cell, byte) in cells.iter_mut().zip(b"PATCH") {
        cell.Char.UnicodeChar = u16::from(*byte);
    }
    let mut source = SMALL_RECT {
        Left: 0,
        Top: 100,
        Right: 4,
        Bottom: 100,
    };
    // SAFETY: This helper owns its console; the fixed arrays cover both validated native rectangles.
    unsafe {
        if WriteConsoleOutputW(
            output,
            cells.as_ptr(),
            COORD { X: 5, Y: 1 },
            COORD { X: 0, Y: 0 },
            &raw mut source,
        ) == 0
            || ScrollConsoleScreenBufferW(
                output,
                &raw const source,
                core::ptr::null(),
                COORD { X: 0, Y: 10 },
                cells.as_ptr(),
            ) == 0
        {
            return Err(windows_sys::Win32::Foundation::GetLastError());
        }
    }
    check(output, 11, 9)
}
#[cfg(windows)]
fn launch_child() -> Result<(), u32> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError, WAIT_OBJECT_0},
        System::Threading::{
            CreateProcessW, GetExitCodeProcess, PROCESS_INFORMATION, STARTUPINFOW,
            TerminateProcess, WaitForSingleObject,
        },
    };
    // SAFETY: The child is our disposable helper, with inherited console handles.
    unsafe {
        let mut line = [0_u16; 128];
        for (dest, unit) in line
            .iter_mut()
            .zip("C:\\v7\\b9\\b8_query.exe /child".encode_utf16())
        {
            *dest = unit;
        }
        let mut startup: STARTUPINFOW = core::mem::zeroed();
        startup.cb = u32::try_from(core::mem::size_of_val(&startup)).map_err(|_| 87_u32)?;
        let mut process: PROCESS_INFORMATION = core::mem::zeroed();
        if CreateProcessW(
            core::ptr::null(),
            line.as_mut_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            1,
            0,
            core::ptr::null(),
            core::ptr::null(),
            &raw const startup,
            &raw mut process,
        ) == 0
        {
            return Err(GetLastError());
        }
        CloseHandle(process.hThread);
        let waited = WaitForSingleObject(process.hProcess, 10000);
        let mut code = 1;
        GetExitCodeProcess(process.hProcess, &raw mut code);
        if waited != WAIT_OBJECT_0 {
            TerminateProcess(process.hProcess, 1);
        }
        CloseHandle(process.hProcess);
        if waited != WAIT_OBJECT_0 || code != 0 {
            return Err(1003);
        }
    }
    Ok(())
}
#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn mainCRTStartup() -> ! {
    let result = run().err().unwrap_or(0);
    // SAFETY: Return this helper's result to the test shell.
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(result) }
}
