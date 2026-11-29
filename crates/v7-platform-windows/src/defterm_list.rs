//! The Settings "Default terminal" drop-down, drawn like Windows Terminal's
//! own list (owner request 2026-11-29): each terminal with its icon, its
//! name, and its publisher and version on a second line, read from the
//! program itself (`conhost.exe`'s version resource, Windows Terminal's
//! package); Voyager7 shows its own icon and version. "Let Windows decide"
//! is a plain line.
// Native HWND dimensions, pixel geometry and packed colours use Win32
// scalar types.
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]
use crate::look::{self, Look};
use alloc::{format, string::String, vec, vec::Vec};
use core::{ffi::c_void, ptr};
use v7_core::default_terminal::Choice;
use windows_sys::Win32::{
    Foundation::{COLORREF, RECT},
    Graphics::Gdi::{COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, DT_BOTTOM, DT_TOP},
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_COMBOBOXEDIT, ODS_SELECTED},
        WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON},
    },
};

/// What an entry shows besides its name.
#[derive(Debug)]
pub(crate) struct Info {
    pub choice: Choice,
    pub publisher: String,
    pub version: String,
    pub icon: HICON,
}
impl Drop for Info {
    fn drop(&mut self) {
        if !self.icon.is_null() {
            // SAFETY: The icon was created for this entry and is drawn no more.
            unsafe {
                DestroyIcon(self.icon);
            }
        }
    }
}
/// The icons' size: two lines of text.
pub(crate) fn icon_size(look: &Look) -> i32 {
    (look.unit.1 * 2).min(crate::app_ui::px(32))
}
/// Read an entry's icon, publisher and version once.
pub(crate) fn info(look: &Look, choice: Choice) -> Info {
    let size = icon_size(look);
    let (publisher, version, icon) = match choice {
        Choice::Voyager7 => (
            String::from("MrPancakes39"),
            String::from(env!("CARGO_PKG_VERSION")),
            look::app_icon(size),
        ),
        Choice::Conhost | Choice::WindowsTerminal => match crate::defterm::program(choice) {
            Some(path) => {
                let (publisher, file_version) = version_info(&path);
                let version = crate::defterm::package_version(choice).unwrap_or(file_version);
                (publisher, version, crate::profiles::extract(&path, 0, size))
            }
            None => (String::new(), String::new(), ptr::null_mut()),
        },
        Choice::Windows | Choice::Other => (String::new(), String::new(), ptr::null_mut()),
    };
    Info {
        choice,
        publisher,
        version,
        icon,
    }
}
/// The second line: publisher and version.
fn details(info: &Info) -> String {
    match (info.publisher.is_empty(), info.version.is_empty()) {
        (false, false) => format!("{}  ·  {}", info.publisher, info.version),
        (false, true) => info.publisher.clone(),
        (true, false) => info.version.clone(),
        (true, true) => String::new(),
    }
}
/// The widest entry, for the open list's width.
pub(crate) fn width(look: &Look, label: &str, info: Option<&Info>) -> i32 {
    let text =
        Look::width(look.body, label).max(info.map_or(0, |i| Look::width(look.body, &details(i))));
    icon_size(look) + look.x(12) + text
}

