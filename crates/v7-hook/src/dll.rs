//! Interception artifact. Initialization is explicit and runs outside the loader lock.
#![cfg_attr(windows, no_std)]
#[cfg(windows)]
mod buffers;
#[cfg(windows)]
mod cells;
#[cfg(windows)]
mod directory;
#[cfg(windows)]
use v7_hook::{protocol, security, transport, wait_set};
#[cfg(windows)]
mod grid;
#[cfg(windows)]
mod interception;
#[cfg(windows)]
mod legacy_writer;
#[cfg(windows)]
mod lifetime;
#[cfg(windows)]
mod loader;
#[cfg(windows)]
#[path = "shared_lock.rs"]
mod local_lock;
#[cfg(windows)]
mod metadata;
#[cfg(windows)]
mod propagation;
#[cfg(windows)]
mod query;
#[cfg(windows)]
mod reader;
#[cfg(windows)]
mod runtime;
#[cfg(windows)]
mod scroll;
#[cfg(windows)]
mod window;
#[cfg(windows)]
mod writer;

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
