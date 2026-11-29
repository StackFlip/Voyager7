//! `v7-defterm.dll`: the default-terminal hook a host process (Explorer) loads
//! (ADR 0015). The watcher loads it with `LoadLibraryW` on a remote thread and
//! then calls `Voyager7DefaultTerminalInstall` with a [`v7_defterm::Config`];
//! `Voyager7DefaultTerminalRemove` undoes everything and unloads it.
//!
//! Every replacement passes straight through to the original call unless the
//! hook is on and the decision (`v7_defterm::candidate`, `v7_defterm::takes`)
//! says the program would open a new console window. Nothing here waits for
//! Voyager7 and nothing allocates except one `HeapAlloc` per hand-over.
#![cfg_attr(windows, no_std)]
#[cfg(windows)]
#[path = "dll/patch.rs"]
mod patch;
#[cfg(windows)]
#[path = "dll/start.rs"]
mod start;

// The project's tested CRT-free x64 memory primitives (memcpy, memset, …).
#[cfg(windows)]
#[allow(dead_code)]
#[path = "../../v7-platform-windows/src/memory.rs"]
mod memory;

#[cfg(windows)]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    // No code path here panics (no indexing, unwrap or arithmetic checks in
    // release). A violated invariant fails fast like any crash; Windows then
    // restarts Explorer, which is better than a host thread stuck in a hook.
    // SAFETY: Ends this process; nothing can unwind across a foreign call.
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

/// The DLL entry point. No work under the loader lock.
#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn mainCRTStartup(
    _: *mut core::ffi::c_void,
    _: u32,
    _: *mut core::ffi::c_void,
) -> i32 {
    1
}

/// Turn the hook on with `config` (a [`v7_defterm::Config`] in this process).
/// Returns the number of import entries patched, or `0x8000_0000 | error`.
/// Installing again is harmless and patches modules loaded since.
/// # Safety
/// `config` points to a readable `Config` for the duration of the call.
#[cfg(windows)]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Voyager7DefaultTerminalInstall(
    config: *const v7_defterm::Config,
) -> u32 {
    // SAFETY: Forwarded caller contract.
    unsafe { patch::install(config) }
}

/// Turn the hook off: restore every patched entry, wait until no call is in a
/// replacement, then unload this DLL and end the calling thread (exit code 0).
/// Exit code 2: an entry was replaced by someone else since, or a call did
/// not leave, so the DLL stays loaded and passes every call through.
/// # Safety
/// Run as the entry point of a thread of its own (`CreateRemoteThread`).
#[cfg(windows)]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Voyager7DefaultTerminalRemove(_: *mut core::ffi::c_void) -> u32 {
    // SAFETY: Forwarded caller contract.
    unsafe { patch::remove() }
}
