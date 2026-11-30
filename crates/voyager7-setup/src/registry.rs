use crate::{install::Scope, util::wide};
use alloc::{string::String, vec};
use windows_sys::Win32::{
    System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_DWORD, REG_EXPAND_SZ,
        REG_SZ, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW,
        RegDeleteTreeW, RegGetValueW, RegSetValueExW,
    },
    UI::WindowsAndMessaging::{
        HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
    },
};
pub const PRODUCT: voyager7_setup::Product =
    voyager7_setup::product(option_env!("VOYAGER7_SETUP_TEST_ID").is_some());
pub const KEY: &str = PRODUCT.key;
pub const PRODUCT_FOLDER: &str = PRODUCT.folder;

pub fn read(scope: Scope, key: &str, name: &str) -> String {
    read_root(root(scope), key, name)
}
fn read_root(hive: HKEY, key: &str, name: &str) -> String {
    let mut data = vec![0_u16; 32768];
    let mut size = 65536;
    // SAFETY: Query buffer is writable for size bytes, strings are terminated.
    let code = unsafe {
        RegGetValueW(
            hive,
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
pub fn write(scope: Scope, key: &str, name: &str, value: &str) -> Result<(), u32> {
    write_typed(scope, key, name, value, REG_SZ)
}
fn write_typed(scope: Scope, key: &str, name: &str, value: &str, kind: u32) -> Result<(), u32> {
    let value = wide(value);
    set(scope, key, name, kind, unsafe {
        core::slice::from_raw_parts(value.as_ptr().cast(), value.len() * 2)
    })
}
pub fn number(scope: Scope, name: &str, value: u32) -> Result<(), u32> {
    set(scope, KEY, name, REG_DWORD, &value.to_le_bytes())
}
fn set(scope: Scope, key: &str, name: &str, kind: u32, bytes: &[u8]) -> Result<(), u32> {
    let mut handle = core::ptr::null_mut();
    // SAFETY: Terminated strings and writable output handle; no class/security.
    let status = unsafe {
        RegCreateKeyExW(
            root(scope),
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
pub fn remove(scope: Scope) {
    // SAFETY: Only the product's own HKCU registration is removed.
    unsafe {
        RegDeleteTreeW(root(scope), wide(KEY).as_ptr());
    }
}
/// Write or remove the "Open in Voyager7" verbs in Explorer's folder,
/// folder background, drive and library background menus. Every run
/// removes them first, so an unchecked box, a moved folder or an upgrade
/// leaves exactly the current keys (or none).
pub fn context_menu(scope: Scope, directory: &str, add: bool) -> Result<(), u32> {
    let keys = voyager7_setup::context_menu_keys(PRODUCT);
    for key in &keys {
        // SAFETY: Only this product's own verb keys are removed.
        unsafe {
            RegDeleteTreeW(root(scope), wide(key).as_ptr());
        }
    }
    if !add {
        // Drop the class keys this left empty (HKCU has none until setup
        // writes the first verb); a key with any value or subkey stays.
        for key in &keys {
            for parent in voyager7_setup::context_menu_parents(key) {
                if !delete_if_empty(scope, parent) {
                    break;
                }
            }
        }
        return Ok(());
    }
    let text = voyager7_setup::context_menu_text(PRODUCT);
    let icon = voyager7_setup::context_menu_icon(directory);
    let command = voyager7_setup::context_menu_command(PRODUCT, directory);
    for key in &keys {
        write(scope, key, "", &text)?;
        write(scope, key, "Icon", &icon)?;
        write(scope, &alloc::format!("{key}\\command"), "", &command)?;
    }
    Ok(())
}
/// Delete `key` only if it holds no values and no subkeys.
fn delete_if_empty(scope: Scope, key: &str) -> bool {
    use windows_sys::Win32::System::Registry::{
        KEY_READ, RegDeleteKeyW, RegOpenKeyExW, RegQueryInfoKeyW,
    };
    let name = wide(key);
    let mut handle = core::ptr::null_mut();
    let (mut subkeys, mut values) = (1_u32, 1_u32);
    // SAFETY: Terminated name, owned handle closed once; counts are writable.
    unsafe {
        if RegOpenKeyExW(root(scope), name.as_ptr(), 0, KEY_READ, &raw mut handle) != 0 {
            return false;
        }
        let status = RegQueryInfoKeyW(
            handle,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null(),
            &raw mut subkeys,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            &raw mut values,
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        );
        RegCloseKey(handle);
        status == 0 && subkeys == 0 && values == 0 && RegDeleteKeyW(root(scope), name.as_ptr()) == 0
    }
}
pub fn path(scope: Scope, directory: &str, add: bool) -> Result<(), u32> {
    let key = environment_key(scope);
    let old = read(scope, key, "Path");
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
    write_typed(scope, key, "Path", &entries.join(";"), REG_EXPAND_SZ)?;
    refresh_process_path();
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

pub fn root(scope: Scope) -> HKEY {
    if scope == Scope::AllUsers {
        HKEY_LOCAL_MACHINE
    } else {
        HKEY_CURRENT_USER
    }
}
fn environment_key(scope: Scope) -> &'static str {
    if scope == Scope::AllUsers {
        r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment"
    } else {
        "Environment"
    }
}
/// Registry broadcasts do not update the sender's environment (or its children).
pub fn refresh_process_path() {
    use windows_sys::Win32::System::Environment::{
        ExpandEnvironmentStringsW, SetEnvironmentVariableW,
    };
    let machine = read(Scope::AllUsers, environment_key(Scope::AllUsers), "Path");
    let user = read(Scope::CurrentUser, "Environment", "Path");
    let joined = if user.is_empty() {
        machine
    } else if machine.is_empty() {
        user
    } else {
        alloc::format!("{machine};{user}")
    };
    let mut expanded = vec![0_u16; 32768];
    // SAFETY: Both buffers are terminated/capacity bounded; environment is process-local.
    unsafe {
        let count = ExpandEnvironmentStringsW(wide(&joined).as_ptr(), expanded.as_mut_ptr(), 32768);
        if count > 0 && count <= 32768 {
            SetEnvironmentVariableW(windows_sys::core::w!("PATH"), expanded.as_ptr());
        }
    }
}

/// Inspect every local profile, including signed-out users. A hive that cannot
/// be inspected blocks machine installation rather than risking a second copy.
pub fn check_user_installs() -> Result<(), u32> {
    use windows_sys::Win32::System::Registry::{KEY_READ, RegOpenKeyExW};
    let mut profiles = core::ptr::null_mut();
    // SAFETY: Owned read-only handles and bounded enum buffers. App hives are
    // private to this process; closing the handle unloads them without writes.
    unsafe {
        let code = RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            windows_sys::core::w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\ProfileList"),
            0,
            KEY_READ,
            &raw mut profiles,
        );
        if code != 0 {
            return Err(code);
        }
        let result = inspect_profiles(profiles);
        RegCloseKey(profiles);
        result
    }
}
unsafe fn inspect_profiles(profiles: HKEY) -> Result<(), u32> {
    use windows_sys::Win32::{
        Foundation::GetLastError,
        Storage::FileSystem::{GetFileAttributesW, INVALID_FILE_ATTRIBUTES},
        System::Registry::{HKEY_USERS, KEY_READ, RegEnumKeyExW, RegLoadAppKeyW, RegOpenKeyExW},
    };

    // SAFETY: Profiles is a live read handle; each child/hive is closed once.
    unsafe {
        for index in 0..1024 {
            let mut name = [0_u16; 256];
            let mut size = 256;
            let code = RegEnumKeyExW(
                profiles,
                index,
                name.as_mut_ptr(),
                &raw mut size,
                core::ptr::null(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                core::ptr::null_mut(),
            );
            if code == 259 {
                return Ok(());
            }
            if code != 0 {
                return Err(code);
            }
            let sid = String::from_utf16_lossy(name.get(..size as usize).unwrap_or(&[]));
            let path = read_root(profiles, &sid, "ProfileImagePath");
            let mut expanded = vec![0_u16; 32768];
            let count = windows_sys::Win32::System::Environment::ExpandEnvironmentStringsW(
                wide(&path).as_ptr(),
                expanded.as_mut_ptr(),
                32768,
            );
            if count == 0 || count > 32768 {
                return Err(87);
            }
            let path = String::from_utf16_lossy(expanded.get(..count as usize - 1).unwrap_or(&[]));
            let mut hive = core::ptr::null_mut();
            let code = RegOpenKeyExW(HKEY_USERS, name.as_ptr(), 0, KEY_READ, &raw mut hive);
            if code != 0 {
                let file = wide(&alloc::format!("{path}\\NTUSER.DAT"));
                if GetFileAttributesW(file.as_ptr()) == INVALID_FILE_ATTRIBUTES {
                    let error = GetLastError();
                    if error == 2 || error == 3 {
                        continue;
                    }
                    return Err(error);
                }
                let code = RegLoadAppKeyW(file.as_ptr(), &raw mut hive, KEY_READ, 1, 0);
                if code != 0 {
                    return Err(code);
                }
            }
            let installed = !read_root(hive, KEY, "InstallLocation").is_empty();
            RegCloseKey(hive);
            if installed {
                return Err(1638);
            }
        }
        Err(234)
    }
}
