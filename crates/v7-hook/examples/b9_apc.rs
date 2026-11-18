//! Guest-only APC success/fallback checks using an owned native console.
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
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(99) }
}
#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn mainCRTStartup() -> ! {
    let code = checks::run().err().unwrap_or(0);
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(code) }
}
#[cfg(windows)]
mod checks {
    use core::{
        mem::zeroed,
        ptr::{null, null_mut},
    };
    use v7_hook::{
        initialization::Initialization,
        injector::{self, Loaded},
        transport::Endpoint,
    };
    use windows_sys::{
        Win32::{
            Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
            Security::SECURITY_ATTRIBUTES,
            Storage::FileSystem::{
                CREATE_ALWAYS, CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
                WriteFile,
            },
            System::{
                Console::{
                    AllocConsole, COORD, FillConsoleOutputCharacterW, FreeConsole,
                    GetConsoleWindow, ReadConsoleOutputCharacterW, SetConsoleCursorPosition,
                    SetConsoleMode,
                },
                Threading::{
                    CREATE_SUSPENDED, CreateProcessW, GetCurrentProcessId, GetExitCodeProcess,
                    OpenProcess, OpenThread, PROCESS_INFORMATION, PROCESS_QUERY_INFORMATION,
                    PROCESS_VM_OPERATION, PROCESS_VM_WRITE, ResumeThread, STARTF_USESTDHANDLES,
                    STARTUPINFOW, THREAD_QUERY_LIMITED_INFORMATION, THREAD_SET_CONTEXT,
                    WaitForSingleObject,
                },
            },
            UI::WindowsAndMessaging::ShowWindow,
        },
        w,
    };
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn QueryProcessCycleTime(process: HANDLE, cycles: *mut u64) -> i32;
    }
    pub fn run() -> Result<(), u32> {
        // SAFETY: This session-0 harness detaches only its own console and creates a private one.
        unsafe {
            FreeConsole();
            if AllocConsole() == 0 {
                return Err(1);
            }
            ShowWindow(GetConsoleWindow(), 0);
            let security = SECURITY_ATTRIBUTES {
                nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>()).map_err(|_| 4_u32)?,
                lpSecurityDescriptor: null_mut(),
                bInheritHandle: 1,
            };
            let output = CreateFileW(
                w!("CONOUT$"),
                0xc000_0000,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                &raw const security,
                OPEN_EXISTING,
                0,
                null_mut(),
            );
            let input = CreateFileW(
                w!("CONIN$"),
                0xc000_0000,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                &raw const security,
                OPEN_EXISTING,
                0,
                null_mut(),
            );
            if output == INVALID_HANDLE_VALUE || input == INVALID_HANDLE_VALUE {
                return Err(2);
            }
            SetConsoleMode(output, 3);
            let report = CreateFileW(
                w!("C:\\v7\\b9\\apc-check\\results.txt"),
                0x4000_0000,
                FILE_SHARE_READ,
                null(),
                CREATE_ALWAYS,
                0,
                null_mut(),
            );
            if report == INVALID_HANDLE_VALUE {
                return Err(3);
            }
            let cases = if cfg!(feature = "fault-tests") { 15 } else { 9 };
            for case in 0..cases {
                let result = check(case, input, output);
                record(report, case, result.is_ok())?;
                result?;
            }
            CloseHandle(report);
            CloseHandle(input);
            CloseHandle(output);
        }
        Ok(())
    }
    unsafe fn record(report: HANDLE, case: u8, pass: bool) -> Result<(), u32> {
        let row = [
            b'0' + case / 10,
            b'0' + case % 10,
            b',',
            if pass { b'1' } else { b'0' },
            b'\r',
            b'\n',
        ];
        let mut written = 0;
        // SAFETY: Six initialized report bytes and a live owned output file.
        if unsafe { WriteFile(report, row.as_ptr(), 6, &raw mut written, null_mut()) } == 0
            || written != 6
        {
            return Err(6);
        }
        Ok(())
    }
    unsafe fn check(case: u8, input: HANDLE, output: HANDLE) -> Result<(), u32> {
        // SAFETY: Private console handles and a child owned until its exit wait.
        unsafe {
            let origin = COORD { X: 0, Y: 0 };
            let mut written = 0;
            FillConsoleOutputCharacterW(output, 32, 200, origin, &raw mut written);
            SetConsoleCursorPosition(output, origin);
            let (endpoint, names) = Endpoint::listen().map_err(|_| 10_u32)?;
            let identity = endpoint.allocate_buffer().ok_or(11_u32)?;
            let _ = endpoint.set_active_buffer(identity);
            let mut config = Initialization::new(GetCurrentProcessId(), names.wire_names());
            config.bind_standard_output(identity);
            if case == 4 {
                config.version = 0;
            }
            if case == 5 {
                config.names = [[0; 64]; 4];
            }
            if case == 10 {
                config.version = 0xb900;
            }
            if case == 13 {
                config.version = 0xb901;
            }
            #[cfg(feature = "fault-tests")]
            windows_sys::Win32::System::Environment::SetEnvironmentVariableW(
                w!("V7_APC_FAULT"),
                if case == 9 {
                    w!("1")
                } else if case == 12 {
                    w!("2")
                } else {
                    w!("0")
                },
            );
            let owned = spawn(case, input, output)?;
            let child = &owned.0;
            let loaded = inject(case, child, &config);
            if case == 12 {
                let mut cycles = 0;
                if QueryProcessCycleTime(child.hProcess, &raw mut cycles) == 0 || cycles == 0 {
                    return Err(14);
                }
            }
            // The session owner closes its listener before resuming on injection failure.
            if loaded.is_err() {
                drop(endpoint);
            }
            verify(case, child, loaded, output)?;
            Ok(())
        }
    }
    unsafe fn inject(
        case: u8,
        child: &PROCESS_INFORMATION,
        config: &Initialization,
    ) -> Result<Loaded, injector::Error> {
        // SAFETY: Guard owns a suspended child; aliases intentionally restrict rights for OS failure checks.
        unsafe {
            let path = match case {
                1 => "relative.dll",
                2 => "C:\\v7\\b9\\apc-check\\missing.dll",
                3 => "C:\\Windows\\System32\\kernel32.dll",
                _ => "C:\\v7\\b9\\apc-check\\v7-hook.dll",
            };
            let mut wide = [0_u16; 260];
            let length = path.encode_utf16().count() + 1;
            for (dest, unit) in wide.iter_mut().zip(path.encode_utf16()) {
                *dest = unit;
            }
            let thread = if case == 6 || case == 11 {
                let rights = if case == 6 {
                    THREAD_QUERY_LIMITED_INFORMATION
                } else {
                    THREAD_SET_CONTEXT
                };
                OpenThread(rights, 0, child.dwThreadId)
            } else {
                child.hThread
            };
            let process = if case == 7 || case == 14 {
                let rights = PROCESS_QUERY_INFORMATION
                    | if case == 14 {
                        PROCESS_VM_OPERATION | PROCESS_VM_WRITE
                    } else {
                        0
                    };
                OpenProcess(rights, 0, child.dwProcessId)
            } else {
                child.hProcess
            };
            let loaded = injector::apc::initialize(
                process,
                thread,
                child.dwProcessId,
                wide.get(..length).ok_or(injector::Error::InvalidPath)?,
                config,
            );
            if case == 6 || case == 11 {
                CloseHandle(thread);
            }
            if case == 7 || case == 14 {
                CloseHandle(process);
            }
            loaded
        }
    }
    struct Child(PROCESS_INFORMATION);
    impl Drop for Child {
        fn drop(&mut self) {
            // SAFETY: This guard owns only the harness child and always reaps it on failure.
            unsafe {
                if WaitForSingleObject(self.0.hProcess, 0) != 0 {
                    windows_sys::Win32::System::Threading::TerminateProcess(self.0.hProcess, 98);
                    WaitForSingleObject(self.0.hProcess, 5000);
                }
                CloseHandle(self.0.hThread);
                CloseHandle(self.0.hProcess);
            }
        }
    }
    unsafe fn spawn(case: u8, input: HANDLE, output: HANDLE) -> Result<Child, u32> {
        // SAFETY: Handles belong to the private console; guard retains the child.
        unsafe {
            let command = if case == 8 {
                "C:\\Windows\\SysWOW64\\cmd.exe /d /c echo APC-FALLBACK"
            } else {
                "cmd.exe /d /c echo APC-FALLBACK"
            };
            let mut line = [0_u16; 128];
            for (dest, unit) in line.iter_mut().zip(command.encode_utf16()) {
                *dest = unit;
            }
            let mut startup: STARTUPINFOW = zeroed();
            startup.cb = u32::try_from(size_of::<STARTUPINFOW>()).map_err(|_| 5_u32)?;
            startup.dwFlags = STARTF_USESTDHANDLES;
            startup.hStdInput = input;
            startup.hStdOutput = output;
            startup.hStdError = output;
            let mut child: PROCESS_INFORMATION = zeroed();
            if CreateProcessW(
                null(),
                line.as_mut_ptr(),
                null(),
                null(),
                1,
                CREATE_SUSPENDED,
                null(),
                null(),
                &raw const startup,
                &raw mut child,
            ) == 0
            {
                return Err(12);
            }
            Ok(Child(child))
        }
    }
    unsafe fn verify(
        case: u8,
        child: &PROCESS_INFORMATION,
        loaded: Result<Loaded, injector::Error>,
        output: HANDLE,
    ) -> Result<(), u32> {
        // SAFETY: The child is owned and live until its exit wait; console is private.
        unsafe {
            let origin = COORD { X: 0, Y: 0 };
            let expected = match case {
                0 => loaded == Ok(Loaded::Acknowledged),
                8 => loaded == Ok(Loaded::Wow64Skipped),
                9 | 10 => loaded == Err(injector::Error::Timeout),
                12 => loaded == Err(injector::Error::OperatingSystem(5)),
                13 => matches!(loaded, Err(injector::Error::Coverage { failures: 1, .. })),
                _ => loaded.is_err(),
            };
            if !expected {
                return Err(20 + u32::from(case));
            }
            if ResumeThread(child.hThread) != 1 {
                return Err(30 + u32::from(case));
            }
            if WaitForSingleObject(child.hProcess, 10000) != 0 {
                return Err(40 + u32::from(case));
            }
            let mut code = 99;
            GetExitCodeProcess(child.hProcess, &raw mut code);
            if code != 0 {
                return Err(code);
            }
            // Successful Win10 hook output is VT-owned; the UI oracle checks it.
            // Failed injections and WOW64 must leave native cells readable.
            if case == 0 {
                return Ok(());
            }
            let mut text = [0_u16; 12];
            let mut read = 0;
            if ReadConsoleOutputCharacterW(output, text.as_mut_ptr(), 12, origin, &raw mut read)
                == 0
                || !text.iter().copied().eq("APC-FALLBACK".encode_utf16())
            {
                return Err(60 + u32::from(case));
            }
            Ok(())
        }
    }
}
