//! Read-only facts about this Windows for `voyager7 +version`: registry
//! values, the real version, the desktop's look and scale. No process spawns,
//! no writes, no user names (callers pass paths through
//! `v7_core::version_report::private_path`).
use alloc::{string::String, vec, vec::Vec};
use core::ptr;
use windows_sys::{
    Win32::{
        Foundation::FreeLibrary,
        System::{
            LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW},
            Registry::{
                HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_NOEXPAND, RRF_RT_REG_DWORD,
                RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegGetValueW,
            },
        },
    },
    core::w,
};

/// Which registry hive to read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Hive {
    User,
    Machine,
}
const fn root(hive: Hive) -> HKEY {
    match hive {
        Hive::User => HKEY_CURRENT_USER,
        Hive::Machine => HKEY_LOCAL_MACHINE,
    }
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// A string value (`REG_SZ`, or `REG_EXPAND_SZ` unexpanded); `None` when absent.
#[must_use]
pub fn string(hive: Hive, key: &str, name: &str) -> Option<String> {
    let mut data = vec![0_u16; 1024];
    let mut size = 2048_u32;
    // SAFETY: Terminated strings; the buffer is writable for `size` bytes.
    let status = unsafe {
        RegGetValueW(
            root(hive),
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND,
            ptr::null_mut(),
            data.as_mut_ptr().cast(),
            &raw mut size,
        )
    };
    (status == 0).then(|| {
        let units = data.get(..size as usize / 2).unwrap_or_default();
        let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
        String::from_utf16_lossy(units.get(..end).unwrap_or_default())
    })
}
/// A `REG_DWORD` value; `None` when absent.
#[must_use]
pub fn dword(hive: Hive, key: &str, name: &str) -> Option<u32> {
    let mut value = 0_u32;
    let mut size = 4_u32;
    // SAFETY: Terminated strings; four writable bytes.
    let status = unsafe {
        RegGetValueW(
            root(hive),
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            (&raw mut value).cast(),
            &raw mut size,
        )
    };
    (status == 0).then_some(value)
}
/// Whether a file or folder exists.
#[must_use]
pub fn exists(path: &str) -> bool {
    // SAFETY: Terminated path; attribute query only.
    unsafe {
        windows_sys::Win32::Storage::FileSystem::GetFileAttributesW(wide(path).as_ptr()) != u32::MAX
    }
}
/// `%SystemRoot%\System32` (the 64-bit one; this is a 64-bit process).
#[must_use]
pub fn system_directory() -> String {
    let mut buffer = [0_u16; 260];
    // SAFETY: The buffer is writable for its length.
    let n = unsafe {
        windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(buffer.as_mut_ptr(), 260)
    } as usize;
    String::from_utf16_lossy(buffer.get(..n).unwrap_or_default())
}

const CURRENT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

/// This Windows for `+version`: registry reads and a few cheap queries.
#[must_use]
pub fn windows() -> v7_core::version_report::Os {
    let read = |name| string(Hive::Machine, CURRENT, name).unwrap_or_default();
    let version = real_version();
    let release = [
        read("DisplayVersion"),
        read("ReleaseId"),
        read("CSDVersion"),
    ]
    .into_iter()
    .find(|s| !s.is_empty())
    .unwrap_or_default();
    let revision = dword(Hive::Machine, CURRENT, "UBR").or_else(|| {
        let kernel = alloc::format!("{}\\ntoskrnl.exe", system_directory());
        crate::file_version(&kernel)
            .rsplit('.')
            .next()
            .and_then(|r| r.parse().ok())
    });
    let process_dpi = u32::from(crate::dpi::system());
    v7_core::version_report::Os {
        product: read("ProductName"),
        release,
        edition: read("EditionID"),
        version,
        revision,
        architecture: architecture(),
        composition: crate::desktop::composition_enabled(),
        themed: theme_active(),
        high_contrast: crate::caption::high_contrast(),
        apps_dark: dword(
            Hive::User,
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "AppsUseLightTheme",
        )
        .map(|light| light == 0),
        dpi: dword(
            Hive::User,
            r"Control Panel\Desktop\WindowMetrics",
            "AppliedDPI",
        )
        .filter(|d| (48..=480).contains(d))
        .unwrap_or(process_dpi),
        process_dpi,
        awareness: crate::dpi::awareness(),
        monitors: crate::dpi::monitors().into_iter().map(u32::from).collect(),
    }
}
fn real_version() -> (u32, u32, u32) {
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
    // SAFETY: Resolve the stable ntdll ABI without adding a post-Win7 import;
    // the structure is sized before the call.
    unsafe {
        let module = GetModuleHandleW(w!("ntdll.dll"));
        let Some(address) = GetProcAddress(module, c"RtlGetVersion".as_ptr().cast()) else {
            return (0, 0, 0);
        };
        let query: unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32 =
            core::mem::transmute(address);
        let mut v = OSVERSIONINFOW {
            dwOSVersionInfoSize: u32::try_from(core::mem::size_of::<OSVERSIONINFOW>()).unwrap_or(0),
            ..core::mem::zeroed()
        };
        if query(&raw mut v) == 0 {
            (v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber)
        } else {
            (0, 0, 0)
        }
    }
}
fn architecture() -> &'static str {
    // SAFETY: IsWow64Process2 (Windows 10 1709+) is resolved dynamically and
    // called on this process's pseudo handle; GetNativeSystemInfo fills a struct.
    unsafe {
        let kernel = GetModuleHandleW(w!("kernel32.dll"));
        if let Some(address) = GetProcAddress(kernel, c"IsWow64Process2".as_ptr().cast()) {
            let query: unsafe extern "system" fn(
                *mut core::ffi::c_void,
                *mut u16,
                *mut u16,
            ) -> i32 = core::mem::transmute(address);
            let (mut process, mut native) = (0_u16, 0_u16);
            if query(
                windows_sys::Win32::System::Threading::GetCurrentProcess(),
                &raw mut process,
                &raw mut native,
            ) != 0
            {
                return match native {
                    0x8664 => "x64",
                    0xaa64 => "ARM64 (x64 emulation)",
                    _ => "unknown",
                };
            }
        }
        let mut info = core::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetNativeSystemInfo(&raw mut info);
        match info.Anonymous.Anonymous.wProcessorArchitecture {
            9 => "x64",
            12 => "ARM64 (x64 emulation)",
            _ => "unknown",
        }
    }
}
fn theme_active() -> bool {
    // SAFETY: uxtheme is loaded dynamically and stays loaded through the call.
    unsafe {
        let theme = LoadLibraryW(w!("uxtheme.dll"));
        if theme.is_null() {
            return false;
        }
        let active = GetProcAddress(theme, c"IsThemeActive".as_ptr().cast()).is_some_and(|a| {
            let query: unsafe extern "system" fn() -> i32 = core::mem::transmute(a);
            query() != 0
        });
        FreeLibrary(theme);
        active
    }
}
