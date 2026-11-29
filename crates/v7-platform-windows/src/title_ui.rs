//! Ghostty's title prompt (`prompt_surface_title`, `prompt_tab_title`,
//! `prompt_window_title`) as a small window-modal Windows dialog.
//!
//! Ghostty's GTK `TitleDialog` is an alert: a heading, "Leave blank to
//! restore the default title.", a text field holding the current title, and
//! Cancel and OK, with OK the default. Here it takes the task-dialog look the
//! other Voyager7 tools use: the application name in the caption, the heading
//! as a blue main instruction, the explanation and the field on white, and OK
//! and Cancel at the right of a gray command bar. Standard EDIT and BUTTON
//! controls keep keyboard and screen-reader access, and system colours keep
//! Aero, Basic, Classic, High Contrast and Windows 10 and later consistent.
//!
//! The dialog is modeless with its owner disabled, like a modal dialog, so the
//! terminal keeps reading and drawing output while it is open. Enter answers
//! OK and Esc cancels. The answer goes to the owner's shared reply slot; the
//! application reads it on its next pass.
use crate::look::{self, Look};
use alloc::{boxed::Box, rc::Rc, string::String, vec, vec::Vec};
use core::{
    cell::{Cell, RefCell},
    ptr,
};
use v7_core::{manual_title, tool_layout};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        COLOR_BTNFACE, COLOR_WINDOW, GetMonitorInfoW, HDC, MONITOR_DEFAULTTONEAREST, MONITORINFO,
        MonitorFromWindow, SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{EM_SETLIMITTEXT, EM_SETSEL},
        Input::KeyboardAndMouse::{EnableWindow, SetFocus},
        WindowsAndMessaging::{
            BS_DEFPUSHBUTTON, CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow,
            ES_AUTOHSCROLL, GWLP_USERDATA, GetClientRect, GetDlgCtrlID, GetDlgItem,
            GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, IDC_ARROW,
            IsChild, IsDialogMessageW, IsWindow, LoadCursorW, MSG, SW_SHOW, SendMessageW,
            SetForegroundWindow, SetWindowLongPtrW, WM_CLOSE, WM_COMMAND, WM_CTLCOLORSTATIC,
            WM_ERASEBKGND, WM_KEYDOWN, WM_NCCREATE, WM_NCDESTROY, WNDCLASSW, WS_CAPTION,
            WS_CLIPCHILDREN, WS_EX_CONTROLPARENT, WS_EX_DLGMODALFRAME, WS_POPUP, WS_SYSMENU,
            WS_TABSTOP,
        },
    },
};
// Control IDs: OK and Cancel are IDOK and IDCANCEL, as the dialog manager
// and acceptance probes expect.
const OK: i32 = 1;
const CANCEL: i32 = 2;
const INSTRUCTION: i32 = 100;
const BODY: i32 = 101;
const FIELD: i32 = 102;
/// What the dialog shares with its owner: the answer, None until OK.
pub(crate) type Reply = Rc<RefCell<Option<String>>>;
struct State {
    owner: HWND,
    /// Set once the window exists: `WM_NCDESTROY` frees the state only then,
    /// so a failed creation cannot free it twice.
    window_owns: Cell<bool>,
    look: Look,
    layout: tool_layout::TitlePrompt,
    reply: Reply,
}
/// The dialog's geometry in pixels, from dialog units of the message font:
/// 7-unit margins, 14-unit field and buttons, 50-unit minimum button width.
fn layout(look: &Look, heading: &str) -> tool_layout::TitlePrompt {
    let margin = (look.x(7), look.y(7));
    let button = (["OK", "Cancel"]
        .iter()
        .map(|label| Look::width(look.body, label) + look.x(16))
        .max()
        .unwrap_or(0))
    .max(look.x(50));
    let width = look
        .x(230)
        .max(Look::width(look.title, heading) + 2 * margin.0)
        .max(Look::width(look.body, manual_title::PROMPT_BODY) + 2 * margin.0);
    tool_layout::title_prompt(tool_layout::TitleMetrics {
        width,
        margin,
        instruction: look.title_height,
        line: look.unit.1,
        field: look.y(14),
        gap: look.y(5),
        button: (button, look.y(14)),
        button_gap: look.x(4),
        bar: look.y(7),
    })
}
/// Show the prompt over `owner`, prefilled with `initial` and selected.
/// Returns the dialog, or null if Windows could not create it.
pub(crate) fn open(owner: HWND, heading: &str, initial: &str, reply: &Reply) -> HWND {
    assert!(!owner.is_null());
    let look = Look::new();
    let layout = layout(&look, heading);
    let mut state = Box::new(State {
        owner,
        window_owns: Cell::new(false),
        look,
        layout,
        reply: reply.clone(),
    });
    // SAFETY: Called on the owner's UI thread. The state box is handed to the
    // window at WM_NCCREATE and reclaimed at WM_NCDESTROY; strings are copied.
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(ptr::null()),
            lpszClassName: windows_sys::core::w!("Voyager7TitlePrompt"),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            ..core::mem::zeroed()
        };
        look::register(&class);
        let (style, ex_style) = (
            WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN,
            WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT,
        );
        let mut frame = RECT {
            left: 0,
            top: 0,
            right: state.layout.size.0,
            bottom: state.layout.size.1,
        };
        // Windows draws this frame, at the owner's DPI as Windows sees it.
        crate::dpi::adjust_rect(owner, &mut frame, style, ex_style);
        let (x, y, w, h) = centered(owner, frame.right - frame.left, frame.bottom - frame.top);
        let data = ptr::from_mut(state.as_mut());
        let window = CreateWindowExW(
            ex_style,
            class.lpszClassName,
            windows_sys::core::w!("Voyager7"),
            style,
            x,
            y,
            w,
            h,
            owner,
            ptr::null_mut(),
            class.hInstance,
            data.cast(),
        );
        if window.is_null() {
            return window;
        }
        state.window_owns.set(true);
        crate::theme::frame(window);
        let state = &*Box::into_raw(state);
        controls(window, state, heading, initial);
        // Window-modal: the owner takes no input until the answer.
        EnableWindow(owner, 0);
        crate::look::show_painted(window, SW_SHOW);
        SetForegroundWindow(window);
        let field = GetDlgItem(window, FIELD);
        SetFocus(field);
        SendMessageW(field, EM_SETSEL, 0, -1_isize as LPARAM);
        window
    }
}
/// The window rectangle centred over the owner, kept on its monitor's work area.
fn centered(owner: HWND, width: i32, height: i32) -> (i32, i32, i32, i32) {
    let mut rect = RECT::default();
    // SAFETY: Read-only queries on the live owner into writable locals.
    let work = unsafe {
        GetWindowRect(owner, &raw mut rect);
        let mut info = MONITORINFO {
            cbSize: u32::try_from(core::mem::size_of::<MONITORINFO>()).unwrap_or(0),
            ..core::mem::zeroed()
        };
        if GetMonitorInfoW(
            MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST),
            &raw mut info,
        ) == 0
        {
            rect
        } else {
            info.rcWork
        }
    };
    let mut x = rect.left + (rect.right - rect.left - width) / 2;
    let mut y = rect.top + (rect.bottom - rect.top - height) / 3;
    x = x.min(work.right - width).max(work.left);
    y = y.min(work.bottom - height).max(work.top);
    (x, y, width, height)
}
fn controls(window: HWND, state: &State, heading: &str, initial: &str) {
    let look = &state.look;
    let l = &state.layout;
    // SS_NOPREFIX | SS_ENDELLIPSIS: titles may hold `&`.
    look::control(
        window,
        look.title,
        "STATIC",
        heading,
        0x80 | 0x4000,
        0,
        INSTRUCTION,
    );
    look::control(
        window,
        look.body,
        "STATIC",
        manual_title::PROMPT_BODY,
        0x80 | 0x4000,
        0,
        BODY,
    );
    let field = look::control(
        window,
        look.body,
        "EDIT",
        initial,
        WS_TABSTOP | ES_AUTOHSCROLL as u32,
        0,
        FIELD,
    );
    crate::theme::field(field);
    let limit = manual_title::TITLE_MAX;
    // SAFETY: The field is a live child of this window.
    unsafe {
        SendMessageW(field, EM_SETLIMITTEXT, limit, 0);
    }
    look::control(
        window,
        look.body,
        "BUTTON",
        "OK",
        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        0,
        OK,
    );
    look::control(window, look.body, "BUTTON", "Cancel", WS_TABSTOP, 0, CANCEL);
    look::positions(
        window,
        &[
            (INSTRUCTION, l.instruction),
            (BODY, l.body),
            (FIELD, l.field),
            (OK, l.ok),
            (CANCEL, l.cancel),
        ],
    );
}
/// Route the dialog's keys before terminal input: Enter is OK and Esc is
/// Cancel; Tab and the access keys follow the dialog manager.
pub(crate) fn dialog(window: HWND, message: &MSG) -> bool {
    // SAFETY: Window and message belong to this UI thread.
    unsafe {
        if window.is_null() || IsWindow(window) == 0 {
            return false;
        }
        let inside = message.hwnd == window || IsChild(window, message.hwnd) != 0;
        if inside && message.message == WM_KEYDOWN {
            let answer = match message.wParam {
                0x0d => Some(OK),
                0x1b => Some(CANCEL),
                _ => None,
            };
            if let Some(id) = answer {
                SendMessageW(window, WM_COMMAND, usize::try_from(id).unwrap_or(0), 0);
                return true;
            }
        }
        IsDialogMessageW(window, message) != 0
    }
}
/// The field's text.
fn text(window: HWND) -> String {
    // SAFETY: The field is a live child; the buffer holds length + 1 units.
    unsafe {
        let field = GetDlgItem(window, FIELD);
        let length = usize::try_from(GetWindowTextLengthW(field)).unwrap_or(0);
        let length = length.min(manual_title::TITLE_MAX);
        let mut units: Vec<u16> = vec![0; length + 1];
        let copied = GetWindowTextW(
            field,
            units.as_mut_ptr(),
            i32::try_from(length + 1).unwrap_or(1),
        );
        units.truncate(usize::try_from(copied).unwrap_or(0));
        String::from_utf16_lossy(&units)
    }
}
/// Close with an answer (OK, `reply`) or without (Cancel). The owner is
/// enabled first, so Windows gives it back the activation. Destroying the
/// window frees its state, so this takes copies, not the state.
fn finish(window: HWND, owner: HWND, reply: Option<Reply>) {
    if let Some(reply) = reply {
        *reply.borrow_mut() = Some(text(window));
    }
    // SAFETY: The owner outlives its owned dialog; both are on this thread.
    unsafe {
        EnableWindow(owner, 1);
        DestroyWindow(window);
    }
}
fn background(window: HWND, state: &State, dc: HDC) {
    let mut client = RECT::default();
    // SAFETY: Query of the live window into a writable local.
    unsafe {
        GetClientRect(window, &raw mut client);
    }
    look::fill(dc, &client, look::sys(COLOR_WINDOW));
    let footer = RECT {
        top: state.layout.footer,
        ..client
    };
    look::fill(dc, &footer, look::sys(COLOR_BTNFACE));
    look::rule(dc, &state.look, 0, client.right, state.layout.footer);
    crate::theme::frames(window, dc);
}
fn color(state: &State, dc: HDC, control: HWND) -> LRESULT {
    // SAFETY: The DC and child come from the control's colour request.
    unsafe {
        let ink = if GetDlgCtrlID(control) == INSTRUCTION {
            state.look.instruction()
        } else {
            look::ink(false)
        };
        SetTextColor(dc, ink);
        SetBkColor(dc, look::sys(COLOR_WINDOW));
        SetBkMode(dc, i32::try_from(TRANSPARENT).unwrap_or(1));
        look::brush(dc, COLOR_WINDOW) as LRESULT
    }
}
unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let _dpi = crate::dpi::Scope::enter(w);
    // SAFETY: The state is installed at WM_NCCREATE, used only on this thread,
    // and reclaimed once at WM_NCDESTROY.
    unsafe {
        if let Some(result) = crate::look::minimize_owner(w, msg, wp) {
            return result;
        }
        if msg == WM_NCCREATE {
            let create = &*(lp as *const CREATESTRUCTW);
            SetWindowLongPtrW(w, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let data = GetWindowLongPtrW(w, GWLP_USERDATA) as *mut State;
        if data.is_null() {
            return DefWindowProcW(w, msg, wp, lp);
        }
        if msg == WM_NCDESTROY {
            SetWindowLongPtrW(w, GWLP_USERDATA, 0);
            if (*data).window_owns.get() {
                drop(Box::from_raw(data));
            }
            return DefWindowProcW(w, msg, wp, lp);
        }
        // A button click (BN_CLICKED is 0), Enter, Esc or the close box.
        let id = i32::try_from(wp & 0xffff).unwrap_or(0);
        let answer = match msg {
            WM_COMMAND if wp >> 16 == 0 && matches!(id, OK | CANCEL) => Some(id == OK),
            WM_CLOSE => Some(false),
            _ => None,
        };
        if let Some(ok) = answer {
            let (owner, reply) = ((*data).owner, ok.then(|| (*data).reply.clone()));
            finish(w, owner, reply);
            return 0;
        }
        let state = &*data;
        match msg {
            WM_ERASEBKGND => {
                background(w, state, wp as HDC);
                1
            }
            WM_CTLCOLORSTATIC => color(state, wp as HDC, lp as HWND),
            0x0133 => crate::theme::field_color(wp as HDC, false), // WM_CTLCOLOREDIT
            0x004e => {
                crate::theme::custom_draw(lp).unwrap_or_else(|| DefWindowProcW(w, msg, wp, lp))
            }
            WM_COMMAND if matches!(wp >> 16, 0x0100 | 0x0200) => {
                // EN_SETFOCUS, EN_KILLFOCUS: the field's frame shows focus.
                crate::theme::focus_moved(lp as HWND);
                0
            }
            _ => DefWindowProcW(w, msg, wp, lp),
        }
    }
}
