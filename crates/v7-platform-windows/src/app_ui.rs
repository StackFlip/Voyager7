//! Native application popup, independent of the terminal GPU and text renderer.
// Native HWND dimensions and bounded control indices use Win32 scalar types.
#![allow(clippy::cast_possible_wrap, clippy::cast_sign_loss)]
use crate::look::wide;
use core::ptr;
use v7_core::{
    app_menu,
    bindings::{Action, Bindings},
};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::ClientToScreen,
    UI::WindowsAndMessaging::{
        AppendMenuW, BS_DEFPUSHBUTTON, CREATESTRUCTW, CreateIcon, CreatePopupMenu, CreateWindowExW,
        DefWindowProcW, DestroyMenu, DestroyWindow, EN_CHANGE, ES_AUTOHSCROLL, GW_OWNER,
        GWLP_USERDATA, GetCursorPos, GetDlgItem, GetWindow, GetWindowLongPtrW, GetWindowRect,
        GetWindowTextW, IDC_ARROW, IsChild, IsDialogMessageW, IsWindow, LB_ADDSTRING, LB_GETCURSEL,
        LB_RESETCONTENT, LB_SETCURSEL, LBN_SELCHANGE, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY,
        LoadCursorW, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG, PostMessageW, RegisterClassW,
        STM_SETICON, SW_SHOW, SW_SHOWNORMAL, SWP_NOZORDER, SendMessageW, SetForegroundWindow,
        SetPropW, SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, TPM_RETURNCMD,
        TPM_RIGHTBUTTON, TrackPopupMenuEx, WA_INACTIVE, WM_ACTIVATE, WM_CLOSE, WM_COMMAND,
        WM_CREATE, WM_KEYDOWN, WM_NCCREATE, WM_NCDESTROY, WM_NOTIFY, WM_NULL, WNDCLASSW, WS_BORDER,
        WS_CAPTION, WS_EX_DLGMODALFRAME, WS_POPUP, WS_SYSMENU, WS_TABSTOP, WS_VSCROLL,
    },
};
const BASE: usize = 0x4000;
pub fn action(id: u32) -> Option<Action> {
    if id == 0x4080 {
        return Some(Action::AppMenu);
    }
    if (0x4040..0x4080).contains(&id) {
        return app_menu::EXTRA.get((id - 0x4040) as usize).map(|(a, _)| *a);
    }
    app_menu::ITEMS
        .get((id as usize).checked_sub(BASE)?)
        .and_then(|i| i.map(|(a, _)| a))
}
#[allow(clippy::too_many_lines)] // Popup resource lifetime brackets the native modal loop.
pub fn menu(owner: HWND, bindings: &Bindings, selection: bool, context: bool, height: u32) {
    let model = app_menu::build(bindings, selection);
    // SAFETY: The popup and its copied strings live for this synchronous native menu loop.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        for (index, item) in model.iter().enumerate() {
            if context
                && item.action.is_some_and(|a| {
                    !matches!(
                        a,
                        Action::Copy
                            | Action::Paste
                            | Action::Palette
                            | Action::Inspector
                            | Action::AppMenu
                    )
                })
            {
                continue;
            }
            if context && item.action.is_none() {
                continue;
            }
            AppendMenuW(
                menu,
                if item.action.is_none() {
                    MF_SEPARATOR
                } else if item.enabled {
                    MF_STRING
                } else {
                    MF_STRING | MF_GRAYED
                },
                BASE + index,
                wide(&if item.action == Some(Action::NewTab) {
                    item.label.replacen("New Tab", "New &Tab", 1)
                } else {
                    item.label.clone()
                })
                .as_ptr(),
            );
        }
        if context {
            AppendMenuW(menu, MF_STRING, 0x4080, wide("Application Menu…").as_ptr());
        }
        let mut point = POINT {
            x: 0,
            y: height as i32,
        };
        ClientToScreen(owner, &raw mut point);
        if context {
            GetCursorPos(&raw mut point);
        }
        SetForegroundWindow(owner);
        let choice = TrackPopupMenuEx(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            owner,
            ptr::null(),
        );
        DestroyMenu(menu);
        // Native popup dismissal consumes the second press; swallow its queued release too.
        if windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(1) < 0 {
            GetCursorPos(&raw mut point);
            windows_sys::Win32::Graphics::Gdi::ScreenToClient(owner, &raw mut point);
            let slot = if crate::caption::legacy() {
                crate::glass::slot()
            } else {
                crate::caption::button()
            };
            if point.x >= 0 && point.x < slot && point.y >= 0 && point.y < height as i32 {
                SetPropW(
                    owner,
                    windows_sys::w!("V7AppMenuDismissLatch"),
                    1_usize as _,
                );
            }
        }
        if choice != 0 {
            PostMessageW(owner, WM_COMMAND, choice as usize, 0);
        }
        PostMessageW(owner, WM_NULL, 0, 0);
    }
}

