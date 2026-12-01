//! Native application menu, Command Palette and About window, independent of the
//! terminal GPU and text renderer. Standard EDIT, LISTBOX, `SysLink` and BUTTON
//! controls keep keyboard and screen-reader access; only their surfaces are ours.
// Native HWND dimensions, pixel geometry and bounded control indices use Win32
// scalar types.
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]
use crate::look::{self, Look, wide};
use crate::menu_ui::{BASE, CONTEXT_APP_MENU, CONTEXT_NOTIFY_NEXT, EXTRA_BASE};
use alloc::{boxed::Box, string::String, vec::Vec};
use core::{
    ptr,
    sync::atomic::{AtomicPtr, Ordering},
};
use v7_core::profile_menu;
use v7_core::{
    app_menu,
    bindings::{Action, Bindings},
};
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        BeginPaint, COLOR_BTNFACE, COLOR_BTNSHADOW, COLOR_GRAYTEXT, COLOR_HIGHLIGHT,
        COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT, ClientToScreen, CreateSolidBrush,
        DT_CENTER, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, DeleteObject, EndPaint, GetStockObject,
        HBRUSH, HDC, HFONT, InvalidateRect, NULL_BRUSH, PAINTSTRUCT, SetBkColor, SetBkMode,
        SetTextColor, TRANSPARENT,
    },
    UI::{
        Controls::{
            DRAWITEMSTRUCT, EM_SETLIMITTEXT, MEASUREITEMSTRUCT, NM_CLICK, NM_RETURN, NMLINK,
            ODS_SELECTED, ODT_LISTBOX,
        },
        Input::KeyboardAndMouse::SetFocus,
        Shell::ShellExecuteW,
        WindowsAndMessaging::{
            BS_DEFPUSHBUTTON, CREATESTRUCTW, CS_DROPSHADOW, CreateWindowExW, DefWindowProcW,
            DestroyWindow, EN_CHANGE, ES_AUTOHSCROLL, GW_OWNER, GWLP_USERDATA, GetClientRect,
            GetDlgItem, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextW, HICON,
            IDC_ARROW, IsChild, IsDialogMessageW, IsWindow, LB_DELETESTRING, LB_GETCURSEL,
            LB_GETTOPINDEX, LB_INSERTSTRING, LB_ITEMFROMPOINT, LB_SETCURSEL, LB_SETTOPINDEX,
            LBN_SELCHANGE, LBS_HASSTRINGS, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LBS_OWNERDRAWFIXED,
            LoadCursorW, MSG, PostMessageW, SW_HIDE, SW_SHOW, SW_SHOWNORMAL, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOZORDER, SendMessageW, SetForegroundWindow, SetPropW,
            SetWindowLongPtrW, SetWindowPos, ShowWindow, WA_INACTIVE, WINDOWPOS, WM_ACTIVATE,
            WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLOREDIT, WM_CTLCOLORSTATIC, WM_DRAWITEM,
            WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP,
            WM_MEASUREITEM, WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_NOTIFY, WM_PAINT,
            WM_PRINTCLIENT, WM_SETFONT, WM_SETREDRAW, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING,
            WNDCLASSW, WS_CAPTION, WS_CLIPCHILDREN, WS_EX_COMPOSITED, WS_EX_DLGMODALFRAME,
            WS_EX_TOOLWINDOW, WS_POPUP, WS_SYSMENU, WS_TABSTOP,
        },
    },
};
/// Terminal background and foreground, used where a surface floats over it.
pub type Ink = Option<([u8; 3], [u8; 3])>;
pub fn action(id: u32) -> Option<Action> {
    if id as usize == CONTEXT_APP_MENU {
        return Some(Action::AppMenu);
    }
    if id as usize == CONTEXT_NOTIFY_NEXT {
        return Some(Action::NotifyOnNextCommandFinish);
    }
    if let Some(action) = crate::menu_ui::profile_action(id as usize) {
        return Some(action);
    }
    let id = id as usize;
    if (EXTRA_BASE..CONTEXT_APP_MENU).contains(&id) {
        return app_menu::EXTRA.get(id - EXTRA_BASE).map(|(a, _)| *a);
    }
    app_menu::ITEMS
        .get(id.checked_sub(BASE)?)
        .and_then(|i| i.map(|(a, _)| a))
}
fn dpi() -> i32 {
    i32::from(crate::dpi::current())
}
#[inline(never)]
pub(crate) fn px(value: i32) -> i32 {
    (value * dpi() + 48) / 96
}
#[inline(never)]
pub(crate) fn scale() -> f32 {
    dpi() as f32 / 96.0
}
/// Background and text of a surface floating over the terminal while the
/// app UI theme (`window-theme`) is dark: the terminal's own colours when
/// they are dark, else a neutral dark. None in light mode.
#[inline(never)]
pub(crate) fn dark(ink: Ink) -> Option<(COLORREF, COLORREF)> {
    if !crate::theme::dark() {
        return None;
    }
    let (back, fore) = match ink {
        Some((back, fore)) if !v7_core::window_theme::light_background(back) => (back, fore),
        _ => ([32, 32, 32], [230, 230, 230]),
    };
    Some((look::rgb(back), look::rgb(fore)))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    /// Windows 8 and later: flat, following the terminal colors.
    Modern,
    /// Windows 7 Aero and Basic: light, with Explorer's selection gloss.
    Aero,
    /// Windows Classic and High Contrast: system colors only.
    System,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scheme {
    pub(crate) kind: Kind,
    pub(crate) surface: COLORREF,
    pub(crate) border: COLORREF,
    pub(crate) field: COLORREF,
    pub(crate) field_border: COLORREF,
    pub(crate) text: COLORREF,
    pub(crate) muted: COLORREF,
    pub(crate) selected: [COLORREF; 2],
    pub(crate) selected_border: COLORREF,
    pub(crate) selected_text: COLORREF,
    pub(crate) accent: COLORREF,
}
pub(crate) fn kind(owner: HWND, contrast: bool) -> Kind {
    // Dark is the flat modern look on every Windows (Windows 7 has no dark
    // visual style to follow).
    if !contrast && crate::theme::dark() {
        return Kind::Modern;
    }
    if contrast
        || (crate::caption::legacy()
            && crate::glass::chrome(owner) == v7_tab_strip::Chrome::Classic)
    {
        Kind::System
    } else if crate::caption::legacy() {
        Kind::Aero
    } else {
        Kind::Modern
    }
}
pub(crate) fn scheme(kind: Kind, ink: Ink) -> Scheme {
    let sys = look::sys;
    match kind {
        Kind::System => Scheme {
            kind,
            surface: sys(COLOR_WINDOW),
            border: sys(COLOR_WINDOWTEXT),
            field: sys(COLOR_WINDOW),
            field_border: sys(COLOR_BTNSHADOW),
            text: sys(COLOR_WINDOWTEXT),
            muted: sys(COLOR_GRAYTEXT),
            selected: [sys(COLOR_HIGHLIGHT); 2],
            selected_border: sys(COLOR_HIGHLIGHT),
            selected_text: sys(COLOR_HIGHLIGHTTEXT),
            accent: sys(COLOR_HIGHLIGHT),
        },
        Kind::Aero => Scheme {
            kind,
            surface: sys(COLOR_WINDOW),
            border: look::rgb([151, 151, 151]),
            field: sys(COLOR_WINDOW),
            field_border: look::rgb([120, 158, 204]),
            text: sys(COLOR_WINDOWTEXT),
            muted: sys(COLOR_GRAYTEXT),
            selected: [look::rgb([222, 237, 253]), look::rgb([196, 222, 252])],
            selected_border: look::rgb([125, 162, 206]),
            selected_text: sys(COLOR_WINDOWTEXT),
            accent: sys(COLOR_HIGHLIGHT),
        },
        Kind::Modern => {
            // Dark: the terminal's dark colours or a neutral dark; light: the
            // terminal's light colours or Windows' light surface.
            let (back, fore) = dark(ink).unwrap_or_else(|| match ink {
                Some((back, fore)) if v7_core::window_theme::light_background(back) => {
                    (look::rgb(back), look::rgb(fore))
                }
                _ => (look::rgb([249, 249, 249]), look::rgb([0, 0, 0])),
            });
            let mix = |percent| look::blend(fore, back, percent);
            Scheme {
                kind,
                surface: mix(10),
                border: mix(26),
                field: back,
                field_border: mix(20),
                text: fore,
                muted: mix(58),
                selected: [mix(18); 2],
                selected_border: mix(18),
                selected_text: fore,
                accent: sys(COLOR_HIGHLIGHT),
            }
        }
    }
}

static ABOUT: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(ptr::null_mut());
const ROWS: usize = 8;
struct Tool {
    look: Look,
    palette: bool,
    /// The terminal colours the surface was opened over (theme changes).
    ink: Ink,
    bindings: Bindings,
    selection: bool,
    edit: HWND,
    list: HWND,
    detail: HWND,
    rows: Vec<app_menu::Item>,
    /// Palette: the profiles "New Tab…" and "Split…" list (ADR 0013), and
    /// which of the two lists them now.
    profiles: Option<v7_core::profiles::Profiles>,
    pick: Option<Action>,
    scheme: Scheme,
    /// Palette on Windows 7-10: the rounded card behind it (Aero and modern).
    frame: Option<crate::card::Frame>,
    /// Surface and field brushes for the native controls.
    brushes: [HBRUSH; 2],
    /// About: the large application-name font and the 64 px icon art.
    name: HFONT,
    art: HICON,
    /// About: badge, links card and footer top.
    badge: RECT,
    card: RECT,
    footer: i32,
}
impl Drop for Tool {
    fn drop(&mut self) {
        // SAFETY: Child controls using these objects are destroyed before the tool state.
        unsafe {
            for brush in self.brushes {
                DeleteObject(brush);
            }
            DeleteObject(self.name);
            if !self.art.is_null() {
                windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon(self.art);
            }
        }
    }
}
impl Tool {
    fn row(&self) -> i32 {
        self.look.unit.1 * 2 + px(12)
    }
    fn field(width: i32) -> RECT {
        RECT {
            left: px(8),
            top: px(8),
            right: width - px(8),
            bottom: px(44),
        }
    }
    fn list_top() -> i32 {
        px(57)
    }
}
#[allow(clippy::too_many_lines)] // One native owned-window creation transaction.
#[inline(never)]
pub fn open(
    owner: HWND,
    palette: bool,
    bindings: &Bindings,
    selection: bool,
    profiles: Option<v7_core::profiles::Profiles>,
    ink: Ink,
    top: i32,
) -> Result<HWND, String> {
    // SAFETY: Single UI thread owns these windows and the process-wide About HWND.
    unsafe {
        let existing = ABOUT.load(Ordering::Relaxed);
        if !palette && !existing.is_null() && IsWindow(existing) != 0 {
            SetForegroundWindow(existing);
            return Ok(existing);
        }
        crate::grid::load_common_controls();
        let class = wide(if palette {
            "Voyager7Palette"
        } else {
            "Voyager7AppTool"
        });
        let definition = WNDCLASSW {
            // The palette is a captionless popup; it takes the system menu shadow
            // unless its rounded card draws one (card::prepare, per window).
            style: if palette { CS_DROPSHADOW } else { 0 },
            lpfnWndProc: Some(procedure),
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            ..core::mem::zeroed()
        };
        look::register(&definition);
        let look = Look::new();
        let kind = kind(owner, look.contrast);
        let scheme = scheme(kind, ink);
        let system = kind == Kind::System;
        let frame = if palette {
            crate::card::Frame::create(owner, system, scheme.surface, scheme.border)
        } else {
            None
        };
        let state = Box::new(Tool {
            look,
            palette,
            ink,
            bindings: bindings.clone(),
            selection,
            edit: ptr::null_mut(),
            list: ptr::null_mut(),
            detail: ptr::null_mut(),
            rows: Vec::new(),
            profiles,
            pick: None,
            scheme,
            frame,
            brushes: [
                CreateSolidBrush(scheme.surface),
                CreateSolidBrush(scheme.field),
            ],
            name: if palette {
                ptr::null_mut()
            } else {
                look::scaled_font(200, true)
            },
            art: ptr::null_mut(),
            badge: RECT::default(),
            card: RECT::default(),
            footer: 0,
        });
        let raw = Box::into_raw(state);
        let (style, ex_style, x, y, width, height) = if palette {
            // Float near the top centre of the terminal, below its tab row.
            let mut client = RECT::default();
            GetClientRect(owner, &raw mut client);
            let mut origin = POINT::default();
            ClientToScreen(owner, &raw mut origin);
            let width = px(560).min(client.right - px(32)).max(px(320));
            (
                WS_POPUP | WS_CLIPCHILDREN,
                WS_EX_TOOLWINDOW | WS_EX_COMPOSITED,
                origin.x + (client.right - width) / 2,
                origin.y + top + px(8),
                width,
                px(120),
            )
        } else {
            let mut frame = RECT {
                left: 0,
                top: 0,
                right: px(392),
                bottom: about_height(&(*raw).look),
            };
            // Windows draws this frame, at the owner's DPI as Windows sees it.
            crate::dpi::adjust_rect(
                owner,
                &mut frame,
                WS_CAPTION | WS_SYSMENU,
                WS_EX_DLGMODALFRAME,
            );
            let mut rect = RECT::default();
            GetWindowRect(owner, &raw mut rect);
            let (width, height) = (frame.right - frame.left, frame.bottom - frame.top);
            (
                WS_POPUP | WS_CAPTION | WS_SYSMENU,
                WS_EX_DLGMODALFRAME,
                rect.left + (rect.right - rect.left - width) / 2,
                rect.top + (rect.bottom - rect.top - height) / 2,
                width,
                height,
            )
        };
        let window = CreateWindowExW(
            ex_style,
            class.as_ptr(),
            wide(if palette {
                "Command Palette"
            } else {
                "About Voyager7"
            })
            .as_ptr(),
            style,
            x,
            y,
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
        if palette {
            crate::card::prepare(window, (*raw).frame.is_some(), system, scheme.border);
        } else {
            crate::theme::frame(window);
            ABOUT.store(window, Ordering::Relaxed);
        }
        // The palette's WM_WINDOWPOSCHANGING shows its card first; the
        // palette is painted at once so the card is never seen empty for long.
        crate::look::show_painted(window, SW_SHOW);
        SetFocus(if palette {
            (*raw).edit
        } else {
            GetDlgItem(window, 1)
        });
        Ok(window)
    }
}
/// Make About again at its window's new DPI, where it is now.
///
/// # Safety
/// `state` is `window`'s live Tool; nothing else refers into it.
unsafe fn reopen(window: HWND, state: &Tool) {
    // SAFETY: Per the contract; the state is copied out before the window
    // (and with it the state) is destroyed.
    unsafe {
        let owner = GetWindow(window, GW_OWNER);
        let (bindings, selection) = (state.bindings.clone(), state.selection);
        let (profiles, ink) = (state.profiles.clone(), state.ink);
        let mut rect = RECT::default();
        GetWindowRect(window, &raw mut rect);
        let _dpi = crate::dpi::Scope::enter(window);
        DestroyWindow(window);
        if let Ok(again) = open(owner, false, &bindings, selection, profiles, ink, 0) {
            SetWindowPos(again, ptr::null_mut(), rect.left, rect.top, 0, 0, 0x0015);
        }
    }
}
#[inline(never)]
fn refresh(window: HWND, state: &mut Tool) {
    // SAFETY: Native edit/list controls are owned by the tool and accessed on the UI thread.
    unsafe {
        let mut text = [0_u16; 257];
        GetWindowTextW(state.edit, text.as_mut_ptr(), 257);
        let count = text.iter().position(|c| *c == 0).unwrap_or(256);
        let rows = palette_rows(
            state,
            &String::from_utf16_lossy(text.get(..count).unwrap_or_default()),
        );
        if !update_rows(state, rows) {
            return;
        }
        // Fit the content: one row per command up to ROWS, or the empty state.
        let mut client = RECT::default();
        GetClientRect(window, &raw mut client);
        let shown = state.rows.len().clamp(1, ROWS) as i32 * state.row();
        SetWindowPos(
            window,
            ptr::null_mut(),
            0,
            0,
            client.right,
            Tool::list_top() + shown + px(6),
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        for control in [state.list, state.detail] {
            SetWindowPos(
                control,
                ptr::null_mut(),
                px(6),
                Tool::list_top(),
                client.right - px(12),
                shown,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        // The list was 1 pixel tall when the first row was selected; start at the top.
        SendMessageW(state.list, LB_SETTOPINDEX, 0, 0);
        SendMessageW(state.list, LB_SETCURSEL, 0, 0);
        SendMessageW(state.list, WM_SETREDRAW, 1, 0);
        let empty = state.rows.is_empty();
        ShowWindow(state.list, if empty { SW_HIDE } else { SW_SHOW });
        ShowWindow(state.detail, if empty { SW_SHOW } else { SW_HIDE });
        InvalidateRect(state.list, ptr::null(), 0);
        InvalidateRect(window, ptr::null(), 0);
    }
}
/// The palette's rows for `query`: the commands with "New Tab…" and
/// "Split…" after New Tab, or the profiles one of those lists.
fn palette_rows(state: &Tool, query: &str) -> Vec<app_menu::Item> {
    let Some(profiles) = &state.profiles else {
        return app_menu::filter(&state.bindings, state.selection, query);
    };
    if let Some(pick) = state.pick {
        return profile_menu::palette_rows(&state.bindings, profiles, pick, query);
    }
    let mut rows = app_menu::filter(&state.bindings, state.selection, query);
    let at = rows
        .iter()
        .position(|row| row.action == Some(Action::NewTab))
        .map_or(rows.len(), |index| index + 1);
    rows.splice(at..at, profile_menu::palette_entries(profiles, query));
    rows
}
/// Show or leave the profile list of "New Tab…" or "Split…" (`pick`).
///
/// # Safety
/// `window` is the live palette, whose state no caller holds a reference to.
unsafe fn pick(window: HWND, pick: Option<Action>) {
    // SAFETY: The caller guarantees a live palette and no other borrow; the
    // edit's EN_CHANGE re-enters the procedure only after this borrow ends.
    unsafe {
        let state = GetWindowLongPtrW(window, GWLP_USERDATA) as *mut Tool;
        (*state).pick = pick;
        let edit = (*state).edit;
        windows_sys::Win32::UI::WindowsAndMessaging::SetWindowTextW(edit, [0_u16].as_ptr());
        refresh(window, &mut *state);
    }
}
/// Change the list's middle span with redraw disabled until layout is complete.
fn update_rows(state: &mut Tool, rows: Vec<app_menu::Item>) -> bool {
    // SAFETY: Both native controls belong to this tool on the UI thread.
    unsafe {
        // Keep unchanged accessible rows instead of resetting the list on every key.
        let same = |a: &app_menu::Item, b: &app_menu::Item| a.label == b.label;
        let prefix = state
            .rows
            .iter()
            .zip(&rows)
            .take_while(|(a, b)| same(a, b))
            .count();
        let suffix = state
            .rows
            .get(prefix..)
            .unwrap_or_default()
            .iter()
            .rev()
            .zip(rows.get(prefix..).unwrap_or_default().iter().rev())
            .take_while(|(a, b)| same(a, b))
            .count();
        if prefix == rows.len() && prefix == state.rows.len() && !rows.is_empty() {
            return false;
        }
        SendMessageW(state.list, WM_SETREDRAW, 0, 0);
        for _ in prefix..state.rows.len() - suffix {
            SendMessageW(state.list, LB_DELETESTRING, prefix, 0);
        }
        state.rows = rows;
        for (index, row) in state
            .rows
            .iter()
            .enumerate()
            .take(state.rows.len() - suffix)
            .skip(prefix)
        {
            // Title, shortcut and description: the accessible name of the row.
            let mut item = row.label.clone();
            if !item.contains('\t') {
                item.push('\t');
            }
            item.push('\t');
            item.push_str(row.action.map_or("", app_menu::description));
            SendMessageW(
                state.list,
                LB_INSERTSTRING,
                index,
                wide(&item).as_ptr() as isize,
            );
        }
        true
    }
}
/// Repaint the scroll indicator after the selection or scroll position moved.
#[inline(never)]
fn moved(window: HWND) {
    // SAFETY: The tool window is live on this thread.
    unsafe {
        let mut client = RECT::default();
        GetClientRect(window, &raw mut client);
        client.left = client.right - px(6);
        InvalidateRect(window, &raw const client, 0);
    }
}
#[inline(never)]
fn thumb(state: &Tool, width: i32) -> Option<RECT> {
    let count = state.rows.len();
    if count <= ROWS {
        return None;
    }
    // SAFETY: The list is a live child of the tool.
    let first = unsafe { SendMessageW(state.list, LB_GETTOPINDEX, 0, 0) } as usize;
    let track = ROWS as i32 * state.row() - px(4);
    let height = (track * ROWS as i32 / count as i32).max(px(20));
    let top = Tool::list_top()
        + px(2)
        + (track - height) * first.min(count - ROWS) as i32 / (count - ROWS) as i32;
    Some(RECT {
        left: width - px(5),
        top,
        right: width - px(2),
        bottom: top + height,
    })
}
#[inline(never)]
fn paint_palette(state: &Tool, window: HWND, dc: HDC) {
    let s = &state.scheme;
    let mut client = RECT::default();
    // SAFETY: The tool window is live on this thread.
    unsafe {
        GetClientRect(window, &raw mut client);
    }
    // With a card behind it, the card draws the rounded border; the palette's
    // edge is plain surface that continues the card's interior.
    let framed = state.frame.as_ref().is_some_and(|frame| !frame.failed());
    look::fill(dc, &client, if framed { s.surface } else { s.border });
    let inner = RECT {
        left: 1,
        top: 1,
        right: client.right - 1,
        bottom: client.bottom - 1,
    };
    look::fill(dc, &inner, s.surface);
    // Search field: a rounded well; on Windows 10 its focused bottom edge takes
    // the accent color, as a focused text box does.
    let field = Tool::field(client.right);
    let (w, h) = (
        (field.right - field.left) as f32,
        (field.bottom - field.top) as f32,
    );
    let band = if s.kind == Kind::Modern {
        2.0 * scale()
    } else {
        0.0
    };
    // Classic and High Contrast keep the square system edit shape.
    let radius = if s.kind == Kind::System {
        0.5
    } else {
        4.0 * scale()
    };
    look::raster(dc, &field, s.surface, &|x, y| {
        let distance = look::rounded_distance(x, y, w, h, radius);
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
    let k = scale();
    let middle = i32::midpoint(field.top, field.bottom);
    let glyph = RECT {
        left: field.left + px(11),
        top: middle - px(8),
        right: field.left + px(27),
        bottom: middle + px(8),
    };
    look::raster(dc, &glyph, s.field, &|x, y| {
        let (dx, dy) = (x - 6.5 * k, y - 6.5 * k);
        let ring = (libm::sqrtf(dx * dx + dy * dy) - 4.6 * k).abs() - 0.75 * k;
        let handle =
            look::segment_distance(x, y, (10.0 * k, 10.0 * k), (14.0 * k, 14.0 * k)) - 0.9 * k;
        ((0.5 - ring.min(handle)).clamp(0.0, 1.0), s.muted)
    });
    let rule = RECT {
        left: 1,
        top: Tool::list_top() - px(5),
        right: client.right - 1,
        bottom: Tool::list_top() - px(5) + 1,
    };
    look::fill(dc, &rule, look::blend(s.border, s.surface, 55));
    if let Some(bar) = thumb(state, client.right) {
        let color = look::blend(s.text, s.surface, 32);
        look::rounded(dc, &bar, 1.5 * k, s.surface, [color; 2], color, 0.0);
    }
}
/// Split "Ctrl+Shift+T" into its keys; a trailing "+" is the plus key itself.
#[inline(never)]
fn keys(chord: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    for (index, byte) in chord.bytes().enumerate() {
        if byte == b'+' && index > start {
            out.push(chord.get(start..index).unwrap_or_default());
            start = index + 1;
        }
    }
    if start < chord.len() {
        out.push(chord.get(start..).unwrap_or_default());
    }
    out
}
#[allow(clippy::too_many_lines)] // One owner-drawn palette row.
#[inline(never)]
fn draw_row(state: &Tool, item: &DRAWITEMSTRUCT) {
    let s = &state.scheme;
    let (dc, r) = (item.hDC, item.rcItem);
    look::fill(dc, &r, s.surface);
    let Some(row) = state.rows.get(item.itemID as usize) else {
        return;
    };
    let k = scale();
    let middle = i32::midpoint(r.top, r.bottom);
    let (mut under, mut text, mut muted) = (s.surface, s.text, s.muted);
    if item.itemState & ODS_SELECTED != 0 {
        let pill = RECT {
            left: r.left,
            top: r.top + 1,
            right: r.right,
            bottom: r.bottom - 1,
        };
        match s.kind {
            Kind::System => {
                look::fill(dc, &pill, s.selected[0]);
                muted = s.selected_text;
            }
            Kind::Aero => look::rounded(
                dc,
                &pill,
                3.0 * k,
                s.surface,
                s.selected,
                s.selected_border,
                1.0,
            ),
            Kind::Modern => {
                look::rounded(
                    dc,
                    &pill,
                    4.0 * k,
                    s.surface,
                    s.selected,
                    s.selected_border,
                    0.0,
                );
                let mark = RECT {
                    left: r.left + px(2),
                    top: middle - px(8),
                    right: r.left + px(5),
                    bottom: middle + px(8),
                };
                look::rounded(
                    dc,
                    &mark,
                    1.5 * k,
                    s.selected[0],
                    [s.accent; 2],
                    s.accent,
                    0.0,
                );
            }
        }
        under = look::lerp(s.selected[0], s.selected[1], 0.5);
        text = s.selected_text;
    }
    let mut fields = row.label.splitn(2, '\t');
    let title = fields.next().unwrap_or_default();
    // Shortcut keys as right-aligned key caps, visually secondary to the title.
    let mut right = r.right - px(10);
    let height = px(20);
    for key in keys(fields.next().unwrap_or_default()).iter().rev() {
        let width = (Look::width(state.look.body, key) + px(12)).max(height);
        let cap = RECT {
            left: right - width,
            top: middle - height / 2,
            right,
            bottom: middle - height / 2 + height,
        };
        let (fill, edge, ink) = match s.kind {
            Kind::System => ([under; 2], text, text),
            Kind::Aero => (
                [
                    look::lerp(under, 0x00ff_ffff, 0.9),
                    look::lerp(under, 0, 0.05),
                ],
                look::lerp(under, text, 0.3),
                look::lerp(under, text, 0.78),
            ),
            Kind::Modern => (
                [look::lerp(under, text, 0.11), look::lerp(under, text, 0.07)],
                look::lerp(under, text, 0.22),
                look::lerp(under, text, 0.82),
            ),
        };
        look::rounded(dc, &cap, 3.0 * k, under, fill, edge, 1.0);
        look::text(
            dc,
            state.look.body,
            ink,
            &cap,
            key,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | windows_sys::Win32::Graphics::Gdi::DT_NOPREFIX,
        );
        right = cap.left - px(4);
    }
    let line = state.look.unit.1;
    let top = middle - line;
    let profile = state
        .profiles
        .as_ref()
        .zip(row.action)
        .and_then(|(profiles, action)| profile_menu::profile(profiles, action));
    let indent = if let Some(profile) = profile {
        draw_profile_icon(dc, r.left + px(14), middle - px(8), profile);
        px(24)
    } else {
        0
    };
    let mut label = RECT {
        left: r.left + px(14) + indent,
        top,
        right: right - px(8),
        bottom: top + line,
    };
    look::text(dc, state.look.body, text, &label, title, look::LINE);
    label.top += line;
    label.bottom += line;
    let description = profile.map_or_else(
        || row.action.map_or("", app_menu::description),
        |profile| profile.command.as_str(),
    );
    look::text(dc, state.look.body, muted, &label, description, look::LINE);
}
/// A profile row's icon, Voyager7's when its own cannot be read.
fn draw_profile_icon(dc: HDC, x: i32, y: i32, profile: &v7_core::profiles::Profile) {
    let size = px(16);
    let icon = profile
        .icon
        .as_ref()
        .map_or(ptr::null_mut(), |icon| crate::profiles::icon(icon, size));
    if icon.is_null() {
        return;
    }
    // SAFETY: The cache's live icon, drawn into the row's paint DC.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::DrawIconEx(
            dc,
            x,
            y,
            icon,
            size,
            size,
            0,
            ptr::null_mut(),
            windows_sys::Win32::UI::WindowsAndMessaging::DI_NORMAL,
        );
    }
}
/// Run the selected command and close the palette.
///
/// # Safety
/// `window` is the live palette; `state` is not used after this returns.
unsafe fn run(window: HWND, state: &Tool) {
    // SAFETY: The caller guarantees a live palette; the state is not used after
    // DestroyWindow frees it.
    unsafe {
        let index = SendMessageW(state.list, LB_GETCURSEL, 0, 0) as usize;
        let chosen = state.rows.get(index).and_then(|row| row.action);
        if let Some(action) =
            chosen.filter(|a| [profile_menu::PICK_TAB, profile_menu::PICK_SPLIT].contains(a))
        {
            pick(window, Some(action));
            return;
        }
        if let Some(action) = chosen {
            let owner = GetWindow(window, GW_OWNER);
            // Use a separate range for palette commands including parameterized actions.
            let code = command_id(action);
            DestroyWindow(window);
            if let Some(code) = code {
                PostMessageW(owner, WM_COMMAND, code, 0);
            }
            SetFocus(owner);
        }
    }
}
#[allow(clippy::too_many_lines)] // One keyboard and mouse pre-translation table.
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
        if state.palette {
            let item = || {
                let hit = SendMessageW(state.list, LB_ITEMFROMPOINT, 0, message.lParam) as usize;
                (hit >> 16 == 0 && (hit & 0xffff) < state.rows.len()).then_some(hit & 0xffff)
            };
            match message.message {
                WM_MOUSEWHEEL => {
                    let notches = i32::from((message.wParam >> 16) as u16 as i16) / 40;
                    let first = SendMessageW(state.list, LB_GETTOPINDEX, 0, 0) as i32;
                    SendMessageW(
                        state.list,
                        LB_SETTOPINDEX,
                        (first - notches).max(0) as usize,
                        0,
                    );
                    moved(window);
                    return true;
                }
                // Mouse selection leaves keyboard focus in the search box; a
                // click on the selected row runs it.
                WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if message.hwnd == state.list => {
                    if let Some(index) = item() {
                        SendMessageW(state.list, LB_SETCURSEL, index, 0);
                        moved(window);
                    }
                    return true;
                }
                WM_LBUTTONUP if message.hwnd == state.list => {
                    let current = SendMessageW(state.list, LB_GETCURSEL, 0, 0) as usize;
                    if item() == Some(current) {
                        run(window, state);
                    }
                    return true;
                }
                _ => {}
            }
        }
        if message.message == WM_KEYDOWN {
            let mut input = crate::input::Input::default();
            input.resolve(message, &crate::text_input::TextInput::default());
            if state.palette
                && input.event().is_some_and(|key| {
                    state.bindings.action(v7_core::input::translate(key)) == Some(Action::Palette)
                })
            {
                DestroyWindow(window);
                return true;
            }
            // Esc, or Backspace in an empty search, leaves a profile list.
            let back = message.wParam == 27
                || (message.wParam == 8
                    && windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(
                        state.edit,
                    ) == 0);
            if state.palette && state.pick.is_some() && back {
                pick(window, None);
                return true;
            }
            match message.wParam {
                27 => {
                    DestroyWindow(window);
                    return true;
                }
                13 if state.palette => {
                    run(window, state);
                    return true;
                }
                33 | 34 | 38 | 40 if state.palette => {
                    let step = if matches!(message.wParam, 33 | 34) {
                        ROWS as isize - 1
                    } else {
                        1
                    };
                    let current = SendMessageW(state.list, LB_GETCURSEL, 0, 0);
                    let last = state.rows.len().saturating_sub(1) as isize;
                    let next = (current
                        + if matches!(message.wParam, 33 | 38) {
                            -step
                        } else {
                            step
                        })
                    .clamp(0, last);
                    SendMessageW(state.list, LB_SETCURSEL, next as usize, 0);
                    moved(window);
                    return true;
                }
                _ => {}
            }
        }
        IsDialogMessageW(window, message) != 0
    }
}
fn command_id(action: Action) -> Option<usize> {
    v7_core::command_ids::command(action)
}

const WEBSITE: &str = "https://github.com/StackFlip/Voyager7";
const ISSUES: &str = "https://github.com/StackFlip/Voyager7/issues";
/// About client height: icon, name, author, badge, links card, credits, footer.
fn about_height(look: &Look) -> i32 {
    let line = look.unit.1;
    px(24 + 64 + 14) + line * 2 + px(2) + line + px(12 + 22 + 22 + 72 + 14) + line * 2 + px(20 + 48)
}
#[allow(clippy::too_many_lines)] // One fixed About layout.
#[inline(never)]
fn create_about(window: HWND, state: &mut Tool) {
    let width = px(392);
    let line = state.look.unit.1;
    let body = state.look.body;
    let place = |class: &str, text: &str, style: u32, id: i32, rect: [i32; 4]| {
        let child = look::control(window, body, class, text, style, 0, id);
        // SAFETY: The child was just created by this window on this thread.
        unsafe {
            SetWindowPos(
                child,
                ptr::null_mut(),
                rect[0],
                rect[1],
                rect[2],
                rect[3],
                SWP_NOZORDER,
            );
        }
        child
    };
    let mut y = px(24 + 64 + 14);
    let name = place("STATIC", "Voyager7", 1, 21, [0, y, width, line * 2 + px(2)]);
    // SAFETY: The font outlives the control; both belong to this tool.
    unsafe {
        SendMessageW(name, WM_SETFONT, state.name as usize, 0);
        // The About art is the executable's own icon at 64 px, so they match.
        state.art = look::app_icon(px(64));
    }
    y += line * 2 + px(2);
    place("STATIC", "MrPancakes39", 1, 22, [0, y, width, line]);
    y += line + px(12);
    let version = concat!("Version ", env!("CARGO_PKG_VERSION"));
    let badge = Look::width(body, version) + px(24);
    state.badge = RECT {
        left: (width - badge) / 2,
        top: y,
        right: (width - badge) / 2 + badge,
        bottom: y + px(22),
    };
    place(
        "STATIC",
        version,
        1 | 0x200,
        26,
        [state.badge.left + px(4), y + 1, badge - px(8), px(22) - 2],
    );
    y += px(22 + 22);
    state.card = RECT {
        left: px(20),
        top: y,
        right: width - px(20),
        bottom: y + px(72),
    };
    for (row, (id, text, url)) in [(23, "Website", WEBSITE), (25, "Report an Issue", ISSUES)]
        .into_iter()
        .enumerate()
    {
        let top = y + px(36) * row as i32 + (px(36) - line - 2) / 2;
        let markup = alloc::format!("<a href=\"{url}\">{text}</a>");
        let anchor = place(
            "SysLink",
            &markup,
            WS_TABSTOP | 2,
            id,
            [px(34), top, Look::width(body, text) + px(6), line + 2],
        );
        link_colors(anchor);
    }
    y += px(72 + 14);
    place(
        "STATIC",
        "libghostty-vt (MIT) · cosmic-text (MIT) · Microsoft ConPTY (MIT)\nRun voyager7 +show-licenses for licences and credits.",
        1,
        24,
        [px(16), y, width - px(32), line * 2],
    );
    y += line * 2 + px(20);
    state.footer = y;
    let (button_width, button_height) = (state.look.x(50), state.look.y(14));
    place(
        "BUTTON",
        "OK",
        WS_TABSTOP | BS_DEFPUSHBUTTON as u32,
        1,
        [
            width - px(12) - button_width,
            y + (px(48) - button_height) / 2,
            button_width,
            button_height,
        ],
    );
}
#[allow(clippy::too_many_lines)] // One fixed About surface.
#[inline(never)]
fn paint_about(state: &Tool, window: HWND, dc: HDC) {
    let sys = look::sys;
    let mut client = RECT::default();
    // SAFETY: The tool window is live on this thread.
    unsafe {
        GetClientRect(window, &raw mut client);
    }
    let paper = sys(COLOR_WINDOW);
    let mut top = client;
    top.bottom = state.footer;
    look::fill(dc, &top, paper);
    let mut footer = client;
    footer.top = state.footer;
    look::fill(dc, &footer, sys(COLOR_BTNFACE));
    look::rule(dc, &state.look, 0, client.right, state.footer);
    let size = px(64);
    // SAFETY: The icon belongs to this tool; DrawIconEx alpha-blends it onto the DC.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::DrawIconEx(
            dc,
            (client.right - size) / 2,
            px(24),
            state.art,
            size,
            size,
            0,
            ptr::null_mut(),
            windows_sys::Win32::UI::WindowsAndMessaging::DI_NORMAL,
        );
    }
    let k = scale();
    let (badge_fill, badge_edge, card_fill, card_edge) = card_colors(state);
    let radius = if state.scheme.kind == Kind::Aero {
        3.0
    } else {
        4.0
    };
    look::rounded(
        dc,
        &state.badge,
        11.0 * k,
        paper,
        badge_fill,
        badge_edge,
        1.0,
    );
    look::rounded(
        dc,
        &state.card,
        radius * k,
        paper,
        card_fill,
        card_edge,
        1.0,
    );
    let middle = i32::midpoint(state.card.top, state.card.bottom);
    let divider = RECT {
        left: state.card.left + px(14),
        top: middle,
        right: state.card.right - 1,
        bottom: middle + 1,
    };
    look::fill(dc, &divider, card_edge);
    for (row, url) in [WEBSITE, ISSUES].into_iter().enumerate() {
        let top = state.card.top + px(36) * row as i32;
        let place = RECT {
            left: state.card.left + px(140),
            top,
            right: state.card.right - px(14),
            bottom: top + px(36),
        };
        look::text(
            dc,
            state.look.body,
            sys(COLOR_GRAYTEXT),
            &place,
            url.trim_start_matches("https://github.com/"),
            look::LINE | DT_RIGHT,
        );
    }
}
/// The version badge's and the links card's fill (top, bottom) and edge.
fn card_colors(state: &Tool) -> ([COLORREF; 2], COLORREF, [COLORREF; 2], COLORREF) {
    let sys = look::sys;
    let paper = sys(COLOR_WINDOW);
    match state.scheme.kind {
        Kind::System => (
            [sys(COLOR_BTNFACE); 2],
            sys(COLOR_WINDOWTEXT),
            [paper; 2],
            sys(if state.look.contrast {
                COLOR_WINDOWTEXT
            } else {
                COLOR_BTNSHADOW
            }),
        ),
        Kind::Aero => (
            [look::rgb([250, 252, 255]), look::rgb([215, 232, 252])],
            look::rgb([132, 172, 221]),
            [paper, look::blend(sys(COLOR_BTNFACE), paper, 50)],
            look::rgb([204, 210, 218]),
        ),
        Kind::Modern => {
            let tint = look::blend(sys(COLOR_HIGHLIGHT), paper, 12);
            (
                [tint; 2],
                tint,
                [look::blend(sys(COLOR_BTNFACE), paper, 40); 2],
                look::blend(sys(COLOR_BTNSHADOW), paper, 45),
            )
        }
    }
}
/// In dark mode the links take the theme's link colour (`LIS_DEFAULTCOLORS`:
/// the text colour `WM_CTLCOLORSTATIC` sets) instead of the system blue.
fn link_colors(anchor: HWND) {
    use windows_sys::Win32::UI::Controls::{LIF_ITEMINDEX, LIF_STATE, LIS_DEFAULTCOLORS, LITEM};
    let item = LITEM {
        mask: LIF_ITEMINDEX | LIF_STATE,
        iLink: 0,
        state: if crate::theme::dark() {
            LIS_DEFAULTCOLORS
        } else {
            0
        },
        stateMask: LIS_DEFAULTCOLORS,
        // SAFETY: The identifier and URL buffers are plain arrays.
        ..unsafe { core::mem::zeroed() }
    };
    // SAFETY: The link copies the item during the synchronous call.
    unsafe {
        SendMessageW(anchor, 0x0702, 0, (&raw const item) as isize); // LM_SETITEM
    }
}
/// The badge's text color.
fn badge_ink(state: &Tool) -> COLORREF {
    match state.scheme.kind {
        Kind::System => look::sys(COLOR_WINDOWTEXT),
        Kind::Aero => look::rgb([30, 57, 91]),
        Kind::Modern => state.look.instruction(),
    }
}
#[allow(clippy::too_many_lines)] // Native message dispatcher owns tool controls.
unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    // A new tool records the DPI it is made at (its creator's scope) before
    // its own scope would read its owner's instead.
    if message == WM_NCCREATE {
        crate::dpi::record_current(window);
    }
    let _dpi = crate::dpi::Scope::enter(window);
    // SAFETY: WM_NCCREATE transfers a stable Box to the HWND, reclaimed exactly at WM_NCDESTROY.
    unsafe {
        if let Some(result) = crate::look::minimize_owner(window, message, word) {
            return result;
        }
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
        // About moved to a monitor at another scale: it opens again there,
        // made at the new DPI, once this message has returned.
        if message == crate::dpi::WM_DPICHANGED {
            crate::look::dpi_changed(window, word, long);
            return 0;
        }
        if message == crate::dpi::DIAG_CHANGE && crate::dpi::diagnostic() {
            crate::dpi::fake_change(window, u16::try_from(word).unwrap_or(0));
            return 0;
        }
        if message == look::RESCALE {
            reopen(window, &*data);
            return 0;
        }
        let state = &mut *data;
        if message == crate::theme::changed_message() {
            let owner = GetWindow(window, GW_OWNER);
            state.look.contrast = crate::caption::high_contrast();
            state.scheme = scheme(kind(owner, state.look.contrast), state.ink);
            for brush in state.brushes {
                DeleteObject(brush);
            }
            state.brushes = [
                CreateSolidBrush(state.scheme.surface),
                CreateSolidBrush(state.scheme.field),
            ];
            if !state.palette {
                link_colors(GetDlgItem(window, 23));
                link_colors(GetDlgItem(window, 25));
            }
            return 0;
        }
        match message {
            WM_CREATE => {
                if state.palette {
                    let width = (*(long as *const CREATESTRUCTW)).cx;
                    let field = Tool::field(width);
                    let line = state.look.unit.1;
                    state.edit = look::control(
                        window,
                        state.look.body,
                        "EDIT",
                        "",
                        WS_TABSTOP | ES_AUTOHSCROLL as u32,
                        0,
                        10,
                    );
                    SetWindowPos(
                        state.edit,
                        ptr::null_mut(),
                        field.left + px(34),
                        (field.top + field.bottom - line) / 2,
                        field.right - field.left - px(44),
                        line,
                        SWP_NOZORDER,
                    );
                    SendMessageW(state.edit, EM_SETLIMITTEXT, 256, 0);
                    // EM_SETCUEBANNER: placeholder text while the search is empty.
                    SendMessageW(
                        state.edit,
                        0x1501,
                        1,
                        wide("Search commands").as_ptr() as isize,
                    );
                    state.list = look::control(
                        window,
                        state.look.body,
                        "LISTBOX",
                        "",
                        WS_TABSTOP
                            | (LBS_NOTIFY
                                | LBS_NOINTEGRALHEIGHT
                                | LBS_OWNERDRAWFIXED
                                | LBS_HASSTRINGS) as u32,
                        0,
                        11,
                    );
                    state.detail = look::control(
                        window,
                        state.look.body,
                        "STATIC",
                        "No matching commands",
                        1 | 0x200,
                        0,
                        12,
                    );
                    refresh(window, state);
                } else {
                    create_about(window, state);
                }
                0
            }
            // Composited popup: paint the complete parent during WM_PAINT, then
            // let Windows publish it with its native children in one buffered pass.
            WM_ERASEBKGND if state.palette => 1,
            WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED if state.frame.is_some() => {
                let position = &*(long as *const WINDOWPOS);
                if let Some(frame) = state.frame.as_mut() {
                    if message == WM_WINDOWPOSCHANGING {
                        frame.changing(window, position);
                    } else {
                        frame.changed(window, position);
                    }
                }
                DefWindowProcW(window, message, word, long)
            }
            WM_PAINT if state.palette => {
                let mut paint: PAINTSTRUCT = core::mem::zeroed();
                let dc = BeginPaint(window, &raw mut paint);
                paint_palette(state, window, dc);
                EndPaint(window, &raw const paint);
                0
            }
            WM_ERASEBKGND | WM_PRINTCLIENT => {
                if state.palette {
                    paint_palette(state, window, word as HDC);
                } else {
                    paint_about(state, window, word as HDC);
                }
                1
            }
            WM_MEASUREITEM => {
                let measure = &mut *(long as *mut MEASUREITEMSTRUCT);
                measure.itemHeight = state.row() as u32;
                1
            }
            WM_DRAWITEM => {
                let draw = &*(long as *const DRAWITEMSTRUCT);
                if draw.CtlType == ODT_LISTBOX {
                    draw_row(state, draw);
                }
                1
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
                let dc = word as HDC;
                let id = windows_sys::Win32::UI::WindowsAndMessaging::GetDlgCtrlID(long as HWND);
                if state.palette {
                    let field = message == WM_CTLCOLOREDIT;
                    SetTextColor(
                        dc,
                        if field {
                            state.scheme.text
                        } else {
                            state.scheme.muted
                        },
                    );
                    SetBkColor(
                        dc,
                        if field {
                            state.scheme.field
                        } else {
                            state.scheme.surface
                        },
                    );
                    return if field {
                        state.brushes[1]
                    } else {
                        state.brushes[0]
                    } as LRESULT;
                }
                SetTextColor(
                    dc,
                    match id {
                        21 => look::sys(COLOR_WINDOWTEXT),
                        26 => badge_ink(state),
                        // The links (LIS_DEFAULTCOLORS): the theme's link colour.
                        23 | 25 => crate::theme::palette().link,
                        _ => look::sys(COLOR_GRAYTEXT),
                    },
                );
                SetBkMode(dc, TRANSPARENT as i32);
                if matches!(id, 23 | 25) && crate::theme::dark() {
                    // LIS_DEFAULTCOLORS links paint their own background.
                    let fill = card_colors(state).2[0];
                    SetBkColor(dc, fill);
                    return crate::theme::brush(dc, fill) as LRESULT;
                }
                if matches!(id, 21 | 22 | 24) {
                    SetBkColor(dc, look::sys(COLOR_WINDOW));
                    return look::brush(dc, COLOR_WINDOW) as LRESULT;
                }
                GetStockObject(NULL_BRUSH) as LRESULT
            }
            WM_COMMAND if word >> 16 == EN_CHANGE as usize => {
                refresh(window, state);
                0
            }
            WM_COMMAND if word >> 16 == LBN_SELCHANGE as usize => {
                moved(window);
                0
            }
            WM_NOTIFY => {
                if let Some(result) = crate::theme::custom_draw(long) {
                    return result;
                }
                let link = &*(long as *const NMLINK);
                if matches!(link.hdr.code, NM_CLICK | NM_RETURN)
                    && matches!(link.hdr.idFrom, 23 | 25)
                {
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