/// `CompanyName` and the file version of a program's version resource
/// (version.dll, loaded when used).
#[allow(clippy::too_many_lines)] // One resource walk.
fn version_info(path: &str) -> (String, String) {
    type Size = unsafe extern "system" fn(*const u16, *mut u32) -> u32;
    type Get = unsafe extern "system" fn(*const u16, u32, u32, *mut c_void) -> i32;
    type Query =
        unsafe extern "system" fn(*const c_void, *const u16, *mut *mut c_void, *mut u32) -> i32;
    // SAFETY: The exports have these signatures; every buffer outlives the
    // synchronous calls and the queried pointers point into `data`.
    unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let dll = LoadLibraryW(windows_sys::core::w!("version.dll"));
        if dll.is_null() {
            return (String::new(), String::new());
        }
        let (Some(size), Some(get), Some(query)) = (
            GetProcAddress(dll, c"GetFileVersionInfoSizeW".as_ptr().cast()),
            GetProcAddress(dll, c"GetFileVersionInfoW".as_ptr().cast()),
            GetProcAddress(dll, c"VerQueryValueW".as_ptr().cast()),
        ) else {
            return (String::new(), String::new());
        };
        let size = core::mem::transmute::<unsafe extern "system" fn() -> isize, Size>(size);
        let get = core::mem::transmute::<unsafe extern "system" fn() -> isize, Get>(get);
        let query = core::mem::transmute::<unsafe extern "system" fn() -> isize, Query>(query);
        let file = look::wide(path);
        let mut ignored = 0;
        let length = size(file.as_ptr(), &raw mut ignored);
        if length == 0 || length > 1 << 20 {
            return (String::new(), String::new());
        }
        let mut data = vec![0_u8; length as usize];
        if get(file.as_ptr(), 0, length, data.as_mut_ptr().cast()) == 0 {
            return (String::new(), String::new());
        }
        let mut version = String::new();
        let mut value: *mut c_void = ptr::null_mut();
        let mut bytes = 0_u32;
        if query(
            data.as_ptr().cast(),
            look::wide("\\").as_ptr(),
            &raw mut value,
            &raw mut bytes,
        ) != 0
            && bytes >= 16
        {
            // VS_FIXEDFILEINFO: dwFileVersionMS and LS after two DWORDs.
            let fixed = value.cast::<u32>();
            let (high, low) = (fixed.add(2).read_unaligned(), fixed.add(3).read_unaligned());
            version = format!(
                "{}.{}.{}.{}",
                high >> 16,
                high & 0xffff,
                low >> 16,
                low & 0xffff
            );
        }
        let mut publisher = String::new();
        if query(
            data.as_ptr().cast(),
            look::wide("\\VarFileInfo\\Translation").as_ptr(),
            &raw mut value,
            &raw mut bytes,
        ) != 0
            && bytes >= 4
        {
            let pair = value.cast::<u16>();
            let (language, page) = (pair.read_unaligned(), pair.add(1).read_unaligned());
            let mut read = |field: &str| {
                let name = format!("\\StringFileInfo\\{language:04x}{page:04x}\\{field}");
                if query(
                    data.as_ptr().cast(),
                    look::wide(&name).as_ptr(),
                    &raw mut value,
                    &raw mut bytes,
                ) != 0
                    && bytes > 0
                {
                    let text = core::slice::from_raw_parts(value.cast::<u16>(), bytes as usize);
                    let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
                    return String::from_utf16_lossy(text.get(..end).unwrap_or_default());
                }
                String::new()
            };
            publisher = read("CompanyName");
            // The fixed version of a system file says 6.2 to programs not
            // declared for Windows 10; its version text does not.
            // Its build and revision are right: keep those.
            let text = read("FileVersion");
            let words: Vec<&str> = text
                .split_whitespace()
                .next()
                .unwrap_or("")
                .split('.')
                .collect();
            let fixed: Vec<&str> = version.split('.').collect();
            if let ([major, minor, ..], [_, _, build, revision]) =
                (words.as_slice(), fixed.as_slice())
            {
                version = format!("{major}.{minor}.{build}.{revision}");
            }
        }
        (publisher, version)
    }
}

/// `WM_DRAWITEM` for the drop-down: the closed box shows the icon and name;
/// each row of the open list adds the publisher and version below.
pub(crate) fn draw(look: &Look, item: &DRAWITEMSTRUCT, label: &str, info: Option<&Info>) {
    let p = crate::theme::palette();
    let field = item.itemState & ODS_COMBOBOXEDIT != 0;
    let selected = item.itemState & ODS_SELECTED != 0;
    let dark = crate::theme::dark();
    let (back, ink, gray): (COLORREF, COLORREF, COLORREF) = match (selected, dark) {
        (true, true) => (p.selection, p.text, p.muted),
        (true, false) => {
            let text = look::system(COLOR_HIGHLIGHTTEXT);
            (look::system(COLOR_HIGHLIGHT), text, text)
        }
        (false, true) => (p.input, p.text, p.muted),
        (false, false) => (
            look::system(COLOR_WINDOW),
            look::ink(false),
            look::ink(true),
        ),
    };
    let r = item.rcItem;
    look::fill(item.hDC, &r, back);
    let pad = look.x(3);
    let size = if field {
        (r.bottom - r.top - 2).min(crate::app_ui::px(16))
    } else {
        icon_size(look)
    };
    let icon = info.map_or(ptr::null_mut(), |i| i.icon);
    if !icon.is_null() {
        let top = i32::midpoint(r.top, r.bottom) - size / 2;
        // SAFETY: The icon belongs to this entry; the DC is the caller's.
        unsafe {
            DrawIconEx(
                item.hDC,
                r.left + pad,
                top,
                icon,
                size,
                size,
                0,
                ptr::null_mut(),
                DI_NORMAL,
            );
        }
    }
    let text = RECT {
        left: r.left + pad + size + look.x(4),
        right: r.right - pad,
        ..r
    };
    let second = info.map(details).unwrap_or_default();
    if field || second.is_empty() {
        look::text(item.hDC, look.body, ink, &text, label, look::LINE);
        return;
    }
    let middle = i32::midpoint(r.top, r.bottom);
    let single = look::LINE & !windows_sys::Win32::Graphics::Gdi::DT_VCENTER;
    let upper = RECT {
        bottom: middle,
        ..text
    };
    look::text(item.hDC, look.body, ink, &upper, label, single | DT_BOTTOM);
    let lower = RECT {
        top: middle,
        ..text
    };
    look::text(item.hDC, look.body, gray, &lower, &second, single | DT_TOP);
}
