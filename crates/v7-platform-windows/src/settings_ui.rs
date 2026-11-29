//! Modeless native Settings. All HWNDs and the staging model belong to the UI thread.
//!
//! Layout: a filter and the key list (Key, Value, Source) on the left; the
//! selected key's name, source, documentation and editor on the right; a gray
//! command bar with the secondary actions on the left and Apply/Close on the
//! right. Scalar keys use a one-line edit or a drop-down list; only repeatable
//! keys use the multi-line entries editor.
use crate::look::{self, Look, wide};
use alloc::{boxed::Box, format, rc::Rc, string::String, vec, vec::Vec};
use core::{cell::RefCell, ptr};
use v7_core::settings_editor::{Editor, expected, repeatable, source_label};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{COLOR_BTNFACE, COLOR_WINDOW, HDC, InvalidateRect},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED},
        Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled, SetFocus},
        WindowsAndMessaging::{
            BS_DEFPUSHBUTTON, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL,
            CBN_SELCHANGE, CBS_DROPDOWNLIST, CREATESTRUCTW, CW_USEDEFAULT, CreateWindowExW,
            DefWindowProcW, DestroyWindow, EN_CHANGE, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE,
            ES_READONLY, ES_WANTRETURN, GW_OWNER, GWLP_USERDATA, GetClientRect, GetDlgItem,
            GetWindow, GetWindowLongPtrW, IDC_ARROW, IDYES, IsDialogMessageW, IsWindow,
            LB_ADDSTRING, LB_GETCURSEL, LB_GETTOPINDEX, LB_RESETCONTENT, LB_SETITEMDATA,
            LB_SETITEMHEIGHT, LB_SETTOPINDEX, LBN_SELCHANGE, LBS_HASSTRINGS, LBS_NOINTEGRALHEIGHT,
            LBS_NOTIFY, LBS_OWNERDRAWFIXED, LoadCursorW, MB_ICONQUESTION, MB_YESNO, MINMAXINFO,
            MSG, MessageBoxW, PostMessageW, SW_HIDE, SW_RESTORE, SW_SHOW, SendDlgItemMessageW,
            SendMessageW, SetDlgItemTextW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow,
            WM_CLOSE, WM_COMMAND, WM_CREATE, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DRAWITEM,
            WM_ERASEBKGND, WM_GETMINMAXINFO, WM_MEASUREITEM, WM_NCCREATE, WM_NCDESTROY, WM_NOTIFY,
            WM_SETREDRAW, WM_SIZE, WM_SYSCOMMAND, WNDCLASSW, WS_CLIPCHILDREN, WS_EX_CONTROLPARENT,
            WS_TABSTOP, WS_VSCROLL,
        },
    },
};
pub type Loader = fn() -> Result<(Editor, String), String>;
pub type Validator = fn(&str, &str) -> Result<(), String>;
type OpenFile = fn() -> Result<(), String>;
// Control IDs. Acceptance probes use 1, 100, 101, 103, 104, 105 and 106-108.
const APPLY: i32 = 1;
const CLOSE: i32 = 2;
const FILTER: i32 = 100;
const LIST: i32 = 101;
const DOC: i32 = 102;
const VALUE: i32 = 103;
const CHOICE: i32 = 104;
const STATUS: i32 = 105;
const RESET: i32 = 106;
const RELOAD: i32 = 107;
const OPEN: i32 = 108;
const SWATCH: i32 = 109;
const FILTER_LABEL: i32 = 110;
const LEGEND: i32 = 111;
const VALUE_LABEL: i32 = 112;
const HINT: i32 = 113;
const NAME: i32 = 115;
const SOURCE: i32 = 116;
const ENTRIES: i32 = 117;
const HEADER: i32 = 118;
/// Windows' default terminal application (ADR 0014): not a configuration
/// key, applied when chosen. Absent where Windows has no such setting.
const DEFTERM_LABEL: i32 = 119;
const DEFTERM: i32 = 120;
/// Controls of the detail pane, hidden while no key is selected.
const DETAIL: [i32; 7] = [VALUE_LABEL, VALUE, ENTRIES, CHOICE, SWATCH, HINT, RESET];
// Row flags stored as list item data.
const MODIFIED: usize = 1;
const RESTART: usize = 2;
const COLOR: usize = 4;
const PLACEHOLDER: usize = 8;
// Dialog-unit metrics (Windows UX guidelines: 7 DLU margins, 14 DLU fields and buttons).
const MARGIN: i32 = 8;
const FOOTER: i32 = 28;
const FIELD: i32 = 14;
#[derive(Debug)]
struct State {
    model: Editor,
    path: String,
    loader: Loader,
    open_file: OpenFile,
    validate: Validator,
    selected: Option<usize>,
    visible: Vec<usize>,
    updating: bool,
    look: Rc<Look>,
    /// Last Apply/Reload/Open outcome, and whether it is an error.
    status: (String, bool),
    key_width: i32,
    /// The default-terminal entries offered with their names, empty where
    /// unsupported, and the current one.
    defterm: Vec<(v7_core::default_terminal::Choice, String)>,
    defterm_current: usize,
}
// A callback retains the model if an owned modal loop destroys its HWND.
// Painting and color requests can arrive synchronously while the model is
// borrowed (control moves and text changes), so the immutable look is shared
// outside the RefCell.
struct Shared {
    state: Rc<RefCell<State>>,
    look: Rc<Look>,
    window_owns: bool,
}

