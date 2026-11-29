//! Ghostty's close confirmation (`confirm-close-surface`) as a small
//! window-modal Windows dialog: GTK's `CloseConfirmationDialog` heading
//! ("Close Tab?") and body, with Cancel and Close, in the look of the title
//! prompt (`title_ui`): the heading as the main instruction, the body and
//! what is running on the window colour, the buttons on a command bar.
//! Close is the default button, as on Ghostty's macOS alert; Esc and the
//! close box cancel. The owner is disabled meanwhile, so the terminal keeps
//! drawing output; the answer goes to the owner's shared slot.
use crate::look::{self, Look};
use alloc::{boxed::Box, rc::Rc};
use core::{
    cell::{Cell, RefCell},
    ptr,
};
use v7_core::tool_layout;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        COLOR_BTNFACE, COLOR_WINDOW, GetMonitorInfoW, HDC, MONITOR_DEFAULTTONEAREST, MONITORINFO,
        MonitorFromWindow, SetBkColor, SetBkMode, SetTextColor, TRANSPARENT,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::{EnableWindow, SetFocus},
        WindowsAndMessaging::{
            BS_DEFPUSHBUTTON, CREATESTRUCTW, CreateWindowExW, DefWindowProcW, DestroyWindow,
            GWLP_USERDATA, GetClientRect, GetDlgCtrlID, GetDlgItem, GetWindowLongPtrW,
            GetWindowRect, IDC_ARROW, IsChild, IsDialogMessageW, IsWindow, LoadCursorW, MSG,
            SW_SHOW, SendMessageW, SetForegroundWindow, SetWindowLongPtrW, WM_CLOSE, WM_COMMAND,
            WM_CTLCOLORSTATIC, WM_ERASEBKGND, WM_KEYDOWN, WM_NCCREATE, WM_NCDESTROY, WNDCLASSW,
            WS_CAPTION, WS_CLIPCHILDREN, WS_EX_CONTROLPARENT, WS_EX_DLGMODALFRAME, WS_POPUP,
            WS_SYSMENU, WS_TABSTOP,
        },
    },
};
// Control IDs: Close and Cancel are IDOK and IDCANCEL, as the dialog
// manager and acceptance probes expect.
const OK: i32 = 1;
const CANCEL: i32 = 2;
const INSTRUCTION: i32 = 100;
const BODY: i32 = 101;
const RUNNING: i32 = 102;
/// What the dialog shares with its owner: None until answered, then
/// whether to close.
pub(crate) type Reply = Rc<RefCell<Option<bool>>>;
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
fn layout(look: &Look, heading: &str, body: &str, running: &str) -> tool_layout::TitlePrompt {
    let margin = (look.x(7), look.y(7));
    let button = (["Close", "Cancel"]
        .iter()
        .map(|label| Look::width(look.body, label) + look.x(16))
        .max()
        .unwrap_or(0))
    .max(look.x(50));
    let width = look
        .x(230)
        .max(Look::width(look.title, heading) + 2 * margin.0)
        .max(Look::width(look.body, body) + 2 * margin.0)
        .max(Look::width(look.body, running) + 2 * margin.0);
    tool_layout::title_prompt(tool_layout::TitleMetrics {
        width,
        margin,
        instruction: look.title_height,
        line: look.unit.1,
        field: look.unit.1,
        gap: look.y(5),
        button: (button, look.y(14)),
        button_gap: look.x(4),
        bar: look.y(7),
    })
}
/// Show the question over `owner`: `heading`, `body` and, when known,
/// what is running. Returns the dialog, or null if Windows could not
/// create it.
pub(crate) fn open(owner: HWND, text: [&str; 3], reply: &Reply) -> HWND {
    assert!(!owner.is_null());
    let [heading, body, running] = text;
    let look = Look::new();
    let layout = layout(&look, heading, body, running);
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
            lpszClassName: windows_sys::core::w!("Voyager7CloseConfirm"),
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
        controls(window, state, [heading, body, running]);
        // Window-modal: the owner takes no input until the answer.
        EnableWindow(owner, 0);
        crate::look::show_painted(window, SW_SHOW);
        SetForegroundWindow(window);
        SetFocus(GetDlgItem(window, OK));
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
fn controls(window: HWND, state: &State, text: [&str; 3]) {
    let look = &state.look;
    let l = &state.layout;
    let [heading, body, running] = text;
    // SS_NOPREFIX | SS_ENDELLIPSIS: program names may hold `&`.
    for (id, font, line) in [
        (INSTRUCTION, look.title, heading),
        (BODY, look.body, body),
        (RUNNING, look.body, running),
    ] {
        look::control(window, font, "STATIC", line, 0x80 | 0x4000, 0, id);
    }
    look::control(
        window,
        look.body,
        "BUTTON",
        "Close",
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
            (RUNNING, l.field),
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
/// Answer and close. The owner is enabled first, so Windows gives it back
/// the activation. Destroying the window frees its state, so this takes
/// copies, not the state.
fn finish(window: HWND, owner: HWND, reply: &Reply, close: bool) {
    *reply.borrow_mut() = Some(close);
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
        if let Some(close) = answer {
            let (owner, reply) = ((*data).owner, (*data).reply.clone());
            finish(w, owner, &reply, close);
            return 0;
        }
        let state = &*data;
        match msg {
            WM_ERASEBKGND => {
                background(w, state, wp as HDC);
                1
            }
            WM_CTLCOLORSTATIC => color(state, wp as HDC, lp as HWND),
            0x004e => {
                crate::theme::custom_draw(lp).unwrap_or_else(|| DefWindowProcW(w, msg, wp, lp))
            }
            _ => DefWindowProcW(w, msg, wp, lp),
        }
    }
}

/// A window's close confirmation: the dialog while open, and its answer.
#[derive(Debug)]
pub(crate) struct Confirm {
    pub(crate) window: Cell<HWND>,
    reply: Reply,
}
impl Default for Confirm {
    fn default() -> Self {
        Self {
            window: Cell::new(ptr::null_mut()),
            reply: Reply::default(),
        }
    }
}
impl crate::Window {
    /// Ask before closing: `heading`, `body` and what runs (empty when not
    /// known), over this window. While one is open it comes forward instead.
    pub fn confirm_close(&self, text: [&str; 3]) {
        let shown = self.confirm.window.get();
        // SAFETY: Handle checks and activation on this thread.
        unsafe {
            if !shown.is_null() && IsWindow(shown) != 0 {
                SetForegroundWindow(shown);
                return;
            }
        }
        self.confirm.reply.borrow_mut().take();
        self.confirm
            .window
            .set(open(self.handle(), text, &self.confirm.reply));
    }
    /// Whether a close confirmation is open.
    #[must_use]
    pub fn confirming(&self) -> bool {
        let shown = self.confirm.window.get();
        // SAFETY: Read-only handle validity check on this thread.
        !shown.is_null() && unsafe { IsWindow(shown) } != 0
    }
    /// The answer, once: true to close.
    pub fn close_answer(&self) -> Option<bool> {
        self.confirm.reply.borrow_mut().take()
    }
}
