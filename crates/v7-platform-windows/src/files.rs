use alloc::{vec, vec::Vec};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, GetLastError, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        CREATE_ALWAYS, CREATE_NEW, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ,
        GetFileSizeEx, OPEN_EXISTING, ReadFile, WriteFile,
    },
};
const FILE_BYTES_MAX: usize = 16 * 1024 * 1024;
#[derive(Debug)]
struct File(windows_sys::Win32::Foundation::HANDLE);
impl Drop for File {
    fn drop(&mut self) {
        // SAFETY: This wrapper owns the live file handle.
        unsafe {
            CloseHandle(self.0);
        }
    }
}
fn open(path: &str, write: bool) -> Result<File, u32> {
    open_with(
        path,
        write,
        if write { CREATE_ALWAYS } else { OPEN_EXISTING },
    )
}
fn open_with(
    path: &str,
    write: bool,
    disposition: windows_sys::Win32::Storage::FileSystem::FILE_CREATION_DISPOSITION,
) -> Result<File, u32> {
    if path.contains('\0') {
        return Err(1);
    }
    let name: Vec<u16> = path.encode_utf16().chain(core::iter::once(0)).collect();
    // SAFETY: The UTF-16 name is terminated and security/template arguments are optional.
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            if write { GENERIC_WRITE } else { GENERIC_READ },
            FILE_SHARE_READ,
            core::ptr::null(),
            disposition,
            FILE_ATTRIBUTE_NORMAL,
            core::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        // SAFETY: GetLastError reads the failure status from this thread.
        return Err(unsafe { GetLastError() });
    }
    Ok(File(handle))
}
/// # Errors
/// Returns an error for I/O failure or a file over the 16 MiB replay limit.
pub fn read_file(path: &str) -> Result<Vec<u8>, u32> {
    let file = open(path, false)?;
    let mut size = 0_i64;
    // SAFETY: Handle is live and output points to i64.
    if unsafe { GetFileSizeEx(file.0, &raw mut size) } == 0 {
        return Err(1);
    }
    let size = usize::try_from(size).map_err(|_| 1_u32)?;
    if size > FILE_BYTES_MAX {
        return Err(1);
    }
    let mut bytes = vec![0; size];
    let mut read = 0;
    // SAFETY: Buffer covers the bounded request; synchronous I/O uses no OVERLAPPED.
    if unsafe {
        ReadFile(
            file.0,
            bytes.as_mut_ptr(),
            u32::try_from(size).map_err(|_| 1_u32)?,
            &raw mut read,
            core::ptr::null_mut(),
        )
    } == 0
        || read as usize != size
    {
        return Err(1);
    }
    Ok(bytes)
}
/// # Errors
/// Returns an error for I/O failure or output exceeding the replay limit.
pub fn write_file(path: &str, bytes: &[u8]) -> Result<(), u32> {
    write_with(path, bytes, CREATE_ALWAYS)
}
/// Delete a file; a missing one is not an error.
/// # Errors
/// Returns the Win32 error for any other failure.
pub fn delete_file(path: &str) -> Result<(), u32> {
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    // SAFETY: The path is NUL-terminated and outlives the call.
    unsafe {
        if windows_sys::Win32::Storage::FileSystem::DeleteFileW(wide.as_ptr()) == 0 {
            let error = GetLastError();
            if error != 2 && error != 3 {
                return Err(error);
            }
        }
    }
    Ok(())
}
/// Write a new file; an existing file is left as it is (error 80,
/// `ERROR_FILE_EXISTS`).
/// # Errors
/// Returns an error when the file exists, for I/O failure or output over the limit.
pub fn create_file(path: &str, bytes: &[u8]) -> Result<(), u32> {
    write_with(path, bytes, CREATE_NEW)
}
fn write_with(
    path: &str,
    bytes: &[u8],
    disposition: windows_sys::Win32::Storage::FileSystem::FILE_CREATION_DISPOSITION,
) -> Result<(), u32> {
    if bytes.len() > FILE_BYTES_MAX {
        return Err(1);
    }
    let file = open_with(path, true, disposition)?;
    let mut written = 0;
    // SAFETY: Input covers the bounded request and remains live for synchronous I/O.
    if unsafe {
        WriteFile(
            file.0,
            bytes.as_ptr(),
            u32::try_from(bytes.len()).map_err(|_| 1_u32)?,
            &raw mut written,
            core::ptr::null_mut(),
        )
    } == 0
        || written as usize != bytes.len()
    {
        return Err(1);
    }
    Ok(())
}