fn text(w: HWND, id: i32, s: &str) {
    // SAFETY: The live child copies this terminated string synchronously.
    unsafe {
        SetDlgItemTextW(w, id, wide(s).as_ptr());
    }
}
fn child(w: HWND, id: i32) -> HWND {
    // SAFETY: Child lookup on the live parent has no preconditions.
    unsafe { GetDlgItem(w, id) }
}
fn show(w: HWND, id: i32, visible: bool) {
    // SAFETY: Visibility change of a live child on this thread.
    unsafe {
        ShowWindow(child(w, id), if visible { SW_SHOW } else { SW_HIDE });
    }
}
fn read(w: HWND, id: i32) -> String {
    // SAFETY: Querying a child on this thread neither transfers ownership nor
    // retains the bounded output buffer. Use the actual length for Win7 edits.
    let control = unsafe { GetDlgItem(w, id) };
    let length =
        unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextLengthW(control) };
    let capacity = usize::try_from(length)
        .unwrap_or(0)
        .min(v7_core::config::FILE_BYTES_MAX)
        + 1;
    let mut buffer = vec![0; capacity];
    // SAFETY: The live control writes at most this allocated buffer's length.
    let count = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW(
            control,
            buffer.as_mut_ptr(),
            i32::try_from(capacity).unwrap_or(0),
        )
    };
    String::from_utf16_lossy(
        buffer
            .get(..usize::try_from(count).unwrap_or(0))
            .unwrap_or_default(),
    )
}
/// Reuse a live owned window, otherwise load a fresh staging snapshot.
/// # Errors
/// Returns configuration or native creation failures.
#[allow(clippy::too_many_lines)] // Native creation and singleton activation transaction.
pub(crate) fn open(
    owner: HWND,
    previous: HWND,
    loader: Loader,
    open_file: OpenFile,
    validate: Validator,
) -> Result<HWND, String> {
    // SAFETY: Called only on the terminal UI thread; strings are copied by Win32.
    unsafe {
        let previous = if !previous.is_null() && IsWindow(previous) != 0 {
            previous
        } else {
            let mut found = ptr::null_mut();
            loop {
                found = windows_sys::Win32::UI::WindowsAndMessaging::FindWindowExW(
                    ptr::null_mut(),
                    found,
                    windows_sys::core::w!("Voyager7Settings"),
                    ptr::null(),
                );
                if found.is_null() {
                    break;
                }
                let mut pid = 0;
                windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                    found,
                    &raw mut pid,
                );
                if pid == windows_sys::Win32::System::Threading::GetCurrentProcessId() {
                    break;
                }
            }
            found
        };
        if !previous.is_null() {
            ShowWindow(previous, SW_RESTORE);
            SetForegroundWindow(previous);
            return Ok(previous);
        }
        let (model, path) = loader()?;
        crate::grid::load_common_controls();
        let look = Rc::new(Look::new());
        let size = (look.x(470), look.y(300));
        let key_width = key_width(&look, &model);
        let state = Rc::new(RefCell::new(State {
            model,
            path,
            loader,
            open_file,
            validate,
            selected: None,
            visible: Vec::new(),
            updating: false,
            look: look.clone(),
            status: (String::new(), false),
            key_width,
            defterm: if crate::defterm::supported() {
                crate::defterm::entries().0
            } else {
                Vec::new()
            },
            defterm_current: 0,
        }));
        let mut shared = Box::new(Shared {
            state,
            look,
            window_owns: false,
        });
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(ptr::null()),
            lpszClassName: windows_sys::core::w!("Voyager7Settings"),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            ..core::mem::zeroed()
        };
        crate::look::register(&class);
        let data = ptr::from_mut(shared.as_mut());
        let w = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class.lpszClassName,
            windows_sys::core::w!("Voyager7 Settings"),
            crate::look::OWNED_WINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            size.0,
            size.1,
            owner,
            ptr::null_mut(),
            class.hInstance,
            data.cast(),
        );
        if w.is_null() {
            return Err("Cannot create Settings window".into());
        }
        shared.window_owns = true;
        let _ = Box::into_raw(shared);
        crate::theme::frame(w);
        crate::look::show_painted(w, SW_SHOW);
        SetForegroundWindow(w);
        SetFocus(GetDlgItem(w, FILTER));
        Ok(w)
    }
}
fn key_width(look: &Look, model: &Editor) -> i32 {
    let mut width = look.x(60);
    for row in &model.rows {
        let mut key = row.key.clone();
        if row.key == "v7-conpty" {
            key.push_str(" (restart)");
        }
        width = width.max(Look::width(look.body, &key));
    }
    width + look.x(18)
}

unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: State is installed before child creation, used only on this thread,
    // and reclaimed at WM_NCDESTROY after all outstanding borrows have ended.
    unsafe {
        if let Some(result) = crate::look::minimize_owner(w, msg, wp) {
            return result;
        }
        if msg == WM_NCCREATE {
            let create = &*(lp as *const CREATESTRUCTW);
            SetWindowLongPtrW(w, GWLP_USERDATA, create.lpCreateParams as isize);
        }
        let data = GetWindowLongPtrW(w, GWLP_USERDATA) as *mut Shared;
        if data.is_null() {
            return DefWindowProcW(w, msg, wp, lp);
        }
        if msg == WM_NCDESTROY {
            SetWindowLongPtrW(w, GWLP_USERDATA, 0);
            let owned = (*data).window_owns;
            if owned {
                drop(Box::from_raw(data));
            }
            return DefWindowProcW(w, msg, wp, lp);
        }
        let state = (*data).state.clone();
        if msg == WM_CLOSE {
            close(w, &state);
            return 0;
        }
        let look = &(*data).look;
        match msg {
            WM_ERASEBKGND => {
                background(w, look, wp as HDC);
                return 1;
            }
            WM_CTLCOLORSTATIC => return color(look, wp as HDC, lp as HWND),
            WM_CTLCOLORLISTBOX => return crate::theme::field_color(wp as HDC, true),
            0x0133 => return crate::theme::field_color(wp as HDC, false), // WM_CTLCOLOREDIT
            WM_NOTIFY => {
                if let Some(result) = crate::theme::custom_draw(lp) {
                    return result;
                }
            }
            WM_COMMAND if matches!(wp >> 16, 0x0100 | 0x0200) => {
                // EN_SETFOCUS, EN_KILLFOCUS: a field's frame shows the focus.
                crate::theme::focus_moved(lp as HWND);
            }
            _ => {}
        }
        let Ok(mut s) = state.try_borrow_mut() else {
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
        WM_CREATE => {
            controls(w, s);
            refresh(w, s);
            select(w, s);
            layout(w, s);
            Some(0)
        }
        WM_SIZE => {
            layout(w, s);
            Some(0)
        }
        // Activation (opening, reopening, coming back from Windows
        // Terminal's Settings) re-reads the default terminal.
        windows_sys::Win32::UI::WindowsAndMessaging::WM_ACTIVATE if wp & 0xffff != 0 => {
            defterm_refresh(w, s);
            None
        }
        0x02e0 => {
            // WM_DPICHANGED: honor the system's suggested window rectangle.
            // SAFETY: This message carries a valid suggested RECT for this call.
            let r = unsafe { &*(lp as *const RECT) };
            // SAFETY: Position the live window; WM_SIZE follows after this callback.
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos(
                    w,
                    ptr::null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    0x0014,
                );
            }
            layout(w, s);
            Some(0)
        }
        WM_GETMINMAXINFO => {
            // SAFETY: The message supplies a live, writable MINMAXINFO.
            let info = unsafe { &mut *(lp as *mut MINMAXINFO) };
            info.ptMinTrackSize.x = s.look.x(470);
            info.ptMinTrackSize.y = s.look.y(300);
            Some(0)
        }
        WM_MEASUREITEM => {
            // SAFETY: The message supplies a live, writable MEASUREITEMSTRUCT.
            let item = unsafe { &mut *(lp as *mut MEASUREITEMSTRUCT) };
            item.itemHeight = u32::try_from(s.look.unit.1 + s.look.y(5)).unwrap_or(20);
            Some(1)
        }
        WM_DRAWITEM => {
            // SAFETY: WM_DRAWITEM supplies a live structure and DC for this call.
            let item = unsafe { &*(lp as *const DRAWITEMSTRUCT) };
            draw(w, s, item);
            Some(1)
        }
        WM_NOTIFY => {
            crate::grid::notify(w, lp, LIST);
            Some(0)
        }
        WM_COMMAND if !s.updating => {
            command(
                w,
                s,
                i32::try_from(wp & 0xffff).unwrap_or(0),
                u32::try_from((wp >> 16) & 0xffff).unwrap_or(0),
            );
            Some(0)
        }
        _ => None,
    }
}
fn close(w: HWND, state: &RefCell<State>) {
    // SAFETY: Requests target this UI thread's owned window. Defer closing
    // while another callback borrows the model; modal prompts hold no borrow.
    unsafe {
        let Ok(model) = state.try_borrow() else {
            PostMessageW(w, WM_CLOSE, 0, 0);
            return;
        };
        let dirty = model.model.dirty();
        drop(model);
        if !dirty
            || MessageBoxW(
                w,
                windows_sys::core::w!("Discard unsaved changes?"),
                windows_sys::core::w!("Voyager7 Settings"),
                MB_YESNO | MB_ICONQUESTION,
            ) == IDYES
        {
            DestroyWindow(w);
        }
    }
}

