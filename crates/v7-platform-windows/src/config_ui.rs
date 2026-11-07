//! Windows 7 system menu and nonactivating configuration diagnostics.
use alloc::{string::String, vec::Vec};
use core::ptr;
use v7_core::bindings::{Action, Bindings};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, GetMenuState, GetSystemMenu, InsertMenuW, MF_BYCOMMAND,
        MF_SEPARATOR, MF_STRING, ModifyMenuW, RegisterClassW, SC_CLOSE, SW_SHOWNOACTIVATE,
        ShowWindow, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_OVERLAPPED, WS_SYSMENU, WS_VISIBLE,
    },
};
pub const COMMANDS: [(usize, Action, &str); 4] = [
    (0x1000, Action::Settings, "Settings…"),
    (0x1010, Action::Reload, "Reload configuration"),
    (0x1020, Action::Open, "Open configuration file"),
    (0x1030, Action::Inspector, "Terminal Inspector"),
];
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}
pub fn menu(window: HWND, bindings: &Bindings) {
    // SAFETY: Called on the owner thread; menu strings are copied synchronously.
    unsafe {
        let menu = GetSystemMenu(window, 0);
        if GetMenuState(menu, 0x1000, MF_BYCOMMAND) == u32::MAX {
            InsertMenuW(menu, SC_CLOSE, MF_BYCOMMAND | MF_SEPARATOR, 0, ptr::null());
            for (id, _, _) in COMMANDS {
                InsertMenuW(
                    menu,
                    SC_CLOSE,
                    MF_BYCOMMAND | MF_STRING,
                    id,
                    wide("").as_ptr(),
                );
            }
            InsertMenuW(menu, SC_CLOSE, MF_BYCOMMAND | MF_SEPARATOR, 0, ptr::null());
        }
        for (id, action, title) in COMMANDS {
            ModifyMenuW(
                menu,
                u32::try_from(id).unwrap_or(0),
                MF_BYCOMMAND | MF_STRING,
                id,
                wide(&bindings.menu_label(title, action)).as_ptr(),
            );
        }
    }
}
pub fn notice(owner: HWND, text: &str) -> HWND {
    let title = wide("Voyager7 — configuration");
    let class = wide("Voyager7ConfigNotice");
    let text = wide(&text.replace("\r\n", "\n").replace('\n', "\r\n"));
    // SAFETY: Native static controls copy strings. WS_EX_NOACTIVATE and
    // SW_SHOWNOACTIVATE keep terminal focus; the caption provides a close button.
    unsafe {
        let definition = WNDCLASSW {
            lpfnWndProc: Some(DefWindowProcW),
            lpszClassName: class.as_ptr(),
            hbrBackground: (windows_sys::Win32::Graphics::Gdi::COLOR_WINDOW + 1)
                as windows_sys::Win32::Graphics::Gdi::HBRUSH,
            ..core::mem::zeroed()
        };
        RegisterClassW(&raw const definition);
        let window = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU,
            80,
            80,
            700,
            260,
            owner,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null(),
        );
        if !window.is_null() {
            let content = CreateWindowExW(
                0,
                wide("EDIT").as_ptr(),
                text.as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | windows_sys::Win32::UI::WindowsAndMessaging::WS_VSCROLL
                    | windows_sys::Win32::UI::WindowsAndMessaging::ES_MULTILINE as u32
                    | windows_sys::Win32::UI::WindowsAndMessaging::ES_READONLY as u32,
                12,
                12,
                660,
                200,
                window,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            let font = windows_sys::Win32::Graphics::Gdi::GetStockObject(
                windows_sys::Win32::Graphics::Gdi::DEFAULT_GUI_FONT,
            );
            windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
                content,
                0x0030,
                font as usize,
                1,
            );
            ShowWindow(window, SW_SHOWNOACTIVATE);
        }
        window
    }
}
pub fn message(error: &str) -> String {
    alloc::format!(
        "Configuration was not applied. The last good configuration is still active.\r\n\r\n{error}"
    )
}
