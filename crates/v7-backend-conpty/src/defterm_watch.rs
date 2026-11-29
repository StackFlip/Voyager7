//! `voyager7.exe --v7-defterm-watch`: keeps the default-terminal hook loaded
//! in the session's host processes (ADR 0015, "Watcher").
//!
//! One watcher per session and class (a named mutex). It copies
//! `v7-defterm.dll` into its cache directory, loads it into every host
//! (`explorer.exe`, or the `--v7-defterm-hosts=` list) and calls its install
//! export with the configuration block, looks again every 3 s (a restarted
//! Explorer), and on its stop event unloads the DLL everywhere and removes
//! the cache copy.
use crate::windows::Handle;
use alloc::{format, string::String, vec::Vec};
use core::ptr;
use v7_platform_windows::defterm_hook as hook;
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, FILETIME, GetLastError, WAIT_OBJECT_0},
    System::Threading::{
        CreateEventW, CreateMutexW, GetProcessTimes, OpenProcess, ResetEvent, WaitForSingleObject,
    },
};

/// What the watcher was started with.
#[derive(Debug)]
pub struct Watch<'a> {
    /// Host file names (`explorer.exe`).
    pub hosts: &'a [String],
    pub class: &'a str,
    /// `--class`/`--config`, quoted, for the agents' Voyager7.
    pub forward: &'a str,
    /// `v7-default-terminal-exclude`.
    pub exclude: &'a str,
    /// `--v7-defterm-log=`: a file to note each step in (tests).
    pub log: Option<&'a str>,
}

struct Log<'a>(Option<&'a str>);
impl Log<'_> {
    fn line(&self, text: &str) {
        let Some(path) = self.0 else {
            return;
        };
        let mut bytes = v7_platform_windows::read_file(path).unwrap_or_default();
        bytes.extend_from_slice(text.as_bytes());
        bytes.extend_from_slice(b"\r\n");
        let _ = v7_platform_windows::write_file(path, &bytes);
    }
}

/// Run the watcher until told to stop. Returns its exit code.
#[must_use]
pub fn run(watch: &Watch<'_>) -> u32 {
    let log = Log(watch.log);
    let (mutex_name, stop_name) = hook::names(watch.class);
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    // SAFETY: Terminated names; the handles live as long as this process.
    let (_mutex, stop) = unsafe {
        let mutex = Handle(CreateMutexW(ptr::null(), 1, wide(&mutex_name).as_ptr()));
        if mutex.0.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            log.line("another watcher runs");
            return 0;
        }
        let stop = Handle(CreateEventW(ptr::null(), 1, 0, wide(&stop_name).as_ptr()));
        if stop.0.is_null() {
            return GetLastError();
        }
        // A stop left signalled by an earlier watcher is not for this one.
        ResetEvent(stop.0);
        (mutex, stop)
    };
    let Ok((_, exe)) = crate::scraper::executable_path() else {
        return 87;
    };
    let image = match dll(&exe) {
        Ok(image) => image,
        Err(error) => {
            log.line(&format!("no hook DLL (error {error})"));
            v7_platform_windows::trace(format_args!(
                "default terminal: {} unavailable (error {error})",
                hook::DLL
            ));
            return error;
        }
    };
    let path = String::from_utf16_lossy(v7_defterm::terminated(&image.path));
    let Some(install) = hook::export(&path, c"Voyager7DefaultTerminalInstall") else {
        log.line("no install export");
        return 127;
    };
    let Some(config) = v7_defterm::Config::new(&exe, watch.forward, watch.exclude) else {
        log.line("configuration too long");
        return 206;
    };
    log.line(&format!("watching {:?} with {path}", watch.hosts));
    let mut known = Vec::new();
    loop {
        known.retain(|&(pid, created)| created_at(pid) == Some(created));
        for (pid, name) in hook::processes() {
            if watch.hosts.iter().any(|h| h.eq_ignore_ascii_case(&name))
                && !known.iter().any(|&(k, _)| k == pid)
            {
                let note = attach(pid, &image.path, &path, install, &config);
                log.line(&format!("{name} {pid}: {note}"));
                if let Some(created) = created_at(pid) {
                    known.push((pid, created));
                }
            }
        }
        // SAFETY: Live event handle.
        if unsafe { WaitForSingleObject(stop.0, 3000) } == WAIT_OBJECT_0 {
            break;
        }
    }
    let found = hook::unhook_all();
    log.line(&format!("stopped; unloaded from {found} processes"));
    drop(image);
    remove_cache(&path);
    0
}

