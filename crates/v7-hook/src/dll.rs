//! Interception artifact. Initialization is explicit and runs outside the loader lock.
#![cfg_attr(windows, no_std)]
#[cfg(windows)]
mod interception;

// Reuse the project's tested CRT-free x64 memory primitives.
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../../v7-platform-windows/src/memory.rs"]
mod memory;

#[cfg(windows)]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // SAFETY: A violated Rust invariant cannot unwind across an intercepted foreign call.
    unsafe {
        windows_sys::Win32::System::Threading::TerminateProcess(
            windows_sys::Win32::System::Threading::GetCurrentProcess(),
            0xc000_0409,
        );
    }
    loop {
        core::hint::spin_loop();
    }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn mainCRTStartup(
    _: *mut core::ffi::c_void,
    _: u32,
    _: *mut core::ffi::c_void,
) -> i32 {
    // No mapping, locks, module enumeration or patching under the loader lock.
    1
}
