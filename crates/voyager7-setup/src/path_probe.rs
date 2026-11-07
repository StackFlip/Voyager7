//! Acceptance-only probes call the shipping PATH refresh and exercise cleanup's
//! original-parent wait. Never included in any shipping archive.
#![cfg_attr(windows, no_std)]
#![cfg_attr(windows, no_main)]
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
extern crate alloc;
#[cfg(windows)]
#[allow(dead_code)]
mod registry;
#[cfg(windows)]
mod install {
    #[derive(Clone, Copy, PartialEq, Eq)]
    pub enum Scope {
        CurrentUser,
        AllUsers,
    }
}
#[cfg(windows)]
mod util {
    pub fn wide(s: &str) -> alloc::vec::Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }
}
#[cfg(windows)]
v7_platform_windows::entry!(run);
#[cfg(windows)]
fn run() -> u32 {
    use windows_sys::Win32::System::Environment::{
        GetEnvironmentVariableW, SetEnvironmentVariableW,
    };
    let args = v7_platform_windows::arguments();
    let Some(output) = args.get(1) else {
        return 87;
    };
    if output == "/cleanup-parent" {
        return args.get(2).map_or(87, |dir| cleanup_parent(dir));
    }
    // SAFETY: Terminated buffers and capacity bounded output.
    unsafe {
        SetEnvironmentVariableW(
            windows_sys::core::w!("PATH"),
            windows_sys::core::w!("C:\\stale-path"),
        );
        registry::refresh_process_path();
        let mut path = alloc::vec![0_u16; 32768];
        let count =
            GetEnvironmentVariableW(windows_sys::core::w!("PATH"), path.as_mut_ptr(), 32768);
        let text =
            alloc::string::String::from_utf16_lossy(path.get(..count as usize).unwrap_or(&[]));
        if let Err(code) = v7_platform_windows::write_file(
            output,
            alloc::format!("PATH after shipping refresh: {text}\r\n").as_bytes(),
        ) {
            return code;
        }
    }
    child("cmd.exe /d /c voyager7 +version >nul")
}
#[cfg(windows)]
fn cleanup_parent(directory: &str) -> u32 {
    use windows_sys::Win32::{
        Storage::FileSystem::{GetFileAttributesW, INVALID_FILE_ATTRIBUTES},
        System::Threading::GetCurrentProcessId,
    };
    // SAFETY: Process query and terminated filename.
    unsafe {
        let pid = GetCurrentProcessId();
        let image = alloc::format!("{directory}\\uninstall.exe");
        let code = child(&alloc::format!("\"{image}\" /S /waitpid={pid}"));
        if code != 0 {
            return code;
        }
        // Cleanup must still be waiting for us after the worker has exited.
        if GetFileAttributesW(util::wide(&image).as_ptr()) == INVALID_FILE_ATTRIBUTES {
            return 1;
        }
        0
    }
}
#[cfg(windows)]
fn child(command: &str) -> u32 {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{
            CREATE_NO_WINDOW, CreateProcessW, GetExitCodeProcess, INFINITE, PROCESS_INFORMATION,
            STARTUPINFOW, WaitForSingleObject,
        },
    };
    // SAFETY: Writable command line, initialized outputs and owned process handles.
    unsafe {
        let mut line = util::wide(command);
        let mut start: STARTUPINFOW = core::mem::zeroed();
        start.cb = u32::try_from(core::mem::size_of::<STARTUPINFOW>()).unwrap_or(0);
        let mut process: PROCESS_INFORMATION = core::mem::zeroed();
        if CreateProcessW(
            core::ptr::null(),
            line.as_mut_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            0,
            CREATE_NO_WINDOW,
            core::ptr::null(),
            core::ptr::null(),
            &raw const start,
            &raw mut process,
        ) == 0
        {
            return 1;
        }
        WaitForSingleObject(process.hProcess, INFINITE);
        let mut code = 1;
        GetExitCodeProcess(process.hProcess, &raw mut code);
        CloseHandle(process.hProcess);
        CloseHandle(process.hThread);
        code
    }
}
