use alloc::{vec, vec::Vec};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, GetLastError, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        CREATE_ALWAYS, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, GetFileSizeEx,
        OPEN_EXISTING, ReadFile, WriteFile,
    },
};
const FILE_BYTES_MAX: usize = 16 * 1024 * 1024;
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
            if write { CREATE_ALWAYS } else { OPEN_EXISTING },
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
    if bytes.len() > FILE_BYTES_MAX {
        return Err(1);
    }
    let file = open(path, true)?;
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
