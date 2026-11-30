#![no_std]

#[cfg(windows)]
pub mod crash;
#[cfg(windows)]
mod dpi;
#[cfg(windows)]
pub use dpi::Scope as DpiScope;
#[cfg(windows)]
mod drop_target;
#[cfg(windows)]
mod heap;
#[cfg(windows)]
mod input;
#[cfg(any(windows, all(test, target_arch = "x86_64")))]
mod memory;
#[cfg(any(windows, test))]
mod modal;
#[cfg(windows)]
mod runtime;
#[cfg(windows)]
pub use drop_target::{DropContent, Dropped};
#[cfg(windows)]
mod tab_drag;
#[cfg(any(windows, test))]
mod text_input;
#[cfg(windows)]
mod window;
#[cfg(windows)]
pub use input::clipboard;
#[cfg(windows)]
pub use tab_drag::Carry;

#[cfg(test)]
extern crate std;

#[cfg(any(windows, test))]
mod command_line;
#[cfg(any(windows, test))]
pub mod terminal_environment;

extern crate alloc;
#[cfg(windows)]
mod files;
#[cfg(windows)]
pub use files::{
    Trace, create_directory, create_file, delete_file, read_file, replace_file, write_file,
};
#[cfg(windows)]
pub use heap::{allocation_bytes, allocation_count};
#[cfg(windows)]
pub use runtime::{arguments, debug, exit, hold_exit, pause_ms, release_exit, shell, trace};
#[cfg(windows)]
pub use window::{
    Events, Message, Window, cursor, next_window_placed, place_next_window, system_dpi,
    window_through,
};
#[cfg(windows)]
mod backdrop;
#[cfg(windows)]
pub mod desktop;
#[cfg(windows)]
pub mod diagnostics;
#[cfg(windows)]
pub mod environment;
#[cfg(windows)]
pub mod jump_list;
#[cfg(windows)]
pub mod placement;
#[cfg(windows)]
pub mod profiles;
#[cfg(windows)]
pub mod quick;
#[cfg(windows)]
pub mod session_end;
/// Exercise allocator, memory and independent native window ownership.
/// # Panics
/// Panics if any platform smoke invariant fails.
#[cfg(windows)]
pub fn smoke_check() {
    heap::smoke_check();
    memory::smoke_check();
    assert!(window::smoke_check().is_ok());
}

/// Own the raw OS entry while the supplied safe application function owns policy.
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        #[unsafe(no_mangle)]
        extern "system" fn mainCRTStartup() -> ! {
            $crate::exit($main())
        }
    };
}

#[cfg(windows)]
pub mod fonts;
#[cfg(windows)]
mod raster_font;
#[cfg(any(windows, test))]
mod registry_text;

#[cfg(windows)]
mod mouse;
#[cfg(windows)]
pub use input::confirm_paste;
#[cfg(windows)]
pub use input::{is_folder, path_exists, shell_open};
#[cfg(windows)]
pub use input::{set_clipboard, set_clipboard_rich};
#[cfg(windows)]
pub use mouse::{Mouse, double_click_time};

#[cfg(windows)]
pub use input::clipboard_bytes;

#[cfg(windows)]
pub use input::{confirm_clipboard, set_clipboard_owner};

#[cfg(windows)]
pub mod child;
#[cfg(windows)]
pub mod cli;

#[cfg(windows)]
mod config_ui;
#[cfg(windows)]
pub use config_ui::{Notice, Severity};

#[cfg(windows)]
pub mod settings_ui;

#[cfg(windows)]
mod defterm_list;
#[cfg(windows)]
mod doc_view;
#[cfg(windows)]
mod pickers;
#[cfg(windows)]
mod settings_edit;
#[cfg(windows)]
mod settings_keys;
#[cfg(windows)]
mod settings_profiles;
#[cfg(windows)]
mod settings_theme;

#[cfg(windows)]
mod inspector_ui;

#[cfg(windows)]
mod look;

/// The app UI theme, Ghostty's `window-theme`.
#[cfg(windows)]
pub mod theme;

/// The console while `+list-themes` previews (ADR 0016).
#[cfg(windows)]
pub mod console_tui;

#[cfg(windows)]
mod scroll;

#[cfg(windows)]
mod native;

#[cfg(windows)]
mod grid;

/// Read-only system facts for `voyager7 +version`.
#[cfg(windows)]
pub mod system_info;

