//! The environment a new shell starts with: Voyager7's own, refreshed from
//! Windows' settings after they change (`WM_SETTINGCHANGE` "Environment", as
//! Windows Terminal and `ConEmu` do), with Ghostty's `env` over it for that
//! one spawn.
//!
//! Spawns happen on the UI thread, which owns the process environment while
//! it creates a Backend: overrides are set, the child is created and
//! inherits them, and the old values come back before dispatch resumes
//! (the same transaction as `ipc::with_prompt`).
use alloc::{string::String, vec::Vec};
use core::ptr;
use core::sync::atomic::{AtomicBool, Ordering};
use windows_sys::Win32::{
    Foundation::{GetLastError, LPARAM},
    System::Environment::{GetEnvironmentVariableW, SetEnvironmentVariableW},
};

/// A broadcast said the user or system environment changed.
static STALE: AtomicBool = AtomicBool::new(false);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// `WM_SETTINGCHANGE`: note an "Environment" change for the next spawn.
pub(crate) fn setting_changed(long: LPARAM) {
    if long == 0 {
        return;
    }
    let expected = wide("Environment");
    for (index, unit) in expected.iter().enumerate() {
        // SAFETY: For WM_SETTINGCHANGE a nonzero lParam is a terminated
        // string; reading stops at its first difference, so never past its
        // terminator.
        let actual = unsafe { *(long as *const u16).add(index) };
        if actual != *unit {
            return;
        }
    }
    STALE.store(true, Ordering::Relaxed);
}

/// One variable of this process, if set.
fn variable(name: &str) -> Option<Vec<u16>> {
    let key = wide(name);
    // SAFETY: A terminated name; the first call only sizes the value.
    let count = unsafe { GetEnvironmentVariableW(key.as_ptr(), ptr::null_mut(), 0) };
    if count == 0 {
        return None;
    }
    let mut value = alloc::vec![0_u16; count as usize];
    // SAFETY: The buffer holds `count` units, terminator included.
    let written = unsafe { GetEnvironmentVariableW(key.as_ptr(), value.as_mut_ptr(), count) };
    if written == 0 || written >= count {
        return None;
    }
    value.truncate(written as usize + 1);
    Some(value)
}
fn set(name: &str, value: Option<&[u16]>) -> Result<(), u32> {
    let key = wide(name);
    // SAFETY: Terminated name and value; a null value deletes the variable.
    let done = unsafe {
        SetEnvironmentVariableW(key.as_ptr(), value.map_or(ptr::null(), <[u16]>::as_ptr))
    };
    if done == 0 && value.is_some() {
        // SAFETY: Reads this thread's error from the call above.
        return Err(unsafe { GetLastError() });
    }
    Ok(())
}

/// Create a Backend with `env` set over this process's environment, after
/// applying a pending refresh from Windows' settings.
/// # Errors
/// Returns a Windows error when a variable cannot be set or restored.
pub fn with<T>(env: &v7_core::env::Env, create: impl FnOnce() -> T) -> Result<T, u32> {
    if STALE.swap(false, Ordering::Relaxed) {
        refresh();
    } else {
        remember_names();
    }
    if env.entries.is_empty() {
        return Ok(create());
    }
    let mut saved = Vec::with_capacity(env.entries.len());
    for (name, value) in &env.entries {
        saved.push((name.as_str(), variable(name)));
        let value = wide(value);
        if let Err(error) = set(name, Some(&value)) {
            restore(&saved);
            return Err(error);
        }
    }
    let result = create();
    restore(&saved);
    Ok(result)
}
fn restore(saved: &[(&str, Option<Vec<u16>>)]) {
    for (name, value) in saved.iter().rev() {
        if set(name, value.as_deref()).is_err() {
            crate::debug("Voyager7: an env variable could not be restored\n");
        }
    }
}

/// The names under the user and system environment keys when the last
/// refresh ran; None before the first.
static NAMES: core::sync::atomic::AtomicPtr<Vec<String>> =
    core::sync::atomic::AtomicPtr::new(ptr::null_mut());
fn take_names() -> Option<Vec<String>> {
    let names = NAMES.swap(ptr::null_mut(), Ordering::AcqRel);
    // SAFETY: Only `put_names` stores here, a leaked Box taken back once.
    (!names.is_null()).then(|| *unsafe { alloc::boxed::Box::from_raw(names) })
}
fn put_names(names: Vec<String>) {
    let old = NAMES.swap(
        alloc::boxed::Box::into_raw(alloc::boxed::Box::new(names)),
        Ordering::AcqRel,
    );
    if !old.is_null() {
        // SAFETY: As in `take_names`: swapped out, so owned here alone.
        drop(unsafe { alloc::boxed::Box::from_raw(old) });
    }
}

