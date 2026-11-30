//! This session's processes, for `confirm-close-surface`'s process-tree
//! fallback (`v7_core::confirm_close::busy_process`).
use alloc::{string::String, vec::Vec};
use core::mem::{size_of, zeroed};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};

/// (id, parent id, file name) of every process, at most
/// `v7_core::confirm_close::PROCESSES_MAX`.
#[must_use]
pub fn snapshot() -> Vec<(u32, u32, String)> {
    let mut list = Vec::new();
    // SAFETY: A process snapshot, closed here; the entry is sized.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return list;
        }
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0);
        let mut valid = Process32FirstW(snapshot, &raw mut entry) != 0;
        while valid && list.len() < v7_core::confirm_close::PROCESSES_MAX {
            let name = &entry.szExeFile;
            let length = name.iter().position(|c| *c == 0).unwrap_or(name.len());
            list.push((
                entry.th32ProcessID,
                entry.th32ParentProcessID,
                String::from_utf16_lossy(name.get(..length).unwrap_or_default()),
            ));
            valid = Process32NextW(snapshot, &raw mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    list
}
