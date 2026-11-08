//! Stable shell identity, shared by standalone processes and installed shortcuts.
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::core::w;

/// Set before creating any window, so all terminal and tool windows inherit it.
pub fn initialize() {
    // SAFETY: Shell32 is a system DLL; the documented Win7+ signature is HRESULT(PCWSTR).
    // Keep it loaded for process lifetime, as with the platform's other shell APIs.
    unsafe {
        let module = LoadLibraryW(w!("shell32.dll"));
        if let Some(address) = GetProcAddress(
            module,
            c"SetCurrentProcessExplicitAppUserModelID".as_ptr().cast(),
        ) {
            let set: unsafe extern "system" fn(*const u16) -> i32 = core::mem::transmute(address);
            if set(w!("MrPancakes39.Voyager7")) < 0 {
                crate::debug("Voyager7: could not set AppUserModelID\n");
            }
        }
    }
}
