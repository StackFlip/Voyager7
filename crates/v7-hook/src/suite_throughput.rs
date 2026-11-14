//! S8b-matched bulk workload setup and dedicated-conhost CPU sampling.
use super::{Child, Initialization, Report, append, last_error, process_cpu, wide};
use core::{
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{CREATE_ALWAYS, CreateDirectoryW, CreateFileW, WriteFile},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        Threading::{OpenProcess, Sleep},
    },
};

pub(super) struct Host(HANDLE);
impl Host {
    pub fn handle(&self) -> HANDLE {
        self.0
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub(super) fn hosts() -> Result<[u32; 128], u32> {
    let mut result = [0; 128];
    let mut count = 0;
    // SAFETY: Snapshot entries have their documented size; traversal is bounded to 4096 processes.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(last_error());
        }
        let owned = Host(snapshot);
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = u32::try_from(size_of::<PROCESSENTRY32W>()).unwrap_or(0);
        let mut valid = Process32FirstW(owned.0, &raw mut entry) != 0;
        for _ in 0..4096 {
            if !valid {
                break;
            }
            if entry
                .szExeFile
                .iter()
                .take(12)
                .copied()
                .eq("conhost.exe\0".encode_utf16())
            {
                *result.get_mut(count).ok_or(2200_u32)? = entry.th32ProcessID;
                count += 1;
            }
            valid = Process32NextW(owned.0, &raw mut entry) != 0;
        }
        if valid {
            return Err(2201);
        }
    }
    Ok(result)
}
pub(super) fn dedicated(previous: &[u32]) -> Result<Host, u32> {
    // SAFETY: Allow conhost creation to settle, matching the S8b setup pause.
    unsafe {
        Sleep(100);
    }
    let current = hosts()?;
    let mut candidates = current
        .iter()
        .copied()
        .filter(|pid| *pid != 0 && !previous.contains(pid));
    let pid = candidates.next().ok_or(2202_u32)?;
    if candidates.next().is_some() {
        return Err(2203);
    }
    // SAFETY: Only query process times; the host is never terminated or otherwise modified.
    let handle = unsafe { OpenProcess(0x1000, 0, pid) };
    if handle.is_null() {
        return Err(last_error());
    }
    Ok(Host(handle))
}
struct File(HANDLE);
impl File {
    fn create(path: &[u16]) -> Result<Self, u32> {
        // SAFETY: Callers supply bounded terminated own-directory paths.
        let file = unsafe {
            CreateFileW(
                path.as_ptr(),
                0x4000_0000,
                0,
                null(),
                CREATE_ALWAYS,
                0,
                null_mut(),
            )
        };
        if file == INVALID_HANDLE_VALUE {
            Err(last_error())
        } else {
            Ok(Self(file))
        }
    }
    fn write(&self, bytes: &[u8]) -> Result<(), u32> {
        let mut written = 0;
        // SAFETY: Synchronous write uses exactly the initialized source range.
        let result = unsafe {
            WriteFile(
                self.0,
                bytes.as_ptr(),
                u32::try_from(bytes.len()).unwrap_or(0),
                &raw mut written,
                null_mut(),
            )
        };
        if result == 0 || written as usize != bytes.len() {
            return Err(2204);
        }
        Ok(())
    }
}
impl Drop for File {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn directory(path: &[u16]) -> Result<(), u32> {
    // SAFETY: All paths are in C:\v7\b8\h8; an already-existing directory is normal for a retry.
    if unsafe { CreateDirectoryW(path.as_ptr(), null()) } == 0 && last_error() != 183 {
        return Err(last_error());
    }
    Ok(())
}
fn tree_path(directory: Option<u32>, file: Option<u32>) -> Result<[u16; 128], u32> {
    let mut bytes = [0; 128];
    let mut length = 0;
    append(&mut bytes, &mut length, b"C:\\v7\\b8\\h8\\tree")?;
    if let Some(index) = directory {
        append(&mut bytes, &mut length, b"\\d")?;
        decimal(&mut bytes, &mut length, index)?;
    }
    if let Some(index) = file {
        append(&mut bytes, &mut length, b"\\f")?;
        decimal(&mut bytes, &mut length, index)?;
        append(&mut bytes, &mut length, b".txt")?;
    }
    let path = core::str::from_utf8(bytes.get(..length).ok_or(2205_u32)?).map_err(|_| 2206_u32)?;
    Ok(wide::<128>(path)?.0)
}
fn decimal(bytes: &mut [u8], length: &mut usize, value: u32) -> Result<(), u32> {
    if value >= 100 {
        return Err(2207);
    }
    if value >= 10 {
        append(
            bytes,
            length,
            &[b'0' + u8::try_from(value / 10).unwrap_or(0)],
        )?;
    }
    append(
        bytes,
        length,
        &[b'0' + u8::try_from(value % 10).unwrap_or(0)],
    )
}
fn prepare() -> Result<(), u32> {
    let path = wide::<128>("C:\\v7\\b8\\h8\\text25.txt")?.0;
    let file = File::create(&path)?;
    let mut line = [b'x'; 1000];
    line.get_mut(998..)
        .ok_or(2208_u32)?
        .copy_from_slice(b"\r\n");
    for _ in 0..2500 {
        file.write(&line)?;
    }
    directory(&tree_path(None, None)?)?;
    for group in 0..100 {
        directory(&tree_path(Some(group), None)?)?;
        for entry in 0..100 {
            File::create(&tree_path(Some(group), Some(entry))?)?.write(b"s7")?;
        }
    }
    Ok(())
}
pub(super) fn run(
    report: &Report,
    configuration: &Initialization,
    host: HANDLE,
) -> Result<(), u32> {
    prepare()?;
    for block in 0..21 {
        for (metric, command, bytes) in [
            (
                "type",
                "C:\\Windows\\System32\\cmd.exe /d /c type C:\\v7\\b8\\h8\\text25.txt",
                2_500_000,
            ),
            (
                "dir",
                "C:\\Windows\\System32\\cmd.exe /d /c dir /s C:\\v7\\b8\\h8\\tree",
                0,
            ),
            ("lines", "C:\\v7\\b8\\h8\\h8-workload.exe lines", 750_000),
        ] {
            for order in 0..2 {
                let hooked = (order + block) % 2 == 1;
                let before = process_cpu(host)?;
                let child =
                    Child::execute(command, if hooked { Some(configuration) } else { None })?;
                let cpu = process_cpu(host)?.saturating_sub(before);
                report.row(
                    metric,
                    if hooked { "ring" } else { "off" },
                    block,
                    &[child.elapsed_ns, child.cpu_100ns, cpu, bytes],
                )?;
                // Drain pause is outside elapsed and CPU windows, as in S8b.
                unsafe {
                    Sleep(30);
                }
            }
        }
    }
    Ok(())
}
