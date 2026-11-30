//! Windows ending the session (shut down, restart, sign out) and Restart
//! Manager restarts, for `window-save-state`.
//!
//! Ghostty never asks before quitting when the system logs out or shuts
//! down (its macOS `applicationShouldTerminate`), so neither does Voyager7:
//! `WM_QUERYENDSESSION` always answers yes, and the application saves its
//! windows on its next pass (`ending`). In case Windows ends the process
//! before that pass, `WM_ENDSESSION` writes the last layout the application
//! handed over (`snapshot`), without terminal output.
use alloc::{boxed::Box, string::String, vec::Vec};
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
use windows_sys::Win32::Foundation::HWND;

static ENDING: AtomicBool = AtomicBool::new(false);
static SAVED: AtomicBool = AtomicBool::new(false);
/// (path, bytes) of the latest layout, owned through `Box::into_raw`.
static SNAPSHOT: AtomicPtr<(String, Vec<u8>)> = AtomicPtr::new(ptr::null_mut());

/// The latest layout to write if the session ends before a full save.
pub fn snapshot(path: String, bytes: Vec<u8>) {
    let fresh = Box::into_raw(Box::new((path, bytes)));
    let old = SNAPSHOT.swap(fresh, Ordering::AcqRel);
    if !old.is_null() {
        // SAFETY: Every stored pointer came from Box::into_raw and is taken once.
        drop(unsafe { Box::from_raw(old) });
    }
}
/// Windows is ending the session and the windows are not saved yet.
#[must_use]
pub fn ending() -> bool {
    ENDING.load(Ordering::Acquire) && !SAVED.load(Ordering::Acquire)
}
/// The windows were saved for this session end.
pub fn saved() {
    SAVED.store(true, Ordering::Release);
}
/// `WM_QUERYENDSESSION`: yes, and wake the application to save.
pub(crate) fn query(window: HWND) -> isize {
    ENDING.store(true, Ordering::Release);
    // SAFETY: Posting carries no borrowed data.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(
            window,
            crate::window::WM_WAKE,
            0,
            0,
        );
    }
    1
}
/// `WM_ENDSESSION`: the session ends (write the layout if nothing was
/// saved), or it goes on after all.
pub(crate) fn end(ends: bool) {
    if !ends {
        ENDING.store(false, Ordering::Release);
        SAVED.store(false, Ordering::Release);
        return;
    }
    if SAVED.swap(true, Ordering::AcqRel) {
        return;
    }
    let latest = SNAPSHOT.load(Ordering::Acquire);
    if latest.is_null() {
        return;
    }
    // SAFETY: Read on the UI thread that alone replaces it.
    let (path, bytes) = unsafe { &*latest };
    if crate::write_file(path, bytes).is_err() {
        crate::debug("Voyager7: the window state could not be saved\n");
    }
}

/// Ask Windows to start Voyager7 again with `arguments` after a restart
/// for an update (`RegisterApplicationRestart`, Vista and later), never
/// after a crash or a hang.
pub fn register_restart(arguments: &str) {
    type Register = unsafe extern "system" fn(*const u16, u32) -> i32;
    let line: Vec<u16> = arguments.encode_utf16().chain(Some(0)).collect();
    // SAFETY: kernel32 stays loaded; the symbol has the documented signature.
    unsafe {
        let kernel = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(
            windows_sys::core::w!("kernel32.dll"),
        );
        if kernel.is_null() {
            return;
        }
        let Some(address) = windows_sys::Win32::System::LibraryLoader::GetProcAddress(
            kernel,
            c"RegisterApplicationRestart".as_ptr().cast(),
        ) else {
            return;
        };
        let register: Register = core::mem::transmute(address);
        // RESTART_NO_CRASH | RESTART_NO_HANG.
        register(line.as_ptr(), 1 | 2);
    }
}
