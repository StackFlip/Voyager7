//! Whether this process runs as administrator (docs/history/w68-2026-11-09.txt).
//!
//! Read once from the process token: `TokenElevationType` (Windows Vista and
//! later, so every supported system). `OpenProcessToken` and
//! `GetTokenInformation` are advapi32 exports since Windows NT, already
//! imported by the IPC endpoint, so the Windows 7 import policy is unchanged.
//! The shield shows only for the elevated half of a split UAC token; see
//! `v7_core::shield::shows` for UAC off and the built-in Administrator.
use core::sync::atomic::{AtomicU8, Ordering};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    Security::{GetTokenInformation, TOKEN_QUERY, TokenElevationType},
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

/// 0 = not read yet, 1 = no shield, 2 = shield.
static STATE: AtomicU8 = AtomicU8::new(0);

/// Whether the administrator shield (and the "Administrator: " window text)
/// applies to this process. The token is read on the first call (window
/// creation) and cached; elevation never changes for a running process.
pub fn shield() -> bool {
    match STATE.load(Ordering::Relaxed) {
        0 => {
            let on = v7_core::shield::shows(elevation_type());
            STATE.store(1 + u8::from(on), Ordering::Relaxed);
            on
        }
        state => state == 2,
    }
}

/// Whether this process has an administrator's full token: elevated by
/// UAC, or an administrator with UAC off (`TokenElevation`). A profile with
/// `v7-profile-elevate` then opens in place (ADR 0013).
#[must_use]
pub fn elevated() -> bool {
    use windows_sys::Win32::Security::TokenElevation;
    let mut token = core::ptr::null_mut();
    // SAFETY: Our own pseudo process handle; a sized u32 output buffer; the
    // token handle is closed before return.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) == 0 {
            return false;
        }
        let mut elevated = 0_u32;
        let mut size = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            (&raw mut elevated).cast(),
            4,
            &raw mut size,
        );
        CloseHandle(token);
        ok != 0 && elevated != 0
    }
}

/// `TOKEN_ELEVATION_TYPE` of our own token, or 0 when it cannot be read.
fn elevation_type() -> u32 {
    let mut token = core::ptr::null_mut();
    // SAFETY: Our own pseudo process handle; a sized u32 output buffer; the
    // token handle is closed before return.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) == 0 {
            return 0;
        }
        let mut kind = 0_u32;
        let mut size = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevationType,
            (&raw mut kind).cast(),
            4,
            &raw mut size,
        );
        CloseHandle(token);
        if ok == 0 { 0 } else { kind }
    }
}
