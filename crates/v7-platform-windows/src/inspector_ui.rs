//! Modeless terminal-owned native diagnostics. Closing hides and stops its timer.
//!
//! A gray navigation pane selects a panel; the white content pane shows the
//! panel's sheet (see `v7_core::inspector_view`) in one owner-drawn list box:
//! section headings with rules, name/value rows, mode tables with on/off
//! indicators, color swatches, and, for the event panels, a column header.
use crate::look::{self, Look, wide};
use alloc::{boxed::Box, rc::Rc, string::String, vec::Vec};
use core::{
    cell::{Cell, RefCell},
    ptr,
};
use v7_core::inspector_view as sheet;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        COLOR_BTNFACE, COLOR_WINDOW, DrawFocusRect, HDC, InvalidateRect, SetBkColor, SetBkMode,
        SetTextColor, TRANSPARENT,
    },
    UI::{
        Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED},
        WindowsAndMessaging::{
            BS_AUTOCHECKBOX, CREATESTRUCTW, CW_USEDEFAULT, CheckMenuItem, CreateWindowExW,
            DefWindowProcW, GW_OWNER, GWLP_USERDATA, GetClientRect, GetDlgItem, GetSystemMenu,
            GetWindow, GetWindowLongPtrW, IDC_ARROW, IsChild, IsDialogMessageW, IsWindow,
            KillTimer, LB_ADDSTRING, LB_DELETESTRING, LB_GETCURSEL, LB_GETITEMRECT, LB_GETTOPINDEX,
            LB_INSERTSTRING, LB_SETCURSEL, LB_SETITEMDATA, LB_SETITEMHEIGHT, LB_SETTOPINDEX,
            LBN_KILLFOCUS, LBN_SELCHANGE, LBN_SETFOCUS, LBS_HASSTRINGS, LBS_NOINTEGRALHEIGHT,
            LBS_NOTIFY, LBS_OWNERDRAWFIXED, LBS_OWNERDRAWVARIABLE, LoadCursorW, MF_BYCOMMAND,
            MF_CHECKED, MF_UNCHECKED, MINMAXINFO, MSG, PostMessageW, SW_HIDE, SW_SHOW,
            SendDlgItemMessageW, SendMessageW, SetTimer, SetWindowLongPtrW, SetWindowTextW,
            ShowWindow, WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC,
            WM_DRAWITEM, WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_MEASUREITEM, WM_NCCREATE,
            WM_NCDESTROY, WM_NOTIFY, WM_SETREDRAW, WM_SIZE, WM_SYSCOMMAND, WNDCLASSW,
            WS_CLIPCHILDREN, WS_EX_CONTROLPARENT, WS_TABSTOP,
        },
    },
};
const NAV: i32 = 100;
const CONTENT: i32 = 101;
const PAUSE: i32 = 102;
const CLEAR: i32 = 103;
const HEADER: i32 = 104;
const TITLE: i32 = 110;
const SUMMARY: i32 = 111;
/// Panel names and one-sentence descriptions, in navigation order.
const PANELS: [(&str, &str); 7] = [
    (
        "Screen",
        "Grid, cursor and terminal modes of the active screen. Updates at most 10 times a second.",
    ),
    (
        "Backend",
        "The pseudoconsole provider and the child process it runs.",
    ),
    (
        "Modes",
        "All modes in the pinned libghostty-vt mode table, plus Voyager7 Win32 input.",
    ),
    (
        "Keyboard",
        "Key events and the exact bytes sent to the application, newest last. Pause and Clear apply to Keyboard and Terminal I/O.",
    ),
    (
        "Terminal I/O",
        "Output received from the application, decoded, newest last. Pause and Clear apply to Keyboard and Terminal I/O.",
    ),
    (
        "Cells",
        "Click a cell in the terminal to see its text, colors, style and font.",
    ),
    (
        "Surface Info",
        "Physical dimensions, font and pointer position for this terminal surface.",
    ),
];
/// Window data. Painting and color requests can arrive synchronously while the
/// state is borrowed (control moves and text changes), so the immutable look
/// is shared outside the `RefCell`.
#[derive(Debug)]
struct Data {
    look: Rc<Look>,
    state: RefCell<State>,
}
#[derive(Debug)]
struct State {
    look: Rc<Look>,
    clear: isize,
    /// Kind tag and text of each content row, mirroring the list box.
    rows: Vec<(char, String)>,
    /// Current table column specification, empty for a property sheet.
    columns: String,
    /// Monospace flag per table column.
    mono: Vec<bool>,
    /// Pixel width of the name column of a property sheet.
    name_width: i32,
    panel: usize,
    rows_panel: usize,
    edited: usize,
    invalidated: usize,
    damage_mask: usize,
    drawn: Cell<usize>,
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
        crate::grid::load_common_controls();
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            lpszClassName: windows_sys::core::w!("Voyager7Inspector"),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            ..core::mem::zeroed()
        };
        crate::look::register(&class);
        let look = Rc::new(Look::new());
        let size = (look.x(470), look.y(300));
        let state = Box::new(Data {
            look: look.clone(),
            state: RefCell::new(State {
                look,
                clear: 0,
                rows: Vec::new(),
                columns: String::new(),
                mono: Vec::new(),
                name_width: 0,
                panel: usize::MAX,
                rows_panel: usize::MAX,
                edited: 0,
                invalidated: 0,
                damage_mask: 0,
                drawn: Cell::new(0),
            }),
        });
        let w = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class.lpszClassName,
            windows_sys::core::w!("Voyager7 Terminal Inspector"),
            crate::look::OWNED_WINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            size.0,
            size.1,
            owner,
            ptr::null_mut(),
            ptr::null_mut(),
            Box::into_raw(state).cast(),
        );
        if w.is_null() {
            return Err("Cannot create Terminal Inspector".into());
        }
        crate::dpi::adopt(w);
        crate::theme::frame(w);
        crate::look::show_painted(w, SW_SHOW);
        SetTimer(w, 3, 100, None);
        checked(owner, true);
        Ok(w)
    }
}
/// A new DPI (`look::RESCALE`): the look is measured again and the controls
/// made with its fonts, and the sheet shown is filled into them again.
///
/// # Safety
/// `data` is this window's live `Data`, with no reference into it held.
unsafe fn rescale(w: HWND, data: *mut Data) {
    // SAFETY: Per the contract; the state borrow ends before the look moves.
    unsafe {
        let Ok(mut s) = (*data).state.try_borrow_mut() else {
            PostMessageW(w, look::RESCALE, 0, 0);
            return;
        };
        let index = selected(w);
        let next = Rc::new(Look::new());
        // The controls go first: they hold the old look's fonts.
        look::destroy_children(w);
        let old = core::mem::replace(&mut s.look, next.clone());
        controls_create(w, &s.look);
        SendDlgItemMessageW(w, NAV, LB_SETCURSEL, index, 0);
        // The same sheet, measured and filled again with the new look.
        let rows = core::mem::take(&mut s.rows);
        let columns = core::mem::take(&mut s.columns);
        s.panel = usize::MAX;
        s.rows_panel = usize::MAX;
        panel(w, &mut s);
        if !columns.is_empty() {
            s.mono = crate::grid::columns(w, HEADER, &s.look, &columns);
        }
        s.columns = columns;
        s.name_width = name_width(&s.look, &rows);
        layout(w, &s);
        replace(w, &mut s, rows, true);
        drop(s);
        (*data).look = next;
        drop(old);
        InvalidateRect(w, ptr::null(), 1);
    }
}
fn controls_create(w: HWND, look: &Look) {
    let list = WS_TABSTOP | LBS_NOTIFY as u32 | LBS_HASSTRINGS as u32 | LBS_NOINTEGRALHEIGHT as u32;
    look::control(
        w,
        look.body,
        "LISTBOX",
        "",
        list | LBS_OWNERDRAWFIXED as u32,
        0,
        NAV,
    );
    look::control(w, look.title, "STATIC", "", 0x80, 0, TITLE);
    look::control(w, look.body, "STATIC", "", 0x80, 0, SUMMARY);
    let check = WS_TABSTOP | BS_AUTOCHECKBOX as u32;
    look::control(w, look.body, "BUTTON", "&Pause capture", check, 0, PAUSE);
    look::control(w, look.body, "BUTTON", "C&lear", WS_TABSTOP, 0, CLEAR);
    crate::grid::header(w, look, HEADER);
    // Voyager7's own scroll bar, in the app UI theme on every Windows.
    let content = list | LBS_OWNERDRAWVARIABLE as u32;
    let content = look::control(w, look.body, "LISTBOX", "", content, 0, CONTENT);
    crate::scroll::attach(content);
    for (name, _) in PANELS {
        // SAFETY: The list copies each string during the synchronous send.
        unsafe {
            SendDlgItemMessageW(w, NAV, LB_ADDSTRING, 0, wide(name).as_ptr() as isize);
        }
    }
    let height = isize::try_from(look.unit.1 + look.y(9)).unwrap_or(24);
    // SAFETY: The navigation list is live on this thread. WM_MEASUREITEM
    // arrived while the state was borrowed, so set the fixed row height here.
    unsafe {
        SendDlgItemMessageW(w, NAV, LB_SETITEMHEIGHT, 0, height);
        SendDlgItemMessageW(w, NAV, LB_SETCURSEL, 0, 0);
    }
}
fn layout(w: HWND, s: &State) {
    let look = &s.look;
    let mut r = RECT::default();
    // SAFETY: Children and writable rectangle are live on this thread.
    unsafe {
        GetClientRect(w, &raw mut r);
    }
    let nav = look.x(78);
    let left = nav + look.x(10);
    let right = (r.right - look.x(10)).max(left + 1);
    let top = look.y(7);
    let table = !s.columns.is_empty();
    let capture = matches!(selected(w), 3 | 4);
    let button = (look.x(50), look.y(14));
    let check = Look::width(look.body, "Pause capture") + look.x(16);
    let summary_top = top + look.title_height + look.y(2);
    let grid_top = summary_top + 2 * look.unit.1 + look.y(7);
    let header = if table { look.unit.1 + look.y(6) } else { 0 };
    let title_right = if table {
        right - button.0 - check - look.x(4)
    } else {
        right
    };
    let place = [
        (NAV, 0, top, nav, r.bottom - top),
        (TITLE, left, top, title_right - left, look.title_height),
        (SUMMARY, left, summary_top, right - left, 2 * look.unit.1),
        (CLEAR, right - button.0, top, button.0, button.1),
        (
            PAUSE,
            right - button.0 - check - look.x(4),
            top,
            check,
            button.1,
        ),
        (HEADER, left, grid_top, right - left, header),
        (
            CONTENT,
            left,
            grid_top + header,
            right - left,
            r.bottom - grid_top - header - look.y(7),
        ),
    ];
    let positions: Vec<_> = place
        .into_iter()
        .map(|(id, x, y, cx, cy)| (id, [x, y, cx, cy]))
        .collect();
    look::positions(w, &positions);
    for id in [PAUSE, CLEAR, HEADER] {
        // SAFETY: Children are live on this thread.
        unsafe {
            ShowWindow(
                GetDlgItem(w, id),
                if (id == HEADER && table) || (id != HEADER && capture) {
                    SW_SHOW
                } else {
                    SW_HIDE
                },
            );
        }
    }
    crate::grid::fit(w, HEADER, right - left);
    note_heights(w, s);
}
unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: State is installed before child creation, used only on this thread,
    // and reclaimed at WM_NCDESTROY. Reentrant messages fail try_borrow and fall back.
    unsafe {
        if let Some(result) = crate::look::minimize_owner(w, msg, wp) {
            return result;
        }
        if msg == WM_NCCREATE {
            let create = &*(lp as *const CREATESTRUCTW);
            SetWindowLongPtrW(w, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let data = GetWindowLongPtrW(w, GWLP_USERDATA) as *const Data;
        if data.is_null() {
            return DefWindowProcW(w, msg, wp, lp);
        }
        if msg == WM_NCDESTROY {
            SetWindowLongPtrW(w, GWLP_USERDATA, 0);
            drop(Box::from_raw(data.cast_mut()));
            return DefWindowProcW(w, msg, wp, lp);
        }
        if msg == WM_CLOSE {
            ShowWindow(w, SW_HIDE);
            KillTimer(w, 3);
            checked(GetWindow(w, GW_OWNER), false);
            return 0;
        }
        if msg == crate::dpi::WM_DPICHANGED {
            crate::look::dpi_changed(w, wp, lp);
            return 0;
        }
        if msg == crate::dpi::DIAG_CHANGE && crate::dpi::diagnostic() {
            crate::dpi::fake_change(w, u16::try_from(wp).unwrap_or(0));
            return 0;
        }
        let _dpi = crate::dpi::Scope::enter(w);
        if msg == look::RESCALE {
            rescale(w, data.cast_mut());
            return 0;
        }
        let look = &(*data).look;
        if msg == WM_NOTIFY
            && let Some(result) = crate::theme::custom_draw(lp)
        {
            return result;
        }
        match msg {
            WM_ERASEBKGND => {
                background(w, look, wp as HDC);
                return 1;
            }
            WM_CTLCOLORSTATIC | WM_CTLCOLORLISTBOX => return color(look, wp as HDC, lp as HWND),
            _ => {}
        }
        let Ok(mut s) = (*data).state.try_borrow_mut() else {
            if msg == WM_DRAWITEM {
                crate::grid::redraw_later(lp);
                return 1;
            }
            return DefWindowProcW(w, msg, wp, lp);
        };
        let result = handle(w, &mut s, msg, wp, lp);
        // Default WM_WINDOWPOSCHANGED processing sends WM_SIZE synchronously.
        // Release the borrow so that nested layout can access the model.
        drop(s);
        result.unwrap_or_else(|| DefWindowProcW(w, msg, wp, lp))
    }
}
fn handle(w: HWND, s: &mut State, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        // Read-only desktop-probe counters: changed rows, invalidated rectangles,
        // damage row mask and actual owner-draw calls. No on-screen debug UI.
        0x8044 => Some(
            isize::try_from(match wp {
                0 => s.edited,
                1 => s.invalidated,
                2 => s.damage_mask,
                3 => s.drawn.get(),
                _ => 0,
            })
            .unwrap_or(isize::MAX),
        ),
        WM_CREATE => {
            controls_create(w, &s.look);
            panel(w, s);
            layout(w, s);
            Some(0)
        }
        WM_SIZE => {
            layout(w, s);
            Some(0)
        }
        WM_GETMINMAXINFO => {
            // SAFETY: The message supplies a live, writable MINMAXINFO.
            let info = unsafe { &mut *(lp as *mut MINMAXINFO) };
            info.ptMinTrackSize.x = s.look.x(330);
            info.ptMinTrackSize.y = s.look.y(200);
            Some(0)
        }
        WM_MEASUREITEM => {
            // SAFETY: The message supplies a live, writable MEASUREITEMSTRUCT.
            let item = unsafe { &mut *(lp as *mut MEASUREITEMSTRUCT) };
            item.itemHeight = u32::try_from(row_height(&s.look, sheet::FIELD)).unwrap_or(16);
            if item.CtlID == NAV as u32 {
                item.itemHeight = u32::try_from(s.look.unit.1 + s.look.y(9)).unwrap_or(24);
            }
            Some(1)
        }
        WM_DRAWITEM => {
            // SAFETY: The message supplies a live DRAWITEMSTRUCT for this call.
            let item = unsafe { &*(lp as *const DRAWITEMSTRUCT) };
            draw(s, item);
            Some(1)
        }
        WM_NOTIFY => {
            crate::grid::notify(w, lp, CONTENT);
            Some(0)
        }
        WM_COMMAND => {
            command(w, s, wp);
            Some(0)
        }
        _ => None,
    }
}
fn command(w: HWND, s: &mut State, wp: WPARAM) {
    let id = i32::try_from(wp & 0xffff).unwrap_or(0);
    let code = u32::try_from(wp >> 16).unwrap_or(0);
    if id == CLEAR {
        s.clear += 1;
    } else if id == NAV && code == LBN_SELCHANGE {
        panel(w, s);
    } else if id == NAV && (code == LBN_SETFOCUS || code == LBN_KILLFOCUS) {
        // SAFETY: Repaint the live navigation list so its focus cue follows.
        unsafe {
            InvalidateRect(GetDlgItem(w, NAV), ptr::null(), 0);
        }
    }
}
/// Show the selected panel's title and description.
fn panel(w: HWND, s: &mut State) {
    let index = selected(w);
    if index == s.panel {
        return;
    }
    s.panel = index;
    let (title, summary) = PANELS.get(index).copied().unwrap_or(PANELS[0]);
    // SAFETY: The static controls copy these strings synchronously.
    unsafe {
        SetWindowTextW(GetDlgItem(w, TITLE), wide(title).as_ptr());
        SetWindowTextW(GetDlgItem(w, SUMMARY), wide(summary).as_ptr());
    }
}
fn selected(w: HWND) -> usize {
    // SAFETY: Query of the live navigation list on this thread.
    let index = unsafe { SendDlgItemMessageW(w, NAV, LB_GETCURSEL, 0, 0) };
    usize::try_from(index).unwrap_or(0).min(PANELS.len() - 1)
}
fn background(w: HWND, look: &Look, dc: HDC) {
    let mut client = RECT::default();
    // SAFETY: The DC belongs to this window's erase request.
    unsafe {
        GetClientRect(w, &raw mut client);
    }
    look::fill(dc, &client, look::sys(COLOR_WINDOW));
    let nav = RECT {
        right: look.x(78),
        ..client
    };
    look::fill(dc, &nav, look::sys(COLOR_BTNFACE));
    let edge = RECT {
        left: nav.right,
        right: nav.right + look.line,
        ..client
    };
    look::fill(
        dc,
        &edge,
        look::sys(windows_sys::Win32::Graphics::Gdi::COLOR_3DLIGHT),
    );
}
fn color(look: &Look, dc: HDC, control: HWND) -> LRESULT {
    // SAFETY: The DC and child handle come from the control's color request.
    unsafe {
        let id = windows_sys::Win32::UI::WindowsAndMessaging::GetDlgCtrlID(control);
        let back = if id == NAV {
            COLOR_BTNFACE
        } else {
            COLOR_WINDOW
        };
        let text = match id {
            TITLE => look.instruction(),
            SUMMARY => look::ink(true),
            _ => look::ink(false),
        };
        SetTextColor(dc, text);
        SetBkColor(dc, look::sys(back));
        SetBkMode(dc, i32::try_from(TRANSPARENT).unwrap_or(1));
        look::brush(dc, back) as LRESULT
    }
}
fn row_height(look: &Look, kind: char) -> i32 {
    if kind == sheet::HEADING {
        look.unit.1 + look.y(11)
    } else {
        look.unit.1 + look.y(5)
    }
}
fn draw(s: &State, item: &DRAWITEMSTRUCT) {
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, SRCCOPY,
        SelectObject, SetWindowOrgEx,
    };
    let r = item.rcItem;
    if item.CtlID == CONTENT as u32 {
        s.drawn.set(s.drawn.get().saturating_add(1));
    }
    // SAFETY: The temporary bitmap and DC belong to this synchronous draw call.
    unsafe {
        let dc = CreateCompatibleDC(item.hDC);
        let bitmap = CreateCompatibleBitmap(
            item.hDC,
            (r.right - r.left).max(1),
            (r.bottom - r.top).max(1),
        );
        if dc.is_null() || bitmap.is_null() {
            if !dc.is_null() {
                DeleteDC(dc);
            }
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            draw_row(s, item);
            return;
        }
        let previous = SelectObject(dc, bitmap);
        SetWindowOrgEx(dc, r.left, r.top, ptr::null_mut());
        let mut buffered = *item;
        buffered.hDC = dc;
        draw_row(s, &buffered);
        BitBlt(
            item.hDC,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            dc,
            r.left,
            r.top,
            SRCCOPY,
        );
        SelectObject(dc, previous);
        DeleteObject(bitmap);
        DeleteDC(dc);
    }
}
fn draw_row(s: &State, item: &DRAWITEMSTRUCT) {
    if item.itemID == u32::MAX {
        return;
    }
    let text = crate::grid::item_text(item.hwndItem, item.itemID);
    let selected = item.itemState & ODS_SELECTED != 0;
    if item.CtlID == NAV as u32 {
        let (back, ink) = s.look.selection(true);
        let back = if selected {
            back
        } else {
            look::sys(COLOR_BTNFACE)
        };
        look::fill(item.hDC, &item.rcItem, back);
        let mut rect = item.rcItem;
        rect.left += s.look.x(8);
        look::text(item.hDC, s.look.body, ink, &rect, &text, look::LINE);
    } else {
        let kind = char::from(u8::try_from(item.itemData).unwrap_or(b'F'));
        let plain = matches!(kind, sheet::HEADING | sheet::NOTE | sheet::COLUMNS);
        let back = if selected && !plain {
            s.look.selection(item.itemState & ODS_FOCUS != 0).0
        } else {
            look::sys(COLOR_WINDOW)
        };
        look::fill(item.hDC, &item.rcItem, back);
        crate::grid::draw_row(s.into(), item, kind, &text);
    }
    if item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0 {
        // SAFETY: The DC belongs to this draw request.
        unsafe {
            DrawFocusRect(item.hDC, &raw const item.rcItem);
        }
    }
}
impl<'a> From<&'a State> for crate::grid::Style<'a> {
    fn from(s: &'a State) -> Self {
        crate::grid::Style {
            look: &s.look,
            name_width: s.name_width,
            mono: &s.mono,
            header: HEADER,
        }
    }
}
/// Replace the shown sheet, keeping unchanged leading rows and the scroll position.
pub(crate) fn update(w: HWND, text: &str) {
    // SAFETY: The window is live on this thread; its state outlives this call.
    let data = unsafe { GetWindowLongPtrW(w, GWLP_USERDATA) } as *const Data;
    // SAFETY: Non-null user data is the Data installed at creation.
    let Some(Ok(mut s)) = (unsafe { data.as_ref() }).map(|d| d.state.try_borrow_mut()) else {
        return;
    };
    panel(w, &mut s);
    let mut rows: Vec<(char, String)> = Vec::new();
    let mut columns = String::new();
    for line in text.lines() {
        let mut characters = line.chars();
        let Some(kind) = characters.next() else {
            continue;
        };
        if kind == sheet::COLUMNS {
            columns = String::from(characters.as_str());
        } else if rows.len() < 4096 {
            rows.push((kind, String::from(characters.as_str())));
        }
    }
    if columns != s.columns {
        s.mono = crate::grid::columns(w, HEADER, &s.look, &columns);
        s.columns = columns;
        layout(w, &s);
    }
    let width = name_width(&s.look, &rows);
    let resized = width != s.name_width;
    s.name_width = width;
    replace(w, &mut s, rows, resized);
}
fn name_width(look: &Look, rows: &[(char, String)]) -> i32 {
    let mut width = look.x(70);
    for (kind, text) in rows {
        if matches!(
            *kind,
            sheet::FIELD | sheet::CODE | sheet::COLOR | sheet::FLAG
        ) && let Some((name, _)) = text.split_once('\t')
        {
            width = width.max(Look::width(look.body, name) + look.x(14));
        }
    }
    width.min(look.x(150))
}
fn replace(w: HWND, s: &mut State, rows: Vec<(char, String)>, resized: bool) {
    use windows_sys::Win32::Graphics::Gdi::{
        CreateRectRgn, DeleteObject, GetUpdateRgn, InvalidateRgn, ValidateRect,
    };
    let list = child(w, CONTENT);
    let switched = s.rows_panel != s.panel;
    let diff = crate::inspector_model::changes(&s.rows, &rows, !switched && !s.columns.is_empty());
    if !switched
        && !resized
        && diff.removed == 0
        && diff.changed.is_empty()
        && s.rows.len() == rows.len()
    {
        return;
    }
    let follow = !switched && !s.columns.is_empty() && at_end(list, s.rows.len());
    // SAFETY: Suppress native list-box mutation paints, preserve any preexisting
    // update region, then invalidate precisely the rows whose pixels changed.
    unsafe {
        let saved = CreateRectRgn(0, 0, 0, 0);
        if !saved.is_null() {
            GetUpdateRgn(list, saved, 0);
        }
        let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0);
        let selected = SendMessageW(list, LB_GETCURSEL, 0, 0);
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        let mut count = s.rows.len();
        for _ in 0..diff.removed {
            SendMessageW(list, LB_DELETESTRING, 0, 0);
            count -= 1;
        }
        let mut structural = switched
            || resized
            || top < isize::try_from(diff.removed).unwrap_or(0)
            || count > rows.len();
        for index in (rows.len()..count).rev() {
            SendMessageW(list, LB_DELETESTRING, index, 0);
        }
        count = count.min(rows.len());
        structural |= put_changes(list, s, &rows, &diff.changed, count);
        structural |= restore_view(
            list,
            (selected, top),
            diff.removed,
            rows.len(),
            switched,
            follow,
        );
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        if !saved.is_null() {
            ValidateRect(list, ptr::null());
            InvalidateRgn(list, saved, 0);
            DeleteObject(saved);
        }
        if structural {
            let mut client = RECT::default();
            GetClientRect(list, &raw mut client);
            // Panel switches and shrinking models must erase the now-empty tail.
            InvalidateRect(list, &raw const client, 1);
            s.invalidated = s.invalidated.saturating_add(1);
        } else {
            for &index in &diff.changed {
                invalidate_row(list, s, index);
            }
        }
    }
    s.rows = rows;
    s.rows_panel = s.panel;
}
fn put_changes(
    list: HWND,
    s: &mut State,
    rows: &crate::inspector_model::Rows,
    changed: &[usize],
    mut count: usize,
) -> bool {
    let mut resized = false;
    s.damage_mask = 0;
    for &index in changed {
        if let Some((kind, text)) = rows.get(index) {
            resized |= put_row(list, s, index, *kind, text, index < count);
            count = count.max(index + 1);
            s.edited = s.edited.saturating_add(1);
            s.damage_mask |= 1_usize
                .checked_shl(u32::try_from(index).unwrap_or(u32::MAX))
                .unwrap_or(0);
        }
    }
    resized
}
fn restore_view(
    list: HWND,
    (selected, top): (isize, isize),
    removed: usize,
    len: usize,
    switched: bool,
    follow: bool,
) -> bool {
    let removed = isize::try_from(removed).unwrap_or(0);
    let selection = if switched || selected < removed {
        -1
    } else {
        selected - removed
    };
    let target = if switched {
        0
    } else if follow {
        isize::try_from(len).unwrap_or(0) - 1
    } else {
        (top - removed).max(0)
    };
    // SAFETY: Restore anchors after editing strings in the same live list.
    unsafe {
        if SendMessageW(list, LB_GETCURSEL, 0, 0) != selection {
            SendMessageW(
                list,
                LB_SETCURSEL,
                usize::try_from(selection).unwrap_or(usize::MAX),
                0,
            );
        }
        if SendMessageW(list, LB_GETTOPINDEX, 0, 0) != target {
            SendMessageW(
                list,
                LB_SETTOPINDEX,
                usize::try_from(target.max(0)).unwrap_or(0),
                0,
            );
        }
        SendMessageW(list, LB_GETTOPINDEX, 0, 0) != (top - removed).max(0)
    }
}
/// Replace one native string at its own index; all other strings stay in place.
fn put_row(list: HWND, s: &State, index: usize, kind: char, text: &str, existing: bool) -> bool {
    let height = if kind == sheet::NOTE {
        crate::grid::note_height(list, &s.look, text)
    } else {
        row_height(&s.look, kind)
    };
    let mut old = RECT::default();
    // SAFETY: Index and strings belong to the live bounded row model.
    unsafe {
        if existing {
            SendMessageW(list, LB_GETITEMRECT, index, (&raw mut old) as isize);
            SendMessageW(list, LB_DELETESTRING, index, 0);
        }
        SendMessageW(list, LB_INSERTSTRING, index, wide(text).as_ptr() as isize);
        SendMessageW(list, LB_SETITEMDATA, index, kind as isize);
        SendMessageW(list, LB_SETITEMHEIGHT, index, height as isize);
    }
    existing && old.bottom - old.top != height
}
fn invalidate_row(list: HWND, s: &mut State, index: usize) {
    let mut rect = RECT::default();
    let mut client = RECT::default();
    // SAFETY: Read the row's bounds and repaint without a background erase.
    unsafe {
        SendMessageW(list, LB_GETITEMRECT, index, (&raw mut rect) as isize);
        GetClientRect(list, &raw mut client);
        if rect.bottom > 0 && rect.top < client.bottom {
            InvalidateRect(list, &raw const rect, 0);
            s.invalidated = s.invalidated.saturating_add(1);
        }
    }
}

