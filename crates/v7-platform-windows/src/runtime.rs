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
