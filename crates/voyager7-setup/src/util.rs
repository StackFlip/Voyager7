use alloc::{string::String, vec, vec::Vec};
use windows_sys::Win32::{
    System::{Environment::GetEnvironmentVariableW, LibraryLoader::GetModuleFileNameW},
    UI::{
        Shell::{SHCreateDirectoryExW, ShellExecuteW},
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
};
pub fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
pub fn own_path() -> String {
    let mut buffer = vec![0; 32768];
    // SAFETY: Buffer has the supplied capacity; null module selects this image.
    let count = unsafe { GetModuleFileNameW(core::ptr::null_mut(), buffer.as_mut_ptr(), 32768) };
    String::from_utf16_lossy(buffer.get(..count as usize).unwrap_or(&[]))
}
pub fn env(name: &str) -> String {
    let mut buffer = vec![0; 32768];
    // SAFETY: Name is terminated and buffer covers the stated capacity.
    let count = unsafe { GetEnvironmentVariableW(wide(name).as_ptr(), buffer.as_mut_ptr(), 32768) };
    String::from_utf16_lossy(buffer.get(..count as usize).unwrap_or(&[]))
}
pub fn mkdir(path: &str) -> Result<(), u32> {
    // SAFETY: Terminated path, optional owner and security descriptor are null.
    match unsafe {
        SHCreateDirectoryExW(
            core::ptr::null_mut(),
            wide(path).as_ptr(),
            core::ptr::null(),
        )
    } {
        0 | 183 => Ok(()),
        code => Err(code.cast_unsigned()),
    }
}
/// Start the installed terminal as the signed-in user, never elevated by setup.
///
/// The setup window runs un-elevated (`asInvoker`; only the separate all-users
/// worker asks for elevation), so a plain `ShellExecute` already uses the user's
/// own token. If setup itself was started elevated ("Run as administrator"),
/// the terminal is instead created as a child of the desktop shell, which gives
/// it the shell's token and the user's own environment. If that is not possible,
/// it is not started at all rather than started elevated.
pub fn launch_as_user(path: &str) {
    if elevated().unwrap_or(true) {
        launch_from_shell(path);
        return;
    }
    // SAFETY: ShellExecute borrows the terminated path for this call.
    unsafe {
        ShellExecuteW(
            core::ptr::null_mut(),
            core::ptr::null(),
            wide(path).as_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}
/// `CreateProcess` with the desktop shell (Explorer) as the parent process
/// (`PROC_THREAD_ATTRIBUTE_PARENT_PROCESS`, Vista and later): the new process
/// inherits the shell's token instead of ours. Its environment is built from the
/// shell user's profile, so it also sees the PATH setup just registered.
fn launch_from_shell(path: &str) -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE},
        Security::{TOKEN_DUPLICATE, TOKEN_QUERY},
        System::{
            Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock},
            Threading::{
                OpenProcess, OpenProcessToken, PROCESS_CREATE_PROCESS, PROCESS_QUERY_INFORMATION,
            },
        },
        UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId},
    };
    // SAFETY: Every handle and environment block obtained here is released
    // before returning; `spawn` only borrows them.
    unsafe {
        let shell = GetShellWindow();
        let mut id = 0;
        if shell.is_null() || GetWindowThreadProcessId(shell, &raw mut id) == 0 {
            return false;
        }
        let parent: HANDLE = OpenProcess(PROCESS_CREATE_PROCESS | PROCESS_QUERY_INFORMATION, 0, id);
        if parent.is_null() {
            return false;
        }
        let mut environment = core::ptr::null_mut();
        let mut token = core::ptr::null_mut();
        if OpenProcessToken(parent, TOKEN_QUERY | TOKEN_DUPLICATE, &raw mut token) != 0 {
            if CreateEnvironmentBlock(&raw mut environment, token, 0) == 0 {
                environment = core::ptr::null_mut();
            }
            CloseHandle(token);
        }
        let started = spawn(path, parent, environment);
        if !environment.is_null() {
            DestroyEnvironmentBlock(environment);
        }
        CloseHandle(parent);
        started
    }
}
/// Create `path` as a child of `parent`, with `environment` if it is not null.
unsafe fn spawn(
    path: &str,
    parent: windows_sys::Win32::Foundation::HANDLE,
    environment: *const core::ffi::c_void,
) -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE},
        System::Threading::{
            CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList,
            EXTENDED_STARTUPINFO_PRESENT, InitializeProcThreadAttributeList,
            PROC_THREAD_ATTRIBUTE_PARENT_PROCESS, PROCESS_INFORMATION, STARTUPINFOEXW,
            UpdateProcThreadAttribute,
        },
    };
    // SAFETY: The attribute list lives in an 8-byte aligned buffer of the size
    // the system requested; the parent handle it references outlives the call.
    unsafe {
        let mut size = 0;
        InitializeProcThreadAttributeList(core::ptr::null_mut(), 1, 0, &raw mut size);
        let mut buffer = vec![0_u64; size.div_ceil(8).max(1)];
        let list = buffer.as_mut_ptr().cast();
        if InitializeProcThreadAttributeList(list, 1, 0, &raw mut size) == 0 {
            return false;
        }
        let mut started = false;
        if UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_PARENT_PROCESS as usize,
            (&raw const parent).cast(),
            core::mem::size_of::<HANDLE>(),
            core::ptr::null_mut(),
            core::ptr::null(),
        ) != 0
        {
            let mut startup: STARTUPINFOEXW = core::mem::zeroed();
            startup.StartupInfo.cb =
                u32::try_from(core::mem::size_of::<STARTUPINFOEXW>()).unwrap_or(0);
            startup.lpAttributeList = list;
            let mut line = wide(&alloc::format!("\"{path}\""));
            let mut process: PROCESS_INFORMATION = core::mem::zeroed();
            let flags = EXTENDED_STARTUPINFO_PRESENT
                | if environment.is_null() {
                    0
                } else {
                    CREATE_UNICODE_ENVIRONMENT
                };
            started = CreateProcessW(
                wide(path).as_ptr(),
                line.as_mut_ptr(),
                core::ptr::null(),
                core::ptr::null(),
                0,
                flags,
                environment,
                core::ptr::null(),
                &raw const startup.StartupInfo,
                &raw mut process,
            ) != 0;
            if started {
                CloseHandle(process.hProcess);
                CloseHandle(process.hThread);
            }
        }
        DeleteProcThreadAttributeList(list);
        started
    }
}
pub fn delete(path: &str) {
    // SAFETY: The path is a terminated string.
    unsafe {
        windows_sys::Win32::Storage::FileSystem::DeleteFileW(wide(path).as_ptr());
    }
}

