use windows_sys::Win32::System::Diagnostics::Debug::OutputDebugStringA;
use windows_sys::Win32::System::Environment::GetCommandLineW;
use windows_sys::Win32::System::Threading::ExitProcess;

#[unsafe(no_mangle)]
extern "system" fn mainCRTStartup() -> ! {
    let smoke = smoke_requested();
    if smoke {
        super::heap::smoke_check();
    }
    let code = super::window::run(smoke);
    exit(code)
}

fn smoke_requested() -> bool {
    // SAFETY: Windows provides a process-lifetime NUL-terminated UTF-16 command line.
    unsafe {
        let command = GetCommandLineW();
        if command.is_null() {
            return false;
        }
        for length in 0..32767 {
            if *command.add(length) == 0 {
                return super::command_line::smoke_requested(core::slice::from_raw_parts(
                    command, length,
                ));
            }
        }
    }
    false
}

pub(crate) fn exit(code: u32) -> ! {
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
