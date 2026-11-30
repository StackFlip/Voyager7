//! Ghostty's find bar (the GTK `SearchOverlay`): a field with the "Find…"
//! placeholder, the "n/m" match count, Previous (↑) and Next (↓) Match
//! buttons and Close, at the top right of the terminal.
//!
//! It is a child window over the render surface, as the progress bar is: the
//! surface clips its siblings, so terminal frames never cover it, and the
//! top-level window stays active while it has focus. A standard EDIT keeps
//! IME, clipboard and screen-reader access; the bar and its buttons are drawn
//! with the Command Palette's colours (light on Windows 7, the terminal's
//! colours on Windows 10 and later, system colours in Classic and High
//! Contrast).
//!
//! Enter and Shift+Enter go to the next and previous match, as F3 and
//! Shift+F3 and GTK's Ctrl+G and Ctrl+Shift+G do, and Esc ends the search.
//! Other chords run their keybinds (a new tab, `start_search` again), so only
//! plain typing and editing stay in the field. The application reads the
//! edited text and the chosen commands on its next pass.
// Native HWND dimensions, pixel geometry and bounded control indices use Win32
// scalar types.
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]
use crate::app_ui::{Ink, Kind, Scheme, px, scale};
use crate::look::{self, Look, wide};
use alloc::{boxed::Box, string::String};
use core::{
    cell::{Cell, RefCell},
    ptr,
};
use v7_core::bindings::{Action, Bindings};
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        BeginPaint, CreateSolidBrush, DT_RIGHT, DeleteObject, EndPaint, HBRUSH, HDC,
        InvalidateRect, PAINTSTRUCT, SetBkColor, SetTextColor,
    },
    UI::{
        Controls::{DRAWITEMSTRUCT, EM_SETLIMITTEXT, EM_SETSEL, ODS_SELECTED},
        Input::KeyboardAndMouse::{GetFocus, GetKeyState, SetFocus},
        WindowsAndMessaging::{
            BS_OWNERDRAW, CREATESTRUCTW, CreateWindowExW, DefWindowProcW, ES_AUTOHSCROLL,
            GWLP_USERDATA, GetClientRect, GetParent, GetWindowLongPtrW, GetWindowTextLengthW,
            GetWindowTextW, HWND_TOP, IDC_ARROW, IsChild, IsDialogMessageW, IsWindowVisible,
            LoadCursorW, MSG, PostMessageW, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SendMessageW,
            SetWindowLongPtrW, SetWindowPos, SetWindowTextW, ShowWindow, WM_COMMAND,
            WM_CTLCOLOREDIT, WM_DRAWITEM, WM_ERASEBKGND, WM_KEYDOWN, WM_NCCREATE, WM_NCDESTROY,
            WM_PAINT, WM_SYSKEYDOWN, WNDCLASSW, WS_CHILD, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
            WS_EX_CONTROLPARENT, WS_TABSTOP,
        },
    },
};

/// Control IDs: the field and the three buttons, left to right.
const FIELD: i32 = 10;
const OLDER: i32 = 11;
const NEWER: i32 = 12;
const CLOSE: i32 = 13;
/// The longest needle the field takes, in UTF-16 units.
const FIELD_UNITS_MAX: usize = 1024;
/// `EN_CHANGE` and `EM_SETCUEBANNER`.
const EN_CHANGE: usize = 0x0300;
const EM_SETCUEBANNER: u32 = 0x1501;

/// What the bar shows for the focused surface.
#[derive(Clone, Copy, Debug)]
pub struct SearchView<'a> {
    /// The surface's needle; the field shows it unless the user is editing it.
    pub needle: &'a str,
    pub total: Option<usize>,
    pub selected: Option<usize>,
    /// Move keyboard focus to the field and select its text (`start_search`).
    pub focus: bool,
}

