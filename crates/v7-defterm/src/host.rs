//! VM test host for ADR 0015: a windowless program with no console, like
//! Explorer, that starts one program once `<log>.go` exists, then logs what
//! `CreateProcess` returned and the process's exit code.
//!
//! `v7dt_host.exe <log> <mode> <program> [<parameters>]`, modes:
//! `shell` (ShellExecuteExW, as Explorer's Run box), `create`
//! (CreateProcessW), `createa` (CreateProcessA), `hidden` (CreateProcessW
//! with SW_HIDE, which must stay a console program), `createex`
//! (CreateProcessW with EXTENDED_STARTUPINFO_PRESENT and a STARTUPINFOEXW
//! whose attribute list is NULL).
#![cfg_attr(windows, no_std)]
#![cfg_attr(windows, no_main)]
// A VM test program, not shipped.
#![allow(clippy::pedantic, clippy::indexing_slicing)]
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../../v7-platform-windows/src/memory.rs"]
mod memory;
#[cfg(windows)]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // SAFETY: Test program; ends at once.
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(99) }
}
#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn mainCRTStartup() -> ! {
    // SAFETY: Test program entry.
    let code = unsafe { host::run() };
    // SAFETY: As above.
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(code) }
}

#[cfg(windows)]
mod host {
    use core::{
        fmt::Write as _,
        mem::{size_of, zeroed},
        ptr::{null, null_mut},
    };
    use windows_sys::{
        Win32::{
            Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE},
            Storage::FileSystem::{
                CreateFileW, FILE_APPEND_DATA, FILE_SHARE_READ, GetFileAttributesW,
                INVALID_FILE_ATTRIBUTES, OPEN_ALWAYS, WriteFile,
            },
            System::{
                Environment::GetCommandLineW,
                Threading::{
                    CreateProcessA, CreateProcessW, EXTENDED_STARTUPINFO_PRESENT,
                    GetCurrentProcessId, GetExitCodeProcess, GetProcessId, PROCESS_INFORMATION,
                    STARTF_USESHOWWINDOW, STARTUPINFOA, STARTUPINFOEXW, STARTUPINFOW, Sleep,
                    WaitForSingleObject,
                },
            },
            UI::Shell::{
                CommandLineToArgvW, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
            },
        },
        core::PWSTR,
    };

    struct Text {
        bytes: [u8; 1024],
        length: usize,
    }
    impl core::fmt::Write for Text {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            for &b in s.as_bytes() {
                if self.length < self.bytes.len() {
                    self.bytes[self.length] = b;
                    self.length += 1;
                }
            }
            Ok(())
        }
    }

    unsafe fn log(path: *const u16, args: core::fmt::Arguments<'_>) {
        let mut text = Text {
            bytes: [0; 1024],
            length: 0,
        };
        let _ = text.write_fmt(args);
        let _ = text.write_str("\r\n");
        unsafe {
            let file = CreateFileW(
                path,
                FILE_APPEND_DATA,
                FILE_SHARE_READ,
                null(),
                OPEN_ALWAYS,
                0,
                null_mut(),
            );
            if file != INVALID_HANDLE_VALUE {
                let mut written = 0;
                WriteFile(
                    file,
                    text.bytes.as_ptr(),
                    text.length as u32,
                    &raw mut written,
                    null_mut(),
                );
                CloseHandle(file);
            }
        }
    }

    unsafe fn length(text: *const u16) -> usize {
        let mut n = 0;
        while unsafe { *text.add(n) } != 0 {
            n += 1;
        }
        n
    }

    pub unsafe fn run() -> u32 {
        unsafe {
            let mut count = 0;
            let argv = CommandLineToArgvW(GetCommandLineW(), &raw mut count);
            if argv.is_null() || count < 4 {
                return 2;
            }
            let arg = |i: usize| *argv.add(i) as *const u16;
            let log_path = arg(1);
            let mode = core::slice::from_raw_parts(arg(2), length(arg(2)));
            let program = arg(3);
            let parameters = if count > 4 { arg(4) } else { null() };
            log(
                log_path,
                format_args!("ready pid={}", GetCurrentProcessId()),
            );
            // Wait for `<log>.go`.
            let mut go = [0_u16; 600];
            let n = length(log_path);
            go[..n].copy_from_slice(core::slice::from_raw_parts(log_path, n));
            go[n..n + 3].copy_from_slice(&[u16::from(b'.'), u16::from(b'g'), u16::from(b'o')]);
            let mut waited = 0;
            while GetFileAttributesW(go.as_ptr()) == INVALID_FILE_ATTRIBUTES {
                Sleep(100);
                waited += 100;
                if waited > 180_000 {
                    log(log_path, format_args!("no go file"));
                    return 3;
                }
            }
            let ascii = |m: &[u8]| mode.iter().copied().eq(m.iter().map(|&b| u16::from(b)));
            let process: HANDLE;
            if ascii(b"shell") {
                let mut info: SHELLEXECUTEINFOW = zeroed();
                info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
                info.fMask = SEE_MASK_NOCLOSEPROCESS;
                info.lpFile = program;
                info.lpParameters = parameters;
                info.nShow = 1;
                let ok = ShellExecuteExW(&raw mut info);
                log(
                    log_path,
                    format_args!(
                        "shell ok={ok} error={} process={:?}",
                        GetLastError(),
                        info.hProcess
                    ),
                );
                process = info.hProcess;
            } else {
                // Command line: "<program>" <parameters>
                let mut line = [0_u16; 4096];
                let mut at = 0;
                line[at] = u16::from(b'"');
                at += 1;
                let p = length(program);
                line[at..at + p].copy_from_slice(core::slice::from_raw_parts(program, p));
                at += p;
                line[at] = u16::from(b'"');
                at += 1;
                if !parameters.is_null() {
                    line[at] = u16::from(b' ');
                    at += 1;
                    let q = length(parameters);
                    line[at..at + q].copy_from_slice(core::slice::from_raw_parts(parameters, q));
                    at += q;
                }
                let mut info: PROCESS_INFORMATION = zeroed();
                let ok;
                if ascii(b"createa") {
                    let mut narrow = [0_u8; 4096];
                    for (n, w) in narrow.iter_mut().zip(&line[..at]) {
                        *n = u8::try_from(*w).unwrap_or(b'?');
                    }
                    let mut startup: STARTUPINFOA = zeroed();
                    startup.cb = size_of::<STARTUPINFOA>() as u32;
                    ok = CreateProcessA(
                        null(),
                        narrow.as_mut_ptr(),
                        null(),
                        null(),
                        0,
                        0,
                        null(),
                        null(),
                        &raw const startup,
                        &raw mut info,
                    );
                } else if ascii(b"createex") {
                    let mut startup: STARTUPINFOEXW = zeroed();
                    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
                    ok = CreateProcessW(
                        null(),
                        line.as_mut_ptr() as PWSTR,
                        null(),
                        null(),
                        0,
                        EXTENDED_STARTUPINFO_PRESENT,
                        null(),
                        null(),
                        &raw const startup.StartupInfo,
                        &raw mut info,
                    );
                } else {
                    let mut startup: STARTUPINFOW = zeroed();
                    startup.cb = size_of::<STARTUPINFOW>() as u32;
                    if ascii(b"hidden") {
                        startup.dwFlags = STARTF_USESHOWWINDOW;
                        startup.wShowWindow = 0;
                    }
                    ok = CreateProcessW(
                        null(),
                        line.as_mut_ptr() as PWSTR,
                        null(),
                        null(),
                        0,
                        0,
                        null(),
                        null(),
                        &raw const startup,
                        &raw mut info,
                    );
                }
                log(
                    log_path,
                    format_args!(
                        "create ok={ok} error={} pid={} tid={}",
                        GetLastError(),
                        info.dwProcessId,
                        info.dwThreadId
                    ),
                );
                if ok != 0 {
                    CloseHandle(info.hThread);
                }
                process = info.hProcess;
            }
            if process.is_null() {
                return 4;
            }
            log(log_path, format_args!("pid={}", GetProcessId(process)));
            let wait = WaitForSingleObject(process, 180_000);
            let mut code = 0;
            GetExitCodeProcess(process, &raw mut code);
            log(log_path, format_args!("wait={wait} exit={code}"));
            CloseHandle(process);
            0
        }
    }
}