/// The process's creation time, which tells a reused id apart.
fn created_at(pid: u32) -> Option<u64> {
    // SAFETY: Opens by id for a query; closed by the wrapper.
    let process = Handle(unsafe { OpenProcess(0x1000, 0, pid) }); // QUERY_LIMITED_INFORMATION
    if process.0.is_null() {
        return None;
    }
    let mut times = [FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    }; 4];
    let [created, exited, kernel, user] = &mut times;
    // SAFETY: Four writable FILETIMEs.
    let ok = unsafe {
        GetProcessTimes(
            process.0,
            &raw mut *created,
            &raw mut *exited,
            &raw mut *kernel,
            &raw mut *user,
        )
    } != 0;
    ok.then(|| u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime))
}

/// Load the DLL into one host and install it there; a short note on what
/// happened, for the log.
fn attach(
    pid: u32,
    dll: &[u16],
    path: &str,
    install: usize,
    config: &v7_defterm::Config,
) -> String {
    // SAFETY: Opens by id; closed by the wrapper.
    let process = Handle(unsafe { OpenProcess(hook::HOST_RIGHTS, 0, pid) });
    if process.0.is_null() {
        // SAFETY: Reads the failed call's error.
        return format!("not opened (error {})", unsafe { GetLastError() });
    }
    let base = match hook::loaded(pid) {
        Some((base, loaded)) if loaded.eq_ignore_ascii_case(path) => base,
        Some((base, old)) => {
            // Another version's copy: unload it first.
            // SAFETY: Our handle to the host that has `old` loaded at `base`.
            let removed = unsafe { hook::remove_from(process.0, base, &old) };
            if removed != Some(0) {
                return format!("old copy {old} not unloaded ({removed:?})");
            }
            match load(&process, pid, dll) {
                Ok(base) => base,
                Err(note) => return note,
            }
        }
        None => match load(&process, pid, dll) {
            Ok(base) => base,
            Err(note) => return note,
        },
    };
    // SAFETY: The install export of the DLL just found or loaded at `base`.
    match unsafe { v7_hook::injector::call(process.0, base.wrapping_add(install), config.bytes()) }
    {
        Ok(code) if code & 0x8000_0000 == 0 => format!("hooked ({code} entries)"),
        Ok(code) => format!("install failed ({code:#x})"),
        Err(error) => format!("install not run ({error:?})"),
    }
}

fn load(process: &Handle, pid: u32, dll: &[u16]) -> Result<usize, String> {
    // SAFETY: A host process opened with the loader's rights; terminated path.
    match unsafe { v7_hook::injector::load_running(process.0, pid, dll, hook::DLL) } {
        Ok(Some(base)) => Ok(base),
        Ok(None) => Err(String::from("32-bit process, skipped")),
        Err(error) => Err(format!("not loaded ({error:?})")),
    }
}

/// The DLL beside `voyager7.exe`, copied into this user's cache directory
/// (named by its SHA-256), so a loaded copy never locks the install directory.
fn dll(exe: &str) -> Result<crate::hook_cache::Image, u32> {
    let (directory, _) = exe.rsplit_once('\\').ok_or(87_u32)?;
    let bytes = v7_platform_windows::read_file(&format!("{directory}\\{}", hook::DLL))?;
    let hash = crate::hook_cache::sha256(&bytes)?;
    crate::hook_cache::cache(&bytes, hash, hook::CACHE_PREFIX, hook::DLL)
}

/// Delete the cache copy and its directory once nothing has it loaded.
fn remove_cache(path: &str) {
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    // SAFETY: Terminated paths; failures (still loaded somewhere) leave them.
    unsafe {
        if windows_sys::Win32::Storage::FileSystem::DeleteFileW(wide(path).as_ptr()) != 0
            && let Some((directory, _)) = path.rsplit_once('\\')
        {
            windows_sys::Win32::Storage::FileSystem::RemoveDirectoryW(wide(directory).as_ptr());
        }
    }
}
