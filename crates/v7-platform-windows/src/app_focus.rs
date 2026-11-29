//! Keyboard focus on the ☰, as a menu bar or `WordPad`'s application button takes
//! it when Alt is tapped alone or the focus action is bound.
//!
//! Focus moves to a real BUTTON child with an empty window region. Windows' own
//! accessibility proxy then gives it a name ("Application menu", or
//! "Application menu, running as administrator" beside the administrator
//! shield, which is a glyph and not focusable itself), the push-button
//! role, a default action and the focus event that screen readers announce; no
//! COM server of our own is needed. The child paints nothing. The visible ☰ (the
//! Windows 7 strip, the Windows 10 caption or the Windows 7 title bar) draws the
//! focus state from the `V7AppFocus` property.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss
)] // Control ids, window-procedure addresses and bounded pixel values.
use core::ptr;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::{
        Input::KeyboardAndMouse::{GetFocus, SetFocus},
        WindowsAndMessaging::{
            CallWindowProcW, CreateWindowExW, GWLP_WNDPROC, GetDlgItem, GetPropW, HMENU,
            PostMessageW, RemovePropW, SWP_NOACTIVATE, SWP_NOZORDER, SetPropW, SetWindowLongPtrW,
            SetWindowPos, WM_KILLFOCUS, WM_SETFOCUS, WS_CHILD, WS_VISIBLE,
        },
    },
};
use windows_sys::w;

/// Control id; its `BN_CLICKED` command is the application-menu command.
pub const ID: usize = crate::menu_ui::CONTEXT_APP_MENU;

