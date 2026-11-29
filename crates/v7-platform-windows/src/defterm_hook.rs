//! Voyager7 as the default terminal through a hook in Explorer, where Windows
//! has no console delegation (ADR 0015). This is the part Settings, the
//! uninstaller and the watcher share: the per-user `Run` value, starting and
//! stopping the watcher, and unloading the hook DLL from every process.
//!
//! Turning it on writes `HKCU\…\Run\Voyager7 default terminal` =
//! `"<dir>\voyager7.exe" --v7-defterm-watch` and starts that command; the
//! watcher loads `v7-defterm.dll` into Explorer. Turning it off deletes the
//! value, stops the watcher and unloads the DLL wherever it is loaded.
use alloc::{format, string::String, vec::Vec};
use core::{mem::zeroed, ptr};
use v7_core::default_terminal::Choice;
use windows_sys::Win32::{
    Foundation::{CloseHandle, FreeLibrary, HANDLE, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, MODULEENTRY32W, Module32FirstW, Module32NextW,
            PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPMODULE,
            TH32CS_SNAPPROCESS,
        },
        LibraryLoader::{GetProcAddress, LoadLibraryW},
        Registry::HKEY_CURRENT_USER,
        RemoteDesktop::ProcessIdToSessionId,
        Threading::{
            CreateProcessW, GetCurrentProcessId, OpenEventW, OpenMutexW, OpenProcess,
            PROCESS_CREATE_THREAD, PROCESS_INFORMATION, PROCESS_QUERY_INFORMATION,
            PROCESS_SYNCHRONIZE, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
            STARTUPINFOW, SetEvent, WaitForSingleObject,
        },
    },
};

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
/// The `Run` value's name.
pub const VALUE: &str = "Voyager7 default terminal";
/// The hook DLL's file name, beside `voyager7.exe` and in its cache.
pub const DLL: &str = "v7-defterm.dll";
/// The cache directories' prefix under `%LOCALAPPDATA%`.
pub const CACHE_PREFIX: &str = "Voyager7DefTerm";
/// Rights to load the DLL into a host and call it.
pub const HOST_RIGHTS: u32 = PROCESS_CREATE_THREAD
    | PROCESS_QUERY_INFORMATION
    | PROCESS_VM_OPERATION
    | PROCESS_VM_READ
    | PROCESS_VM_WRITE
    | PROCESS_SYNCHRONIZE;

/// Tests point the `Run` value at a key of their own
/// (`--diag-defterm-run-key=`); Settings never does.
static RUN_KEY: spin::Key = spin::Key::new();
mod spin {
    use alloc::string::String;
    use core::cell::UnsafeCell;
    use core::sync::atomic::{AtomicBool, Ordering};
    pub struct Key(AtomicBool, UnsafeCell<Option<String>>);
    // SAFETY: Written once at startup, before any reader (see `set`).
    unsafe impl Sync for Key {}
    impl Key {
        pub const fn new() -> Self {
            Self(AtomicBool::new(false), UnsafeCell::new(None))
        }
        pub fn set(&self, key: String) {
            if !self.0.swap(true, Ordering::AcqRel) {
                // SAFETY: Only the first caller writes, before readers start.
                unsafe { *self.1.get() = Some(key) };
            }
        }
        pub fn get(&self) -> Option<&str> {
            // SAFETY: See `set`.
            self.0
                .load(Ordering::Acquire)
                .then(|| unsafe { (*self.1.get()).as_deref() })
                .flatten()
        }
    }
}
/// Use `key` (under `HKCU`) instead of the real `Run` key, for tests.
pub fn use_run_key(key: &str) {
    RUN_KEY.set(String::from(key));
}
fn run_key() -> &'static str {
    RUN_KEY.get().unwrap_or(RUN)
}

/// Whether the hook can be offered: Windows without console delegation.
#[must_use]
pub fn available() -> bool {
    !crate::defterm::supported()
}

