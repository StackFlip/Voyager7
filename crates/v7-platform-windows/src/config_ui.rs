//! Windows 7 system menu and the nonactivating configuration notice.
//!
//! The notice is a captionless card pinned to the terminal's top-right corner.
//! It never takes activation or keyboard focus: `WS_EX_NOACTIVATE`,
//! `SW_SHOWNOACTIVATE` and `MA_NOACTIVATE`, and its actions and close glyph
//! are painted and hit-tested rather than focusable child buttons.
use crate::look::{self, Look, wide};
use alloc::{boxed::Box, string::String, vec::Vec};
use core::{
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};
use v7_core::bindings::{Action, Bindings};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        BeginPaint, BitBlt, COLOR_3DSHADOW, COLOR_BTNFACE, COLOR_HOTLIGHT, COLOR_WINDOW,
        CreateCompatibleBitmap, CreateCompatibleDC, CreateFontIndirectW, DT_CALCRECT, DT_LEFT,
        DT_NOPREFIX, DT_PATH_ELLIPSIS, DT_SINGLELINE, DT_WORDBREAK, DeleteDC, DeleteObject,
        DrawTextW, EndPaint, GetDC, HDC, HFONT, InvalidateRect, LOGFONTW, PAINTSTRUCT, ReleaseDC,
        SRCCOPY, SelectObject,
    },
    UI::{
        Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
        WindowsAndMessaging::{
            CREATESTRUCTW, CS_DROPSHADOW, CreateWindowExW, DefWindowProcW, DestroyWindow,
            GWLP_USERDATA, GetClientRect, GetMenuState, GetSystemMenu, GetWindowLongPtrW,
            IDC_ARROW, IDC_HAND, InsertMenuW, IsWindow, LoadCursorW, MA_NOACTIVATE, MF_BYCOMMAND,
            MF_SEPARATOR, MF_STRING, ModifyMenuW, PostMessageW, RegisterClassW, SC_CLOSE,
            SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOZORDER, SetCursor, SetWindowLongPtrW,
            SetWindowPos, WM_ERASEBKGND, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCCREATE,
            WM_NCDESTROY, WM_PAINT, WM_SETCURSOR, WM_SYSCOMMAND, WNDCLASSW, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_POPUP,
        },
    },
};
pub const COMMANDS: [(usize, Action, &str); 4] = [
    (0x1000, Action::Settings, "Settings…"),
    (0x1010, Action::Reload, "Reload configuration"),
    (0x1020, Action::Open, "Open configuration file"),
    (0x1030, Action::Inspector, "Terminal Inspector"),
];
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
/// How serious a notice is; selects its system icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Information,
}
/// Content of one notice. `lines` holds one diagnostic per line, each
/// `subject: message` with an optional tab and location.
#[derive(Clone, Copy, Debug)]
pub struct Notice<'a> {
    pub heading: &'a str,
    pub detail: &'a str,
    pub lines: &'a str,
    pub hint: &'a str,
    /// Offer "Open configuration file".
    pub open: bool,
    /// Offer "Don't show again". The owner then reports
    /// `Events::notice_hidden` and the app remembers the choice.
    pub hideable: bool,
    pub severity: Severity,
}
/// At most this many diagnostics are listed; the rest are counted.
const ENTRIES_MAX: usize = 5;
#[derive(Debug)]
struct Entry {
    subject: String,
    message: String,
    location: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Close,
    Open,
    Dismiss,
    Hide,
}
/// Posted to the owner by "Don't show again"; the window reports it as
/// `Events::notice_hidden`.
pub(crate) const WM_NOTICE_HIDDEN: u32 = 0x8006;
const fn label(target: Target) -> &'static str {
    match target {
        Target::Open => "Open configuration file",
        Target::Hide => "Don't show again",
        Target::Dismiss | Target::Close => "Dismiss",
    }
}
struct State {
    look: Look,
    glyphs: HFONT,
    heading: String,
    detail: String,
    entries: Vec<Entry>,
    more: usize,
    hint: String,
    open: bool,
    hideable: bool,
    icon: u16,
    hover: Option<Target>,
    targets: Vec<(Target, RECT)>,
}
impl Drop for State {
    fn drop(&mut self) {
        // SAFETY: The notice that drew with this font has been destroyed.
        unsafe {
            DeleteObject(self.glyphs);
        }
    }
}
/// Sent when the pointer leaves a window tracked with `TrackMouseEvent`.
const WM_MOUSELEAVE: u32 = 0x02a3;
/// The live notice, so the terminal can keep it pinned while it moves.
static NOTICE: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(ptr::null_mut());