/// One window's bar, created on first use.
#[derive(Debug, Default)]
pub(crate) struct Bar {
    window: HWND,
    /// The surface's top in client pixels (below the tab strip).
    top: i32,
    /// The DPI the bar was made at; at another it is made again (ADR 0020).
    dpi: u16,
}
struct State {
    look: Look,
    scheme: Scheme,
    /// The terminal background around the bar's rounded corners.
    under: COLORREF,
    brush: HBRUSH,
    field: HWND,
    buttons: [HWND; 3],
    label: RefCell<String>,
    /// The field changed by the user since the application last read it.
    edited: Cell<bool>,
    /// The field is being set by the application, not edited.
    setting: Cell<bool>,
    command: Cell<Option<Action>>,
}
impl Drop for State {
    fn drop(&mut self) {
        // SAFETY: The brush belongs to this state; the controls are gone.
        unsafe {
            DeleteObject(self.brush);
        }
    }
}
/// The bar's pieces in its client coordinates.
struct Layout {
    well: RECT,
    field: RECT,
    label: RECT,
    buttons: [RECT; 3],
}
fn button_size() -> i32 {
    px(26)
}
fn height(look: &Look) -> i32 {
    (look.unit.1 + px(14)).max(button_size() + px(10))
}
fn layout(width: i32, height: i32, look: &Look) -> Layout {
    let size = button_size();
    let middle = height / 2;
    let button = |right: i32| RECT {
        left: right - size,
        top: middle - size / 2,
        right,
        bottom: middle - size / 2 + size,
    };
    let close = button(width - px(5));
    let newer = button(close.left - px(6));
    let older = button(newer.left - px(1));
    let label_width = Look::width(look.body, "0000/0000");
    let label = RECT {
        left: older.left - px(6) - label_width,
        top: 0,
        right: older.left - px(6),
        bottom: height,
    };
    let well_height = look.unit.1 + px(10);
    let well = RECT {
        left: px(5),
        top: middle - well_height / 2,
        right: label.left - px(6),
        bottom: middle - well_height / 2 + well_height,
    };
    let field = RECT {
        left: well.left + px(26),
        top: middle - look.unit.1 / 2,
        right: well.right - px(6),
        bottom: middle - look.unit.1 / 2 + look.unit.1,
    };
    Layout {
        well,
        field,
        label,
        buttons: [older, newer, close],
    }
}

