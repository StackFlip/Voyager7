#![cfg_attr(windows, no_std)]
#![cfg_attr(windows, no_main)]
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
mod windows {
    extern crate alloc;
    use alloc::vec::Vec;
    use windows_sys::Win32::{
        Foundation::{
            CloseHandle, DUPLICATE_SAME_ACCESS, DuplicateHandle, GetLastError, HANDLE,
            INVALID_HANDLE_VALUE,
        },
        System::{
            Console::{
                GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
                SetConsoleCtrlHandler,
            },
            Environment::GetCommandLineW,
            LibraryLoader::GetModuleFileNameW,
            Threading::{
                CreateProcessW, DETACHED_PROCESS, GetCurrentProcess, GetExitCodeProcess, INFINITE,
                PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOW, WaitForSingleObject,
            },
        },
    };
    v7_platform_windows::entry!(run);
    // The child shares the console and receives Ctrl+C/Break directly. Keep this
    // process alive to collect its status; do not generate a second control event.
    unsafe extern "system" fn control(event: u32) -> i32 {
        i32::from(event <= 1)
    }
    fn cli_argument(argument: &str) -> bool {
        argument.starts_with('+')
            || matches!(
                argument,
                "--version"
                    | "--help"
                    | "-h"
                    | "--list-fonts"
                    | "--replay"
                    | "--render-burst"
                    | "--conpty-smoke"
                    | "--smoke"
            )
    }
    fn run() -> u32 {
        v7_platform_windows::crash::install(concat!(
            "voyager7.com ",
            env!("CARGO_PKG_VERSION"),
            ", the console launcher"
        ));
        launch().unwrap_or_else(|code| code)
    }
    fn launch() -> Result<u32, u32> {
        let wait = v7_platform_windows::arguments()
            .iter()
            .skip(1)
            .any(|a| cli_argument(a));
        let mut path = alloc::vec![0_u16; 32768];
        // SAFETY: Writable bounded buffer; null module selects this executable.
        let length =
            unsafe { GetModuleFileNameW(core::ptr::null_mut(), path.as_mut_ptr(), 32768) } as usize;
        let units = path
            .get(..length)
            .filter(|_| length > 0 && length < path.len())
            .ok_or(206_u32)?;
        let end = units.iter().rposition(|c| *c == 92).ok_or(3_u32)? + 1;
        let mut executable = Vec::from(units.get(..end).ok_or(3_u32)?);
        executable.extend("voyager7.exe".encode_utf16());
        executable.push(0);
        let mut command = command_line(&executable)?;
        // SAFETY: These output structs permit zero initialization.
        let mut startup: STARTUPINFOW = unsafe { core::mem::zeroed() };
        startup.cb = u32::try_from(core::mem::size_of::<STARTUPINFOW>()).map_err(|_| 87_u32)?;
        let mut inherited = Vec::new();
        if wait {
            for kind in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
                inherited.push(duplicate(kind)?);
            }
            startup.dwFlags = STARTF_USESTDHANDLES;
            startup.hStdInput = *inherited.first().ok_or(6_u32)?;
            startup.hStdOutput = *inherited.get(1).ok_or(6_u32)?;
            startup.hStdError = *inherited.get(2).ok_or(6_u32)?;
            // SAFETY: Handler has the required ABI and static lifetime.
            unsafe {
                SetConsoleCtrlHandler(Some(control), 1);
            }
        }
        // SAFETY: Output-only struct; all pointers remain live through CreateProcessW.
        let mut process: PROCESS_INFORMATION = unsafe { core::mem::zeroed() };
        let created = unsafe {
            CreateProcessW(
                executable.as_ptr(),
                command.as_mut_ptr(),
                core::ptr::null(),
                core::ptr::null(),
                i32::from(wait),
                if wait { 0 } else { DETACHED_PROCESS },
                core::ptr::null(),
                core::ptr::null(),
                &raw const startup,
                &raw mut process,
            )
        };
        // SAFETY: Capture failure before closing the duplicate handles.
        let error = unsafe { GetLastError() };
        for handle in inherited {
            unsafe {
                CloseHandle(handle);
            }
        }
        if created == 0 {
            return Err(error);
        }
        let mut code = 0;
        // SAFETY: CreateProcessW supplied both owned handles; wait precedes exit query.
        unsafe {
            if wait {
                WaitForSingleObject(process.hProcess, INFINITE);
                GetExitCodeProcess(process.hProcess, &raw mut code);
            }
            CloseHandle(process.hThread);
            CloseHandle(process.hProcess);
        }
        Ok(code)
    }
    fn duplicate(kind: u32) -> Result<HANDLE, u32> {
        let mut output = core::ptr::null_mut();
        // SAFETY: All handles belong to this process; output is writable.
        unsafe {
            let input = GetStdHandle(kind);
            if input.is_null() || input == INVALID_HANDLE_VALUE {
                return Ok(input);
            }
            if DuplicateHandle(
                GetCurrentProcess(),
                input,
                GetCurrentProcess(),
                &raw mut output,
                0,
                1,
                DUPLICATE_SAME_ACCESS,
            ) == 0
            {
                return Err(GetLastError());
            }
        }
        Ok(output)
    }
    fn command_line(executable: &[u16]) -> Result<Vec<u16>, u32> {
        // Preserve the raw argument tail, including Windows quoting and empty args.
        // SAFETY: Windows owns this NUL-terminated buffer (at most 32767 units).
        let raw = unsafe { GetCommandLineW() };
        let mut tail = 0;
        let mut quoted = false;
        for index in 0..32767 {
            // SAFETY: We stop at the terminator within the Windows command line cap.
            let unit = unsafe { *raw.add(index) };
            if unit == 34 {
                quoted = !quoted;
            }
            if unit == 0 || (!quoted && (unit == 32 || unit == 9)) {
                tail = index;
                break;
            }
        }
        let mut command = alloc::vec![34];
        command.extend(executable.iter().copied().take_while(|c| *c != 0));
        command.push(34);
        for index in tail..32767 {
            // SAFETY: Same process-owned command line, bounded by its terminator.
            let unit = unsafe { *raw.add(index) };
            command.push(unit);
            if unit == 0 {
                return Ok(command);
            }
        }
        Err(206)
    }
}
