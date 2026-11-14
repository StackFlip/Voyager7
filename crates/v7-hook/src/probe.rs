//! Interactive-session development probe; never runs against the owner's console.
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
    // SAFETY: A probe assertion failure terminates only this probe process.
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(99) }
}

#[cfg(windows)]
mod windows {
    use core::mem::transmute;
    use v7_hook::{initialization::Initialization, protocol::Kind, transport::Endpoint};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{CREATE_ALWAYS, CreateFileW, FILE_ATTRIBUTE_NORMAL, WriteFile},
        System::{
            Console::{AllocConsole, FreeConsole, GetStdHandle, STD_OUTPUT_HANDLE, WriteConsoleW},
            LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW},
            Threading::{ExitProcess, GetCurrentProcessId},
        },
    };
    static ENCODING_PAGE: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
    static ENCODING_ERROR: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
    static DIRECTORY_SEEN: core::sync::atomic::AtomicBool =
        core::sync::atomic::AtomicBool::new(false);
    static POWERSHELL_EXIT: core::sync::atomic::AtomicU32 =
        core::sync::atomic::AtomicU32::new(u32::MAX);
    static LAST_LAUNCH: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
    static RECORD_PIDS: [core::sync::atomic::AtomicU32; 8] =
        [const { core::sync::atomic::AtomicU32::new(0) }; 8];
    static SHELL_FEEDS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
    static INITIALIZER_SEEN: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
    type Initialize = unsafe extern "system" fn(*mut Initialization) -> u32;
    type Write = unsafe extern "system" fn(
        *mut core::ffi::c_void,
        *const u16,
        u32,
        *mut u32,
        *const core::ffi::c_void,
    ) -> i32;

    pub fn run() -> Result<Initialization, u32> {
        // SAFETY: Detach only this probe from its scheduled-task parent's console; create our own.
        unsafe {
            FreeConsole();
            if AllocConsole() == 0 {
                return Err(GetLastError());
            }
        }
        let (mut listener, names) = Endpoint::listen().map_err(|_| 1001_u32)?;
        // SAFETY: The checked development artifact is loaded by absolute path.
        let module = unsafe { LoadLibraryW(windows_sys::w!("C:\\v7\\b8\\h8\\v7-hook.dll")) };
        if module.is_null() {
            return Err(1002);
        }
        // SAFETY: The DLL entry has our documented, versioned initialization ABI.
        let initialize: Initialize = unsafe {
            transmute(
                GetProcAddress(module, c"Voyager7HookInitialize".as_ptr().cast())
                    .ok_or(1003_u32)?,
            )
        };
        // SAFETY: GetCurrentProcessId has no preconditions.
        let mut configuration =
            Initialization::new(unsafe { GetCurrentProcessId() }, names.wire_names());
        let buffer = listener.allocate_buffer().ok_or(1000_u32)?;
        let _ = listener.set_active_buffer(buffer);
        configuration.inherited_modes = [1; 2];
        configuration.inherited_buffers = [buffer; 2];
        // SAFETY: Local, initialized argument remains live and writable until the call returns.
        unsafe {
            initialize(&raw mut configuration);
        }
        if configuration.slots == 0 {
            return Err(1004);
        }
        legacy_probe(&mut listener)?;
        loader_probe(&mut listener)?;
        vt_probe(&mut listener)?;
        failed_launch_probe()?;
        child_probe(&mut listener)?;
        directory_probe(&mut listener)?;
        shell_probe(
            &mut listener,
            "C:\\Windows\\System32\\cmd.exe /d /c cd /d C:\\v7\\b8\\h8 & echo H8 cmd & C:\\v7\\b8\\h8\\h8-child.exe --child",
            2,
        )?;
        wow64_probe(&mut listener)?;
        powershell_probe(&mut listener)?;
        Ok(configuration)
    }
    fn legacy_probe(listener: &mut Endpoint) -> Result<(), u32> {
        // SAFETY: Fresh console owns the output handle; the source and output count are valid.
        unsafe {
            let output = GetStdHandle(STD_OUTPUT_HANDLE);
            let text = [0x010a_u16, 0x020a, 10];
            let mut accepted = 0;
            if WriteConsoleW(
                output,
                text.as_ptr(),
                3,
                &raw mut accepted,
                core::ptr::null(),
            ) == 0
            {
                return Err(1005);
            }
            let record = listener
                .receive(1000)
                .map_err(|_| 1006_u32)?
                .ok_or(1007_u32)?;
            if record.kind != Kind::LineFeeds as u32 || record.line_feeds != 1 {
                return Err(1008);
            }
            let kernel = GetModuleHandleW(windows_sys::w!("kernel32.dll"));
            let dynamic: Write = transmute(
                GetProcAddress(kernel, c"WriteConsoleW".as_ptr().cast()).ok_or(1009_u32)?,
            );
            if dynamic(
                output,
                text.as_ptr(),
                3,
                &raw mut accepted,
                core::ptr::null(),
            ) == 0
            {
                return Err(1010);
            }
            let record = listener
                .receive(1000)
                .map_err(|_| 1011_u32)?
                .ok_or(1012_u32)?;
            if record.kind != Kind::LineFeeds as u32 || record.line_feeds != 1 {
                return Err(1013);
            }
        }
        Ok(())
    }
    fn launch(command_text: &str) -> Result<u32, u32> {
        use windows_sys::Win32::System::Threading::{
            CreateProcessW, GetExitCodeProcess, PROCESS_INFORMATION, STARTUPINFOW,
            WaitForSingleObject,
        };
        // SAFETY: Launch only the specified test fixture/shell in this probe's fresh console.
        unsafe {
            let mut startup: STARTUPINFOW = core::mem::zeroed();
            startup.cb = u32::try_from(core::mem::size_of::<STARTUPINFOW>()).unwrap_or(0);
            let mut process: PROCESS_INFORMATION = core::mem::zeroed();
            let mut command = [0_u16; 1024];
            if command_text.len() >= command.len() {
                return Err(1300);
            }
            for (destination, unit) in command.iter_mut().zip(command_text.encode_utf16()) {
                *destination = unit;
            }
            if CreateProcessW(
                core::ptr::null(),
                command.as_mut_ptr(),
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
                return Err(1301);
            }
            LAST_LAUNCH.store(process.dwProcessId, core::sync::atomic::Ordering::Relaxed);
            let waited = WaitForSingleObject(process.hProcess, 30000);
            let mut code = 0;
            GetExitCodeProcess(process.hProcess, &raw mut code);
            CloseHandle(process.hThread);
            CloseHandle(process.hProcess);
            if waited != 0 {
                return Err(1302);
            }
            Ok(code)
        }
    }
    fn drain(listener: &mut Endpoint) -> Result<u32, u32> {
        for pid in &RECORD_PIDS {
            pid.store(0, core::sync::atomic::Ordering::Relaxed);
        }
        let mut feeds = 0;
        for _ in 0..256 {
            match listener.receive(0) {
                Ok(Some(record)) => {
                    if record.kind == Kind::CurrentDirectory as u32
                        && record.process == LAST_LAUNCH.load(core::sync::atomic::Ordering::Relaxed)
                        && directory_matches(&record, "C:\\v7\\b8\\h8")
                    {
                        DIRECTORY_SEEN.store(true, core::sync::atomic::Ordering::Relaxed);
                    }

                    if record.kind != Kind::CurrentDirectory as u32
                        && !RECORD_PIDS.iter().any(|pid| {
                            pid.load(core::sync::atomic::Ordering::Relaxed) == record.process
                        })
                        && let Some(pid) = RECORD_PIDS
                            .iter()
                            .find(|pid| pid.load(core::sync::atomic::Ordering::Relaxed) == 0)
                    {
                        pid.store(record.process, core::sync::atomic::Ordering::Relaxed);
                    }
                    if record.kind == Kind::LineFeeds as u32 {
                        feeds += record.line_feeds;
                    }
                }
                Ok(None) | Err(v7_hook::transport::Error::Timeout) => return Ok(feeds),
                Err(_) => return Err(1303),
            }
        }
        Err(1304)
    }
    fn shell_probe(listener: &mut Endpoint, command: &str, minimum: u32) -> Result<(), u32> {
        if launch(command)? != 0 {
            return Err(1305);
        }
        let feeds = drain(listener)?;
        SHELL_FEEDS.store(feeds, core::sync::atomic::Ordering::Relaxed);
        let parent = LAST_LAUNCH.load(core::sync::atomic::Ordering::Relaxed);
        let pids = RECORD_PIDS
            .each_ref()
            .map(|pid| pid.load(core::sync::atomic::Ordering::Relaxed));
        let child = pids
            .iter()
            .copied()
            .find(|pid| *pid != 0 && *pid != parent)
            .ok_or(1307_u32)?;
        if !pids.contains(&parent)
            || !pids
                .iter()
                .any(|pid| *pid != 0 && *pid != parent && *pid != child)
        {
            return Err(1308);
        }
        if !DIRECTORY_SEEN.load(core::sync::atomic::Ordering::Relaxed) {
            return Err(1330);
        }
        if feeds < minimum {
            return Err(1306);
        }
        Ok(())
    }
    fn wow64_probe(listener: &mut Endpoint) -> Result<(), u32> {
        if launch("C:\\v7\\b8\\h8\\h8-wow64.exe")? != 0 {
            return Err(1310);
        }
        if drain(listener)? != 0 {
            return Err(1311);
        }
        // SAFETY: Our resident diagnostic export reports root-process skip/failure counts.
        unsafe {
            let module = GetModuleHandleW(windows_sys::w!("v7-hook.dll"));
            let counts: unsafe extern "system" fn() -> u64 = transmute(
                GetProcAddress(module, c"Voyager7PropagationCounts".as_ptr().cast())
                    .ok_or(1312_u32)?,
            );
            if counts() & 0x0000_00ff_fff0_0000 == 0 {
                return Err(1313);
            }
        }
        Ok(())
    }
    fn powershell_probe(listener: &mut Endpoint) -> Result<(), u32> {
        // Win10's optional v2 engine requires both the CLR2 runtime and its v1 automation assembly.
        // Inspect prerequisites first; do not launch a missing legacy engine.
        unsafe {
            use windows_sys::Win32::Storage::FileSystem::GetFileAttributesW;
            let version = windows_sys::Win32::System::SystemInformation::GetVersion();
            if version & 0xffff != 0x0106
                && (GetFileAttributesW(windows_sys::w!(
                    "C:\\Windows\\Microsoft.NET\\Framework64\\v2.0.50727\\mscorwks.dll"
                )) == u32::MAX
                    || GetFileAttributesW(windows_sys::w!(
                        "C:\\Windows\\assembly\\GAC_MSIL\\System.Management.Automation\\1.0.0.0__31bf3856ad364e35\\System.Management.Automation.dll"
                    )) == u32::MAX)
            {
                POWERSHELL_EXIT.store(u32::MAX - 1, core::sync::atomic::Ordering::Relaxed);
                return Ok(());
            }
        }
        let code = launch(
            "C:\\Windows\\System32\\WindowsPowerShell\\v1.0\\powershell.exe -NoProfile -Version 2 -Command \"'H8 powershell'\"",
        )?;
        POWERSHELL_EXIT.store(code, core::sync::atomic::Ordering::Relaxed);
        let feeds = drain(listener)?;
        // SAFETY: The manifest-free probe distinguishes Win7 6.1 from Win10's compatibility version.
        let version = unsafe { windows_sys::Win32::System::SystemInformation::GetVersion() };
        if code != 0 && version & 0xffff != 0x0106 {
            return Ok(());
        }
        if code != 0 {
            return Err(1320);
        }
        if feeds == 0 {
            return Err(1321);
        }
        Ok(())
    }
    fn directory_probe(listener: &mut Endpoint) -> Result<(), u32> {
        use windows_sys::Win32::{
            Storage::FileSystem::CreateDirectoryW,
            System::Environment::{
                GetCurrentDirectoryW, SetCurrentDirectoryA, SetCurrentDirectoryW,
            },
        };
        // SAFETY: Work is confined to our guest directory. Restore this test process's original cwd.
        unsafe {
            let mut original = [0_u16; 1024];
            let length = GetCurrentDirectoryW(1024, original.as_mut_ptr());
            if length == 0 || length >= 1024 {
                return Err(1340);
            }
            CreateDirectoryW(windows_sys::w!("C:\\v7\\b8\\h8\\cwd Ω"), core::ptr::null());
            if SetCurrentDirectoryW(windows_sys::w!("C:\\v7\\b8\\h8")) == 0 {
                return Err(1341);
            }
            check_directory(listener, "C:\\v7\\b8\\h8")?;
            if SetCurrentDirectoryW(windows_sys::w!(".\\cwd Ω")) == 0 {
                return Err(1342);
            }
            check_directory(listener, "C:\\v7\\b8\\h8\\cwd Ω")?;
            if SetCurrentDirectoryA(c"..".as_ptr().cast()) == 0 {
                return Err(1343);
            }
            check_directory(listener, "C:\\v7\\b8\\h8")?;
            if SetCurrentDirectoryW(windows_sys::w!("nonexistent-h8-directory")) != 0 {
                return Err(1344);
            }
            match listener.receive(0) {
                Ok(None) | Err(v7_hook::transport::Error::Timeout) => {}
                _ => return Err(1345),
            }
            if SetCurrentDirectoryW(original.as_ptr()) == 0 {
                return Err(1346);
            }
            let record = listener
                .receive(1000)
                .map_err(|_| 1347_u32)?
                .ok_or(1348_u32)?;
            let expected = original.get(..length as usize).ok_or(1349_u32)?;
            if record.kind != Kind::CurrentDirectory as u32
                || record.length as usize != expected.len() * 2
                || !record
                    .data
                    .chunks_exact(2)
                    .zip(expected)
                    .all(|(bytes, unit)| bytes == unit.to_le_bytes())
            {
                return Err(1350);
            }
        }
        Ok(())
    }
    fn directory_matches(record: &v7_hook::protocol::Record, expected: &str) -> bool {
        record.length as usize == expected.encode_utf16().count() * 2
            && record
                .data
                .chunks_exact(2)
                .zip(expected.encode_utf16())
                .all(|(bytes, unit)| bytes == unit.to_le_bytes())
    }
    fn check_directory(listener: &mut Endpoint, expected: &str) -> Result<(), u32> {
        let record = listener
            .receive(1000)
            .map_err(|_| 1351_u32)?
            .ok_or(1352_u32)?;
        if record.kind != Kind::CurrentDirectory as u32
            || record.boundaries != 3
            || record.buffer != 0
            || !directory_matches(&record, expected)
        {
            return Err(1353);
        }
        Ok(())
    }
    fn failed_launch_probe() -> Result<(), u32> {
        use windows_sys::Win32::System::Threading::{
            CreateProcessA, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOA, STARTUPINFOW,
        };
        // SAFETY: A nonexistent own-directory path fails before creating a process or invoking a loader.
        // No incompatible image is executed. Both wrappers must preserve native ERROR_FILE_NOT_FOUND.
        unsafe {
            let mut info: PROCESS_INFORMATION = core::mem::zeroed();
            let mut wide: STARTUPINFOW = core::mem::zeroed();
            wide.cb = u32::try_from(core::mem::size_of::<STARTUPINFOW>()).unwrap_or(0);
            if CreateProcessW(
                windows_sys::w!("C:\\v7\\b8\\h8\\does-not-exist.exe"),
                core::ptr::null_mut(),
                core::ptr::null(),
                core::ptr::null(),
                0,
                0,
                core::ptr::null(),
                core::ptr::null(),
                &raw const wide,
                &raw mut info,
            ) != 0
                || GetLastError() != 2
            {
                return Err(1210);
            }
            let mut narrow: STARTUPINFOA = core::mem::zeroed();
            narrow.cb = u32::try_from(core::mem::size_of::<STARTUPINFOA>()).unwrap_or(0);
            if CreateProcessA(
                c"C:\\v7\\b8\\h8\\does-not-exist.exe".as_ptr().cast(),
                core::ptr::null_mut(),
                core::ptr::null(),
                core::ptr::null(),
                0,
                0,
                core::ptr::null(),
                core::ptr::null(),
                &raw const narrow,
                &raw mut info,
            ) != 0
                || GetLastError() != 2
            {
                return Err(1211);
            }
        }
        Ok(())
    }
    fn child_probe(listener: &mut Endpoint) -> Result<(), u32> {
        use windows_sys::Win32::System::Threading::{
            CREATE_SUSPENDED, CreateProcessW, GetExitCodeProcess, PROCESS_INFORMATION,
            ResumeThread, STARTUPINFOW, WaitForSingleObject,
        };
        // SAFETY: All process-creation arguments are initialized and belong only to our fixture.
        unsafe {
            let mut startup: STARTUPINFOW = core::mem::zeroed();
            startup.cb = u32::try_from(core::mem::size_of::<STARTUPINFOW>()).unwrap_or(0);
            let mut process: PROCESS_INFORMATION = core::mem::zeroed();
            let mut command = [0_u16; 128];
            for (destination, unit) in command
                .iter_mut()
                .zip("C:\\v7\\b8\\h8\\h8-child.exe --child".encode_utf16())
            {
                *destination = unit;
            }
            if CreateProcessW(
                core::ptr::null(),
                command.as_mut_ptr(),
                core::ptr::null(),
                core::ptr::null(),
                1,
                CREATE_SUSPENDED,
                core::ptr::null(),
                core::ptr::null(),
                &raw const startup,
                &raw mut process,
            ) == 0
            {
                return Err(1201);
            }
            if ResumeThread(process.hThread) != 1 {
                return Err(1202);
            }
            if WaitForSingleObject(process.hProcess, 30000) != 0 {
                return Err(1203);
            }
            let mut code = 0;
            GetExitCodeProcess(process.hProcess, &raw mut code);
            CloseHandle(process.hThread);
            CloseHandle(process.hProcess);
            if code != 0 {
                return Err(1204);
            }
            let first = listener
                .receive(1000)
                .map_err(|_| 1205_u32)?
                .ok_or(1206_u32)?;
            let second = listener
                .receive(1000)
                .map_err(|_| 1207_u32)?
                .ok_or(1208_u32)?;
            if first.kind != Kind::LineFeeds as u32
                || second.kind != Kind::LineFeeds as u32
                || first.line_feeds != 1
                || second.line_feeds != 1
                || first.process == second.process
            {
                return Err(1209);
            }
        }
        Ok(())
    }
    fn vt_probe(listener: &mut Endpoint) -> Result<(), u32> {
        use windows_sys::Win32::System::Console::{GetConsoleMode, SetConsoleMode, WriteConsoleA};
        const EXPECTED: &[u8] = b"\x1b[38;5;196m256\x1b[0m\x1b[38;2;12;34;56mtruecolor\x1b[0m";
        // SAFETY: Fresh console, bounded ASCII source, and live listener owned by this probe.
        unsafe {
            let output = GetStdHandle(STD_OUTPUT_HANDLE);
            let mut original = 0;
            if GetConsoleMode(output, &raw mut original) == 0 {
                return Err(1101);
            }
            if SetConsoleMode(output, original | 4) == 0 {
                return Err(1102);
            }
            let mut reported = 0;
            if GetConsoleMode(output, &raw mut reported) == 0 || reported & 4 == 0 {
                return Err(1103);
            }
            let mut wide = [0_u16; 256];
            for (destination, byte) in wide.iter_mut().zip(EXPECTED) {
                *destination = u16::from(*byte);
            }
            let count = u32::try_from(EXPECTED.len()).map_err(|_| 1104_u32)?;
            let mut accepted = 0;
            if WriteConsoleW(
                output,
                wide.as_ptr(),
                count,
                &raw mut accepted,
                core::ptr::null(),
            ) == 0
                || accepted != count
            {
                return Err(1105);
            }
            check_vt(listener, EXPECTED)?;
            if WriteConsoleA(
                output,
                EXPECTED.as_ptr(),
                count,
                &raw mut accepted,
                core::ptr::null(),
            ) == 0
                || accepted != count
            {
                return Err(1106);
            }
            check_vt(listener, EXPECTED)?;
            if WriteFile(
                output,
                EXPECTED.as_ptr(),
                count,
                &raw mut accepted,
                core::ptr::null_mut(),
            ) == 0
                || accepted != count
            {
                return Err(1107);
            }
            check_vt(listener, EXPECTED)?;
            alias_probe(listener, output)?;
            access_probe(listener)?;
            buffer_probe(listener, output)?;
            encoding_probe(listener, output)?;
            input_probe()?;
            if SetConsoleMode(output, original) == 0 {
                return Err(1108);
            }
        }
        Ok(())
    }
    fn access_probe(listener: &mut Endpoint) -> Result<(), u32> {
        use windows_sys::Win32::System::Console::{GetConsoleMode, SetConsoleMode};
        // SAFETY: Probe only our read-only console alias; restore the shared output mode.
        unsafe {
            let output = GetStdHandle(STD_OUTPUT_HANDLE);
            let mut mode = 0;
            if GetConsoleMode(output, &raw mut mode) == 0 || SetConsoleMode(output, mode & !4) == 0
            {
                return Err(1179);
            }
            let read = CreateFileW(
                windows_sys::w!("CONOUT$"),
                0x8000_0000,
                3,
                core::ptr::null(),
                3,
                0,
                core::ptr::null_mut(),
            );
            if read == INVALID_HANDLE_VALUE {
                return Err(1180);
            }
            let mut written = 0;
            let baseline = WriteConsoleW(
                read,
                windows_sys::w!("denied"),
                6,
                &raw mut written,
                core::ptr::null(),
            );
            let expected_error = GetLastError();
            if baseline != 0 || SetConsoleMode(output, mode) == 0 {
                return Err(1181);
            }
            let result = WriteConsoleW(
                read,
                windows_sys::w!("denied"),
                6,
                &raw mut written,
                core::ptr::null(),
            );
            let error = GetLastError();
            CloseHandle(read);
            if result != baseline || error != expected_error {
                return Err(1182);
            }
            if listener.receive(0).map_err(|_| 1183_u32)?.is_some() {
                return Err(1184);
            }
        }
        Ok(())
    }
    fn input_probe() -> Result<(), u32> {
        use windows_sys::Win32::System::Console::{
            GetConsoleMode, STD_INPUT_HANDLE, SetConsoleMode,
        };
        // SAFETY: Only the probe's newly allocated console input mode is changed, then restored.
        unsafe {
            let input = GetStdHandle(STD_INPUT_HANDLE);
            let mut original = 0;
            if GetConsoleMode(input, &raw mut original) == 0 {
                return Err(1120);
            }
            if SetConsoleMode(input, original ^ 4) == 0 {
                return Err(1121);
            }
            let mut observed = 0;
            if GetConsoleMode(input, &raw mut observed) == 0 || observed & 4 != (original ^ 4) & 4 {
                return Err(1122);
            }
            if SetConsoleMode(input, original) == 0 {
                return Err(1123);
            }
        }
        Ok(())
    }
    fn alias_probe(
        listener: &mut Endpoint,
        output: windows_sys::Win32::Foundation::HANDLE,
    ) -> Result<(), u32> {
        use windows_sys::Win32::{
            Foundation::{DUPLICATE_SAME_ACCESS, DuplicateHandle},
            System::{
                Console::{GetConsoleMode, STD_ERROR_HANDLE},
                Threading::GetCurrentProcess,
            },
        };
        // SAFETY: Both initial outputs were explicitly bound to this probe's fresh console buffer.
        unsafe {
            let mut mode = 0;
            if GetConsoleMode(GetStdHandle(STD_ERROR_HANDLE), &raw mut mode) == 0 || mode & 4 == 0 {
                return Err(1130);
            }
            let mut alias = core::ptr::null_mut();
            if DuplicateHandle(
                GetCurrentProcess(),
                output,
                GetCurrentProcess(),
                &raw mut alias,
                0,
                0,
                DUPLICATE_SAME_ACCESS,
            ) == 0
            {
                return Err(1131);
            }
            if GetConsoleMode(alias, &raw mut mode) == 0 || mode & 4 == 0 {
                return Err(1132);
            }
            let mut written = 0;
            if WriteFile(
                alias,
                b"alias".as_ptr(),
                5,
                &raw mut written,
                core::ptr::null_mut(),
            ) == 0
            {
                return Err(1133);
            }
            check_vt(listener, b"alias")?;
            CloseHandle(alias);
            for _ in 0..100 {
                let alias = CreateFileW(
                    windows_sys::w!("CONOUT$"),
                    0xc000_0000,
                    3,
                    core::ptr::null(),
                    3,
                    0,
                    core::ptr::null_mut(),
                );
                if alias == INVALID_HANDLE_VALUE {
                    return Err(1134);
                }
                if GetConsoleMode(alias, &raw mut mode) == 0 || mode & 4 == 0 {
                    return Err(1135);
                }
                CloseHandle(alias);
            }
        }
        Ok(())
    }
    fn buffer_probe(
        listener: &mut Endpoint,
        original: windows_sys::Win32::Foundation::HANDLE,
    ) -> Result<(), u32> {
        use windows_sys::Win32::System::Console::{
            CreateConsoleScreenBuffer, GetConsoleMode, SetConsoleActiveScreenBuffer, SetConsoleMode,
        };
        // SAFETY: The probe creates and closes its own alternate buffer and restores its original active buffer.
        unsafe {
            let alternate =
                CreateConsoleScreenBuffer(0xc000_0000, 3, core::ptr::null(), 1, core::ptr::null());
            if alternate == INVALID_HANDLE_VALUE || alternate.is_null() {
                return Err(1160);
            }
            let mut mode = 0;
            if GetConsoleMode(alternate, &raw mut mode) == 0 || mode & 4 != 0 {
                return Err(1161);
            }
            if SetConsoleMode(alternate, mode | 4) == 0
                || SetConsoleActiveScreenBuffer(alternate) == 0
            {
                return Err(1162);
            }
            let activated = listener
                .receive(1000)
                .map_err(|_| 1163_u32)?
                .ok_or(1164_u32)?;
            if activated.kind != Kind::Dirty as u32 || activated.buffer == 0 {
                return Err(1165);
            }
            let alias = CreateFileW(
                windows_sys::w!("CONOUT$"),
                0xc000_0000,
                3,
                core::ptr::null(),
                3,
                0,
                core::ptr::null_mut(),
            );
            if alias == INVALID_HANDLE_VALUE {
                return Err(1166);
            }
            if GetConsoleMode(alias, &raw mut mode) == 0 || mode & 4 == 0 {
                return Err(1167);
            }
            let mut accepted = 0;
            if WriteFile(
                alias,
                b"buffer2".as_ptr(),
                7,
                &raw mut accepted,
                core::ptr::null_mut(),
            ) == 0
            {
                return Err(1168);
            }
            buffer_text(listener, activated.buffer)?;
            CloseHandle(alias);
            if SetConsoleActiveScreenBuffer(original) == 0 {
                return Err(1172);
            }
            let restored = listener
                .receive(1000)
                .map_err(|_| 1173_u32)?
                .ok_or(1174_u32)?;
            if restored.kind != Kind::Dirty as u32 || restored.buffer == activated.buffer {
                return Err(1175);
            }
            CloseHandle(alternate);
        }
        Ok(())
    }
    fn buffer_text(listener: &mut Endpoint, buffer: u64) -> Result<(), u32> {
        let text = listener
            .receive(1000)
            .map_err(|_| 1169_u32)?
            .ok_or(1170_u32)?;
        if text.kind != Kind::Vt as u32
            || text.buffer != buffer
            || text.data.get(..text.length as usize) != Some(&b"buffer2"[..])
        {
            return Err(1171);
        }
        Ok(())
    }
    fn encoding_probe(
        listener: &mut Endpoint,
        output: windows_sys::Win32::Foundation::HANDLE,
    ) -> Result<(), u32> {
        use windows_sys::Win32::System::Console::{
            GetConsoleOutputCP, SetConsoleOutputCP, WriteConsoleA,
        };
        // SAFETY: The probe restores its own console's code page after the fixed encoding corpus.
        unsafe {
            let original = GetConsoleOutputCP();
            for (page, source, expected) in [
                (437, &b"\x82\n"[..], "é\n".as_bytes()),
                (932, &b"\x82\xa0\n"[..], "あ\n".as_bytes()),
                (65001, "€\n".as_bytes(), "€\n".as_bytes()),
            ] {
                if SetConsoleOutputCP(page) == 0 {
                    ENCODING_PAGE.store(page, core::sync::atomic::Ordering::Relaxed);
                    ENCODING_ERROR.store(GetLastError(), core::sync::atomic::Ordering::Relaxed);
                    if page == 932 {
                        continue;
                    }
                    return Err(1140);
                }
                let mut written = 0;
                if WriteConsoleA(
                    output,
                    source.as_ptr(),
                    u32::try_from(source.len()).unwrap_or(0),
                    &raw mut written,
                    core::ptr::null(),
                ) == 0
                    || written as usize != source.len()
                {
                    return Err(1141);
                }
                check_vt(listener, expected)?;
            }
            if SetConsoleOutputCP(932) == 0 {
                if SetConsoleOutputCP(original) == 0 {
                    return Err(1150);
                }
                return Ok(());
            }
            encoding_boundary(listener, output)?;
            if SetConsoleOutputCP(original) == 0 {
                return Err(1150);
            }
        }
        Ok(())
    }
    fn encoding_boundary(
        listener: &mut Endpoint,
        output: windows_sys::Win32::Foundation::HANDLE,
    ) -> Result<(), u32> {
        use windows_sys::Win32::System::Console::WriteConsoleA;
        // SAFETY: The fixed corpus is a complete valid CP932 string, including the chunk boundary.
        unsafe {
            let mut source = [b'x'; 1025];
            source
                .get_mut(1023..)
                .ok_or(1143_u32)?
                .copy_from_slice(b"\x82\xa0");
            let mut written = 0;
            if WriteConsoleA(
                output,
                source.as_ptr(),
                1025,
                &raw mut written,
                core::ptr::null(),
            ) == 0
                || written != 1025
            {
                return Err(1144);
            }
            let first = listener
                .receive(1000)
                .map_err(|_| 1145_u32)?
                .ok_or(1146_u32)?;
            let last = listener
                .receive(1000)
                .map_err(|_| 1147_u32)?
                .ok_or(1148_u32)?;
            if first.length != 1023
                || first.boundaries != 1
                || last.boundaries != 2
                || last.data.get(..last.length as usize) != Some("あ".as_bytes())
            {
                return Err(1149);
            }
        }
        Ok(())
    }
    fn check_vt(listener: &mut Endpoint, expected: &[u8]) -> Result<(), u32> {
        let record = listener
            .receive(1000)
            .map_err(|_| 1110_u32)?
            .ok_or(1111_u32)?;
        if record.kind != Kind::Vt as u32
            || record.boundaries != 3
            || record.data.get(..record.length as usize) != Some(expected)
        {
            return Err(1112);
        }
        Ok(())
    }
    fn loader_probe(listener: &mut Endpoint) -> Result<(), u32> {
        // SAFETY: This own-code checked DLL writes one LF in DllMain, then one in AfterLoad.
        unsafe {
            let late = LoadLibraryW(windows_sys::w!("C:\\v7\\b8\\h8\\late-writer.dll"));
            if late.is_null() {
                return Err(1015);
            }
            let initializer_seen = match listener.receive(0) {
                Ok(Some(_)) => true,
                Ok(None) | Err(v7_hook::transport::Error::Timeout) => false,
                Err(_) => return Err(1016),
            };
            let after: unsafe extern "system" fn() -> u32 =
                transmute(GetProcAddress(late, c"AfterLoad".as_ptr().cast()).ok_or(1017_u32)?);
            if after() == 0 {
                return Err(1018);
            }
            let record = listener
                .receive(1000)
                .map_err(|_| 1019_u32)?
                .ok_or(1020_u32)?;
            if record.kind != Kind::LineFeeds as u32 || record.line_feeds != 1 {
                return Err(1021);
            }
            let own = GetModuleHandleW(windows_sys::w!("v7-hook.dll"));
            let observations: unsafe extern "system" fn() -> u64 = transmute(
                GetProcAddress(own, c"Voyager7LoaderObservations".as_ptr().cast())
                    .ok_or(1022_u32)?,
            );
            let stats = observations();
            // A notification must precede the after-load call. The low bits count unresolved IAT slots.
            let _ = stats;
            INITIALIZER_SEEN.store(
                u32::from(initializer_seen),
                core::sync::atomic::Ordering::Relaxed,
            );
        }
        Ok(())
    }
    pub fn save(result: &Result<Initialization, u32>) {
        let mut bytes = [0; 1024];
        let mut length = 0;
        append(
            &mut bytes,
            &mut length,
            b"status,modules,slots,failures,error\r\n",
        );
        let values = match result {
            Ok(r) => [r.status, r.modules, r.slots, r.failures, 0],
            Err(e) => [0, 0, 0, 0, *e],
        };
        for value in values {
            number(&mut bytes, &mut length, value);
            append(&mut bytes, &mut length, b",");
        }
        append(&mut bytes, &mut length, b"\r\n");
        save_loader(&mut bytes, &mut length);
        // SAFETY: Write only our task's result file, with bounded initialized bytes.
        unsafe {
            let file = CreateFileW(
                windows_sys::w!("C:\\v7\\b8\\h8\\probe.csv"),
                0x4000_0000,
                0,
                core::ptr::null(),
                CREATE_ALWAYS,
                FILE_ATTRIBUTE_NORMAL,
                core::ptr::null_mut(),
            );
            if file == INVALID_HANDLE_VALUE {
                ExitProcess(98);
            }
            let mut written = 0;
            WriteFile(
                file,
                bytes.as_ptr(),
                u32::try_from(length).unwrap_or(0),
                &raw mut written,
                core::ptr::null_mut(),
            );
            CloseHandle(file);
        }
    }
    fn save_loader(bytes: &mut [u8], length: &mut usize) {
        // SAFETY: Our loaded artifact retains this diagnostic export for its process lifetime.
        unsafe {
            let own = GetModuleHandleW(windows_sys::w!("v7-hook.dll"));
            if let Some(function) =
                GetProcAddress(own, c"Voyager7LoaderObservations".as_ptr().cast())
            {
                let observations: unsafe extern "system" fn() -> u64 = transmute(function);
                let stats = observations();
                append(bytes, length, b"notifications,bound,unbound\r\n");
                for value in [
                    stats >> 40,
                    (stats >> 20) & 0x000f_ffff,
                    stats & 0x000f_ffff,
                ] {
                    number(bytes, length, u32::try_from(value).unwrap_or(0));
                    append(bytes, length, b",");
                }
                append(bytes, length, b"\r\n");
            }
        }

        append(bytes, length, b"initializer_seen,iat_protection\r\n");
        number(
            bytes,
            length,
            INITIALIZER_SEEN.load(core::sync::atomic::Ordering::Relaxed),
        );
        append(bytes, length, b",");
        // SAFETY: Same resident diagnostic DLL and fixed exported ABI as above.
        unsafe {
            let own = GetModuleHandleW(windows_sys::w!("v7-hook.dll"));
            if let Some(function) = GetProcAddress(own, c"Voyager7LoaderProtection".as_ptr().cast())
            {
                let protection: unsafe extern "system" fn() -> u32 = transmute(function);
                number(bytes, length, protection());
            }
        }
        append(bytes, length, b"\r\n");
        save_processes(bytes, length);
    }
    fn save_processes(bytes: &mut [u8], length: &mut usize) {
        append(bytes, length, b"encoding_page,error\r\n");
        number(
            bytes,
            length,
            ENCODING_PAGE.load(core::sync::atomic::Ordering::Relaxed),
        );
        append(bytes, length, b",");
        number(
            bytes,
            length,
            ENCODING_ERROR.load(core::sync::atomic::Ordering::Relaxed),
        );
        append(bytes, length, b"\r\n");
        append(bytes, length, b"powershell2_exit\r\n");
        number(
            bytes,
            length,
            POWERSHELL_EXIT.load(core::sync::atomic::Ordering::Relaxed),
        );
        append(bytes, length, b"\r\n");
        append(bytes, length, b"last_launch,record_pids\r\n");
        number(
            bytes,
            length,
            LAST_LAUNCH.load(core::sync::atomic::Ordering::Relaxed),
        );
        for pid in &RECORD_PIDS {
            append(bytes, length, b",");
            number(
                bytes,
                length,
                pid.load(core::sync::atomic::Ordering::Relaxed),
            );
        }
        append(bytes, length, b"\r\n");
        append(bytes, length, b"shell_feeds\r\n");
        number(
            bytes,
            length,
            SHELL_FEEDS.load(core::sync::atomic::Ordering::Relaxed),
        );
        append(
            bytes,
            length,
            b"\r\npropagation_attached,skipped,failed\r\n",
        );
        // SAFETY: The resident development artifact owns this fixed diagnostic export.
        unsafe {
            let own = GetModuleHandleW(windows_sys::w!("v7-hook.dll"));
            if let Some(function) =
                GetProcAddress(own, c"Voyager7PropagationCounts".as_ptr().cast())
            {
                let counts: unsafe extern "system" fn() -> u64 = transmute(function);
                let counts = counts();
                for value in [
                    counts >> 40,
                    (counts >> 20) & 0x000f_ffff,
                    counts & 0x000f_ffff,
                ] {
                    number(bytes, length, u32::try_from(value).unwrap_or(0));
                    append(bytes, length, b",");
                }
            }
        }
        append(bytes, length, b"\r\n");
    }
    fn append(bytes: &mut [u8], length: &mut usize, text: &[u8]) {
        if let Some(output) = bytes.get_mut(*length..*length + text.len()) {
            output.copy_from_slice(text);
            *length += text.len();
        }
    }
    fn number(bytes: &mut [u8], length: &mut usize, mut value: u32) {
        let mut digits = [0; 10];
        let mut count = 0;
        loop {
            if let Some(digit) = digits.get_mut(count) {
                *digit = u8::try_from(value % 10).unwrap_or(0) + b'0';
            }
            count += 1;
            value /= 10;
            if value == 0 {
                break;
            }
        }
        for digit in digits.iter().take(count).rev() {
            append(bytes, length, &[*digit]);
        }
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn mainCRTStartup() -> ! {
    let result = windows::run();
    windows::save(&result);
    // SAFETY: Exit only our probe, after flushing the synchronous result write.
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(u32::from(result.is_err())) }
}
