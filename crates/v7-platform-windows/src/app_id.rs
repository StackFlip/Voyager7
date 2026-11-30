//! Stable shell identity, shared by standalone processes and installed shortcuts.
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::core::w;

/// The `AppUserModelID` of every Voyager7 window, the Setup's shortcuts, the
/// taskbar jump list and the toasts. A build may set `V7_APP_ID` to get an
/// identity of its own (tests, so they never touch an installed Voyager7's
/// jump list or taskbar group).
pub const APP_ID: &str = match option_env!("V7_APP_ID") {
    Some(id) => id,
    None => "MrPancakes39.Voyager7",
};

/// `APP_ID` as a terminated wide string.
#[must_use]
pub fn wide() -> alloc::vec::Vec<u16> {
    APP_ID.encode_utf16().chain(core::iter::once(0)).collect()
}

/// Set before creating any window, so all terminal and tool windows inherit it.
pub fn initialize() {
    // SAFETY: Shell32 is a system DLL; the documented Win7+ signature is HRESULT(PCWSTR).
    // Keep it loaded for process lifetime, as with the platform's other shell APIs.
    unsafe {
        let module = LoadLibraryW(w!("shell32.dll"));
        if !module.is_null()
            && let Some(address) = GetProcAddress(
                module,
                c"SetCurrentProcessExplicitAppUserModelID".as_ptr().cast(),
            )
        {
            let set: unsafe extern "system" fn(*const u16) -> i32 = core::mem::transmute(address);
            if set(wide().as_ptr()) < 0 {
                crate::debug("Voyager7: could not set AppUserModelID\n");
            }
        }
    }
}
