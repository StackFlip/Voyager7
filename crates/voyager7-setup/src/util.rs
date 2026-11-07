use alloc::{string::String, vec, vec::Vec};
use windows_sys::Win32::{
    System::{Environment::GetEnvironmentVariableW, LibraryLoader::GetModuleFileNameW},
    UI::{
        Shell::{SHCreateDirectoryExW, ShellExecuteW},
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
};
pub fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(Some(0)).collect()
}
pub fn own_path() -> String {
    let mut buffer = vec![0; 32768];
    // SAFETY: Buffer has the supplied capacity; null module selects this image.
    let count = unsafe { GetModuleFileNameW(core::ptr::null_mut(), buffer.as_mut_ptr(), 32768) };
    String::from_utf16_lossy(buffer.get(..count as usize).unwrap_or(&[]))
}
pub fn env(name: &str) -> String {
    let mut buffer = vec![0; 32768];
    // SAFETY: Name is terminated and buffer covers the stated capacity.
    let count = unsafe { GetEnvironmentVariableW(wide(name).as_ptr(), buffer.as_mut_ptr(), 32768) };
    String::from_utf16_lossy(buffer.get(..count as usize).unwrap_or(&[]))
}
pub fn mkdir(path: &str) -> Result<(), u32> {
    // SAFETY: Terminated path, optional owner and security descriptor are null.
    match unsafe {
        SHCreateDirectoryExW(
            core::ptr::null_mut(),
            wide(path).as_ptr(),
            core::ptr::null(),
        )
    } {
        0 | 183 => Ok(()),
        code => Err(code.cast_unsigned()),
    }
}
pub fn launch(path: &str) {
    // SAFETY: ShellExecute borrows the terminated path for this call.
    unsafe {
        ShellExecuteW(
            core::ptr::null_mut(),
            core::ptr::null(),
            wide(path).as_ptr(),
            core::ptr::null(),
            core::ptr::null(),
            SW_SHOWNORMAL,
        );
    }
}
pub fn delete(path: &str) {
    // SAFETY: The path is a terminated string.
    unsafe {
        windows_sys::Win32::Storage::FileSystem::DeleteFileW(wide(path).as_ptr());
    }
}

pub fn modern_console() -> bool {
    #[repr(C)]
    struct Version {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        service: [u16; 128],
    }
    // SAFETY: RtlGetVersion is available on all supported systems and fills the
    // documented OSVERSIONINFOW layout; ntdll is process-owned.
    unsafe {
        let module = windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(
            windows_sys::core::w!("ntdll.dll"),
        );
        let Some(address) = windows_sys::Win32::System::LibraryLoader::GetProcAddress(
            module,
            c"RtlGetVersion".as_ptr().cast(),
        ) else {
            return false;
        };
        let query: unsafe extern "system" fn(*mut Version) -> i32 = core::mem::transmute(address);
        let mut version = Version {
            size: 284,
            major: 0,
            minor: 0,
            build: 0,
            platform: 0,
            service: [0; 128],
        };
        query(&raw mut version) >= 0 && version.build >= 17763
    }
}
