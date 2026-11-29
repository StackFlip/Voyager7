//! Windows' own pickers for the Profiles page: Open (a program), Browse for
//! Folder (a starting directory) and Change Icon (an icon in a file). Each
//! system DLL is loaded when its picker is first used.
// Win32 structure sizes and buffer lengths use Win32 scalar types.
#![allow(clippy::cast_possible_truncation, clippy::cast_possible_wrap)]
use crate::look::wide;
use alloc::{string::String, vec};
use core::{ffi::c_void, ptr};
use windows_sys::Win32::{
    Foundation::HWND,
    System::LibraryLoader::{GetProcAddress, LoadLibraryW},
};

const PATH_MAX: usize = 1024;

fn text(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|c| *c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(buffer.get(..end).unwrap_or_default())
}

/// `OPENFILENAMEW`, which `windows-sys` declares under a feature this crate
/// does not enable.
#[repr(C)]
struct OpenFileName {
    size: u32,
    owner: HWND,
    instance: *mut c_void,
    filter: *const u16,
    custom_filter: *mut u16,
    custom_filter_max: u32,
    filter_index: u32,
    file: *mut u16,
    file_max: u32,
    file_title: *mut u16,
    file_title_max: u32,
    initial_directory: *const u16,
    title: *const u16,
    flags: u32,
    file_offset: u16,
    extension_offset: u16,
    default_extension: *const u16,
    data: isize,
    hook: usize,
    template: *const u16,
    reserved: *mut c_void,
    reserved_word: u32,
    flags_ex: u32,
}
#[cfg(target_pointer_width = "64")]
const _: () = assert!(core::mem::size_of::<OpenFileName>() == 152);

/// Windows' Open dialog for one existing file. `filter` is pairs of a
/// description and patterns, as `GetOpenFileNameW` takes them.
pub(crate) fn open(
    owner: HWND,
    title: &str,
    filter: &[(&str, &str)],
    start: &str,
) -> Option<String> {
    let mut filters: alloc::vec::Vec<u16> = alloc::vec::Vec::new();
    for (name, patterns) in filter {
        filters.extend(name.encode_utf16().chain(Some(0)));
        filters.extend(patterns.encode_utf16().chain(Some(0)));
    }
    filters.push(0);
    let mut file = vec![0_u16; PATH_MAX];
    for (slot, unit) in file.iter_mut().zip(start.encode_utf16().take(PATH_MAX - 1)) {
        *slot = unit;
    }
    let title = wide(title);
    let mut dialog = OpenFileName {
        size: core::mem::size_of::<OpenFileName>() as u32,
        owner,
        instance: ptr::null_mut(),
        filter: filters.as_ptr(),
        custom_filter: ptr::null_mut(),
        custom_filter_max: 0,
        filter_index: 1,
        file: file.as_mut_ptr(),
        file_max: PATH_MAX as u32,
        file_title: ptr::null_mut(),
        file_title_max: 0,
        initial_directory: ptr::null(),
        title: title.as_ptr(),
        // OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR
        flags: 0x1000 | 0x0800 | 0x0004 | 0x0008,
        file_offset: 0,
        extension_offset: 0,
        default_extension: ptr::null(),
        data: 0,
        hook: 0,
        template: ptr::null(),
        reserved: ptr::null_mut(),
        reserved_word: 0,
        flags_ex: 0,
    };
    // SAFETY: comdlg32 stays loaded; every buffer outlives the modal call;
    // the export has GetOpenFileNameW's signature.
    let chosen = unsafe {
        let dll = LoadLibraryW(windows_sys::core::w!("comdlg32.dll"));
        if dll.is_null() {
            return None;
        }
        let address = GetProcAddress(dll, c"GetOpenFileNameW".as_ptr().cast())?;
        let open: unsafe extern "system" fn(*mut OpenFileName) -> i32 =
            core::mem::transmute(address);
        open(&raw mut dialog) != 0
    };
    chosen.then(|| text(&file))
}

/// `BROWSEINFOW`.
#[repr(C)]
struct BrowseInfo {
    owner: HWND,
    root: *const c_void,
    display: *mut u16,
    title: *const u16,
    flags: u32,
    callback: usize,
    data: isize,
    image: i32,
}
/// Windows' Browse for Folder dialog.
pub(crate) fn folder(owner: HWND, title: &str) -> Option<String> {
    let mut display = vec![0_u16; 260];
    let title = wide(title);
    // SAFETY: shell32 and ole32 stay loaded; the structure and buffers
    // outlive the modal call; the exports have these signatures; the item
    // list is freed with CoTaskMemFree.
    unsafe {
        let ole = LoadLibraryW(windows_sys::core::w!("ole32.dll"));
        let shell = LoadLibraryW(windows_sys::core::w!("shell32.dll"));
        if ole.is_null() || shell.is_null() {
            return None;
        }
        let initialize: unsafe extern "system" fn(*const c_void, u32) -> i32 =
            core::mem::transmute(GetProcAddress(ole, c"CoInitializeEx".as_ptr().cast())?);
        let free: unsafe extern "system" fn(*mut c_void) =
            core::mem::transmute(GetProcAddress(ole, c"CoTaskMemFree".as_ptr().cast())?);
        let browse: unsafe extern "system" fn(*const BrowseInfo) -> *mut c_void =
            core::mem::transmute(GetProcAddress(
                shell,
                c"SHBrowseForFolderW".as_ptr().cast(),
            )?);
        let path: unsafe extern "system" fn(*const c_void, *mut u16) -> i32 = core::mem::transmute(
            GetProcAddress(shell, c"SHGetPathFromIDListW".as_ptr().cast())?,
        );
        // The resizable dialog needs an apartment; without one, the old one.
        let apartment = initialize(ptr::null(), 0x2) >= 0;
        // BIF_RETURNONLYFSDIRS, then BIF_NEWDIALOGSTYLE.
        let flags = 0x0001 | if apartment { 0x0040 } else { 0 };
        let info = BrowseInfo {
            owner,
            root: ptr::null(),
            display: display.as_mut_ptr(),
            title: title.as_ptr(),
            flags,
            callback: 0,
            data: 0,
            image: 0,
        };
        let list = browse(&raw const info);
        if list.is_null() {
            return None;
        }
        let mut chosen = vec![0_u16; 1024];
        let found = path(list, chosen.as_mut_ptr()) != 0;
        free(list);
        found.then(|| text(&chosen))
    }
}

/// Windows' Change Icon dialog over `path` at `index`: the chosen file and
/// icon index.
pub(crate) fn icon(owner: HWND, path: &str, index: i32) -> Option<(String, i32)> {
    let mut file = vec![0_u16; 260];
    for (slot, unit) in file.iter_mut().zip(path.encode_utf16().take(259)) {
        *slot = unit;
    }
    let mut index = index;
    // SAFETY: shell32 stays loaded; the buffer holds 260 units as told;
    // the export (by name since Vista, ordinal 62 before) has PickIconDlg's
    // signature.
    unsafe {
        let shell = LoadLibraryW(windows_sys::core::w!("shell32.dll"));
        if shell.is_null() {
            return None;
        }
        let address = GetProcAddress(shell, c"PickIconDlg".as_ptr().cast())
            .or_else(|| GetProcAddress(shell, ptr::without_provenance(62)))?;
        let pick: unsafe extern "system" fn(HWND, *mut u16, u32, *mut i32) -> i32 =
            core::mem::transmute(address);
        (pick(owner, file.as_mut_ptr(), 260, &raw mut index) != 0).then(|| (text(&file), index))
    }
}
