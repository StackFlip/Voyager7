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

pub fn exit(code: u32) -> ! {
    // SAFETY: No cleanup is required after the process has been terminated.
    unsafe { ExitProcess(code) }
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // SAFETY: The static message is NUL-terminated and readable for the call.
    unsafe { OutputDebugStringA(c"Voyager7: panic; terminating.\n".as_ptr().cast()) };
    exit(101)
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