fn child(w: HWND, id: i32) -> HWND {
    // SAFETY: Child lookup on the live parent has no preconditions.
    unsafe { GetDlgItem(w, id) }
}
/// Whether the last row is fully visible, so new events should stay in view.
fn at_end(list: HWND, count: usize) -> bool {
    if count == 0 {
        return true;
    }
    let mut item = RECT::default();
    let mut client = RECT::default();
    // SAFETY: Queries of the live list into writable locals.
    unsafe {
        SendMessageW(list, LB_GETITEMRECT, count - 1, (&raw mut item) as isize);
        GetClientRect(list, &raw mut client);
    }
    item.bottom <= client.bottom + 1
}
/// Notes wrap, so their heights follow the list width.
fn note_heights(w: HWND, s: &State) {
    let list = child(w, CONTENT);
    for (index, (kind, text)) in s.rows.iter().enumerate() {
        if *kind == sheet::NOTE {
            let height = crate::grid::note_height(list, &s.look, text);
            // SAFETY: Synchronous height change of a live list item.
            unsafe {
                SendMessageW(list, LB_SETITEMHEIGHT, index, height as isize);
            }
        }
    }
}
pub(crate) fn controls(w: HWND) -> (usize, bool, isize) {
    // SAFETY: Queries are synchronous on this UI thread.
    let data = unsafe { GetWindowLongPtrW(w, GWLP_USERDATA) } as *const Data;
    // SAFETY: Non-null user data is the Data installed at creation.
    let clear = unsafe { data.as_ref() }
        .and_then(|data| data.state.try_borrow().ok())
        .map_or(0, |state| state.clear);
    // SAFETY: Queries are synchronous on this UI thread.
    let paused = unsafe { SendDlgItemMessageW(w, PAUSE, 0x00f0, 0, 0) } == 1;
    (selected(w), paused, clear)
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
