use crate::util::wide;
use alloc::{string::String, vec};
use windows_sys::Win32::{
    System::Registry::{
        HKEY_CURRENT_USER, KEY_SET_VALUE, REG_DWORD, REG_EXPAND_SZ, RRF_NOEXPAND,
        RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW,
        RegGetValueW, RegSetValueExW,
    },
    UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
    },
};
pub const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Voyager7";
pub fn read(key: &str, name: &str) -> String {
    let mut data = vec![0_u16; 32768];
    let mut size = 65536;
    // SAFETY: Query buffer is writable for size bytes, strings are terminated.
    let code = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND,
            core::ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    if code != 0 {
        return String::new();
    }
    String::from_utf16_lossy(
        data.get(..(size as usize / 2).saturating_sub(1))
            .unwrap_or(&[]),
    )
}
pub fn write(key: &str, name: &str, value: &str) -> Result<(), u32> {
    let value = wide(value);
    set(key, name, REG_EXPAND_SZ, unsafe {
        core::slice::from_raw_parts(value.as_ptr().cast(), value.len() * 2)
    })
}
pub fn number(name: &str, value: u32) -> Result<(), u32> {
    set(KEY, name, REG_DWORD, &value.to_le_bytes())
}
fn set(key: &str, name: &str, kind: u32, bytes: &[u8]) -> Result<(), u32> {
    let mut handle = core::ptr::null_mut();
    // SAFETY: Terminated strings and writable output handle; no class/security.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(key).as_ptr(),
            0,
            core::ptr::null(),
            0,
            KEY_SET_VALUE,
            core::ptr::null(),
            &raw mut handle,
            core::ptr::null_mut(),
        )
    };
    if status != 0 {
        return Err(status);
    }
    // SAFETY: Value buffer is readable for the supplied size; handle is owned.
    let status = unsafe {
        RegSetValueExW(
            handle,
            wide(name).as_ptr(),
            0,
            kind,
            bytes.as_ptr(),
            u32::try_from(bytes.len()).unwrap_or(0),
        )
    };
    unsafe {
        RegCloseKey(handle);
    }
    if status == 0 { Ok(()) } else { Err(status) }
}
pub fn remove() {
    // SAFETY: Only the product's own HKCU registration is removed.
    unsafe {
        RegDeleteTreeW(HKEY_CURRENT_USER, wide(KEY).as_ptr());
    }
}
pub fn path(directory: &str, add: bool) -> Result<(), u32> {
    let old = read("Environment", "Path");
    let mut entries: alloc::vec::Vec<&str> = old
        .split(';')
        .filter(|s| {
            !s.is_empty()
                && !s
                    .trim_end_matches('\\')
                    .eq_ignore_ascii_case(directory.trim_end_matches('\\'))
        })
        .collect();
    if add {
        entries.push(directory);
    }
    write("Environment", "Path", &entries.join(";"))?;
    // SAFETY: Broadcast uses a static terminated string, bounded timeout.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            windows_sys::core::w!("Environment") as isize,
            SMTO_ABORTIFHUNG,
            2000,
            core::ptr::null_mut(),
        );
    }
    Ok(())
}
