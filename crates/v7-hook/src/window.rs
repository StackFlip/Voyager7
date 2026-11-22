//! `ShowWindow`, `ShowWindowAsync` and `SetWindowPos` leave Voyager7's hidden console
//! window hidden (`v7_hook::console_window`); every other window gets the real API.
//!
//! The hook DLL imports kernel32 only, so the real user32 functions are reached
//! through the originals resolved for patching. A slot is patched only when its
//! user32 original is known, so a replacement never runs without one.
use core::sync::atomic::{AtomicUsize, Ordering};
use v7_hook::console_window::{passes, position_flags};
use windows_sys::Win32::{Foundation::HWND, System::Console::GetConsoleWindow};

type Show = unsafe extern "system" fn(HWND, i32) -> i32;
type Position = unsafe extern "system" fn(HWND, HWND, i32, i32, i32, i32, u32) -> i32;

/// The console window this process started in; 0 when it had none.
static HOSTED: AtomicUsize = AtomicUsize::new(0);

/// Record the console window the process runs in, before the first patch.
pub(crate) fn remember() {
    // SAFETY: Reads this process's console attachment only.
    let window = unsafe { GetConsoleWindow() };
    HOSTED.store(window as usize, Ordering::Release);
}
fn hosted() -> usize {
    HOSTED.load(Ordering::Acquire)
}

fn show_with(name: &[u8], window: HWND, command: i32, swallowed: i32) -> i32 {
    if !passes(window as usize, hosted(), command) {
        return swallowed;
    }
    let address = crate::interception::user32(name);
    if address == 0 {
        return 0;
    }
    // SAFETY: `address` is user32's own export of `name`, which has this signature;
    // the original API validates the caller's window and command.
    unsafe { core::mem::transmute::<usize, Show>(address)(window, command) }
}

/// `ShowWindow`. A swallowed call answers 0, "was hidden", which the hosted window is.
pub(crate) unsafe extern "system" fn show(window: HWND, command: i32) -> i32 {
    show_with(b"ShowWindow", window, command, 0)
}
/// `ShowWindowAsync`. A swallowed call reports the request as posted.
pub(crate) unsafe extern "system" fn show_async(window: HWND, command: i32) -> i32 {
    show_with(b"ShowWindowAsync", window, command, 1)
}
/// `SetWindowPos` without `SWP_SHOWWINDOW` for the hosted console window.
pub(crate) unsafe extern "system" fn position(
    window: HWND,
    after: HWND,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    flags: u32,
) -> i32 {
    let address = crate::interception::user32(b"SetWindowPos");
    if address == 0 {
        return 0;
    }
    let flags = position_flags(window as usize, hosted(), flags);
    // SAFETY: user32's own SetWindowPos; the original API validates every argument.
    unsafe {
        core::mem::transmute::<usize, Position>(address)(window, after, x, y, width, height, flags)
    }
}