pub fn notice(owner: HWND, notice: &Notice<'_>) -> HWND {
    let state = Box::new(state(notice));
    let class = wide("Voyager7ConfigNotice");
    // SAFETY: The class and state outlive creation; the window takes ownership
    // of the state pointer and frees it at WM_NCDESTROY.
    unsafe {
        let definition = WNDCLASSW {
            style: CS_DROPSHADOW,
            lpfnWndProc: Some(procedure),
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            ..core::mem::zeroed()
        };
        RegisterClassW(&raw const definition);
        let window = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            wide("Voyager7 — configuration").as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            owner,
            ptr::null_mut(),
            ptr::null_mut(),
            Box::into_raw(state).cast(),
        );
        if !window.is_null() {
            NOTICE.store(window, Ordering::Relaxed);
            follow(owner);
            crate::look::show_painted(window, SW_SHOWNOACTIVATE);
        }
        window
    }
}
fn state(notice: &Notice<'_>) -> State {
    let look = Look::new();
    let mut entries = Vec::new();
    let mut count = 0;
    for line in notice
        .lines
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
    {
        count += 1;
        if entries.len() < ENTRIES_MAX {
            entries.push(entry(line));
        }
    }
    // SAFETY: Marlett ships with every Windows version; the LOGFONT is copied.
    let glyphs = unsafe {
        let mut font: LOGFONTW = core::mem::zeroed();
        font.lfHeight = -look.unit.1 * 3 / 4;
        font.lfCharSet = 2;
        for (slot, unit) in font.lfFaceName.iter_mut().zip("Marlett".encode_utf16()) {
            *slot = unit;
        }
        CreateFontIndirectW(&raw const font)
    };
    State {
        look,
        glyphs,
        heading: notice.heading.into(),
        detail: notice.detail.into(),
        more: count - entries.len(),
        entries,
        hint: notice.hint.into(),
        open: notice.open,
        hideable: notice.hideable,
        icon: match notice.severity {
            Severity::Error => look::ICON_ERROR,
            Severity::Warning => look::ICON_WARNING,
            Severity::Information => look::ICON_INFORMATION,
        },
        hover: None,
        targets: Vec::new(),
    }
}
/// Split `subject: message<TAB>location`, capitalizing the message.
fn entry(line: &str) -> Entry {
    let (text, location) = line.split_once('\t').unwrap_or((line, ""));
    let (subject, message) = text.split_once(": ").unwrap_or(("", text));
    let mut characters = message.chars();
    let mut capital: String = characters
        .next()
        .map(char::to_uppercase)
        .into_iter()
        .flatten()
        .collect();
    capital.push_str(characters.as_str());
    Entry {
        subject: subject.into(),
        message: capital,
        location: location.into(),
    }
}
/// Keep the notice pinned to the terminal's top-right client corner.
pub fn follow(owner: HWND) {
    follow_at(owner, NOTICE.load(Ordering::Relaxed));
}
/// Re-anchor the specific notice owned by a terminal whose strip height changed.
pub(crate) fn follow_at(owner: HWND, window: HWND) {
    // SAFETY: Both windows belong to this UI thread; state is read only.
    unsafe {
        if window.is_null() || IsWindow(window) == 0 {
            return;
        }
        let data = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut State;
        let Some(state) = data.as_mut() else {
            return;
        };
        let mut client = RECT::default();
        GetClientRect(owner, &raw mut client);
        let margin = (state.look.x(6), state.look.y(6));
        let width = state
            .look
            .x(240)
            .min(client.right - 2 * margin.0)
            .max(state.look.x(150));
        let height = arrange(state, width);
        let mut corner = POINT {
            x: client.right - margin.0 - width,
            y: margin.1
                + if crate::glass::mode(owner) != 0 {
                    i32::try_from(
                        windows_sys::Win32::UI::WindowsAndMessaging::GetPropW(
                            owner,
                            windows_sys::w!("V7TabHeight"),
                        ) as usize
                            + crate::aero7::band(owner) as usize,
                    )
                    .unwrap_or(0)
                } else if crate::caption::enabled(owner) {
                    crate::caption::height()
                } else {
                    0
                },
        };
        windows_sys::Win32::Graphics::Gdi::ClientToScreen(owner, &raw mut corner);
        SetWindowPos(
            window,
            ptr::null_mut(),
            corner.x,
            corner.y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        InvalidateRect(window, ptr::null(), 1);
    }
}
unsafe extern "system" fn procedure(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let _dpi = crate::dpi::Scope::enter(window);
    // SAFETY: State is installed at WM_NCCREATE, used only on this thread and
    // reclaimed at WM_NCDESTROY.
    unsafe {
        if message == WM_NCCREATE {
            let create = &*(l as *const CREATESTRUCTW);
            SetWindowLongPtrW(window, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let data = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut State;
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(window, GWLP_USERDATA, 0);
            let _ = NOTICE.compare_exchange(
                window,
                ptr::null_mut(),
                Ordering::Relaxed,
                Ordering::Relaxed,
            );
            if !data.is_null() {
                drop(Box::from_raw(data));
            }
            return DefWindowProcW(window, message, w, l);
        }
        let Some(state) = data.as_mut() else {
            return DefWindowProcW(window, message, w, l);
        };
        match message {
            WM_MOUSEACTIVATE => LRESULT::try_from(MA_NOACTIVATE).unwrap_or(3),
            WM_PAINT => {
                let mut paint: PAINTSTRUCT = core::mem::zeroed();
                let dc = BeginPaint(window, &raw mut paint);
                buffered(window, state, dc);
                EndPaint(window, &raw const paint);
                0
            }
            // WM_PAINT covers every pixel; erasing first would flash.
            WM_ERASEBKGND => 1,
            WM_MOUSEMOVE | WM_MOUSELEAVE => {
                hover(window, state, message, l);
                0
            }
            WM_SETCURSOR if state.hover.is_some() => {
                SetCursor(LoadCursorW(ptr::null_mut(), IDC_HAND));
                1
            }
            WM_LBUTTONUP => {
                click(window, state, l);
                0
            }
            _ => DefWindowProcW(window, message, w, l),
        }
    }
}
fn point(l: LPARAM) -> POINT {
    POINT {
        x: i32::from(u16::try_from(l & 0xffff).unwrap_or(0).cast_signed()),
        y: i32::from(u16::try_from((l >> 16) & 0xffff).unwrap_or(0).cast_signed()),
    }
}
fn hit(state: &State, l: LPARAM) -> Option<Target> {
    let p = point(l);
    state
        .targets
        .iter()
        .find(|(_, r)| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom)
        .map(|(target, _)| *target)
}
fn hover(window: HWND, state: &mut State, message: u32, l: LPARAM) {
    let target = if message == WM_MOUSELEAVE {
        None
    } else {
        hit(state, l)
    };
    if target != state.hover {
        state.hover = target;
        // SAFETY: The live notice repaints and tracks the pointer leaving it.
        unsafe {
            InvalidateRect(window, ptr::null(), 0);
        }
    }
    if message == WM_MOUSEMOVE {
        let mut track = TRACKMOUSEEVENT {
            cbSize: u32::try_from(core::mem::size_of::<TRACKMOUSEEVENT>()).unwrap_or(0),
            dwFlags: TME_LEAVE,
            hwndTrack: window,
            dwHoverTime: 0,
        };
        // SAFETY: The structure is live for this synchronous call.
        unsafe {
            TrackMouseEvent(&raw mut track);
        }
    }
}
fn click(window: HWND, state: &State, l: LPARAM) {
    let Some(target) = hit(state, l) else {
        return;
    };
    // SAFETY: The owner and notice are live windows on this thread.
    unsafe {
        let owner = windows_sys::Win32::UI::WindowsAndMessaging::GetWindow(window, 4);
        match target {
            Target::Open => {
                PostMessageW(owner, WM_SYSCOMMAND, 0x1020, 0);
            }
            Target::Hide => {
                PostMessageW(owner, WM_NOTICE_HIDDEN, 0, 0);
                DestroyWindow(window);
            }
            Target::Dismiss | Target::Close => {
                DestroyWindow(window);
            }
        }
    }
}
/// Wrapped text height in `font` at `width` pixels.
fn wrapped(font: HFONT, text: &str, width: i32) -> i32 {
    if text.is_empty() {
        return 0;
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut rect = RECT {
        right: width.max(1),
        ..RECT::default()
    };
    // SAFETY: The screen DC is borrowed, restored and released on this thread.
    unsafe {
        let dc = GetDC(ptr::null_mut());
        let previous = SelectObject(dc, font);
        DrawTextW(
            dc,
            units.as_ptr(),
            i32::try_from(units.len()).unwrap_or(0),
            &raw mut rect,
            DT_CALCRECT | DT_WORDBREAK | DT_LEFT | DT_NOPREFIX,
        );
        SelectObject(dc, previous);
        ReleaseDC(ptr::null_mut(), dc);
    }
    rect.bottom
}
/// Geometry shared by measuring and painting.
struct Frame {
    pad: (i32, i32),
    icon: i32,
    text_left: i32,
    text_width: i32,
    footer: i32,
}
fn frame(look: &Look, width: i32) -> Frame {
    let pad = (look.x(9), look.y(8));
    let icon = look.unit.1 * 2;
    let text_left = pad.0 + icon + look.x(6);
    Frame {
        pad,
        icon,
        text_left,
        text_width: width - text_left - pad.0,
        footer: look.y(22),
    }
}
/// Lay out text and actions for `width`; returns the notice height.
fn arrange(state: &mut State, width: i32) -> i32 {
    let look = &state.look;
    let f = frame(look, width);
    let mut y = f.pad.1 + look.title_height + look.y(2);
    y += wrapped(look.body, &state.detail, f.text_width);
    for entry in &state.entries {
        y += look.y(6) + look.unit.1 + wrapped(look.body, &entry.message, f.text_width);
        if !entry.location.is_empty() {
            y += look.unit.1;
        }
    }
    if state.more > 0 {
        y += look.y(4) + look.unit.1;
    }
    if !state.hint.is_empty() {
        y += look.y(6) + wrapped(look.body, &state.hint, f.text_width);
    }
    let footer_top = y.max(f.pad.1 + f.icon) + f.pad.1;
    let height = footer_top + f.footer;
    state.targets.clear();
    let close = look.unit.1 + look.y(2);
    state.targets.push((
        Target::Close,
        RECT {
            left: width - look.x(4) - close,
            top: look.y(4),
            right: width - look.x(4),
            bottom: look.y(4) + close,
        },
    ));
    let mut right = width - f.pad.0;
    let middle = footer_top + f.footer / 2;
    let mut actions = alloc::vec![Target::Dismiss];
    if state.hideable {
        actions.push(Target::Hide);
    }
    if state.open {
        actions.push(Target::Open);
    }
    for target in actions {
        let text = Look::width(look.body, label(target));
        let rect = RECT {
            left: right - text,
            top: middle - look.unit.1 / 2 - 2,
            right,
            bottom: middle + look.unit.1 / 2 + 2,
        };
        state.targets.push((target, rect));
        right = rect.left - look.x(12);
    }
    height
}
/// Paint off screen and copy the finished card in one step. Painting the
/// border, background and text straight to the window shows each stage on a
/// desktop without composition, which flickers on every hover change.
fn buffered(window: HWND, state: &State, target: HDC) {
    let mut client = RECT::default();
    // SAFETY: The memory DC and bitmap are created, selected, restored and
    // deleted within this call on the UI thread; `target` is the paint DC.
    unsafe {
        GetClientRect(window, &raw mut client);
        let (width, height) = (client.right, client.bottom);
        if width <= 0 || height <= 0 {
            return;
        }
        let dc = CreateCompatibleDC(target);
        let bitmap = if dc.is_null() {
            ptr::null_mut()
        } else {
            CreateCompatibleBitmap(target, width, height)
        };
        if bitmap.is_null() {
            if !dc.is_null() {
                DeleteDC(dc);
            }
            draw(window, state, target);
            return;
        }
        let previous = SelectObject(dc, bitmap);
        draw(window, state, dc);
        BitBlt(target, 0, 0, width, height, dc, 0, 0, SRCCOPY);
        SelectObject(dc, previous);
        DeleteObject(bitmap);
        DeleteDC(dc);
    }
}
fn draw(window: HWND, state: &State, dc: HDC) {
    let look = &state.look;
    let mut client = RECT::default();
    // SAFETY: Query of the live notice into a writable local.
    unsafe {
        GetClientRect(window, &raw mut client);
    }
    let f = frame(look, client.right);
    look::fill(dc, &client, look::sys(COLOR_3DSHADOW));
    let inner = RECT {
        left: 1,
        top: 1,
        right: client.right - 1,
        bottom: client.bottom - 1,
    };
    look::fill(dc, &inner, look::sys(COLOR_WINDOW));
    let footer = RECT {
        top: client.bottom - 1 - f.footer,
        ..inner
    };
    look::fill(dc, &footer, look::sys(COLOR_BTNFACE));
    look::rule(dc, look, inner.left, inner.right, footer.top);
    look::icon(dc, f.pad.0, f.pad.1, f.icon, state.icon);
    body(dc, state, &f);
    for (target, rect) in &state.targets {
        action(dc, state, *target, rect);
    }
}
/// Text column writer: draws one block at the current line and advances.
struct Column<'a> {
    dc: HDC,
    look: &'a Look,
    frame: &'a Frame,
    y: i32,
}
impl Column<'_> {
    fn gap(&mut self, units: i32) {
        self.y += self.look.y(units);
    }
    /// One line; `path` shortens long paths in the middle instead of the end.
    fn line(&mut self, font: HFONT, ink: u32, text: &str, path: bool) {
        let height = self.look.unit.1.max(if font == self.look.title {
            self.look.title_height
        } else {
            0
        });
        let format = if path {
            DT_SINGLELINE | DT_NOPREFIX | DT_PATH_ELLIPSIS
        } else {
            look::LINE
        };
        look::text(self.dc, font, ink, &self.rect(height), text, format);
        self.y += height;
    }
    fn wrap(&mut self, ink: u32, text: &str) {
        let height = wrapped(self.look.body, text, self.frame.text_width);
        let format = DT_WORDBREAK | DT_LEFT | DT_NOPREFIX;
        look::text(
            self.dc,
            self.look.body,
            ink,
            &self.rect(height),
            text,
            format,
        );
        self.y += height;
    }
    fn rect(&self, height: i32) -> RECT {
        RECT {
            left: self.frame.text_left,
            top: self.y,
            right: self.frame.text_left + self.frame.text_width,
            bottom: self.y + height,
        }
    }
}
fn body(dc: HDC, state: &State, frame: &Frame) {
    let look = &state.look;
    let mut column = Column {
        dc,
        look,
        frame,
        y: frame.pad.1,
    };
    column.line(look.title, look.instruction(), &state.heading, false);
    column.gap(2);
    column.wrap(look::ink(false), &state.detail);
    for entry in &state.entries {
        column.gap(6);
        column.line(look.heading, look::ink(false), &entry.subject, false);
        column.wrap(look::ink(false), &entry.message);
        if !entry.location.is_empty() {
            column.line(look.body, look::ink(true), &entry.location, true);
        }
    }
    if state.more > 0 {
        column.gap(4);
        let more = alloc::format!("And {} more.", state.more);
        column.line(look.body, look::ink(true), &more, false);
    }
    if !state.hint.is_empty() {
        column.gap(6);
        column.wrap(look::ink(true), &state.hint);
    }
}
fn action(dc: HDC, state: &State, target: Target, rect: &RECT) {
    let look = &state.look;
    let hot = state.hover == Some(target);
    if target == Target::Close {
        if hot {
            look::fill(dc, rect, look::sys(COLOR_BTNFACE));
        }
        // Marlett "r" is the system close glyph.
        let centered = windows_sys::Win32::Graphics::Gdi::DT_CENTER | look::LINE;
        look::text(dc, state.glyphs, look::ink(!hot), rect, "r", centered);
        return;
    }
    let link = look::sys(COLOR_HOTLIGHT);
    look::text(dc, look.body, link, rect, label(target), look::LINE);
    if hot {
        let baseline = rect.bottom - 2;
        let underline = RECT {
            top: baseline,
            bottom: baseline + look.line,
            ..*rect
        };
        look::fill(dc, &underline, link);
    }
}
