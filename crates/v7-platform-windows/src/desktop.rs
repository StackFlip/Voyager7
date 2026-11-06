//! Optional desktop diagnostics and dynamically resolved compositor policy.
use core::ptr;
use windows_sys::{
    Win32::{
        Foundation::FreeLibrary,
        System::LibraryLoader::{GetProcAddress, LoadLibraryW},
    },
    core::w,
};
/// Failure retains synchronized presentation; no optional DLL enters the import table.
#[must_use]
pub fn composition_enabled() -> bool {
    // SAFETY: The library remains loaded while the resolved system ABI function runs.
    unsafe {
        let library = LoadLibraryW(w!("dwmapi.dll"));
        if library.is_null() {
            return true;
        }
        let mut enabled = 1;
        if let Some(address) = GetProcAddress(library, c"DwmIsCompositionEnabled".as_ptr().cast()) {
            let query: unsafe extern "system" fn(*mut i32) -> i32 = core::mem::transmute(address);
            if query(&raw mut enabled) < 0 {
                enabled = 1;
            }
        }
        FreeLibrary(library);
        enabled != 0
    }
}
/// Whole process kernel + user time, in 100 ns units.
#[must_use]
pub fn cpu_time() -> u64 {
    use windows_sys::Win32::{
        Foundation::FILETIME,
        System::Threading::{GetCurrentProcess, GetProcessTimes},
    };
    let mut creation = FILETIME::default();
    let mut exit = FILETIME::default();
    let mut kernel = FILETIME::default();
    let mut user = FILETIME::default();
    // SAFETY: All four output FILETIMEs are initialized, writable storage.
    unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &raw mut creation,
            &raw mut exit,
            &raw mut kernel,
            &raw mut user,
        );
    }
    let value =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    value(kernel) + value(user)
}
/// Snapshot fixed-width counters without allocating in the diagnostic event path.
/// # Errors
/// Returns a Win32 file error.
pub fn snapshot(path: &[u16], counters: &[u64]) -> Result<(), u32> {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{
            CREATE_ALWAYS, CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, WriteFile,
        },
    };
    // SAFETY: Path is terminated by the initialization caller; counters cover all bytes written.
    unsafe {
        let file = CreateFileW(
            path.as_ptr(),
            GENERIC_WRITE,
            FILE_SHARE_READ,
            ptr::null(),
            CREATE_ALWAYS,
            FILE_ATTRIBUTE_NORMAL,
            ptr::null_mut(),
        );
        if file == INVALID_HANDLE_VALUE {
            return Err(1);
        }
        let mut written = 0;
        let size = u32::try_from(core::mem::size_of_val(counters)).map_err(|_| 1_u32)?;
        let result = WriteFile(
            file,
            counters.as_ptr().cast(),
            size,
            &raw mut written,
            ptr::null_mut(),
        );
        CloseHandle(file);
        if result == 0 || written != size {
            return Err(2);
        }
    }
    Ok(())
}
