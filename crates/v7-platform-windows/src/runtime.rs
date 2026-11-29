use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Storage::FileSystem::WriteFile;
use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE};
use windows_sys::Win32::System::Diagnostics::Debug::OutputDebugStringA;
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::ExitProcess;

#[must_use]
pub fn arguments() -> alloc::vec::Vec<alloc::string::String> {
    // SAFETY: Windows owns the NUL-terminated command line for the process lifetime.
    unsafe {
        let command = GetCommandLineW();
        if command.is_null() {
            return alloc::vec::Vec::new();
        }
        for length in 0..32767 {
            if *command.add(length) == 0 {
                return super::command_line::arguments(core::slice::from_raw_parts(
                    command, length,
                ));
            }
        }
    }
    alloc::vec::Vec::new()
}

pub fn debug(message: &str) {
    let mut bytes = alloc::vec::Vec::from(message.as_bytes());
    bytes.push(0);
    // SAFETY: The message has a trailing NUL and lives throughout the call.
    unsafe {
        OutputDebugStringA(bytes.as_ptr());
        let handle = GetStdHandle(STD_ERROR_HANDLE);
        if !handle.is_null() && handle != INVALID_HANDLE_VALUE {
            let mut written = 0;
            WriteFile(
                handle,
                message.as_ptr(),
                u32::try_from(message.len()).unwrap_or(0),
                &raw mut written,
                core::ptr::null_mut(),
            );
        }
    }
}

/// Work that must end before the process does, such as a closed tab whose
/// shell is still saving its history: `exit` waits for it.
static EXIT_HOLDS: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
/// The longest `exit` waits for held work.
const EXIT_HOLD_MS: u64 = 10_000;

/// Keep the process alive until `release_exit` (bounded by `exit`).
pub fn hold_exit() {
    EXIT_HOLDS.fetch_add(1, core::sync::atomic::Ordering::AcqRel);
}
/// End one `hold_exit`.
pub fn release_exit() {
    EXIT_HOLDS.fetch_sub(1, core::sync::atomic::Ordering::AcqRel);
}

pub fn exit(code: u32) -> ! {
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    // SAFETY: The system clock is always available.
    let deadline = unsafe { GetTickCount64() } + EXIT_HOLD_MS;
    while EXIT_HOLDS.load(core::sync::atomic::Ordering::Acquire) != 0
        && unsafe { GetTickCount64() } < deadline
    {
        pause_ms(10);
    }
    terminate(code)
}

fn terminate(code: u32) -> ! {
    // SAFETY: No cleanup is required after the process has been terminated.
    unsafe { ExitProcess(code) }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // SAFETY: The static message is NUL-terminated and readable for the call.
    unsafe { OutputDebugStringA(c"Voyager7: panic; terminating.\n".as_ptr().cast()) };
    trace(format_args!("panic; terminating"));
    // No message or location: reading them keeps every panic site's strings
    // in the executable (crash.rs).
    super::crash::panic();
    terminate(101)
}