/// The named objects of one watcher (per session and `class`).
#[must_use]
pub fn names(class: &str) -> (String, String) {
    use core::fmt::Write as _;
    let mut hex = String::new();
    for byte in class.bytes().take(96) {
        let _ = write!(hex, "{byte:02x}");
    }
    (
        format!("Local\\Voyager7DefaultTerminal-{hex}"),
        format!("Local\\Voyager7DefaultTerminalStop-{hex}"),
    )
}

/// The `Run` command, when the hook is on.
#[must_use]
pub fn registered() -> Option<String> {
    crate::defterm::read(HKEY_CURRENT_USER, run_key(), Some(VALUE))
}
fn directory_of(command: &str) -> Option<&str> {
    let exe = command.strip_prefix('"')?.split_once('"')?.0;
    Some(exe.rsplit_once('\\')?.0)
}

/// `Voyager7 (hook)` when the `Run` value exists, else the console window.
#[must_use]
pub fn current() -> Choice {
    if registered().is_some() {
        Choice::Voyager7
    } else {
        Choice::Conhost
    }
}
/// The two entries Settings offers here and the current one's index.
#[must_use]
pub fn entries() -> (Vec<(Choice, String)>, usize) {
    let list = alloc::vec![
        (Choice::Conhost, String::from("Windows Console Host")),
        (Choice::Voyager7, String::from("Voyager7 (hook)")),
    ];
    (list, usize::from(current() == Choice::Voyager7))
}

/// Turn the hook on for `voyager7.exe` in `directory` (the watcher gets
/// `arguments`) or off.
/// # Errors
/// Returns why it could not be turned on.
pub fn set(choice: Choice, directory: &str, arguments: &str) -> Result<(), String> {
    match choice {
        Choice::Voyager7 => enable(directory, arguments),
        Choice::Conhost => {
            disable();
            Ok(())
        }
        _ => Err("That terminal cannot be chosen here.".into()),
    }
}

fn enable(directory: &str, arguments: &str) -> Result<(), String> {
    if !crate::system_info::exists(&format!("{directory}\\{DLL}")) {
        return Err(format!(
            "Voyager7 (hook) needs {DLL} beside voyager7.exe; it comes with the Setup and the ZIP."
        ));
    }
    let mut command = format!("\"{directory}\\voyager7.exe\" {}", v7_defterm::WATCH_SWITCH);
    if !arguments.is_empty() {
        command.push(' ');
        command.push_str(arguments);
    }
    // A previous watcher (another directory or other arguments) goes first.
    if registered().is_some_and(|old| old != command) {
        disable();
    }
    crate::defterm::write(run_key(), Some(VALUE), &command)?;
    start(&command).map_err(|e| format!("The default-terminal watcher did not start (error {e})."))
}