/// Read a bounded native file version resource for diagnostics.
#[cfg(windows)]
#[must_use]
pub fn file_version(path: &str) -> alloc::string::String {
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
    };
    let path: alloc::vec::Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    // SAFETY: API inputs are terminated; resource output and fixed structure are validated.
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), core::ptr::null_mut());
        if size == 0 || size > 1024 * 1024 {
            return "unavailable".into();
        }
        let mut bytes = alloc::vec![0_u8;size as usize];
        let mut value = core::ptr::null_mut();
        let mut len = 0;
        if GetFileVersionInfoW(path.as_ptr(), 0, size, bytes.as_mut_ptr().cast()) == 0
            || VerQueryValueW(
                bytes.as_ptr().cast(),
                windows_sys::core::w!("\\"),
                &raw mut value,
                &raw mut len,
            ) == 0
            || usize::try_from(len).unwrap_or(0) < core::mem::size_of::<VS_FIXEDFILEINFO>()
        {
            return "unavailable".into();
        }
        let v = core::ptr::read_unaligned(value.cast::<VS_FIXEDFILEINFO>());
        alloc::format!(
            "{}.{}.{}.{}",
            v.dwFileVersionMS >> 16,
            v.dwFileVersionMS & 65535,
            v.dwFileVersionLS >> 16,
            v.dwFileVersionLS & 65535
        )
    }
}

#[cfg(any(windows, test))]
mod inspector_model;

#[cfg(windows)]
mod caption;
#[cfg(windows)]
mod glass;
#[cfg(windows)]
mod strip_fonts;
#[cfg(windows)]
mod tab_strip;

#[cfg(windows)]
pub mod defterm;
#[cfg(windows)]
pub mod defterm_hook;
#[cfg(windows)]
pub mod ipc;

#[cfg(windows)]
mod app_ui;

#[cfg(windows)]
mod title_ui;

#[cfg(windows)]
mod confirm_ui;

#[cfg(windows)]
pub mod processes;

#[cfg(windows)]
mod menu_ui;

#[cfg(windows)]
mod card;

#[cfg(windows)]
mod toast;

#[cfg(windows)]
mod taskbar;
#[cfg(windows)]
mod taskbar_tabs;
#[cfg(windows)]
pub use taskbar_tabs::Iconic;

#[cfg(windows)]
mod search_ui;
#[cfg(windows)]
pub use search_ui::SearchView;

#[cfg(windows)]
mod resize_ui;
#[cfg(windows)]
pub use resize_ui::ResizeLabel;

#[cfg(windows)]
mod notify;
#[cfg(windows)]
mod toast_history;
/// The bell's `system` feature: Windows' default beep.
#[cfg(windows)]
pub fn beep() {
    notify::beep();
}
/// Whether text Windows draws itself (the native caption, taskbar buttons
/// and thumbnails) shows emoji such as 🔔. Before Windows 10 the caption
/// font has no fallback for them and draws a box.
#[cfg(windows)]
#[must_use]
pub fn native_emoji() -> bool {
    caption::supported()
}

#[cfg(windows)]
mod progress_bar;
#[cfg(windows)]
pub use progress_bar::ProgressBar;
/// A background tab's progress mark (`Window::tab_marks`).
pub use v7_tab_strip::Mark as TabMark;

/// The system accent for program progress: the selection highlight colour,
/// which follows the theme and High Contrast.
#[cfg(windows)]
#[must_use]
pub fn accent() -> [u8; 3] {
    // SAFETY: Reading a system colour has no preconditions.
    let color = unsafe {
        windows_sys::Win32::Graphics::Gdi::GetSysColor(
            windows_sys::Win32::Graphics::Gdi::COLOR_HIGHLIGHT,
        )
    };
    color.to_le_bytes()[..3].try_into().unwrap_or([0, 120, 215])
}
/// Show a toast (`app-notifications`) in the window `owner`; see `toast`.
// HWND is an opaque OS handle; Win32 validates it, Rust never dereferences it.
#[cfg(windows)]
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn toast(owner: *mut core::ffi::c_void, text: &str) {
    toast::show(owner, text);
}
/// `--diag-toast-sheet`: the toast drawn offscreen in every style, to a BMP.
/// # Errors
/// Fails when drawing or writing the file fails.
#[cfg(windows)]
pub fn toast_sheet(path: &str) -> Result<(), u32> {
    toast::sheet(path)
}

#[cfg(windows)]
mod app_focus;

#[cfg(windows)]
mod aero7;
#[cfg(windows)]
mod title7;

#[cfg(windows)]
pub mod elevation;

#[cfg(windows)]
pub mod app_id;
