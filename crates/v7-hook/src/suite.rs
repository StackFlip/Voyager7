//! Own-console robustness and alternating-trial harness. No application dependencies.
#![cfg_attr(windows, no_std)]
#![cfg_attr(windows, no_main)]
#![cfg_attr(windows, windows_subsystem = "console")]
#[cfg(not(windows))]
fn main() {}
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../../v7-platform-windows/src/memory.rs"]
mod memory;
#[cfg(windows)]
mod suite_windows;
#[cfg(windows)]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // SAFETY: Terminate only this test process on an invariant failure.
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(99) }
}
#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn mainCRTStartup() -> ! {
    let code = suite_windows::run().err().unwrap_or(0);
    // SAFETY: Close our test process after the report and consumer have settled.
    unsafe { windows_sys::Win32::System::Threading::ExitProcess(code) }
}