/// Start the `Run` command now, as Windows does at logon.
fn start(command: &str) -> Result<(), u32> {
    let mut line: Vec<u16> = command.encode_utf16().chain(Some(0)).collect();
    // SAFETY: Plain structures; the terminated command line lives through the call.
    unsafe {
        let mut startup: STARTUPINFOW = zeroed();
        startup.cb = u32::try_from(size_of::<STARTUPINFOW>()).map_err(|_| 87_u32)?;
        let mut process: PROCESS_INFORMATION = zeroed();
        if CreateProcessW(
            ptr::null(),
            line.as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            0,
            0,
            ptr::null(),
            ptr::null(),
            &raw const startup,
            &raw mut process,
        ) == 0
        {
            return Err(windows_sys::Win32::Foundation::GetLastError());
        }
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    Ok(())
}

/// Delete the `Run` value, stop the watcher and unload the DLL everywhere.
pub fn disable() {
    let command = registered();
    crate::defterm::delete_value(run_key(), VALUE);
    let class = command
        .as_deref()
        .and_then(|c| {
            c.split(' ')
                .find_map(|w| w.trim_matches('"').strip_prefix("--class="))
                .map(String::from)
        })
        .unwrap_or_else(|| String::from("Voyager7"));
    stop(&class);
    let _ = unhook_all();
    remove_caches();
}

/// Delete every `%LOCALAPPDATA%\Voyager7DefTerm-*` copy of the DLL and its
/// directory; one still loaded somewhere stays (its file is in use).
fn remove_caches() {
    use windows_sys::Win32::Storage::FileSystem::{
        DeleteFileW, FILE_ATTRIBUTE_DIRECTORY, FindClose, FindFirstFileW, FindNextFileW,
        RemoveDirectoryW, WIN32_FIND_DATAW,
    };
    let local = crate::fonts::environment("LOCALAPPDATA");
    if local.is_empty() {
        return;
    }
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    let mut directories = Vec::new();
    // SAFETY: Terminated pattern; plain output structure; handle closed here.
    unsafe {
        let mut data: WIN32_FIND_DATAW = zeroed();
        let find = FindFirstFileW(
            wide(&format!("{local}\\{CACHE_PREFIX}-*")).as_ptr(),
            &raw mut data,
        );
        if find == INVALID_HANDLE_VALUE {
            return;
        }
        loop {
            if data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
                directories.push(String::from_utf16_lossy(terminated(&data.cFileName)));
            }
            if FindNextFileW(find, &raw mut data) == 0 {
                break;
            }
        }
        FindClose(find);
    }
    for name in directories {
        let directory = format!("{local}\\{name}");
        // SAFETY: Terminated paths; failures leave the files.
        unsafe {
            DeleteFileW(wide(&format!("{directory}\\{DLL}")).as_ptr());
            RemoveDirectoryW(wide(&directory).as_ptr());
        }
    }
}

/// Ask the watcher of `class` to stop, and wait (up to 10 s) until it has
/// unloaded the DLL and exited.
pub fn stop(class: &str) {
    let (mutex, event) = names(class);
    let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
    // SAFETY: Terminated names; handles closed here.
    unsafe {
        let stop = OpenEventW(0x0002, 0, wide(&event).as_ptr()); // EVENT_MODIFY_STATE
        if stop.is_null() {
            return;
        }
        SetEvent(stop);
        CloseHandle(stop);
        let alive = OpenMutexW(
            PROCESS_SYNCHRONIZE, /* SYNCHRONIZE */
            0,
            wide(&mutex).as_ptr(),
        );
        if !alive.is_null() {
            // Acquired (or abandoned) once the watcher has exited.
            if WaitForSingleObject(alive, 10_000) <= 0x80 {
                windows_sys::Win32::System::Threading::ReleaseMutex(alive);
            }
            CloseHandle(alive);
        }
    }
}

/// When the hook belongs to `voyager7.exe` in `directory`: stop its watcher
/// (Setup, before replacing files). Returns whether it was on.
#[must_use]
pub fn pause(directory: &str) -> bool {
    let Some(command) = registered() else {
        return false;
    };
    if !directory_of(&command).is_some_and(|d| d.eq_ignore_ascii_case(directory)) {
        return false;
    }
    let class = command
        .split(' ')
        .find_map(|w| w.trim_matches('"').strip_prefix("--class="))
        .unwrap_or("Voyager7");
    stop(class);
    true
}
/// Start the watcher again after `pause`.
pub fn resume() {
    if let Some(command) = registered() {
        let _ = start(&command);
    }
}
/// Uninstall: turn the hook off when it belongs to `directory`.
pub fn uninstall(directory: &str) {
    if registered()
        .as_deref()
        .and_then(directory_of)
        .is_some_and(|d| d.eq_ignore_ascii_case(directory))
    {
        disable();
    }
}