/// Append one line to `%LOCALAPPDATA%\Voyager7\voyager7.log`, for an error that
/// ends the app or a console agent. Allocation-free (the panic handler calls
/// it); any failure is ignored. A log over 1 MiB starts over.
pub fn trace(message: core::fmt::Arguments<'_>) {
    use core::fmt::Write;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    use windows_sys::Win32::System::Threading::GetCurrentProcessId;
    let mut path = [0_u16; 400];
    if !trace_path(&mut path) {
        return;
    }
    // SAFETY: Plain struct written by the call.
    let time = unsafe {
        let mut time = core::mem::zeroed();
        GetLocalTime(&raw mut time);
        time
    };
    // SAFETY: No arguments.
    let process = unsafe { GetCurrentProcessId() };
    let mut line = v7_core::trace_log::Line::new(
        [
            time.wYear,
            time.wMonth,
            time.wDay,
            time.wHour,
            time.wMinute,
            time.wSecond,
        ],
        process,
    );
    let _ = line.write_fmt(message);
    append(&path, line.finish());
}
/// The NUL-terminated log path, creating its directory; false without one.
fn trace_path(path: &mut [u16; 400]) -> bool {
    // SAFETY: The name is NUL terminated; the buffer bounds the write.
    let root = unsafe {
        windows_sys::Win32::System::Environment::GetEnvironmentVariableW(
            windows_sys::core::w!("LOCALAPPDATA"),
            path.as_mut_ptr(),
            300,
        )
    } as usize;
    if root == 0 || root >= 300 {
        return false;
    }
    let mut end = root;
    let mut push = |text: &str, path: &mut [u16; 400]| {
        for unit in text.encode_utf16() {
            if let Some(slot) = path.get_mut(end) {
                *slot = unit;
                end += 1;
            }
        }
        if let Some(slot) = path.get_mut(end) {
            *slot = 0;
        }
    };
    push("\\Voyager7", path);
    // SAFETY: NUL-terminated path; an existing directory is fine.
    unsafe {
        windows_sys::Win32::Storage::FileSystem::CreateDirectoryW(path.as_ptr(), core::ptr::null());
    }
    push("\\", path);
    push(v7_core::trace_log::FILE, path);
    true
}
fn append(path: &[u16; 400], bytes: &[u8]) {
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE};
    use windows_sys::Win32::Storage::FileSystem::{
        CREATE_ALWAYS, CreateFileW, FILE_APPEND_DATA, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ,
        FILE_SHARE_WRITE, GetFileSizeEx, OPEN_ALWAYS,
    };
    // SAFETY: NUL-terminated path; the handle is closed below; the line lives
    // through the synchronous write.
    unsafe {
        let open = |mode, access| {
            CreateFileW(
                path.as_ptr(),
                access,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                core::ptr::null(),
                mode,
                FILE_ATTRIBUTE_NORMAL,
                core::ptr::null_mut(),
            )
        };
        let mut file = open(OPEN_ALWAYS, FILE_APPEND_DATA);
        if file == INVALID_HANDLE_VALUE {
            return;
        }
        let mut size = 0_i64;
        if GetFileSizeEx(file, &raw mut size) != 0
            && u64::try_from(size).unwrap_or(0) > v7_core::trace_log::LIMIT_BYTES
        {
            CloseHandle(file);
            file = open(CREATE_ALWAYS, GENERIC_WRITE);
            if file == INVALID_HANDLE_VALUE {
                return;
            }
        }
        let mut written = 0;
        WriteFile(
            file,
            bytes.as_ptr(),
            u32::try_from(bytes.len()).unwrap_or(0),
            &raw mut written,
            core::ptr::null_mut(),
        );
        CloseHandle(file);
    }
}

// Unwinding is forbidden (panic=abort), but prebuilt core may reference these.
#[unsafe(no_mangle)]
extern "C" fn rust_eh_personality() {
    exit(102)
}

#[unsafe(no_mangle)]
extern "C" fn _Unwind_Resume() -> ! {
    exit(103)
}

/// Resolve COMSPEC at startup, falling back to the in-box shell.
#[must_use]
pub fn shell() -> alloc::string::String {
    let mut buffer = alloc::vec![0_u16; 32768];
    // SAFETY: Environment API writes at most the provided capacity.
    let count = unsafe {
        windows_sys::Win32::System::Environment::GetEnvironmentVariableW(
            windows_sys::core::w!("COMSPEC"),
            buffer.as_mut_ptr(),
            32768,
        )
    };
    if let Some(units) = usize::try_from(count)
        .ok()
        .filter(|n| *n > 0)
        .and_then(|n| buffer.get(..n))
    {
        return alloc::format!("\"{}\"", alloc::string::String::from_utf16_lossy(units));
    }
    alloc::string::String::from("cmd.exe")
}
/// Yield used only by bounded headless verification loops.
pub fn pause_ms(milliseconds: u32) {
    // SAFETY: Sleep has no pointer arguments.
    unsafe {
        windows_sys::Win32::System::Threading::Sleep(milliseconds);
    }
}