pub fn modern_console() -> bool {
    windows_version().is_some_and(|(_, _, build)| build >= 17763)
}
pub fn flat_start_menu() -> bool {
    windows_version().is_some_and(|(major, minor, _)| (major, minor) >= (6, 2))
}
fn windows_version() -> Option<(u32, u32, u32)> {
    #[repr(C)]
    struct Version {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        service: [u16; 128],
    }
    // SAFETY: RtlGetVersion is available on all supported systems and fills the
    // documented OSVERSIONINFOW layout; ntdll is process-owned.
    unsafe {
        let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(
            windows_sys::core::w!("ntdll.dll"),
        );
        let address = windows_sys::Win32::System::LibraryLoader::GetProcAddress(
            module,
            c"RtlGetVersion".as_ptr().cast(),
        )?;
        let query: unsafe extern "system" fn(*mut Version) -> i32 = core::mem::transmute(address);
        let mut version = Version {
            // OSVERSIONINFOW is 276 bytes; 284 requests the EX layout and
            // would let RtlGetVersion overwrite eight bytes past this buffer.
            size: u32::try_from(core::mem::size_of::<Version>()).unwrap_or(0),
            major: 0,
            minor: 0,
            build: 0,
            platform: 0,
            service: [0; 128],
        };
        (query(&raw mut version) >= 0).then_some((version.major, version.minor, version.build))
    }
}

pub fn elevated() -> Result<bool, u32> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    };
    let mut token = core::ptr::null_mut();
    // SAFETY: Query our own token, with correctly sized writable output.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) == 0 {
            return Err(GetLastError());
        }
        let mut info: TOKEN_ELEVATION = core::mem::zeroed();
        let mut size = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut info).cast(),
            4,
            &raw mut size,
        );
        let error = GetLastError();
        CloseHandle(token);
        if ok == 0 {
            Err(error)
        } else {
            Ok(info.TokenIsElevated != 0)
        }
    }
}

/// Only the explicit machine-scope action requests elevation. Wait for its status
/// so the original unelevated UI can launch the terminal with the user's token.
pub fn run_elevated(options: &crate::install::Options) -> Result<(), u32> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GetLastError},
        System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
        UI::Shell::{
            SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
        },
    };
    let flags: String = options
        .choices
        .iter()
        .map(|b| if *b { '1' } else { '0' })
        .collect();
    let parent = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcessId() };
    let args = wide(&alloc::format!(
        "/S /ALLUSERS /waitpid={parent} /choices={flags} \"/D={}\"{}",
        options.directory.trim_end_matches('\\'),
        if options.settings { " /settings" } else { "" }
    ));
    let own = wide(&own_path());
    // SAFETY: Shell strings live through the call; returned process handle is owned.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = core::mem::zeroed();
        info.cbSize =
            u32::try_from(core::mem::size_of::<SHELLEXECUTEINFOW>()).map_err(|_| 87_u32)?;
        info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
        info.lpVerb = windows_sys::core::w!("runas");
        info.lpFile = own.as_ptr();
        info.lpParameters = args.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&raw mut info) == 0 {
            return Err(GetLastError());
        }
        if info.hProcess.is_null() {
            return Err(6);
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1;
        GetExitCodeProcess(info.hProcess, &raw mut code);
        CloseHandle(info.hProcess);
        if code == 0 { Ok(()) } else { Err(code) }
    }
}

pub struct SetupLock(windows_sys::Win32::Foundation::HANDLE);
impl SetupLock {
    pub fn acquire() -> Result<Self, u32> {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, GetLastError},
            System::Threading::CreateMutexW,
        };
        // SAFETY: Named kernel handle is held for the entire mutation. Existing
        // instances fail instead of racing registration checks across sessions.
        unsafe {
            let handle = CreateMutexW(
                core::ptr::null(),
                0,
                windows_sys::core::w!("Global\\Voyager7Setup"),
            );
            let code = GetLastError();
            if handle.is_null() {
                return Err(code);
            }
            if code == 183 {
                CloseHandle(handle);
                return Err(1618);
            }
            Ok(Self(handle))
        }
    }
}
impl Drop for SetupLock {
    fn drop(&mut self) {
        // SAFETY: This value exclusively owns the kernel handle.
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}