fn controls(w: HWND, s: &State) {
    let look = &s.look;
    let edit = WS_TABSTOP | ES_AUTOHSCROLL as u32;
    look::control(w, look.body, "STATIC", "&Filter:", 0, 0, FILTER_LABEL);
    let filter = look::control(w, look.body, "EDIT", "", edit, 0, FILTER);
    crate::theme::field(filter);
    crate::grid::header(w, look, HEADER);
    // Lists and long text scroll with Voyager7's own bar (`crate::scroll`),
    // which follows the app UI theme on every Windows.
    let list = WS_TABSTOP | LBS_NOTIFY as u32 | LBS_HASSTRINGS as u32;
    let list = list | LBS_NOINTEGRALHEIGHT as u32 | LBS_OWNERDRAWFIXED as u32;
    let list = look::control(w, look.body, "LISTBOX", "", list, 0, LIST);
    crate::scroll::attach(list);
    look::control(
        w,
        look.body,
        "STATIC",
        "Changed, not yet applied",
        13,
        0,
        LEGEND,
    );
    look::control(w, look.title, "STATIC", "", 0x80 | 0x4000, 0, NAME);
    look::control(w, look.body, "STATIC", "", 0x80 | 0x8000, 0, SOURCE);
    let doc = WS_TABSTOP | ES_MULTILINE as u32 | ES_READONLY as u32;
    let doc = look::control(w, look.body, "EDIT", "", doc, 0, DOC);
    crate::scroll::attach(doc);
    look::control(w, look.body, "STATIC", "&Value:", 0, 0, VALUE_LABEL);
    let value = look::control(w, look.body, "EDIT", "", edit, 0, VALUE);
    crate::theme::field(value);
    let entries = WS_TABSTOP | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32;
    let entries = entries | ES_WANTRETURN as u32;
    let entries = look::control(w, look.mono, "EDIT", "", entries, 0, ENTRIES);
    crate::theme::field(entries);
    crate::scroll::attach(entries);
    let combo = WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32;
    let choice = look::control(w, look.body, "COMBOBOX", "", combo, 0, CHOICE);
    crate::theme::subclass(choice);
    look::control(w, look.body, "STATIC", "", 13, 0, SWATCH);
    look::control(w, look.body, "STATIC", "", 0x80, 0, HINT);
    look::control(w, look.body, "STATIC", "", 13, 0, STATUS);
    buttons(w, look);
    if !s.defterm.is_empty() {
        look::control(
            w,
            look.body,
            "STATIC",
            "Default &terminal:",
            0,
            0,
            DEFTERM_LABEL,
        );
        let defterm = look::control(w, look.body, "COMBOBOX", "", combo, 0, DEFTERM);
        crate::theme::subclass(defterm);
        defterm_choices(w, s);
    }
    crate::grid::columns(w, HEADER, look, "Key:20\tValue:20\tSource:10");
    let row = isize::try_from(look.unit.1 + look.y(4)).unwrap_or(20);
    // SAFETY: Fixed owner-drawn rows; WM_MEASUREITEM arrived while the state was borrowed.
    unsafe {
        SendDlgItemMessageW(w, LIST, LB_SETITEMHEIGHT, 0, row);
    }
    // SAFETY: The editors are live; the limits are copied synchronously.
    unsafe {
        for id in [VALUE, ENTRIES] {
            SendDlgItemMessageW(w, id, 0x00c5, v7_core::config::FILE_BYTES_MAX, 0);
        }
    }
}
/// Push buttons in tab order: Reset with the editor, then the command bar.
fn buttons(w: HWND, look: &Look) {
    for (id, label) in [
        (RESET, "Reset to &default"),
        (RELOAD, "&Reload configuration"),
        (OPEN, "&Open configuration file"),
        (APPLY, "&Apply"),
        (CLOSE, "Close"),
    ] {
        let default = if id == APPLY {
            BS_DEFPUSHBUTTON as u32
        } else {
            0
        };
        look::control(w, look.body, "BUTTON", label, WS_TABSTOP | default, 0, id);
    }
}
/// Rectangles in client pixels: `[left, top, width, height]`.
use v7_core::tool_layout::Panes;
fn panes(w: HWND, look: &Look) -> Panes {
    let mut client = RECT::default();
    // SAFETY: Query of the live window into a writable local.
    unsafe {
        GetClientRect(w, &raw mut client);
    }
    v7_core::tool_layout::settings(
        client.right,
        client.bottom,
        (look.x(MARGIN), look.y(MARGIN)),
        look.x(14),
        look.y(FOOTER),
        look.x(170),
    )
}
fn place(rects: &mut Vec<(i32, [i32; 4])>, id: i32, rect: [i32; 4]) {
    rects.push((id, rect));
}
fn layout(w: HWND, s: &State) {
    let look = &s.look;
    let mut positions = Vec::new();
    let p = panes(w, look);
    let [left, top, width, height] = p.list;
    let field = look.y(FIELD);
    let label = Look::width(look.body, "Filter:") + look.x(4);
    place(
        &mut positions,
        FILTER_LABEL,
        [left, top + (field - look.unit.1) / 2, label, look.unit.1],
    );
    place(
        &mut positions,
        FILTER,
        [left + label, top, width - label, field],
    );
    let header_top = top + field + look.y(6);
    let header = look.unit.1 + look.y(6);
    let legend = look.unit.1;
    let list_top = header_top + header;
    let list_height = height - (list_top - top) - legend - look.y(4);
    place(&mut positions, HEADER, [left, header_top, width, header]);
    place(&mut positions, LIST, [left, list_top, width, list_height]);
    place(
        &mut positions,
        LEGEND,
        [left, list_top + list_height + look.y(4), width, legend],
    );
    let key = s.key_width.min(width * 50 / 100);
    let source = (width / 5).max(look.x(50));
    let value = width - key - source;
    crate::grid::widths(w, HEADER, &[key, value.max(1), source]);
    detail_layout(w, s, &p, &mut positions);
    let defterm = footer_layout(look, &p, &mut positions, &s.defterm);
    look::positions(w, &positions);
    if !s.defterm.is_empty() {
        show(w, DEFTERM_LABEL, defterm);
        show(w, DEFTERM, defterm);
    }
}
fn detail_layout(w: HWND, s: &State, p: &Panes, positions: &mut Vec<(i32, [i32; 4])>) {
    let look = &s.look;
    let [left, top, width, height] = p.detail;
    let bottom = top + height;
    let mut y = top;
    place(positions, NAME, [left, y, width, look.title_height]);
    y += look.title_height + look.y(2);
    place(positions, SOURCE, [left, y, width, look.unit.1]);
    y += look.unit.1 + look.y(6);
    let row = s.selected.and_then(|i| s.model.rows.get(i));
    let list = row.is_some_and(|r| repeatable(&r.key));
    let reserved = look.y(14) * if list { 3 } else { 2 } + 5 * look.unit.1 + look.y(24);
    let cap = (bottom - y - reserved)
        .max(look.unit.1)
        .min(look.unit.1 * if list { 5 } else { 10 });
    let content = crate::grid::wrapped_height(
        look,
        &read(w, DOC),
        width - look.x(4) - crate::scroll::width(),
    );
    let doc = content.max(look.unit.1).min(cap) + look.y(2);
    place(positions, DOC, [left, y, width, doc]);
    y += doc + look.y(8);
    place(positions, VALUE_LABEL, [left, y, width, look.unit.1]);
    y += look.unit.1 + look.y(3);
    let field = look.y(FIELD);
    let note = 3 * look.unit.1;
    let tail = look.y(4) + note + look.y(4) + field;
    let editor = if list {
        (bottom - tail - y).max(field * 2)
    } else {
        field
    };
    let swatch = if row.is_some_and(|r| is_color(&r.key)) {
        field + look.x(4)
    } else {
        0
    };
    place(positions, VALUE, [left, y, width - swatch, field]);
    place(positions, SWATCH, [left + width - field, y, field, field]);
    place(positions, ENTRIES, [left, y, width, editor]);
    place(
        positions,
        CHOICE,
        [left, y, width, field + look.unit.1 * 10],
    );
    y += editor + look.y(4);
    place(positions, HINT, [left, y, width, note]);
    place(positions, STATUS, [left, y, width, note]);
    y += note + look.y(4);
    let reset = Look::width(look.body, "Reset to default") + look.x(16);
    place(positions, RESET, [left, y, reset.max(look.x(50)), field]);
}
/// Join hard-wrapped documentation lines into paragraphs; keep blank lines,
/// list items and indented lines as they are.
fn reflow(documentation: &str) -> String {
    let mut text = String::new();
    let mut previous = "";
    for line in documentation.lines() {
        let trimmed = line.trim_start();
        let item = trimmed.starts_with(['*', '-']) || line.starts_with(' ');
        if !text.is_empty() {
            let join = !line.is_empty() && !previous.is_empty() && !item;
            text.push_str(if join { " " } else { "\r\n" });
        }
        text.push_str(line);
        previous = line;
    }
    text
}
/// Returns whether the default-terminal choice fits the command bar.
fn footer_layout(
    look: &Look,
    p: &Panes,
    positions: &mut Vec<(i32, [i32; 4])>,
    defterm: &[(v7_core::default_terminal::Choice, String)],
) -> bool {
    let field = look.y(FIELD);
    let y = p.footer + (look.y(FOOTER) - field) / 2;
    let button = |label: &str| (Look::width(look.body, label) + look.x(16)).max(look.x(50));
    let mut x = p.list[0];
    for (id, label) in [
        (RELOAD, "Reload configuration"),
        (OPEN, "Open configuration file"),
    ] {
        place(positions, id, [x, y, button(label), field]);
        x += button(label) + look.x(4);
    }
    let mut right = p.detail[0] + p.detail[2];
    for (id, label) in [(CLOSE, "Close"), (APPLY, "Apply")] {
        right -= button(label);
        place(positions, id, [right, y, button(label), field]);
        right -= look.x(4);
    }
    if defterm.is_empty() {
        return false;
    }
    // Between the configuration buttons and Apply, when it fits.
    let label = Look::width(look.body, "Default terminal:") + look.x(3);
    let combo = defterm
        .iter()
        .map(|(c, _)| Look::width(look.body, c.label()))
        .max()
        .unwrap_or(0)
        + look.x(20);
    let x = x + look.x(6);
    let text = y + (field - look.unit.1) / 2;
    place(positions, DEFTERM_LABEL, [x, text, label, look.unit.1]);
    place(positions, DEFTERM, [x + label, y, combo, look.y(120)]);
    x + label + combo <= right - look.x(6)
}
fn defterm_choices(w: HWND, s: &State) {
    // SAFETY: The live combo box copies each terminated label synchronously.
    unsafe {
        SendDlgItemMessageW(w, DEFTERM, CB_RESETCONTENT, 0, 0);
        for (_, label) in &s.defterm {
            SendDlgItemMessageW(w, DEFTERM, CB_ADDSTRING, 0, wide(label).as_ptr() as LPARAM);
        }
        SendDlgItemMessageW(w, DEFTERM, CB_SETCURSEL, s.defterm_current, 0);
        // An "Other (…)" entry may be wider than the closed box.
        let widest = s
            .defterm
            .iter()
            .map(|(_, label)| Look::width(s.look.body, label))
            .max()
            .unwrap_or(0)
            + s.look.x(12);
        SendDlgItemMessageW(w, DEFTERM, 0x0160, usize::try_from(widest).unwrap_or(0), 0);
    }
}
/// Show Windows' real current default (read live: another app may have
/// changed it), and say so when it was Voyager7 and changed elsewhere.
fn defterm_refresh(w: HWND, s: &mut State) {
    if s.defterm.is_empty() {
        return;
    }
    if let Some(name) = crate::defterm::reconcile() {
        set_status(
            w,
            s,
            format!(
                "Another app changed the default terminal to {name}. Voyager7 is no longer the default terminal."
            ),
            true,
        );
    }
    (s.defterm, s.defterm_current) = crate::defterm::entries();
    defterm_choices(w, s);
}
fn defterm_select(w: HWND, s: &mut State) {
    use v7_core::default_terminal::Choice;
    // SAFETY: Selection query of the live combo box.
    let index = unsafe { SendDlgItemMessageW(w, DEFTERM, CB_GETCURSEL, 0, 0) };
    let Some(&(choice, _)) = usize::try_from(index).ok().and_then(|i| s.defterm.get(i)) else {
        return;
    };
    if choice == crate::defterm::current() || choice == Choice::Other {
        return;
    }
    let result = crate::ipc::executable_path()
        .map_err(|e| format!("Voyager7's location is unknown (error {e})."))
        .and_then(|exe| {
            let directory = exe.rsplit_once('\\').map_or("", |(d, _)| d);
            crate::defterm::set(choice, directory, "", false)
        });
    match result {
        Ok(()) => {
            let message = match choice {
                Choice::Voyager7 => "Console programs started from now on open in Voyager7.",
                Choice::Conhost => "Console programs open in Windows Console Host.",
                Choice::WindowsTerminal => "Console programs open in Windows Terminal.",
                Choice::Windows | Choice::Other => "Windows decides where console programs open.",
            };
            defterm_refresh(w, s);
            set_status(w, s, message.into(), false);
        }
        Err(error) => {
            defterm_refresh(w, s);
            set_status(w, s, error, true);
        }
    }
}
/// White content, a gray command bar under a hairline, and a hairline
/// between the key list and the detail pane.
fn background(w: HWND, look: &Look, dc: HDC) {
    let mut client = RECT::default();
    // SAFETY: Query of the live window into a writable local.
    unsafe {
        GetClientRect(w, &raw mut client);
    }
    look::fill(dc, &client, look::sys(COLOR_WINDOW));
    let p = panes(w, look);
    let footer = RECT {
        top: p.footer,
        ..client
    };
    look::fill(dc, &footer, look::sys(COLOR_BTNFACE));
    look::rule(dc, look, 0, client.right, p.footer);
    let x = p.detail[0] - look.x(7);
    let divider = RECT {
        left: x,
        top: p.list[1],
        right: x + look.line,
        bottom: p.footer - look.y(MARGIN),
    };
    look::fill(
        dc,
        &divider,
        look::sys(windows_sys::Win32::Graphics::Gdi::COLOR_3DLIGHT),
    );
    // One frame around the column header and the key list.
    let palette = crate::theme::palette();
    let mut header = RECT::default();
    let mut list = RECT::default();
    // SAFETY: Rectangles of live children, mapped into this client area.
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowRect;
        GetWindowRect(child(w, HEADER), &raw mut header);
        GetWindowRect(crate::scroll::bar(child(w, LIST)), &raw mut list);
        let mut corners = [
            windows_sys::Win32::Foundation::POINT {
                x: header.left - 1,
                y: header.top - 1,
            },
            windows_sys::Win32::Foundation::POINT {
                x: list.right + 1,
                y: list.bottom + 1,
            },
        ];
        windows_sys::Win32::Graphics::Gdi::MapWindowPoints(
            ptr::null_mut(),
            w,
            corners.as_mut_ptr(),
            2,
        );
        let frame = RECT {
            left: corners[0].x,
            top: corners[0].y,
            right: corners[1].x,
            bottom: corners[1].y,
        };
        crate::theme::outline(dc, &frame, palette.border, palette.well);
    }
    crate::theme::frames(w, dc);
}
fn color(look: &Look, dc: HDC, control: HWND) -> LRESULT {
    use windows_sys::Win32::Graphics::Gdi::{SetBkColor, SetBkMode, SetTextColor, TRANSPARENT};
    // SAFETY: The DC and child handle come from the control's color request.
    unsafe {
        let id = windows_sys::Win32::UI::WindowsAndMessaging::GetDlgCtrlID(control);
        let ink = match id {
            NAME => look.instruction(),
            SOURCE | HINT => look::ink(true),
            _ => look::ink(false),
        };
        SetTextColor(dc, ink);
        SetBkColor(dc, look::sys(COLOR_WINDOW));
        if id != DOC {
            SetBkMode(dc, i32::try_from(TRANSPARENT).unwrap_or(1));
        }
        look::brush(dc, COLOR_WINDOW) as LRESULT
    }
}
fn is_color(key: &str) -> bool {
    v7_core::colors::KEYS.contains(&key) && key != "palette"
}
/// List cell text and flags for one row.
fn row_text(row: &v7_core::settings_editor::Row) -> (String, usize) {
    let mut flags = 0;
    if row.staged.is_some() {
        flags |= MODIFIED;
    }
    if row.key == "v7-conpty" {
        flags |= RESTART;
    }
    let value = match &row.staged {
        Some(Some(value)) => value.as_str(),
        Some(None) => "",
        None => row.value.as_str(),
    };
    let count = value.lines().filter(|l| !l.is_empty()).count();
    let shown = if matches!(row.staged, Some(None)) {
        flags |= PLACEHOLDER;
        String::from("Default")
    } else if count == 0 {
        flags |= PLACEHOLDER;
        String::from("Not set")
    } else if repeatable(&row.key) && count > 1 {
        format!("{count} entries")
    } else {
        value
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(256)
            .collect()
    };
    if is_color(&row.key) && v7_core::colors::rgb(value).is_some() {
        flags |= COLOR;
    }
    (
        format!("{}\t{shown}\t{}", row.key, source_label(&row.source)),
        flags,
    )
}
fn refresh(w: HWND, s: &mut State) {
    s.updating = true;
    let filter = read(w, FILTER).to_lowercase();
    s.visible.clear();
    let list = child(w, LIST);
    // SAFETY: Redraw is suspended around synchronous edits of the live list.
    unsafe {
        let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0);
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for (i, row) in s.model.rows.iter().enumerate() {
            if !row.key.contains(&filter) {
                continue;
            }
            let (label, flags) = row_text(row);
            let index = SendMessageW(list, LB_ADDSTRING, 0, wide(&label).as_ptr() as isize);
            SendMessageW(
                list,
                LB_SETITEMDATA,
                usize::try_from(index).unwrap_or(0),
                flags.cast_signed(),
            );
            s.visible.push(i);
        }
        if let Some(index) = s
            .selected
            .and_then(|selected| s.visible.iter().position(|i| *i == selected))
        {
            SendMessageW(list, 0x0186, index, 0);
        }
        SendMessageW(list, LB_SETTOPINDEX, usize::try_from(top).unwrap_or(0), 0);
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        InvalidateRect(list, ptr::null(), 1);
        EnableWindow(child(w, APPLY), i32::from(s.model.dirty()));
    }
    s.updating = false;
}
fn select(w: HWND, s: &mut State) {
    // SAFETY: Selection and editor controls belong to this window and thread.
    let index = unsafe { SendDlgItemMessageW(w, LIST, LB_GETCURSEL, 0, 0) };
    s.selected = usize::try_from(index)
        .ok()
        .and_then(|i| s.visible.get(i))
        .copied();
    s.updating = true;
    let Some(row) = s.selected.and_then(|i| s.model.rows.get(i)) else {
        text(w, NAME, "Settings");
        text(w, SOURCE, "");
        text(
            w,
            DOC,
            "Select a setting to see what it does and change its value. Changes are staged until you choose Apply.",
        );
        for id in DETAIL {
            show(w, id, false);
        }
        s.updating = false;
        status(w, s);
        layout(w, s);
        return;
    };
    text(w, NAME, &row.key);
    text(w, SOURCE, &source_line(row, &s.path));
    text(w, DOC, &reflow(&row.documentation));
    let value = row
        .staged
        .as_ref()
        .map_or(row.value.as_str(), |v| v.as_deref().unwrap_or(""));
    editor(w, &row.key, value);
    s.updating = false;
    status(w, s);
    layout(w, s);
}
/// Show the one editor that fits the key, with its label and hint.
fn editor(w: HWND, key: &str, value: &str) {
    let options = v7_core::settings_editor::options(key);
    let list = repeatable(key);
    let kind = (!options.is_empty(), list, !list && options.is_empty());
    show(w, CHOICE, kind.0);
    show(w, ENTRIES, kind.1);
    show(w, VALUE, kind.2);
    show(w, SWATCH, is_color(key));
    for id in [VALUE_LABEL, HINT, RESET] {
        show(w, id, true);
    }
    text(
        w,
        VALUE_LABEL,
        if list {
            "&Entries, one per line:"
        } else {
            "&Value:"
        },
    );
    let mut hint = expected(key);
    if list {
        hint.insert_str(0, "Each line is ");
    } else if let Some(first) = hint.get(..1) {
        hint = first.to_uppercase() + hint.get(1..).unwrap_or("");
    }
    if options.is_empty() {
        hint.push('.');
    } else {
        hint.clear();
    }
    if key == v7_core::window_theme::KEY && !options.iter().any(|(v, _)| *v == value) {
        hint = format!(
            "{}: dark when the terminal background is dark (now {}).",
            if value.is_empty() { "auto" } else { value },
            if crate::theme::dark() {
                "dark"
            } else {
                "light"
            }
        );
    }
    text(w, HINT, &hint);
    text(
        w,
        if list { ENTRIES } else { VALUE },
        &value.replace('\n', "\r\n"),
    );
    // SAFETY: Selection and editor controls belong to this window and thread.
    unsafe {
        SendDlgItemMessageW(w, CHOICE, CB_RESETCONTENT, 0, 0);
        for (_, label) in &options {
            SendDlgItemMessageW(w, CHOICE, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
        }
        // A value the list leaves out (`window-theme`'s default, `auto`)
        // selects nothing; the hint says what it does.
        let index = options
            .iter()
            .position(|(v, _)| *v == value)
            .map_or(usize::MAX, |i| i);
        SendDlgItemMessageW(w, CHOICE, CB_SETCURSEL, index, 0);
        InvalidateRect(child(w, SWATCH), ptr::null(), 1);
    }
}
fn source_line(row: &v7_core::settings_editor::Row, path: &str) -> String {
    if row.staged.is_some() {
        return format!("Changed. Apply saves it to {path}");
    }
    match row.source.as_str() {
        "default" => String::from("Default value"),
        "CLI override" => String::from("Set on the command line, which overrides files"),
        source => format!("Set in {}", source.replace("; ", ", ")),
    }
}
/// Show the outcome text in place of the hint while there is one.
fn status(w: HWND, s: &State) {
    let has_status = !s.status.0.is_empty();
    show(w, STATUS, has_status);
    show(w, HINT, !has_status && s.selected.is_some());
    text(w, STATUS, &s.status.0.replace('\t', " — "));
}
fn set_status(w: HWND, s: &mut State, message: String, error: bool) {
    s.status = (message, error);
    status(w, s);
    // SAFETY: Repaint request for a live child.
    unsafe {
        InvalidateRect(child(w, STATUS), ptr::null(), 1);
    }
}
fn command(w: HWND, s: &mut State, id: i32, notification: u32) {
    match id {
        FILTER if notification == EN_CHANGE => refresh(w, s),
        LIST if notification == LBN_SELCHANGE => select(w, s),
        VALUE | ENTRIES | CHOICE if notification == EN_CHANGE || notification == CBN_SELCHANGE => {
            stage(w, s, id);
        }
        RESET => {
            if let Some(row) = s.selected.and_then(|i| s.model.rows.get_mut(i)) {
                row.staged = Some(None);
            }
            refresh(w, s);
            select(w, s);
        }
        APPLY => {
            let restart = s
                .model
                .rows
                .iter()
                .any(|r| r.key == "v7-conpty" && r.staged.is_some());
            match apply(w, s) {
                Ok(()) => {
                    let mut message =
                        String::from("Saved. The terminal is reloading the configuration.");
                    if restart {
                        message.push_str(" Restart Voyager7 to apply v7-conpty.");
                    }
                    set_status(w, s, message, false);
                }
                Err(error) => set_status(w, s, error, true),
            }
        }
        DEFTERM if notification == CBN_SELCHANGE => defterm_select(w, s),
        RELOAD => reload_snapshot(w, s),
        OPEN => {
            if let Err(e) = (s.open_file)() {
                set_status(w, s, e, true);
            }
        }
        // SAFETY: The close request targets this owned window.
        CLOSE => unsafe {
            PostMessageW(w, WM_CLOSE, 0, 0);
        },
        _ => {}
    }
}
fn stage(w: HWND, s: &mut State, id: i32) {
    if let Some(row) = s.selected.and_then(|i| s.model.rows.get_mut(i)) {
        let value = if id == CHOICE {
            // The drop-down shows labels; stage the chosen value.
            // SAFETY: Selection query of the live combo box.
            let index = unsafe { SendDlgItemMessageW(w, CHOICE, CB_GETCURSEL, 0, 0) };
            let options = v7_core::settings_editor::options(&row.key);
            let Some((value, _)) = usize::try_from(index).ok().and_then(|i| options.get(i)) else {
                return;
            };
            String::from(*value)
        } else {
            read(w, id).replace("\r\n", "\n")
        };
        row.stage(value);
        text(w, SOURCE, &source_line(row, &s.path));
    }
    if !s.status.0.is_empty() {
        set_status(w, s, String::new(), false);
    }
    refresh(w, s);
    // SAFETY: Repaint request for a live child.
    unsafe {
        InvalidateRect(child(w, SWATCH), ptr::null(), 1);
    }
}
fn reload(w: HWND) {
    // SAFETY: The owned Settings window has a live terminal owner on this thread.
    unsafe {
        PostMessageW(GetWindow(w, GW_OWNER), WM_SYSCOMMAND, 0x1010, 0);
    }
}
fn apply(w: HWND, s: &mut State) -> Result<(), String> {
    let text = s.model.render()?;
    (s.validate)(&s.path, &text)?;
    let current = match crate::read_file(&s.path) {
        Ok(b) => Some(b),
        Err(2 | 3) => None,
        Err(e) => return Err(format!("Read failed: {e}")),
    };
    if s.model.changed(current.as_deref()) {
        return Err(
            "Configuration changed on disk. Use Reload configuration to refresh before applying."
                .into(),
        );
    }
    if let Some((directory, _)) = s.path.rsplit_once('\\') {
        crate::fonts::create_directory(directory);
    }
    crate::files::replace_config(&s.path, text.as_bytes())
        .map_err(|e| format!("Save failed: Windows error {e}"))?;
    let (model, path) = (s.loader)()?;
    s.model = model;
    s.path = path;
    s.selected = None;
    refresh(w, s);
    select(w, s);
    reload(w);
    Ok(())
}
/// Route modeless dialog keyboard navigation before terminal input handling.
pub(crate) fn dialog(window: HWND, message: &MSG) -> bool {
    // SAFETY: Window and message are on the same UI thread.
    unsafe {
        if window.is_null() || IsWindow(window) == 0 {
            return false;
        }
        if message.message == 0x0100
            && message.wParam == 13
            && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(16) >= 0
            && windows_sys::Win32::UI::WindowsAndMessaging::IsChild(window, message.hwnd) != 0
        {
            // Enter applies, like the default button, only while it is enabled.
            if IsWindowEnabled(GetDlgItem(window, APPLY)) != 0 {
                SendMessageW(window, WM_COMMAND, 1, 0);
            }
            return true;
        }
        IsDialogMessageW(window, message) != 0
    }
}

fn draw(w: HWND, s: &State, item: &DRAWITEMSTRUCT) {
    match i32::try_from(item.CtlID).unwrap_or(0) {
        LIST => draw_row(s, item),
        SWATCH => draw_swatch(w, s, item),
        LEGEND => {
            let look = &s.look;
            look::fill(item.hDC, &item.rcItem, look::sys(COLOR_WINDOW));
            let dot = dot_rect(look, &item.rcItem, item.rcItem.left);
            look::indicator(item.hDC, &dot, true);
            let label = RECT {
                left: dot.right + look.x(4),
                ..item.rcItem
            };
            let legend = "Changed, not yet applied";
            look::text(
                item.hDC,
                look.body,
                look::ink(true),
                &label,
                legend,
                look::LINE,
            );
        }
        STATUS => draw_status(s, item),
        _ => {}
    }
}
fn dot_rect(look: &Look, rect: &RECT, left: i32) -> RECT {
    let size = (look.unit.1 / 2).max(8);
    let top = i32::midpoint(rect.top, rect.bottom) - size / 2;
    RECT {
        left,
        top,
        right: left + size,
        bottom: top + size,
    }
}
fn draw_row(s: &State, item: &DRAWITEMSTRUCT) {
    if item.itemID == u32::MAX {
        return;
    }
    let look = &s.look;
    let selected = item.itemState & ODS_SELECTED != 0;
    let focused = item.itemState & ODS_FOCUS != 0;
    let back = if selected {
        look.selection(focused).0
    } else {
        look::sys(COLOR_WINDOW)
    };
    look::fill(item.hDC, &item.rcItem, back);
    let text = crate::grid::item_text(item.hwndItem, item.itemID);
    let mut cells = text.split('\t');
    let edges = crate::grid::edges_of(item.hwndItem, HEADER);
    let pad = look.x(3);
    let cell = |index: usize| {
        let (left, right) = edges.get(index).copied().unwrap_or((0, 0));
        RECT {
            left: item.rcItem.left + left + pad,
            right: item.rcItem.left + right - pad,
            ..item.rcItem
        }
    };
    let flags = item.itemData;
    draw_key(look, item.hDC, cell(0), cells.next().unwrap_or(""), flags);
    draw_value(look, item.hDC, cell(1), cells.next().unwrap_or(""), flags);
    let source = cells.next().unwrap_or("");
    look::text(
        item.hDC,
        look.body,
        look::ink(true),
        &cell(2),
        source,
        look::LINE,
    );
    if focused && item.itemState & ODS_NOFOCUSRECT == 0 {
        // SAFETY: The DC belongs to this draw request.
        unsafe {
            windows_sys::Win32::Graphics::Gdi::DrawFocusRect(item.hDC, &raw const item.rcItem);
        }
    }
}
/// Modified dot, key name and a restart note.
fn draw_key(look: &Look, dc: HDC, cell: RECT, key: &str, flags: usize) {
    if flags & MODIFIED != 0 {
        look::indicator(dc, &dot_rect(look, &cell, cell.left), true);
    }
    let mut name = RECT {
        left: cell.left + look.x(8),
        ..cell
    };
    look::text(dc, look.body, look::ink(false), &name, key, look::LINE);
    if flags & RESTART != 0 {
        name.left += Look::width(look.body, key) + look.x(2);
        look::text(
            dc,
            look.body,
            look::ink(true),
            &name,
            "(restart)",
            look::LINE,
        );
    }
}
/// Value with a color sample for color keys; placeholders are gray.
fn draw_value(look: &Look, dc: HDC, mut cell: RECT, value: &str, flags: usize) {
    if flags & COLOR != 0
        && let Some(rgb) = v7_core::colors::rgb(value)
    {
        let size = look.unit.1 - look.y(2);
        let top = i32::midpoint(cell.top, cell.bottom) - size / 2;
        let sample = RECT {
            left: cell.left,
            top,
            right: cell.left + size,
            bottom: top + size,
        };
        look::swatch(dc, &sample, rgb);
        cell.left = sample.right + look.x(3);
    }
    let gray = flags & PLACEHOLDER != 0;
    look::text(dc, look.body, look::ink(gray), &cell, value, look::LINE);
}
fn draw_swatch(w: HWND, s: &State, item: &DRAWITEMSTRUCT) {
    look::fill(item.hDC, &item.rcItem, look::sys(COLOR_WINDOW));
    let color = s
        .selected
        .and_then(|i| s.model.rows.get(i))
        .filter(|r| is_color(&r.key))
        .and_then(|_| v7_core::colors::rgb(&read(w, VALUE)));
    if let Some(rgb) = color {
        look::swatch(item.hDC, &item.rcItem, rgb);
    } else {
        look::frame(item.hDC, &item.rcItem);
    }
}
/// Inline outcome: an error icon and red text, or an information icon.
fn draw_status(s: &State, item: &DRAWITEMSTRUCT) {
    let look = &s.look;
    look::fill(item.hDC, &item.rcItem, look::sys(COLOR_WINDOW));
    if s.status.0.is_empty() {
        return;
    }
    let size = look.unit.1.min(16 * look.unit.1 / 15);
    let (icon, ink) = if s.status.1 {
        (look::ICON_ERROR, look.error())
    } else {
        (look::ICON_INFORMATION, look::ink(false))
    };
    look::icon(item.hDC, item.rcItem.left, item.rcItem.top, size, icon);
    let area = RECT {
        left: item.rcItem.left + size + look.x(4),
        ..item.rcItem
    };
    let wrap = windows_sys::Win32::Graphics::Gdi::DT_WORDBREAK
        | windows_sys::Win32::Graphics::Gdi::DT_NOPREFIX;
    look::text(
        item.hDC,
        look.body,
        ink,
        &area,
        &s.status.0.replace('\t', " — "),
        wrap,
    );
}

fn reload_snapshot(w: HWND, s: &mut State) {
    if !s.model.dirty()
        // SAFETY: The modal prompt is owned by this live Settings window.
        || unsafe {
            MessageBoxW(
                w,
                windows_sys::core::w!("Discard edits and reload configuration?"),
                windows_sys::core::w!("Settings"),
                MB_YESNO,
            )
        } == IDYES
    {
        // SAFETY: A modal prompt can dispatch destruction of the terminal owner.
        if unsafe { IsWindow(w) } == 0 {
            return;
        }
        match (s.loader)() {
            Ok((model, path)) => {
                s.model = model;
                s.path = path;
                s.selected = None;
                refresh(w, s);
                select(w, s);
                reload(w);
                defterm_refresh(w, s);
            }
            Err(e) => set_status(w, s, e, true),
        }
    }
}