/// Where the visible ☰ is, in client coordinates; None when no ☰ is shown.
fn target(owner: HWND) -> Option<RECT> {
    if crate::title7::active(owner) {
        return crate::title7::button_client(owner);
    }
    // SAFETY: Read-only scalar property on the live owner.
    let height = unsafe { GetPropW(owner, w!("V7TabHeight")) as usize } as u32;
    if crate::caption::legacy() && height > 0 {
        let unit = f32::from(crate::dpi::current()) / 8.0;
        let r = crate::glass::app_rect(height, unit);
        // Below the Aero custom frame's caption band (aero7).
        let band = crate::aero7::band(owner) as i32;
        #[allow(clippy::cast_possible_truncation)] // Bounded physical pixels.
        return Some(RECT {
            left: r.x as i32,
            top: r.y as i32 + band,
            right: (r.x + r.width) as i32,
            bottom: (r.y + r.height) as i32 + band,
        });
    }
    crate::caption::enabled(owner).then(|| {
        let (left, right) = crate::caption::app_span();
        RECT {
            left,
            top: 0,
            right,
            bottom: crate::caption::height(),
        }
    })
}
fn button(owner: HWND) -> HWND {
    // SAFETY: Child creation and subclassing on the owner's UI thread.
    unsafe {
        let existing = GetDlgItem(owner, ID as i32);
        if !existing.is_null() {
            return existing;
        }
        let child = CreateWindowExW(
            0,
            w!("BUTTON"),
            if crate::elevation::shield() {
                w!("Application menu, running as administrator")
            } else {
                w!("Application menu")
            },
            WS_CHILD | WS_VISIBLE,
            0,
            0,
            1,
            1,
            owner,
            ID as HMENU,
            ptr::null_mut(),
            ptr::null(),
        );
        if child.is_null() {
            return child;
        }
        // An empty region: no pixels and no mouse hits; it stays "visible" to
        // accessibility so its location is the ☰'s.
        let region = windows_sys::Win32::Graphics::Gdi::CreateRectRgn(0, 0, 0, 0);
        if windows_sys::Win32::Graphics::Gdi::SetWindowRgn(child, region, 0) == 0 {
            windows_sys::Win32::Graphics::Gdi::DeleteObject(region);
        }
        let previous = SetWindowLongPtrW(child, GWLP_WNDPROC, subclass as *const () as isize);
        SetPropW(child, w!("V7Previous"), previous as usize as _);
        child
    }
}
/// Whether keyboard focus is on the ☰.
pub fn focused(owner: HWND) -> bool {
    // SAFETY: Read-only focus and child queries on this UI thread.
    unsafe {
        let focus = GetFocus();
        !focus.is_null() && focus == GetDlgItem(owner, ID as i32)
    }
}
/// Move keyboard focus to the ☰. Returns false when no ☰ is visible.
pub fn focus(owner: HWND) -> bool {
    let Some(r) = target(owner) else {
        return false;
    };
    let child = button(owner);
    if child.is_null() {
        return false;
    }
    // SAFETY: Our child, positioned over the visible ☰ before taking focus.
    unsafe {
        SetWindowPos(
            child,
            ptr::null_mut(),
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        SetFocus(child);
    }
    true
}
/// Return keyboard focus to the terminal.
pub fn release(owner: HWND) {
    if focused(owner) {
        // SAFETY: The owner is the live terminal window on this thread.
        unsafe {
            SetFocus(owner);
        }
    }
}
/// Alt alone (`SC_KEYMENU` without a character) toggles the ☰ focus. False
/// leaves the native behaviour, when no ☰ is shown.
///
/// Windows also sends it when Alt is tapped while Shift, Ctrl or Win stays
/// held, as the Alt+Shift input-language hotkey often does. That is a chord,
/// not an Alt tap: it is consumed (no native menu mode) and the ☰ keeps no
/// focus ring.
pub fn toggle(owner: HWND) -> bool {
    if focused(owner) {
        release(owner);
        return true;
    }
    if chord() {
        return target(owner).is_some();
    }
    focus(owner)
}
/// Shift, Ctrl or either Win key is down.
fn chord() -> bool {
    // SAFETY: Read-only key state of this thread's input queue.
    [0x10, 0x11, 0x5b, 0x5c]
        .into_iter()
        .any(|key| unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(key) } < 0)
}
/// Keyboard routing while the ☰ has focus. Returns:
/// - `Some(true)` when the key opens the menu (not dispatched),
/// - `Some(false)` to dispatch it to the button as usual (modifiers, releases;
///   Esc, F10 and Tab first return focus to the terminal),
/// - None for keys that return focus and continue to the terminal.
#[must_use]
pub fn key(owner: HWND, message: u32, key: usize) -> Option<bool> {
    if message == 0x0104 {
        // Alt chords (Alt+F4, Alt+Space, Alt+letter for a TUI) leave the ☰
        // and reach the terminal window; Alt itself toggles natively.
        return match key {
            0x10 | 0x11 | 0x12 | 0xa0..=0xa5 => Some(false),
            0x79 => {
                release(owner);
                Some(false)
            }
            _ => {
                release(owner);
                None
            }
        };
    }
    if message != 0x0100 {
        // Releases and characters stay with the button.
        return Some(false);
    }
    match key {
        // Enter, Space, Down, Up open the menu, as a focused menu-bar item does.
        0x0d | 0x20 | 0x28 | 0x26 => Some(true),
        // Shift, Ctrl, Alt and their sides do not leave the ☰.
        0x10 | 0x11 | 0x12 | 0xa0..=0xa5 => Some(false),
        0x1b | 0x79 | 0x09 => {
            release(owner);
            Some(false)
        }
        _ => {
            release(owner);
            None
        }
    }
}
fn changed(owner: HWND, on: bool) {
    // SAFETY: Scalar property and queued repaints on the live owner.
    unsafe {
        if on {
            SetPropW(owner, w!("V7AppFocus"), 1_usize as _);
        } else {
            RemovePropW(owner, w!("V7AppFocus"));
        }
        PostMessageW(owner, 0x804b, 0, 0);
    }
    if crate::title7::active(owner) {
        crate::title7::refresh(owner);
    }
}
unsafe extern "system" fn subclass(window: HWND, message: u32, word: usize, long: isize) -> isize {
    let _dpi = crate::dpi::Scope::enter(window);
    // SAFETY: Win32 supplies the live child; the stored procedure is the BUTTON one.
    unsafe {
        let owner = windows_sys::Win32::UI::WindowsAndMessaging::GetParent(window);
        match message {
            WM_SETFOCUS => changed(owner, true),
            WM_KILLFOCUS => changed(owner, false),
            // Alt alone while focused: back to the terminal, never the system menu.
            0x0112 if word & 0xfff0 == 0xf100 && long == 0 => {
                release(owner);
                return 0;
            }
            // F10 is ours (see the window procedure); keep it from menu mode.
            0x0104 | 0x0105 if word == 0x79 => return 0,
            // The child paints nothing (the visible ☰ draws the focus state):
            // no erase, no face, no parent background requests.
            0x0014 => return 1,
            0x000f => {
                let mut paint: windows_sys::Win32::Graphics::Gdi::PAINTSTRUCT = core::mem::zeroed();
                windows_sys::Win32::Graphics::Gdi::BeginPaint(window, &raw mut paint);
                windows_sys::Win32::Graphics::Gdi::EndPaint(window, &raw const paint);
                return 0;
            }
            0x0318 => return 0, // WM_PRINTCLIENT
            _ => {}
        }
        let previous = GetPropW(window, w!("V7Previous")) as usize;
        if message == 0x0082 {
            RemovePropW(window, w!("V7Previous"));
        }
        if previous == 0 {
            return windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW(
                window, message, word, long,
            );
        }
        let procedure: windows_sys::Win32::UI::WindowsAndMessaging::WNDPROC =
            Some(core::mem::transmute::<
                usize,
                unsafe extern "system" fn(HWND, u32, usize, isize) -> isize,
            >(previous));
        CallWindowProcW(procedure, window, message, word, long)
    }
}
