//! Modeless terminal-owned native diagnostics. Closing hides and stops its timer.
use alloc::{string::String, vec::Vec};
use core::ptr;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    UI::WindowsAndMessaging::{
        CheckMenuItem, CreateWindowExW, DefWindowProcW, ES_MULTILINE, ES_READONLY, GW_OWNER,
        GWLP_USERDATA, GetClientRect, GetDlgItem, GetSystemMenu, GetWindow, GetWindowLongPtrW,
        IDC_ARROW, IsChild, IsDialogMessageW, IsWindow, KillTimer, LB_ADDSTRING, LB_GETCURSEL,
        LB_SETCURSEL, LBS_NOTIFY, LoadCursorW, MF_BYCOMMAND, MF_CHECKED, MF_UNCHECKED, MSG,
        MoveWindow, PostMessageW, RegisterClassW, SW_HIDE, SW_SHOW, SendDlgItemMessageW,
        SendMessageW, SetDlgItemTextW, SetTimer, SetWindowLongPtrW, ShowWindow, WM_CLOSE,
        WM_COMMAND, WM_KEYDOWN, WM_SETFONT, WM_SIZE, WM_SYSCOMMAND, WNDCLASSW, WS_BORDER, WS_CHILD,
        WS_EX_CONTROLPARENT, WS_HSCROLL, WS_OVERLAPPEDWINDOW, WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
    },
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
static OPEN: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
fn checked(w: HWND, on: bool) {
    OPEN.store(on, core::sync::atomic::Ordering::Relaxed);
    // SAFETY: The menu belongs to the live owner on this UI thread.
    unsafe {
        CheckMenuItem(
            GetSystemMenu(w, 0),
            0x1030,
            MF_BYCOMMAND | if on { MF_CHECKED } else { MF_UNCHECKED },
        );
    }
}
pub(crate) fn visible(_w: HWND) -> bool {
    OPEN.load(core::sync::atomic::Ordering::Relaxed)
}
#[allow(clippy::too_many_lines)] // One cold native window/control creation transaction.
pub(crate) fn toggle(owner: HWND, previous: HWND) -> Result<HWND, String> {
    // SAFETY: All windows and child controls belong to this UI thread, copying strings.
    unsafe {
        if !previous.is_null() && IsWindow(previous) != 0 {
            let on = !visible(previous);
            ShowWindow(previous, if on { SW_SHOW } else { SW_HIDE });
            if on {
                SetTimer(previous, 3, 100, None);
            } else {
                KillTimer(previous, 3);
            }
            checked(owner, on);
            return Ok(previous);
        }
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            lpszClassName: windows_sys::core::w!("Voyager7Inspector"),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            hbrBackground: windows_sys::Win32::Graphics::Gdi::GetSysColorBrush(
                windows_sys::Win32::Graphics::Gdi::COLOR_BTNFACE,
            ),
            ..core::mem::zeroed()
        };
        RegisterClassW(&raw const class);
        let w = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class.lpszClassName,
            windows_sys::core::w!("Voyager7 Terminal Inspector"),
            WS_OVERLAPPEDWINDOW,
            80,
            80,
            850,
            650,
            owner,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null(),
        );
        if w.is_null() {
            return Err("Cannot create Terminal Inspector".into());
        }
        for (id, c, label, style) in [
            (
                100,
                "LISTBOX",
                "",
                WS_BORDER | WS_TABSTOP | LBS_NOTIFY as u32,
            ),
            (
                101,
                "EDIT",
                "",
                WS_BORDER
                    | WS_VSCROLL
                    | WS_HSCROLL
                    | WS_TABSTOP
                    | ES_MULTILINE as u32
                    | ES_READONLY as u32,
            ),
            (102, "BUTTON", "Pause histories", WS_TABSTOP | 3),
            (103, "BUTTON", "Clear histories", WS_TABSTOP),
        ] {
            let c = CreateWindowExW(
                0,
                wide(c).as_ptr(),
                wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                0,
                0,
                1,
                1,
                w,
                id as *mut _,
                ptr::null_mut(),
                ptr::null(),
            );
            SendMessageW(
                c,
                WM_SETFONT,
                windows_sys::Win32::Graphics::Gdi::GetStockObject(
                    windows_sys::Win32::Graphics::Gdi::DEFAULT_GUI_FONT,
                ) as usize,
                1,
            );
        }
        for label in [
            "Screen",
            "Backend",
            "Cell picker",
            "Keyboard",
            "Terminal I/O",
        ] {
            SendDlgItemMessageW(w, 100, LB_ADDSTRING, 0, wide(label).as_ptr() as isize);
        }
        SendDlgItemMessageW(w, 100, LB_SETCURSEL, 0, 0);
        layout(w);
        ShowWindow(w, SW_SHOW);
        SetTimer(w, 3, 100, None);
        checked(owner, true);
        Ok(w)
    }
}
fn layout(w: HWND) {
    // SAFETY: Children and writable rectangle are live on this thread.
    unsafe {
        let mut r = RECT::default();
        GetClientRect(w, &raw mut r);
        for (id, x, y, cx, cy) in [
            (100, 8, 8, 130, r.bottom - 55),
            (101, 146, 8, r.right - 154, r.bottom - 55),
            (102, 8, r.bottom - 38, 150, 28),
            (103, 170, r.bottom - 38, 150, 28),
        ] {
            MoveWindow(GetDlgItem(w, id), x, y, cx.max(1), cy.max(1), 1);
        }
    }
}
unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: Callback operations target only this window's owner and children.
    unsafe {
        match msg {
            WM_CLOSE => {
                ShowWindow(w, SW_HIDE);
                KillTimer(w, 3);
                checked(GetWindow(w, GW_OWNER), false);
                0
            }
            WM_SIZE => {
                layout(w);
                0
            }
            WM_COMMAND if wp & 0xffff == 103 => {
                SetWindowLongPtrW(w, GWLP_USERDATA, GetWindowLongPtrW(w, GWLP_USERDATA) + 1);
                0
            }
            _ => DefWindowProcW(w, msg, wp, lp),
        }
    }
}
pub(crate) fn controls(w: HWND) -> (usize, bool, isize) {
    // SAFETY: Queries are synchronous on this UI thread.
    unsafe {
        (
            usize::try_from(SendDlgItemMessageW(w, 100, LB_GETCURSEL, 0, 0)).unwrap_or(0),
            SendDlgItemMessageW(w, 102, 0x00f0, 0, 0) == 1,
            GetWindowLongPtrW(w, GWLP_USERDATA),
        )
    }
}
pub(crate) fn update(w: HWND, text: &str) {
    // SAFETY: The edit control copies this terminated string synchronously.
    unsafe {
        SetDlgItemTextW(
            w,
            101,
            wide(&text.replace('\n', "\r\n").replace("\r\r\n", "\r\n")).as_ptr(),
        );
    }
}

pub(crate) fn dialog(w: HWND, message: &MSG) -> bool {
    if !visible(w) {
        return false;
    }
    // SAFETY: All messages and handles are on the terminal UI thread.
    unsafe {
        if message.hwnd != w && IsChild(w, message.hwnd) == 0 {
            return false;
        }
        if message.message == WM_KEYDOWN
            && message.wParam == 73
            && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(17) < 0
            && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(16) < 0
        {
            PostMessageW(GetWindow(w, GW_OWNER), WM_SYSCOMMAND, 0x1030, 0);
            return true;
        }
        if message.message == WM_KEYDOWN && message.wParam == 27 {
            SendMessageW(w, WM_CLOSE, 0, 0);
            return true;
        }
        IsDialogMessageW(w, message) != 0
    }
}