impl Bar {
    fn state(&self) -> Option<&State> {
        if self.window.is_null() {
            return None;
        }
        // SAFETY: The state lives until WM_NCDESTROY, which clears the pointer.
        unsafe { (GetWindowLongPtrW(self.window, GWLP_USERDATA) as *const State).as_ref() }
    }
    /// Show the bar for `view`, or hide it. Focus returns to the terminal
    /// when the hidden bar held it.
    pub fn update(&mut self, owner: HWND, top: u32, ink: Ink, view: Option<SearchView<'_>>) {
        let Some(view) = view else {
            self.hide(owner);
            return;
        };
        let dpi = crate::dpi::of(owner);
        let mut focused = false;
        if !self.window.is_null() && self.dpi != dpi {
            focused = self.has_focus();
            // SAFETY: The bar is our live child; its state goes with it.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(self.window);
            }
            self.window = ptr::null_mut();
        }
        if self.window.is_null() {
            self.window = create(owner, ink);
            if self.window.is_null() {
                return;
            }
            self.dpi = dpi;
            self.top = -1;
        }
        let top = i32::try_from(top).unwrap_or(0);
        // SAFETY: The bar is our live child, on this thread.
        if top != self.top || unsafe { IsWindowVisible(self.window) } == 0 {
            self.top = top;
            self.place(owner);
        }
        let Some(state) = self.state() else {
            return;
        };
        let label = v7_core::find::count_label(view.total, view.selected);
        if *state.label.borrow() != label {
            // SAFETY: The bar is live on this thread. Its window text is the
            // count, the name a screen reader reads with the field.
            unsafe {
                SetWindowTextW(self.window, wide(&label).as_ptr());
                InvalidateRect(self.window, ptr::null(), 0);
            }
            *state.label.borrow_mut() = label;
        }
        // The user's edit in progress wins until the application has read it.
        if !state.edited.get() && field_text(state.field) != view.needle {
            state.setting.set(true);
            // SAFETY: The field is the bar's live child; the text is copied.
            unsafe {
                SetWindowTextW(state.field, wide(view.needle).as_ptr());
            }
            state.setting.set(false);
        }
        if view.focus || focused {
            // SAFETY: The field is live; -1 selects to the end, as GTK does.
            unsafe {
                SetFocus(state.field);
                SendMessageW(state.field, EM_SETSEL, 0, -1);
            }
        }
    }
    fn hide(&mut self, owner: HWND) {
        if self.window.is_null() {
            return;
        }
        // SAFETY: The bar is our live child, on this thread.
        unsafe {
            if IsWindowVisible(self.window) == 0 {
                return;
            }
            if self.has_focus() {
                SetFocus(owner);
            }
            ShowWindow(self.window, SW_HIDE);
        }
    }
    /// Top right of the terminal, inset as Ghostty's overlay is.
    fn place(&self, owner: HWND) {
        let Some(state) = self.state() else {
            return;
        };
        let mut client = RECT::default();
        // SAFETY: The owner and bar are live on this thread.
        unsafe {
            GetClientRect(owner, &raw mut client);
            let margin = px(8);
            let width = px(380).min(client.right - 2 * margin).max(px(220));
            SetWindowPos(
                self.window,
                HWND_TOP,
                client.right - margin - width,
                self.top + margin,
                width,
                height(&state.look),
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
    /// Keep a shown bar at the top right after the window or strip changed.
    pub fn follow(&mut self, owner: HWND, top: u32) {
        // SAFETY: The handle is checked before the visibility query.
        if !self.window.is_null() && unsafe { IsWindowVisible(self.window) } != 0 {
            self.top = i32::try_from(top).unwrap_or(0);
            self.place(owner);
        }
    }
    /// Whether keyboard focus is in the bar.
    pub fn has_focus(&self) -> bool {
        // SAFETY: Focus and ancestry queries on this thread's windows.
        unsafe {
            let focus = GetFocus();
            !self.window.is_null()
                && !focus.is_null()
                && (focus == self.window || IsChild(self.window, focus) != 0)
        }
    }
    /// The field's text, once after each edit by the user.
    pub fn take_text(&self) -> Option<String> {
        let state = self.state()?;
        state.edited.replace(false).then(|| field_text(state.field))
    }
    /// A command chosen with a button.
    pub fn take_command(&self) -> Option<Action> {
        self.state()?.command.take()
    }
    /// Keys for the bar: navigation and Esc, keybind chords, and Tab between
    /// its controls. Returns the command a key chose, or None with
    /// `consumed` telling whether the key was used here.
    pub fn route(&self, message: &MSG, bindings: &Bindings) -> (bool, Option<Action>) {
        if !self.has_focus() || !matches!(message.message, WM_KEYDOWN | WM_SYSKEYDOWN) {
            return (false, None);
        }
        // SAFETY: Ancestry query on this thread's windows.
        if message.hwnd != self.window && unsafe { IsChild(self.window, message.hwnd) } == 0 {
            return (false, None);
        }
        let Some(state) = self.state() else {
            return (false, None);
        };
        // SAFETY: Reads this thread's keyboard state.
        let (shift, ctrl, alt) = unsafe {
            (
                GetKeyState(0x10) < 0,
                GetKeyState(0x11) < 0,
                GetKeyState(0x12) < 0,
            )
        };
        let key = message.wParam;
        let plain = !ctrl && !alt;
        let navigate = match key {
            // Enter and F3: next toward older output; Shift goes back.
            0x0d | 0x72 if plain => Some(Action::NavigateSearch(!shift)),
            // GTK's search entry: Ctrl+G and Ctrl+Shift+G.
            0x47 if ctrl && !alt => Some(Action::NavigateSearch(!shift)),
            0x1b if plain && !shift => Some(Action::EndSearch),
            _ => None,
        };
        if navigate.is_some() {
            return (true, navigate);
        }
        if let Some(action) = chord(message, bindings) {
            return match action {
                Action::SelectAll => {
                    // SAFETY: The field is live; select its whole text.
                    unsafe {
                        SendMessageW(state.field, EM_SETSEL, 0, -1);
                    }
                    (true, None)
                }
                // Copy and paste belong to the field; typed text stays there.
                Action::Copy
                | Action::CopyAs(_)
                | Action::Paste
                | Action::Text(_)
                | Action::Ignore => (false, None),
                action => (true, Some(action)),
            };
        }
        // Tab and Shift+Tab move between the field and the buttons.
        // SAFETY: The bar is a live control parent on this thread.
        let dialog = key == 0x09 && unsafe { IsDialogMessageW(self.window, message) } != 0;
        (dialog, None)
    }
}
/// The keybind a Ctrl or Alt chord in the bar would run.
fn chord(message: &MSG, bindings: &Bindings) -> Option<Action> {
    let input = crate::input::Input::chord(message)?;
    let key = input.event()?;
    let none = v7_core::input::Sides::None;
    if key.modifiers.ctrl == none && key.modifiers.alt == none {
        return None;
    }
    bindings.action(v7_core::input::translate(key))
}
fn field_text(field: HWND) -> String {
    let mut units = [0_u16; FIELD_UNITS_MAX + 1];
    // SAFETY: The buffer holds the field's limit plus the terminator.
    let count = unsafe {
        let length = GetWindowTextLengthW(field).clamp(0, FIELD_UNITS_MAX as i32);
        GetWindowTextW(field, units.as_mut_ptr(), length + 1)
    };
    String::from_utf16_lossy(units.get(..count.max(0) as usize).unwrap_or_default())
}

fn create(owner: HWND, ink: Ink) -> HWND {
    let look = Look::new();
    let kind = crate::app_ui::kind(owner, look.contrast);
    let scheme = crate::app_ui::scheme(kind, ink);
    let under = ink.map_or(scheme.surface, |(back, _)| look::rgb(back));
    let state = Box::new(State {
        // SAFETY: Creating a GDI brush has no preconditions.
        brush: unsafe { CreateSolidBrush(scheme.field) },
        look,
        scheme,
        under,
        field: ptr::null_mut(),
        buttons: [ptr::null_mut(); 3],
        label: RefCell::new(String::from("0/0")),
        edited: Cell::new(false),
        setting: Cell::new(false),
        command: Cell::new(None),
    });
    // SAFETY: Registration and creation on the owner's UI thread; the state
    // box moves to the window at WM_NCCREATE and returns at WM_NCDESTROY.
    unsafe {
        let class = windows_sys::core::w!("Voyager7FindBar");
        let definition = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: class,
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            ..core::mem::zeroed()
        };
        look::register(&definition);
        let raw = Box::into_raw(state);
        let window = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class,
            windows_sys::core::w!("0/0"),
            WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN,
            0,
            0,
            1,
            1,
            owner,
            ptr::null_mut(),
            ptr::null_mut(),
            raw.cast(),
        );
        if window.is_null() {
            drop(Box::from_raw(raw));
        }
        window
    }
}
/// Create the field and buttons once the bar has its state.
fn populate(window: HWND, state: &mut State) {
    let body = state.look.body;
    state.field = look::control(
        window,
        body,
        "EDIT",
        "",
        WS_TABSTOP | ES_AUTOHSCROLL as u32,
        0,
        FIELD,
    );
    // SAFETY: The field was just created by this bar on this thread.
    unsafe {
        SendMessageW(state.field, EM_SETLIMITTEXT, FIELD_UNITS_MAX, 0);
        SendMessageW(
            state.field,
            EM_SETCUEBANNER,
            1,
            wide("Find…").as_ptr() as isize,
        );
    }
    // GTK's tooltips: the up arrow is "Previous Match" and selects the next
    // older match (`navigate_search:next`); the down arrow the reverse.
    for (slot, (id, name)) in [
        (OLDER, "Previous Match"),
        (NEWER, "Next Match"),
        (CLOSE, "Close"),
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(button) = state.buttons.get_mut(slot) {
            *button = look::control(
                window,
                body,
                "BUTTON",
                name,
                WS_TABSTOP | BS_OWNERDRAW as u32,
                0,
                id,
            );
        }
    }
}
fn arrange(window: HWND, state: &State) {
    let mut client = RECT::default();
    // SAFETY: The bar and its children are live on this thread.
    unsafe {
        GetClientRect(window, &raw mut client);
        let parts = layout(client.right, client.bottom, &state.look);
        let place = |control: HWND, r: RECT| {
            SetWindowPos(
                control,
                ptr::null_mut(),
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                0x14,
            );
        };
        place(state.field, parts.field);
        for (button, rect) in state.buttons.iter().zip(parts.buttons) {
            place(*button, rect);
        }
    }
}
fn paint(state: &State, window: HWND, dc: HDC) {
    let s = &state.scheme;
    let mut client = RECT::default();
    // SAFETY: The bar is live on this thread.
    unsafe {
        GetClientRect(window, &raw mut client);
    }
    let k = scale();
    let radius = if s.kind == Kind::System { 0.5 } else { 6.0 * k };
    look::rounded(
        dc,
        &client,
        radius,
        state.under,
        [s.surface; 2],
        s.border,
        1.0,
    );
    let parts = layout(client.right, client.bottom, &state.look);
    let (w, h) = (
        (parts.well.right - parts.well.left) as f32,
        (parts.well.bottom - parts.well.top) as f32,
    );
    let band = if s.kind == Kind::Modern { 2.0 * k } else { 0.0 };
    let field_radius = if s.kind == Kind::System { 0.5 } else { 4.0 * k };
    look::raster(dc, &parts.well, s.surface, &|x, y| {
        let distance = look::rounded_distance(x, y, w, h, field_radius);
        let outer = (0.5 - distance).clamp(0.0, 1.0);
        let inner = (0.5 - distance - 1.0).clamp(0.0, 1.0);
        let color = if y > h - band {
            s.accent
        } else if outer > 0.0 {
            look::lerp(s.field_border, s.field, inner / outer)
        } else {
            s.field
        };
        (outer, color)
    });
    let middle = i32::midpoint(parts.well.top, parts.well.bottom);
    let glyph = RECT {
        left: parts.well.left + px(6),
        top: middle - px(8),
        right: parts.well.left + px(22),
        bottom: middle + px(8),
    };
    // The palette's magnifier.
    look::raster(dc, &glyph, s.field, &|x, y| {
        let (dx, dy) = (x - 6.5 * k, y - 6.5 * k);
        let ring = (libm::sqrtf(dx * dx + dy * dy) - 4.6 * k).abs() - 0.75 * k;
        let handle =
            look::segment_distance(x, y, (10.0 * k, 10.0 * k), (14.0 * k, 14.0 * k)) - 0.9 * k;
        ((0.5 - ring.min(handle)).clamp(0.0, 1.0), s.muted)
    });
    look::text(
        dc,
        state.look.body,
        s.muted,
        &parts.label,
        &state.label.borrow(),
        look::LINE | DT_RIGHT,
    );
}
/// One owner-drawn button: a chevron or a cross on a hover-free flat face
/// that darkens while pressed.
fn draw_button(state: &State, item: &DRAWITEMSTRUCT) {
    let s = &state.scheme;
    let k = scale();
    let rect = item.rcItem;
    let pressed = item.itemState & ODS_SELECTED != 0;
    let face = if pressed { s.selected[1] } else { s.surface };
    let (w, h) = (
        (rect.right - rect.left) as f32,
        (rect.bottom - rect.top) as f32,
    );
    let (cx, cy) = (w / 2.0, h / 2.0);
    let arm = 4.0 * k;
    let id = item.CtlID as i32;
    look::raster(item.hDC, &rect, s.surface, &|x, y| {
        let body = look::rounded_distance(x, y, w, h, 4.0 * k);
        let distance = match id {
            OLDER | NEWER => {
                let tip = if id == OLDER { -arm / 2.0 } else { arm / 2.0 };
                let base = -tip;
                look::segment_distance(x, y, (cx - arm, cy + base), (cx, cy + tip)).min(
                    look::segment_distance(x, y, (cx + arm, cy + base), (cx, cy + tip)),
                )
            }
            _ => look::segment_distance(x, y, (cx - arm, cy - arm), (cx + arm, cy + arm)).min(
                look::segment_distance(x, y, (cx + arm, cy - arm), (cx - arm, cy + arm)),
            ),
        } - 0.75 * k;
        let ink = (0.5 - distance).clamp(0.0, 1.0);
        let inside = (0.5 - body).clamp(0.0, 1.0);
        let color = look::lerp(face, s.text, ink);
        (inside.max(ink), color)
    });
}
unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    let _dpi = crate::dpi::Scope::enter(window);
    // SAFETY: WM_NCCREATE transfers a stable Box to the HWND, reclaimed exactly
    // at WM_NCDESTROY; no reference to it outlives one message.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(long as *const CREATESTRUCTW);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
            let state = &mut *create.lpCreateParams.cast::<State>();
            populate(window, state);
            return DefWindowProcW(window, message, word, long);
        }
        let data = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut State;
        if data.is_null() {
            return DefWindowProcW(window, message, word, long);
        }
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            drop(Box::from_raw(data));
            return DefWindowProcW(window, message, word, long);
        }
        let state = &*data;
        match message {
            0x0005 => {
                arrange(window, state);
                InvalidateRect(window, ptr::null(), 0);
                0
            }
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut paint_struct: PAINTSTRUCT = core::mem::zeroed();
                let dc = BeginPaint(window, &raw mut paint_struct);
                paint(state, window, dc);
                EndPaint(window, &raw const paint_struct);
                0
            }
            WM_DRAWITEM => {
                draw_button(state, &*(long as *const DRAWITEMSTRUCT));
                1
            }
            WM_CTLCOLOREDIT => {
                let dc = word as HDC;
                SetTextColor(dc, state.scheme.text);
                SetBkColor(dc, state.scheme.field);
                state.brush as LRESULT
            }
            WM_COMMAND => {
                let id = (word & 0xffff) as i32;
                if id == FIELD && word >> 16 == EN_CHANGE {
                    if !state.setting.get() {
                        state.edited.set(true);
                        // A paste from the field's menu or an IME result
                        // arrives as a sent message: wake the loop to search.
                        PostMessageW(GetParent(window), crate::window::WM_WAKE, 0, 0);
                    }
                    return 0;
                }
                let command = match id {
                    OLDER => Some(Action::NavigateSearch(true)),
                    NEWER => Some(Action::NavigateSearch(false)),
                    CLOSE => Some(Action::EndSearch),
                    _ => None,
                };
                if command.is_some() {
                    state.command.set(command);
                    // A click leaves typing in the field, as GTK's buttons do.
                    if id != CLOSE {
                        SetFocus(state.field);
                    }
                }
                0
            }
            _ => DefWindowProcW(window, message, word, long),
        }
    }
}
