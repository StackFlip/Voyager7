//! Resolve security helpers from the system directory, independent of child CWD.
use windows_sys::Win32::{
    Foundation::{GetLastError, HMODULE},
    System::{LibraryLoader::LoadLibraryW, SystemInformation::GetSystemDirectoryW},
};

pub fn load(name: &str) -> Result<HMODULE, u32> {
    let mut path = [0u16; 320];
    // SAFETY: The buffer is writable for its declared capacity.
    let length = unsafe { GetSystemDirectoryW(path.as_mut_ptr(), 320) } as usize;
    if length == 0 || length >= path.len() {
        return Err(last_error());
    }
    *path.get_mut(length).ok_or(122u32)? = u16::from(b'\\');
    let mut end = length + 1;
    for unit in name.encode_utf16() {
        *path.get_mut(end).ok_or(122u32)? = unit;
        end += 1;
    }
    *path.get_mut(end).ok_or(122u32)? = 0;
    // SAFETY: Full system path is live, bounded and NUL terminated.
    let module = unsafe { LoadLibraryW(path.as_ptr()) };
    if module.is_null() {
        return Err(last_error());
    }
    Ok(module)
}
fn last_error() -> u32 {
    // SAFETY: LastError is thread-local and always readable.
    unsafe { GetLastError() }
}