use crate::look::{self, Look};
use alloc::{boxed::Box, string::String, vec::Vec};
use core::sync::atomic::{AtomicPtr, Ordering};
use windows_sys::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::COLOR_BTNFACE,
    UI::{
        Controls::{EM_SETLIMITTEXT, NM_CLICK, NM_RETURN, NMLINK},
        Input::KeyboardAndMouse::SetFocus,
        Shell::ShellExecuteW,
    },
};
static ABOUT: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(ptr::null_mut());
struct Tool {
    look: Look,
    palette: bool,
    bindings: Bindings,
    selection: bool,
    edit: HWND,
    list: HWND,
    detail: HWND,
    rows: Vec<app_menu::Item>,
}
#[allow(clippy::too_many_lines)] // One native owned-window creation transaction.
pub fn open(
    owner: HWND,
    palette: bool,
    bindings: &Bindings,
    selection: bool,
) -> Result<HWND, String> {
    // SAFETY: Single UI thread owns these windows and the process-wide About HWND.
    unsafe {
        let existing = ABOUT.load(Ordering::Relaxed);
        if !palette && !existing.is_null() && IsWindow(existing) != 0 {
            SetForegroundWindow(existing);
            return Ok(existing);
        }
        crate::grid::load_common_controls();
        let class = wide("Voyager7AppTool");
        let definition = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            hIcon: icon(),
            hbrBackground: (COLOR_BTNFACE + 1) as _,
            ..core::mem::zeroed()
        };
        RegisterClassW(&raw const definition);
        let state = Box::new(Tool {
            look: Look::new(),
            palette,
            bindings: bindings.clone(),
            selection,
            edit: ptr::null_mut(),
            list: ptr::null_mut(),
            detail: ptr::null_mut(),
            rows: Vec::new(),
        });
        let width = state.look.x(330);
        let height = state.look.y(if palette { 225 } else { 180 });
        let mut rect = windows_sys::Win32::Foundation::RECT::default();
        GetWindowRect(owner, &raw mut rect);
        let raw = Box::into_raw(state);
        let window = CreateWindowExW(
            WS_EX_DLGMODALFRAME,
            class.as_ptr(),
            wide(if palette {
                "Command Palette"
            } else {
                "About Voyager7"
            })
            .as_ptr(),
            WS_POPUP | WS_CAPTION | WS_SYSMENU,
            rect.left + (rect.right - rect.left - width) / 2,
            rect.top
                + if palette {
                    crate::caption::height() + 18
                } else {
                    (rect.bottom - rect.top - height) / 2
                },
            width,
            height,
            owner,
            ptr::null_mut(),
            ptr::null_mut(),
            raw.cast(),
        );
        if window.is_null() {
            return Err(String::from("Could not create native application tool"));
        }
        if !palette {
            ABOUT.store(window, Ordering::Relaxed);
        }
        ShowWindow(window, SW_SHOW);
        SetFocus(if palette {
            (*raw).edit
        } else {
            GetDlgItem(window, 1)
        });
        Ok(window)
    }
}
fn refresh(state: &mut Tool) {
    // SAFETY: Native edit/list controls are owned by the tool and accessed on the UI thread.
    unsafe {
        let mut text = [0_u16; 257];
        GetWindowTextW(state.edit, text.as_mut_ptr(), 257);
        let count = text.iter().position(|c| *c == 0).unwrap_or(256);
        state.rows = app_menu::filter(
            &state.bindings,
            state.selection,
            &String::from_utf16_lossy(text.get(..count).unwrap_or_default()),
        );
        SendMessageW(state.list, LB_RESETCONTENT, 0, 0);
        for row in &state.rows {
            SendMessageW(
                state.list,
                LB_ADDSTRING,
                0,
                wide(&row.label.replace('\t', "    ")).as_ptr() as isize,
            );
        }
        SendMessageW(state.list, LB_SETCURSEL, 0, 0);
        detail(state);
    }
}
fn detail(state: &Tool) {
    // SAFETY: List and static text remain live through the synchronous messages.
    unsafe {
        let selected = SendMessageW(state.list, LB_GETCURSEL, 0, 0) as usize;
        let text = state
            .rows
            .get(selected)
            .and_then(|r| r.action)
            .map_or("No matching commands", app_menu::description);
        SetWindowTextW(state.detail, wide(text).as_ptr());
    }
}
pub fn dialog(window: HWND, message: &MSG) -> bool {
    // SAFETY: Tool handle is checked before accessing its state or child controls.
    unsafe {
        if window.is_null()
            || IsWindow(window) == 0
            || (message.hwnd != window && IsChild(window, message.hwnd) == 0)
        {
            return false;
        }
        let state = &*(GetWindowLongPtrW(window, GWLP_USERDATA) as *const Tool);
        if message.message == WM_KEYDOWN {
            let mut input = crate::input::Input::default();
            input.resolve(message);
            if state.palette
                && input.event().is_some_and(|key| {
                    state.bindings.action(v7_core::input::translate(key)) == Some(Action::Palette)
                })
            {
                DestroyWindow(window);
                return true;
            }
            match message.wParam {
                27 => {
                    DestroyWindow(window);
                    return true;
                }
                13 if state.palette => {
                    let index = SendMessageW(state.list, LB_GETCURSEL, 0, 0) as usize;
                    if let Some(action) = state.rows.get(index).and_then(|row| row.action) {
                        let owner = GetWindow(window, GW_OWNER);
                        // Use a separate range for palette commands including parameterized actions.
                        let code = command_id(action);
                        DestroyWindow(window);
                        if let Some(code) = code {
                            PostMessageW(owner, WM_COMMAND, code, 0);
                        }
                        SetFocus(owner);
                    }
                    return true;
                }
                38 | 40 if state.palette => {
                    let current = SendMessageW(state.list, LB_GETCURSEL, 0, 0);
                    let last = state.rows.len().saturating_sub(1) as isize;
                    let next = (current + if message.wParam == 38 { -1 } else { 1 }).clamp(0, last);
                    SendMessageW(state.list, LB_SETCURSEL, next as usize, 0);
                    detail(state);
                    return true;
                }
                _ => {}
            }
        }
        IsDialogMessageW(window, message) != 0
    }
}
fn command_id(action: Action) -> Option<usize> {
    app_menu::ITEMS
        .iter()
        .position(|i| i.is_some_and(|(a, _)| a == action))
        .map(|i| BASE + i)
        .or_else(|| {
            app_menu::EXTRA
                .iter()
                .position(|(a, _)| *a == action)
                .map(|i| 0x4040 + i)
        })
}
#[allow(clippy::too_many_lines)] // Native message dispatcher owns tool controls.
unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    // SAFETY: WM_NCCREATE transfers a stable Box to the HWND, reclaimed exactly at WM_NCDESTROY.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(long as *const CREATESTRUCTW);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
            return DefWindowProcW(window, message, word, long);
        }
        let data = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Tool;
        if data.is_null() {
            return DefWindowProcW(window, message, word, long);
        }
        // No references to state are retained across calls that destroy this window.
        if message == WM_NCDESTROY {
            if ABOUT.load(Ordering::Relaxed) == window {
                ABOUT.store(ptr::null_mut(), Ordering::Relaxed);
            }
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            drop(Box::from_raw(data));
            return DefWindowProcW(window, message, word, long);
        }
        if message == WM_ACTIVATE && word & 0xffff == WA_INACTIVE as usize && (*data).palette {
            PostMessageW(window, WM_CLOSE, 0, 0);
            return 0;
        }
        if message == WM_CLOSE || (message == WM_COMMAND && word == 1) {
            DestroyWindow(window);
            return 0;
        }
        let state = &mut *data;
        match message {
            WM_CREATE => {
                let place = |class: &str, text: &str, style, id, x, y, w, h| {
                    let child = look::control(window, state.look.body, class, text, style, 0, id);
                    SetWindowPos(
                        child,
                        ptr::null_mut(),
                        state.look.x(x),
                        state.look.y(y),
                        state.look.x(w),
                        state.look.y(h),
                        SWP_NOZORDER,
                    );
                    child
                };
                if state.palette {
                    state.edit = place(
                        "EDIT",
                        "",
                        WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
                        10,
                        8,
                        8,
                        300,
                        16,
                    );
                    SendMessageW(state.edit, EM_SETLIMITTEXT, 256, 0);
                    state.list = place(
                        "LISTBOX",
                        "",
                        WS_TABSTOP
                            | WS_BORDER
                            | WS_VSCROLL
                            | LBS_NOTIFY as u32
                            | LBS_NOINTEGRALHEIGHT as u32,
                        11,
                        8,
                        30,
                        300,
                        145,
                    );
                    state.detail = place("STATIC", "", 0, 12, 8, 180, 300, 25);
                    refresh(state);
                } else {
                    let icon_control = place("STATIC", "", 3, 20, 12, 12, 32, 32);
                    let image = icon();
                    SendMessageW(icon_control, STM_SETICON, image as usize, 0);
                    place("STATIC", "Voyager7", 0, 21, 55, 10, 240, 18);
                    place(
                        "STATIC",
                        concat!("Version ", env!("CARGO_PKG_VERSION"), "\nMrPancakes39"),
                        0,
                        22,
                        55,
                        30,
                        240,
                        30,
                    );
                    place(
                        "SysLink",
                        "<a href=\"https://github.com/MrPancakes39/Voyager7\">Website</a>   <a href=\"https://github.com/MrPancakes39/Voyager7/issues\">Report an Issue</a>",
                        WS_TABSTOP,
                        23,
                        12,
                        68,
                        292,
                        18,
                    );
                    place(
                        "STATIC",
                        "libghostty-vt (MIT) · Microsoft ConPTY (MIT)\nSee NOTICE for licences and credits.",
                        0,
                        24,
                        12,
                        92,
                        292,
                        30,
                    );
                    place(
                        "BUTTON",
                        "OK",
                        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
                        1,
                        250,
                        130,
                        55,
                        16,
                    );
                }
                0
            }
            WM_COMMAND if word >> 16 == EN_CHANGE as usize => {
                refresh(state);
                0
            }
            WM_COMMAND if word >> 16 == LBN_SELCHANGE as usize => {
                detail(state);
                0
            }
            WM_NOTIFY => {
                let link = &*(long as *const NMLINK);
                if matches!(link.hdr.code, NM_CLICK | NM_RETURN) && link.hdr.idFrom == 23 {
                    let result = ShellExecuteW(
                        window,
                        windows_sys::w!("open"),
                        link.item.szUrl.as_ptr(),
                        ptr::null(),
                        ptr::null(),
                        SW_SHOWNORMAL,
                    );
                    SetPropW(
                        GetWindow(window, GW_OWNER),
                        windows_sys::w!("V7AboutShellExecuteResult"),
                        result,
                    );
                }
                0
            }
            _ => DefWindowProcW(window, message, word, long),
        }
    }
}