/// A process's loaded copy of the DLL: its base and full path.
#[must_use]
pub fn loaded(pid: u32) -> Option<(usize, String)> {
    // SAFETY: A module snapshot of one process, closed here.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, pid);
        if snapshot == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut entry: MODULEENTRY32W = zeroed();
        entry.dwSize = u32::try_from(size_of::<MODULEENTRY32W>()).unwrap_or(0);
        let mut found = None;
        let mut valid = Module32FirstW(snapshot, &raw mut entry) != 0;
        while valid {
            let name = terminated(&entry.szModule);
            if String::from_utf16_lossy(name).eq_ignore_ascii_case(DLL) {
                found = Some((
                    entry.modBaseAddr as usize,
                    String::from_utf16_lossy(terminated(&entry.szExePath)),
                ));
                break;
            }
            valid = Module32NextW(snapshot, &raw mut entry) != 0;
        }
        CloseHandle(snapshot);
        found
    }
}
fn terminated(text: &[u16]) -> &[u16] {
    v7_defterm::terminated(text)
}

/// The offset of `export` in the DLL at `path` (the same file a process
/// has loaded). The DLL does nothing when loaded, so loading it here is safe.
#[must_use]
pub fn export(path: &str, export: &core::ffi::CStr) -> Option<usize> {
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    // SAFETY: Terminated path; the module is freed here.
    unsafe {
        let module = LoadLibraryW(wide.as_ptr());
        if module.is_null() {
            return None;
        }
        let address = GetProcAddress(module, export.as_ptr().cast());
        FreeLibrary(module);
        address.map(|a| (a as usize).wrapping_sub(module as usize))
    }
}

/// Unload the DLL from `process` (`pid`), loaded at `base` from `path`.
/// Returns the remove thread's exit code: 0 unloaded, 2 kept loaded (passes
/// every call through).
/// # Safety
/// `process` is a live handle with [`HOST_RIGHTS`] to a process that has
/// `path` loaded at `base` (from [`loaded`]), and nothing else unloads it
/// meanwhile.
#[must_use]
pub unsafe fn remove_from(process: HANDLE, base: usize, path: &str) -> Option<u32> {
    let offset = export(path, c"Voyager7DefaultTerminalRemove")?;
    // SAFETY: The export is a thread entry point of the DLL loaded at `base`.
    unsafe { v7_hook::injector::call(process, base.wrapping_add(offset), &[]) }.ok()
}

/// Every process of this session that has the DLL loaded, unloaded.
/// Returns how many were found.
#[must_use]
pub fn unhook_all() -> u32 {
    let mut found = 0;
    for pid in session_processes() {
        let Some((base, path)) = loaded(pid) else {
            continue;
        };
        found += 1;
        // SAFETY: Opens by id; closed here.
        let process = unsafe { OpenProcess(HOST_RIGHTS, 0, pid) };
        if process.is_null() {
            continue;
        }
        // SAFETY: Just found loaded there; unloads run one at a time (the
        // watcher has stopped before Settings or Setup calls this).
        let _ = unsafe { remove_from(process, base, &path) };
        // SAFETY: Our handle.
        unsafe { CloseHandle(process) };
    }
    found
}

/// Ids of this session's processes, without this one.
#[must_use]
pub fn session_processes() -> Vec<u32> {
    processes()
        .into_iter()
        .filter(|(pid, _)| *pid != own_pid())
        .map(|(pid, _)| pid)
        .collect()
}
fn own_pid() -> u32 {
    // SAFETY: No preconditions.
    unsafe { GetCurrentProcessId() }
}

/// (id, file name) of this session's processes.
#[must_use]
pub fn processes() -> Vec<(u32, String)> {
    let mut list = Vec::new();
    let mut session = 0;
    // SAFETY: Own id; writable output.
    if unsafe { ProcessIdToSessionId(own_pid(), &raw mut session) } == 0 {
        return list;
    }
    // SAFETY: A process snapshot, closed here.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return list;
        }
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0);
        let mut valid = Process32FirstW(snapshot, &raw mut entry) != 0;
        while valid {
            let mut theirs = u32::MAX;
            if ProcessIdToSessionId(entry.th32ProcessID, &raw mut theirs) != 0 && theirs == session
            {
                list.push((
                    entry.th32ProcessID,
                    String::from_utf16_lossy(terminated(&entry.szExeFile)),
                ));
            }
            valid = Process32NextW(snapshot, &raw mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    list
}