/// Read the user's environment as a new logon gets it (`CreateEnvironmentBlock`)
/// and apply what changed (`v7_core::env::refresh_plan`).
fn refresh() {
    let start = crate::fonts::ticks();
    let Some(fresh) = user_block() else {
        crate::debug("Voyager7: the environment could not be refreshed\n");
        return;
    };
    let names = registry_names();
    let removed = take_names()
        .map(|before| v7_core::env::removed_names(&before, &names))
        .unwrap_or_default();
    put_names(names);
    let current = |name: &str| {
        variable(name).map(|v| String::from_utf16_lossy(v.split_last().map_or(&[][..], |(_, v)| v)))
    };
    let plan = v7_core::env::refresh_plan(&fresh, current, &removed);
    for (name, value) in &plan {
        let value = value.as_deref().map(wide);
        if set(name, value.as_deref()).is_err() {
            crate::debug("Voyager7: an environment variable could not be refreshed\n");
        }
    }
    crate::debug(&alloc::format!(
        "Voyager7: environment refreshed, {} changes in {} us\n",
        plan.len(),
        crate::fonts::elapsed_us(start)
    ));
}

/// Take the names under the environment keys at the first spawn, so a later
/// refresh sees which ones Windows' settings removed. Cheap: names only.
fn remember_names() {
    if NAMES.load(Ordering::Acquire).is_null() {
        put_names(registry_names());
    }
}

/// The value names of `HKCU\Environment` and the system environment key.
fn registry_names() -> Vec<String> {
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RegCloseKey, RegEnumValueW,
        RegOpenKeyExW,
    };
    let mut names = Vec::new();
    for (root, path) in [
        (HKEY_CURRENT_USER, "Environment"),
        (
            HKEY_LOCAL_MACHINE,
            "System\\CurrentControlSet\\Control\\Session Manager\\Environment",
        ),
    ] {
        let mut key: HKEY = ptr::null_mut();
        // SAFETY: A terminated path and an out handle closed below.
        if unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, KEY_READ, &raw mut key) } != 0 {
            continue;
        }
        let mut buffer = [0_u16; 256];
        for index in 0..u32::try_from(v7_core::env::FRESH_MAX).unwrap_or(u32::MAX) {
            let mut length = u32::try_from(buffer.len()).unwrap_or(0);
            // SAFETY: The buffer holds `length` units; other outputs are unused.
            let status = unsafe {
                RegEnumValueW(
                    key,
                    index,
                    buffer.as_mut_ptr(),
                    &raw mut length,
                    ptr::null(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            };
            // ERROR_MORE_DATA: a name longer than any variable name; skip it.
            if status == 234 {
                continue;
            }
            if status != 0 {
                break;
            }
            if let Some(name) = buffer.get(..length as usize) {
                names.push(String::from_utf16_lossy(name));
            }
        }
        // SAFETY: Opened above.
        unsafe { RegCloseKey(key) };
    }
    names
}

/// `CreateEnvironmentBlock(token, FALSE)` from userenv.dll, loaded only now
/// that the environment changed: the user's variables as Explorer gives
/// them to a newly started program.
fn user_block() -> Option<Vec<(String, String)>> {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::TOKEN_QUERY;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    type Create = unsafe extern "system" fn(*mut *mut core::ffi::c_void, HANDLE, i32) -> i32;
    type Destroy = unsafe extern "system" fn(*const core::ffi::c_void) -> i32;
    // SAFETY: userenv.dll is a system DLL present since Windows 2000; both
    // functions have these documented signatures. The block is read up to
    // its double terminator and destroyed once.
    unsafe {
        let module = LoadLibraryW(wide("userenv.dll").as_ptr());
        if module.is_null() {
            return None;
        }
        let create = GetProcAddress(module, c"CreateEnvironmentBlock".as_ptr().cast())?;
        let destroy = GetProcAddress(module, c"DestroyEnvironmentBlock".as_ptr().cast())?;
        let create: Create = core::mem::transmute(create);
        let destroy: Destroy = core::mem::transmute(destroy);
        let mut token: HANDLE = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) == 0 {
            return None;
        }
        let mut block: *mut core::ffi::c_void = ptr::null_mut();
        let made = create(&raw mut block, token, 0) != 0;
        CloseHandle(token);
        if !made || block.is_null() {
            return None;
        }
        let mut entries = Vec::new();
        let mut cursor = block.cast::<u16>().cast_const();
        // Bounded: at most FRESH_MAX entries of at most 32 Ki units each.
        while entries.len() < v7_core::env::FRESH_MAX {
            let mut length = 0_usize;
            while *cursor.add(length) != 0 && length < 32_768 {
                length += 1;
            }
            if length == 0 {
                break;
            }
            let text = String::from_utf16_lossy(core::slice::from_raw_parts(cursor, length));
            // `=C:=C:\…` entries are per-drive directories, never variables.
            if let Some((name, value)) = text.get(1..).and_then(|rest| {
                rest.find('=').map(|at| {
                    let at = at + 1;
                    (
                        text.get(..at).unwrap_or(""),
                        text.get(at + 1..).unwrap_or(""),
                    )
                })
            }) {
                entries.push((String::from(name), String::from(value)));
            }
            cursor = cursor.add(length + 1);
        }
        destroy(block);
        Some(entries)
    }
}