pub fn about() -> HWND {
    ABOUT.load(Ordering::Relaxed)
}

/// Process-owned native icon, drawn from our own small terminal chevron motif.
pub fn icon() -> windows_sys::Win32::UI::WindowsAndMessaging::HICON {
    static ICON: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(ptr::null_mut());
    let existing = ICON.load(Ordering::Relaxed);
    if !existing.is_null() {
        return existing;
    }
    let mut pixels = [0_u8; 32 * 32 * 4];
    for (index, pixel) in pixels.chunks_exact_mut(4).enumerate() {
        let x = index % 32;
        let y = index / 32;
        let chevron = (8..=16).contains(&x) && (y.abs_diff(x + 4) <= 1 || y.abs_diff(28 - x) <= 1);
        let cursor = (19..=25).contains(&x) && (23..=25).contains(&y);
        pixel.copy_from_slice(if chevron || cursor {
            &[255, 255, 255, 255]
        } else {
            &[148, 82, 24, 255]
        });
    }
    let mask = [0_u8; 128];
    // SAFETY: CreateIcon copies bounded 32x32 BGRA pixels and the 1-bit AND mask.
    let image = unsafe {
        CreateIcon(
            ptr::null_mut(),
            32,
            32,
            1,
            32,
            mask.as_ptr(),
            pixels.as_ptr(),
        )
    };
    ICON.store(image, Ordering::Relaxed);
    image
}