/// Opt-in synchronous byte trace for desktop acceptance diagnostics.
#[derive(Debug)]
pub struct Trace {
    file: File,
    remaining: usize,
}
impl Trace {
    /// Open the file named by an optional diagnostic argument.
    /// # Errors
    /// Returns a file creation failure.
    pub fn argument(flag: &str) -> Result<Option<Self>, u32> {
        let args = crate::arguments();
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .map(|path| {
                open(path, true).map(|file| Self {
                    file,
                    remaining: FILE_BYTES_MAX,
                })
            })
            .transpose()
    }
    /// Record at most 16 MiB; never allocates during input handling.
    /// # Errors
    /// Returns I/O failure or the trace capacity limit.
    pub fn record(&mut self, bytes: &[u8]) -> Result<(), u32> {
        if bytes.len() > self.remaining {
            return Err(122);
        }
        let mut count = 0;
        // SAFETY: Owned file and borrowed bytes stay live through synchronous WriteFile.
        if unsafe {
            WriteFile(
                self.file.0,
                bytes.as_ptr(),
                u32::try_from(bytes.len()).map_err(|_| 122_u32)?,
                &raw mut count,
                core::ptr::null_mut(),
            )
        } == 0
        {
            return Err(5);
        }
        if count as usize != bytes.len() {
            return Err(29);
        }
        self.remaining -= bytes.len();
        Ok(())
    }
}

/// Write a private temporary file, flush it, then atomically replace the target.
pub(crate) fn replace_config(path: &str, bytes: &[u8]) -> Result<(), u32> {
    use windows_sys::Win32::{
        Storage::FileSystem::{
            CREATE_NEW, DeleteFileW, FlushFileBuffers, MOVEFILE_REPLACE_EXISTING,
            MOVEFILE_WRITE_THROUGH, MoveFileExW,
        },
        System::Threading::GetCurrentProcessId,
    };
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    // SAFETY: Temporary file is exclusively created; handles and strings remain
    // valid through synchronous I/O. Rename is on the same filesystem.
    unsafe {
        let temp = wide(&alloc::format!("{path}.{}.tmp", GetCurrentProcessId()));
        let name = wide(path);
        let handle = CreateFileW(
            temp.as_ptr(),
            GENERIC_WRITE,
            0,
            core::ptr::null(),
            CREATE_NEW,
            FILE_ATTRIBUTE_NORMAL,
            core::ptr::null_mut(),
        );
        if handle == INVALID_HANDLE_VALUE {
            return Err(GetLastError());
        }
        let file = File(handle);
        let mut written = 0;
        let count = u32::try_from(bytes.len()).map_err(|_| 87_u32)?;
        let success = WriteFile(
            file.0,
            bytes.as_ptr(),
            count,
            &raw mut written,
            core::ptr::null_mut(),
        ) != 0
            && written == count
            && FlushFileBuffers(file.0) != 0;
        let error = GetLastError();
        drop(file);
        if !success {
            DeleteFileW(temp.as_ptr());
            return Err(error);
        }
        if MoveFileExW(
            temp.as_ptr(),
            name.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        ) == 0
        {
            let error = GetLastError();
            DeleteFileW(temp.as_ptr());
            return Err(error);
        }
        Ok(())
    }
}

/// Replace `path` atomically with `bytes`, creating its folders first.
/// # Errors
/// Returns the Windows error.
pub fn replace_file(path: &str, bytes: &[u8]) -> Result<(), u32> {
    if let Some((folder, _)) = path.rsplit_once('\\') {
        create_directory(folder)?;
    }
    replace_config(path, bytes)
}

/// Create a folder and any missing parents; existing ones are fine.
/// # Errors
/// Returns the Windows error for the folder itself.
pub fn create_directory(path: &str) -> Result<(), u32> {
    // Parents first, each tried once: a drive root or share fails harmlessly.
    for (end, _) in path.match_indices('\\') {
        if let Some(parent) = path.get(..end)
            && !parent.is_empty()
            && !parent.ends_with(':')
            && !parent.ends_with('\\')
        {
            let _ = create_one(parent);
        }
    }
    create_one(path)
}

fn create_one(path: &str) -> Result<(), u32> {
    let name: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    // SAFETY: The terminated name lives through the call; no security attributes.
    unsafe {
        if windows_sys::Win32::Storage::FileSystem::CreateDirectoryW(
            name.as_ptr(),
            core::ptr::null(),
        ) == 0
        {
            let error = GetLastError();
            // ERROR_ALREADY_EXISTS
            if error != 183 {
                return Err(error);
            }
        }
    }
    Ok(())
}

/// Delete a file; a missing one is fine.
/// # Errors
/// Returns the Windows error.
pub fn delete_file(path: &str) -> Result<(), u32> {
    let name: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    // SAFETY: The terminated name lives through the call.
    unsafe {
        if windows_sys::Win32::Storage::FileSystem::DeleteFileW(name.as_ptr()) == 0 {
            let error = GetLastError();
            // ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND
            if error != 2 && error != 3 {
                return Err(error);
            }
        }
    }
    Ok(())
}
