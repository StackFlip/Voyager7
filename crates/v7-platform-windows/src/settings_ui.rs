//! Modeless native Settings. All HWNDs and the staging model belong to the UI thread.
//!
//! Layout A ("compact + categories", owner-approved 2026-11-29): a filter
//! over a category tree and the compact key list (Key, Value, Source); the
//! tree only filters the list ("All settings" is every key, and the filter
//! searches the chosen category). On the right, the selected key's name,
//! source, documentation and its typed editor (`settings_edit`). A gray
//! command bar holds the secondary actions on the left and Apply/Close on
//! the right. Everything follows the app UI theme (`crate::theme`).
//!
//! Extension point: a category whose pane is a dedicated editor
//! (`Category::custom`, for the shell-profile editor in `Profiles`) plugs in
//! at `custom_pane`.
use crate::look::{self, Look, wide};
use crate::native;
use crate::settings_edit::{self as edit, Change};
use crate::settings_profiles as profiles;
use alloc::{boxed::Box, format, rc::Rc, string::String, vec::Vec};
use core::{
    cell::RefCell,
    ptr,
    sync::atomic::{AtomicU8, Ordering},
};
use v7_core::{
    settings_category::{Category, TREE, shows},
    settings_editor::{Editor, expected, source_label},
};
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{COLOR_BTNFACE, COLOR_WINDOW, HDC, InvalidateRect},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED},
        Input::KeyboardAndMouse::{EnableWindow, IsWindowEnabled, SetFocus},
        WindowsAndMessaging::{
            BS_DEFPUSHBUTTON, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT, CB_SETCURSEL,
            CBN_SELCHANGE, CBS_DROPDOWNLIST, CREATESTRUCTW, CW_USEDEFAULT, CreateWindowExW,
            DefWindowProcW, DestroyWindow, EN_CHANGE, ES_AUTOHSCROLL, ES_MULTILINE, ES_READONLY,
            GW_OWNER, GWLP_USERDATA, GetClientRect, GetDlgItem, GetWindow, GetWindowLongPtrW,
            IDC_ARROW, IDYES, IsDialogMessageW, IsWindow, LB_ADDSTRING, LB_GETCURSEL,
            LB_GETTOPINDEX, LB_RESETCONTENT, LB_SETCURSEL, LB_SETITEMDATA, LB_SETITEMHEIGHT,
            LB_SETTOPINDEX, LBN_SELCHANGE, LBS_HASSTRINGS, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY,
            LBS_OWNERDRAWFIXED, LoadCursorW, MB_ICONQUESTION, MB_YESNO, MINMAXINFO, MSG,
            MessageBoxW, PostMessageW, SW_HIDE, SW_RESTORE, SW_SHOW, SendDlgItemMessageW,
            SendMessageW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow, WM_CLOSE, WM_COMMAND,
            WM_CREATE, WM_CTLCOLORLISTBOX, WM_CTLCOLORSTATIC, WM_DRAWITEM, WM_ERASEBKGND,
            WM_GETMINMAXINFO, WM_MEASUREITEM, WM_NCCREATE, WM_NCDESTROY, WM_NOTIFY, WM_SETREDRAW,
            WM_SIZE, WM_SYSCOMMAND, WNDCLASSW, WS_CLIPCHILDREN, WS_EX_CONTROLPARENT, WS_TABSTOP,
            WS_VSCROLL,
        },
    },
};
pub type Loader = fn() -> Result<(Editor, String), String>;
pub type Validator = fn(&str, &str) -> Result<(), String>;
type OpenFile = fn() -> Result<(), String>;
// Control IDs. Acceptance probes use 1, 100, 101, 103, 104, 105 and 106-108;
// the editors' are in `settings_edit`.
const APPLY: i32 = 1;
const CLOSE: i32 = 2;
const FILTER: i32 = 100;
const LIST: i32 = 101;
const DOC: i32 = 102;
const STATUS: i32 = 105;
const RESET: i32 = 106;
const RELOAD: i32 = 107;
const OPEN: i32 = 108;
const FILTER_LABEL: i32 = 110;
const LEGEND: i32 = 111;
const VALUE_LABEL: i32 = 112;
const HINT: i32 = 113;
const NAME: i32 = 115;
const SOURCE: i32 = 116;
const HEADER: i32 = 118;
/// Windows' default terminal application (ADR 0014): not a configuration
/// key, applied when chosen. Absent where Windows has no such setting.
const DEFTERM_LABEL: i32 = 119;
const DEFTERM: i32 = 120;
/// The category tree.
const TREE_LIST: i32 = 121;
// Row flags stored as list item data.
const MODIFIED: usize = 1;
const RESTART: usize = 2;
const COLOR: usize = 4;
const PLACEHOLDER: usize = 8;
// Controls are 14 dialog units tall (Windows UX guidelines): buttons, text
// boxes and drop-downs alike. Margins, gutters and gaps come from the
// spacing scale (`look::space`).
const FIELD: i32 = 14;
/// The category last shown, for the next Settings window of this process.
static CATEGORY: AtomicU8 = AtomicU8::new(0);
/// The Profiles pane is shown: the key list's frame is not painted.
static CUSTOM: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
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
    /// Each offered terminal's icon, publisher and version, read once.
    defterm_info: Vec<crate::defterm_list::Info>,
    category: Category,
    editor: edit::Editor,
    /// The Profiles category's editor, loaded when first shown.
    profiles: Option<profiles::Pane>,
    profile_loader: profiles::Loader,
    /// The controls are Windows' own (`crate::native`), as created.
    native: bool,
    /// The description shown (documentation Markdown).
    doc: String,
    /// A modal dialog a command asked for, run once the command's borrow
    /// of the model ends (`run_dialog`).
    dialog: Option<Dialog>,
}
/// A modal dialog a command asked for. Its loop paints this window, and
/// owner-drawn rows, buttons and frames need the model: run with the model
/// borrowed, the window behind it stayed unpainted (the closed Open
/// dialog's pixels showed through on Windows 7 without composition). So
/// `proc` runs it after the command returns, then applies the choice.
#[derive(Clone, Copy, Debug)]
enum Dialog {
    /// A Profiles picker: Browse…, Change… or Pick… (the button's id).
    Profile(i32),
    /// Pick colour… for the value.
    Colour,
    /// A palette entry's colour, from its current one.
    Palette(usize, Option<[u8; 3]>),
    /// "Discard edits and reload configuration?"
    Reload,
    /// Open the configuration file in an editor (Windows may prompt).
    Open,
}
/// Posted after a theme change: rebuild the controls for the new look.
const REBUILD: u32 = 0x8031;
// A callback retains the model if an owned modal loop destroys its HWND.
// Painting and color requests can arrive synchronously while the model is
// borrowed (control moves and text changes), so the immutable look is shared
// outside the RefCell.
struct Shared {
    state: Rc<RefCell<State>>,
    look: Rc<Look>,
    window_owns: bool,
}

fn show(w: HWND, id: i32, visible: bool) {
    // SAFETY: Visibility change of a live child on this thread.
    unsafe {
        ShowWindow(look::child(w, id), if visible { SW_SHOW } else { SW_HIDE });
    }
}
fn send(w: HWND, id: i32, message: u32, word: usize, long: isize) -> isize {
    // SAFETY: Messages to live children of this window on its thread.
    unsafe { SendDlgItemMessageW(w, id, message, word, long) }
}
/// The open Settings window of this process, if any.
fn existing(previous: HWND) -> HWND {
    // SAFETY: Window queries on this thread; nothing is retained.
    unsafe {
        if !previous.is_null() && IsWindow(previous) != 0 {
            return previous;
        }
        let mut found = ptr::null_mut();
        loop {
            found = windows_sys::Win32::UI::WindowsAndMessaging::FindWindowExW(
                ptr::null_mut(),
                found,
                windows_sys::core::w!("Voyager7Settings"),
                ptr::null(),
            );
            if found.is_null() {
                return found;
            }
            let mut pid = 0;
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                found,
                &raw mut pid,
            );
            if pid == windows_sys::Win32::System::Threading::GetCurrentProcessId() {
                return found;
            }
        }
    }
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
    profile_loader: profiles::Loader,
) -> Result<HWND, String> {
    // SAFETY: Called only on the terminal UI thread; strings are copied by Win32.
    unsafe {
        let previous = existing(previous);
        if !previous.is_null() {
            ShowWindow(previous, SW_RESTORE);
            SetForegroundWindow(previous);
            return Ok(previous);
        }
        let (model, path) = loader()?;
        crate::grid::load_common_controls();
        let look = Rc::new(Look::new());
        let size = (look.x(550), look.y(360));
        let key_width = key_width(&look, &model);
        let category = TREE
            .get(usize::from(CATEGORY.load(Ordering::Relaxed)))
            .copied()
            .unwrap_or(Category::Appearance);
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
            defterm: if crate::defterm::available() {
                crate::defterm::entries().0
            } else {
                Vec::new()
            },
            defterm_current: 0,
            defterm_info: Vec::new(),
            category,
            editor: edit::Editor::default(),
            profiles: None,
            profile_loader,
            native: native::on(),
            doc: String::new(),
            dialog: None,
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
        crate::dpi::adopt(w);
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
            rescale(w, data);
            return 0;
        }
        let state = (*data).state.clone();
        if msg == crate::theme::changed_message() {
            // The model may be borrowed now; rebuild from the queue.
            PostMessageW(w, REBUILD, 0, 0);
        }
        if msg == WM_CLOSE {
            close(w, &state);
            return 0;
        }
        if let Some(result) = paint_message(w, &(*data).look, msg, wp, lp) {
            return result;
        }
        let Ok(mut s) = state.try_borrow_mut() else {
            if msg == WM_DRAWITEM {
                crate::grid::redraw_later(lp);
                return 1;
            }
            return DefWindowProcW(w, msg, wp, lp);
        };
        let result = handle(w, &mut s, msg, wp, lp);
        let modal = s.dialog.take();
        // Default WM_WINDOWPOSCHANGED processing sends WM_SIZE synchronously.
        // Release the borrow so that nested layout can access the model.
        drop(s);
        if let Some(modal) = modal {
            run_dialog(w, &state, modal);
        }
        result.unwrap_or_else(|| DefWindowProcW(w, msg, wp, lp))
    }
}
/// Painting and colour requests, answered without the model.
fn paint_message(w: HWND, look: &Look, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_ERASEBKGND => {
            background(w, look, wp as HDC);
            Some(1)
        }
        WM_CTLCOLORSTATIC => Some(color(look, wp as HDC, lp as HWND)),
        WM_CTLCOLORLISTBOX => Some(crate::theme::field_color(wp as HDC, true)),
        0x0133 => Some(crate::theme::field_color(wp as HDC, false)), // WM_CTLCOLOREDIT
        WM_NOTIFY => crate::theme::custom_draw(lp),
        WM_COMMAND if matches!(wp >> 16, 0x0100 | 0x0200 | 4 | 5) => {
            // EN_/LBN_SETFOCUS and KILLFOCUS: a field's frame shows the focus.
            crate::theme::focus_moved(lp as HWND);
            None
        }
        _ => None,
    }
}
#[allow(clippy::too_many_lines)] // One arm per message.
fn handle(w: HWND, s: &mut State, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_CREATE => {
            controls(w, s);
            defterm_choices(w, s);
            refresh(w, s);
            select(w, s);
            layout(w, s);
            classic(w);
            Some(0)
        }
        REBUILD => {
            rebuild(w, s);
            Some(0)
        }
        crate::settings_keys::CAPTURED => {
            let code = u32::try_from(wp).unwrap_or(u32::MAX);
            let mods = u16::try_from(lp).unwrap_or(0);
            if crate::settings_keys::captured(w, &mut s.editor.keys, code, mods) {
                stage(w, s);
            }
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
            item.itemHeight = u32::try_from(s.look.unit.1 + look::space(look::GAP)).unwrap_or(20);
            Some(1)
        }
        WM_DRAWITEM => {
            // SAFETY: WM_DRAWITEM supplies a live structure and DC for this call.
            let item = unsafe { &*(lp as *const DRAWITEMSTRUCT) };
            draw(w, s, item);
            Some(1)
        }
        WM_NOTIFY => Some(notify(w, s, lp)),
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
/// Column resizes, and the spin button (`UDN_DELTAPOS`), which steps the
/// value and never moves its own position.
fn notify(w: HWND, s: &mut State, lp: LPARAM) -> LRESULT {
    use windows_sys::Win32::UI::Controls::{NMHDR, NMUPDOWN, UDN_DELTAPOS};
    // SAFETY: WM_NOTIFY carries a live NMHDR for this call.
    let header = unsafe { &*(lp as *const NMHDR) };
    if header.code == UDN_DELTAPOS {
        // SAFETY: UDN_DELTAPOS carries an NMUPDOWN.
        let delta = unsafe { (*(lp as *const NMUPDOWN)).iDelta };
        if edit::spin(w, &s.editor, delta.signum()) == Change::Value {
            stage(w, s);
        }
        return 1;
    }
    // NM_CLICK, NM_RETURN on the selected profile's file.
    if header.idFrom == profiles::LINK as usize
        && matches!(header.code, 0xffff_fffe | 0xffff_fffc)
        && let Some(pane) = &s.profiles
    {
        profiles::open_file(w, pane);
        return 0;
    }
    crate::grid::notify(w, lp, LIST);
    0
}
fn close(w: HWND, state: &RefCell<State>) {
    // SAFETY: Requests target this UI thread's owned window. Defer closing
    // while another callback borrows the model; modal prompts hold no borrow.
    unsafe {
        let Ok(model) = state.try_borrow() else {
            PostMessageW(w, WM_CLOSE, 0, 0);
            return;
        };
        let dirty = dirty(&model);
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

/// Create the controls in tab order: filter, categories, list, the detail
/// pane and its editor, then the command bar.
fn controls(w: HWND, s: &State) {
    let look = &s.look;
    let edit_style = WS_TABSTOP | ES_AUTOHSCROLL as u32;
    look::control(w, look.body, "STATIC", "&Filter:", 0, 0, FILTER_LABEL);
    native::field(w, look.body, "EDIT", edit_style, FILTER, false);
    cue(w, s.category);
    let list = WS_TABSTOP | LBS_NOTIFY as u32 | LBS_HASSTRINGS as u32;
    let list = list | LBS_NOINTEGRALHEIGHT as u32 | LBS_OWNERDRAWFIXED as u32;
    let tree = native::field(w, look.body, "LISTBOX", list, TREE_LIST, true);
    native::track(tree);
    for category in TREE {
        send(
            w,
            TREE_LIST,
            LB_ADDSTRING,
            0,
            wide(category.label()).as_ptr() as isize,
        );
    }
    let index = TREE.iter().position(|c| *c == s.category).unwrap_or(0);
    send(w, TREE_LIST, LB_SETCURSEL, index, 0);
    crate::grid::header(w, look, HEADER);
    // The key list sits under its column header inside one frame that the
    // window paints (`background`). Lists and long text scroll with
    // Windows' bar in the light theme and Voyager7's own in the dark one
    // (`crate::native`).
    let scroll = if native::on() { WS_VSCROLL } else { 0 };
    let keys = look::control(w, look.body, "LISTBOX", "", list | scroll, 0, LIST);
    if scroll == 0 {
        crate::scroll::attach(keys);
    }
    native::track(keys);
    let legend = "Changed, not yet applied";
    look::control(w, look.body, "STATIC", legend, 13, 0, LEGEND);
    look::control(w, look.title, "STATIC", "", 0x80 | 0x4000, 0, NAME);
    look::control(w, look.body, "STATIC", "", 0x80 | 0x8000, 0, SOURCE);
    let doc = WS_TABSTOP | ES_MULTILINE as u32 | ES_READONLY as u32 | scroll;
    let doc = crate::doc_view::create(w, look, doc, DOC);
    if scroll == 0 {
        crate::scroll::attach(doc);
    }
    look::control(w, look.body, "STATIC", "&Value:", 0, 0, VALUE_LABEL);
    edit::create(w, look);
    look::control(w, look.body, "STATIC", "", 0x80, 0, HINT);
    look::control(w, look.body, "STATIC", "", 13, 0, STATUS);
    profiles::create(w, look);
    buttons(w, look);
    if !s.defterm.is_empty() {
        let label = "Default &terminal:";
        look::control(w, look.body, "STATIC", label, 0, 0, DEFTERM_LABEL);
        // CBS_OWNERDRAWFIXED | CBS_HASSTRINGS: icons and a second line.
        let combo = WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32 | 0x0010 | 0x0200;
        native::field(w, look.body, "COMBOBOX", combo, DEFTERM, false);
        // CB_SETITEMHEIGHT: the closed box as tall as the buttons beside
        // it, then the rows of the open list.
        native::fit_combo(w, DEFTERM, look.y(FIELD));
        let rows = (look.unit.1 * 2 + look.y(6)).max(crate::defterm_list::icon_size(look) + 4);
        send(w, DEFTERM, 0x0153, 0, rows as isize);
    }
    crate::grid::columns(w, HEADER, look, "Key:20\tValue:20\tSource:10");
    // Rows: the line with a gap around it; the tree's a little roomier.
    let row = isize::try_from(look.unit.1 + look::space(look::GAP)).unwrap_or(20);
    let tree_row = isize::try_from(look.unit.1 + look::space(look::GUTTER)).unwrap_or(22);
    // Fixed owner-drawn rows; WM_MEASUREITEM arrived while the state was borrowed.
    send(w, LIST, LB_SETITEMHEIGHT, 0, row);
    send(w, TREE_LIST, LB_SETITEMHEIGHT, 0, tree_row);
    // EM_SETLIMITTEXT: the editor never holds more than a config file.
    send(w, edit::VALUE, 0x00c5, v7_core::config::FILE_BYTES_MAX, 0);
}
/// The theme switched between Windows' own controls and Voyager7's dark
/// ones: a list's scroll bar and a field's edge are fixed at creation, so
/// make the controls again and show the same state.
fn rebuild(w: HWND, s: &mut State) {
    if s.native == native::on() {
        return;
    }
    s.native = native::on();
    recreate(w, s);
}
/// A new DPI (`look::RESCALE`): the look is measured again and the
/// controls made with its fonts.
///
/// # Safety
/// `data` is this window's live `Shared`, with no reference into it held.
unsafe fn rescale(w: HWND, data: *mut Shared) {
    // SAFETY: Per the contract; the state borrow ends before the look moves.
    unsafe {
        let state = (*data).state.clone();
        let Ok(mut s) = state.try_borrow_mut() else {
            PostMessageW(w, look::RESCALE, 0, 0);
            return;
        };
        let next = Rc::new(Look::new());
        let old = core::mem::replace(&mut s.look, next.clone());
        s.key_width = key_width(&s.look, &s.model);
        // Painting during the rebuild uses the new look too.
        let shared = core::mem::replace(&mut (*data).look, next);
        recreate(w, &mut s);
        drop(s);
        drop(shared);
        drop(old);
    }
}
/// Make the controls again and show the same state: after a theme switch
/// or a DPI change.
fn recreate(w: HWND, s: &mut State) {
    let filter = look::text_of(w, FILTER);
    // The controls hold the old look's fonts: they go first.
    look::destroy_children(w);
    s.editor = edit::Editor::default();
    CUSTOM.store(false, Ordering::Relaxed);
    let updating = s.updating;
    s.updating = true;
    controls(w, s);
    defterm_choices(w, s);
    look::set_text(w, FILTER, &filter);
    s.updating = updating;
    refresh(w, s);
    select(w, s);
    layout(w, s);
    classic(w);
    // SAFETY: Focus moves to a live child of this window.
    unsafe {
        SetFocus(GetDlgItem(w, FILTER));
        InvalidateRect(w, ptr::null(), 1);
    }
}
/// `--diag-classic-controls`: Windows Classic's look for this window's
/// controls only (`SetWindowTheme(control, "", "")`), to check Settings
/// without visual styles while the system keeps its theme.
fn classic(w: HWND) {
    if !crate::arguments()
        .iter()
        .any(|a| a == "--diag-classic-controls")
    {
        return;
    }
    native::classic(w);
}
/// The filter's placeholder (`EM_SETCUEBANNER`): what it searches.
fn cue(w: HWND, category: Category) {
    let cue = if category == Category::All {
        "Search all settings"
    } else {
        "Search this category"
    };
    send(w, FILTER, 0x1501, 1, wide(cue).as_ptr() as isize);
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
    let gutter = look::space(look::GUTTER);
    v7_core::tool_layout::settings(
        client.right,
        client.bottom,
        (gutter, gutter),
        gutter,
        footer_height(look),
        look.x(170),
    )
}
/// The command bar: its controls with the margin above and below.
fn footer_height(look: &Look) -> i32 {
    look.y(FIELD) + 2 * look::space(look::GUTTER)
}
/// Width of the category tree: its longest label, a match count and the
/// rows' padding.
fn tree_width(look: &Look) -> i32 {
    TREE.iter()
        .map(|c| Look::width(look.body, c.label()))
        .max()
        .unwrap_or(0)
        + look.x(14)
        + 2 * (native::row_inset() + look::space(look::GAP))
}
/// The key list's frame (header included) and the tree's rectangle. The
/// legend under them takes a line, except on a custom pane.
fn list_panes(look: &Look, p: &Panes) -> ([i32; 4], [i32; 4]) {
    let [left, top, width, height] = p.list;
    let field = look.y(FIELD);
    let below = top + field + look::space(look::GAP);
    let legend = if CUSTOM.load(Ordering::Relaxed) {
        0
    } else {
        look.unit.1 + look::space(look::GAP)
    };
    let tree = tree_width(look).min(width / 3);
    let bottom = top + height - legend;
    let gutter = look::space(look::GUTTER);
    (
        [
            left + tree + gutter,
            below,
            width - tree - gutter,
            bottom - below,
        ],
        [left, below, tree, bottom - below],
    )
}
fn layout(w: HWND, s: &State) {
    let look = &s.look;
    let mut positions = Vec::new();
    let p = panes(w, look);
    let [left, top, width, _] = p.list;
    let field = look.y(FIELD);
    let label = Look::width(look.body, "Filter:") + look::space(look::GAP);
    positions.push((
        FILTER_LABEL,
        [left, top + (field - look.unit.1) / 2, label, look.unit.1],
    ));
    positions.push((FILTER, [left + label, top, width - label, field]));
    let (list, tree) = list_panes(look, &p);
    positions.push((TREE_LIST, tree));
    key_list_layout(w, s, list, &mut positions);
    positions.push((
        LEGEND,
        [
            left,
            list[1] + list[3] + look::space(look::GAP),
            width,
            look.unit.1,
        ],
    ));
    detail_layout(s, &p, &mut positions);
    if CUSTOM.load(Ordering::Relaxed) {
        // `rest_layout` puts the outcome under the profile's options; one
        // rectangle per control (`DeferWindowPos` takes a window once).
        positions.retain(|(id, _)| *id != STATUS);
    }
    rest_layout(w, s, &p, positions);
}
/// Where the outcome text goes on the Profiles pane: under the profile's
/// options, three lines tall (a long error wraps).
fn custom_status_rect(look: &Look, p: &Panes) -> [i32; 4] {
    let (pane, _) = list_panes(look, p);
    let mut scratch = Vec::new();
    let below = profiles::layout(look, pane, p.detail, &mut scratch);
    let [left, _, width, _] = p.detail;
    [left, below, width, look.unit.1 * 3]
}
/// Put the outcome text in its place on the Profiles pane before it
/// shows, wherever the last layout left it.
fn custom_status(w: HWND, s: &State) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, SetWindowPos};
    let [x, y, width, height] = custom_status_rect(&s.look, &panes(w, &s.look));
    let control = look::child(w, STATUS);
    let mut now = RECT::default();
    // SAFETY: Geometry of a live child of this window, on its thread.
    unsafe {
        GetWindowRect(control, &raw mut now);
        let mut corner = windows_sys::Win32::Foundation::POINT {
            x: now.left,
            y: now.top,
        };
        windows_sys::Win32::Graphics::Gdi::ScreenToClient(w, &raw mut corner);
        if [
            corner.x,
            corner.y,
            now.right - now.left,
            now.bottom - now.top,
        ] != [x, y, width.max(1), height.max(1)]
        {
            // SWP_NOZORDER | SWP_NOACTIVATE
            SetWindowPos(
                control,
                ptr::null_mut(),
                x,
                y,
                width.max(1),
                height.max(1),
                0x0014,
            );
        }
    }
}
/// The key list: its column header and rows inside the frame `background`
/// paints, and the columns' widths.
fn key_list_layout(w: HWND, s: &State, list: [i32; 4], positions: &mut Vec<(i32, [i32; 4])>) {
    let look = &s.look;
    let [list_left, list_top, list_width, list_height] = list;
    let header = look.unit.1 + look::space(look::GAP);
    // Light: Windows' frame, its children just inside. Dark: the header
    // across the top, the rows padded like every other list.
    let inset = native::frame_inset(look::child(w, LIST));
    let (across, down) = if native::on() {
        (inset, inset)
    } else {
        crate::theme::list_padding()
    };
    crate::theme::set_frame(look::child(w, HEADER), list);
    positions.push((
        HEADER,
        [
            list_left + across,
            list_top + inset,
            list_width - 2 * across,
            header,
        ],
    ));
    positions.push((
        LIST,
        [
            list_left + across,
            list_top + inset + header,
            list_width - 2 * across,
            list_height - header - inset - down,
        ],
    ));
    let bar = native::bar_width();
    let inner = list_width - 2 * across - bar;
    let key = s.key_width.min(inner * 50 / 100);
    let source = (inner / 5).max(look.x(50));
    let value = inner - key - source;
    crate::grid::widths(w, HEADER, &[key, value.max(1), source + bar]);
}
/// Lay out the second half of the window: the profile pane and the bar.
fn rest_layout(w: HWND, s: &State, p: &Panes, mut positions: Vec<(i32, [i32; 4])>) {
    let look = &s.look;
    let ([pane_left, pane_top, pane_width, pane_height], _) = list_panes(look, p);
    let below = profiles::layout(
        look,
        [pane_left, pane_top, pane_width, pane_height],
        p.detail,
        &mut positions,
    );
    if CUSTOM.load(Ordering::Relaxed) {
        // The outcome text goes under the profile's options.
        let [left, _, width, _] = p.detail;
        positions.push((STATUS, [left, below, width, look.unit.1 * 3]));
    }
    // The command bar's top, for the corners of its rounded controls.
    // SAFETY: A scalar property on this live window.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SetPropW(
            w,
            windows_sys::core::w!("V7Footer"),
            p.footer.max(1) as isize as *mut core::ffi::c_void,
        );
    }
    let defterm = footer_layout(look, p, &mut positions, &s.defterm);
    look::positions(w, &positions);
    if !s.defterm.is_empty() {
        show(w, DEFTERM_LABEL, defterm);
        show(w, DEFTERM, defterm);
    }
}
fn detail_layout(s: &State, p: &Panes, positions: &mut Vec<(i32, [i32; 4])>) {
    let look = &s.look;
    let [left, top, width, height] = p.detail;
    let bottom = top + height;
    let mut y = top;
    positions.push((NAME, [left, y, width, look.title_height]));
    y += look.title_height + look::space(look::TIGHT);
    positions.push((SOURCE, [left, y, width, look.unit.1]));
    y += look.unit.1 + look::space(look::GUTTER);
    let key = s
        .selected
        .and_then(|i| s.model.rows.get(i))
        .map(|row| row.key.as_str());
    let tall = key.is_some_and(edit::tall);
    let field = look.y(FIELD);
    // Lists leave two lines for the hint; the rest, and the theme and
    // palette with their help, three.
    let short = tall
        && !key.is_some_and(|k| {
            matches!(
                v7_core::settings_editor::kind(k),
                v7_core::settings_editor::Kind::Theme | v7_core::settings_editor::Kind::Palette
            )
        });
    let note = if short { 2 } else { 3 } * look.unit.1;
    // Below the editor: the hint or outcome, then Reset.
    let gap = look::space(look::GAP);
    let below = gap + note + gap + field;
    let reserved = if tall {
        look.unit.1 * 9
    } else {
        look.y(14) * 3 + 5 * look.unit.1 + look.y(24)
    };
    let cap = (bottom - y - reserved - below)
        .max(look.unit.1)
        // The theme and palette editors need the room: their text scrolls.
        .min(
            look.unit.1
                * if tall && !short {
                    3
                } else if tall {
                    4
                } else {
                    10
                },
        );
    let width_text = width - look.x(4) - native::bar_width();
    let content = crate::doc_view::height(look, &s.doc, width_text);
    // Text that fits shows whole; cut, it ends on a whole line.
    let doc = if content <= cap {
        content.max(look.unit.1) + look.y(3)
    } else {
        cap / look.unit.1 * look.unit.1 + look.y(2)
    };
    positions.push((DOC, [left, y, width, doc]));
    y += doc + look::space(look::GUTTER);
    positions.push((VALUE_LABEL, [left, y, width, look.unit.1]));
    y += look.unit.1 + look::space(look::TIGHT);
    if let Some(key) = key {
        y = edit::layout(
            look,
            &s.editor,
            key,
            [left, y, width, bottom - below],
            positions,
        );
    }
    y += gap;
    positions.push((HINT, [left, y, width, note]));
    positions.push((STATUS, [left, y, width, note]));
    let reset = Look::width(look.body, "Reset to default") + look.x(16);
    let reset_top = if tall { bottom - field } else { y + note + gap };
    positions.push((RESET, [left, reset_top, reset.max(look.x(50)), field]));
}
/// Returns whether the default-terminal choice fits the command bar.
fn footer_layout(
    look: &Look,
    p: &Panes,
    positions: &mut Vec<(i32, [i32; 4])>,
    defterm: &[(v7_core::default_terminal::Choice, String)],
) -> bool {
    let field = look.y(FIELD);
    let gap = look::space(look::GAP);
    let y = p.footer + look::space(look::GUTTER);
    let button = |label: &str| (Look::width(look.body, label) + look.x(16)).max(look.x(50));
    let mut x = p.list[0];
    for (id, label) in [
        (RELOAD, "Reload configuration"),
        (OPEN, "Open configuration file"),
    ] {
        positions.push((id, [x, y, button(label), field]));
        x += button(label) + gap;
    }
    let mut right = p.detail[0] + p.detail[2];
    for (id, label) in [(CLOSE, "Close"), (APPLY, "Apply")] {
        right -= button(label);
        positions.push((id, [right, y, button(label), field]));
        right -= gap;
    }
    if defterm.is_empty() {
        return false;
    }
    // Between the configuration buttons and Apply, when it fits: its own
    // group, a section's distance from the buttons.
    let label = Look::width(look.body, "Default terminal:") + look::space(look::TIGHT);
    let combo = defterm
        .iter()
        .map(|(c, _)| Look::width(look.body, c.label()))
        .max()
        .unwrap_or(0)
        + crate::defterm_list::icon_size(look)
        + 2 * look::space(look::GAP)
        + crate::app_ui::px(20);
    let x = x - gap + look::space(look::SECTION);
    let text = y + (field - look.unit.1) / 2;
    positions.push((DEFTERM_LABEL, [x, text, label, look.unit.1]));
    positions.push((DEFTERM, [x + label, y, combo, look.y(120)]));
    x + label + combo <= right + gap - look::space(look::SECTION)
}
fn defterm_choices(w: HWND, s: &mut State) {
    if s.defterm.is_empty() {
        return;
    }
    for (choice, _) in &s.defterm {
        if !s.defterm_info.iter().any(|i| i.choice == *choice) {
            s.defterm_info
                .push(crate::defterm_list::info(&s.look, *choice));
        }
    }
    send(w, DEFTERM, CB_RESETCONTENT, 0, 0);
    for (_, label) in &s.defterm {
        send(w, DEFTERM, CB_ADDSTRING, 0, wide(label).as_ptr() as LPARAM);
    }
    send(w, DEFTERM, CB_SETCURSEL, s.defterm_current, 0);
    // The open list fits each name and its publisher and version.
    let widest = s
        .defterm
        .iter()
        .map(|(choice, label)| {
            let info = s.defterm_info.iter().find(|i| i.choice == *choice);
            crate::defterm_list::width(&s.look, label, info)
        })
        .max()
        .unwrap_or(0)
        + s.look.x(12);
    send(w, DEFTERM, 0x0160, usize::try_from(widest).unwrap_or(0), 0);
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
    let index = send(w, DEFTERM, CB_GETCURSEL, 0, 0);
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
            let message = defterm_hook_message(choice).unwrap_or(match choice {
                Choice::Voyager7 => "Console programs started from now on open in Voyager7.",
                Choice::Conhost => "Console programs open in Windows Console Host.",
                Choice::WindowsTerminal => "Console programs open in Windows Terminal.",
                Choice::Windows | Choice::Other => "Windows decides where console programs open.",
            });
            defterm_refresh(w, s);
            set_status(w, s, message.into(), false);
        }
        Err(error) => {
            defterm_refresh(w, s);
            set_status(w, s, error, true);
        }
    }
}
/// The status after a choice where the hook stands in for delegation (ADR
/// 0015, Windows 7/8.1/older Windows 10); `None` elsewhere.
fn defterm_hook_message(choice: v7_core::default_terminal::Choice) -> Option<&'static str> {
    use v7_core::default_terminal::Choice;
    if crate::defterm::supported() {
        return None;
    }
    Some(match choice {
        Choice::Voyager7 => {
            "Console programs started from Explorer now open in Voyager7. Voyager7 loads a hook into Explorer for this; some antivirus programs report or block that. If they do, consoles keep opening in console windows."
        }
        _ => "Console programs open in Windows Console Host. The hook was removed from Explorer.",
    })
}
/// The content colour, a gray command bar under a hairline, a hairline
/// between the list and the detail pane, and the frames of the key list
/// (around its header) and the fields.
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
    // The panes stand apart by the gutter alone: no divider.
    let palette = crate::theme::palette();
    let ([left, top, width, height], _) = list_panes(look, &p);
    let frame = RECT {
        left,
        top,
        right: left + width,
        bottom: top + height,
    };
    if CUSTOM.load(Ordering::Relaxed) {
    } else if native::on() {
        native::frame(look::child(w, LIST), dc, &frame);
    } else {
        crate::theme::panel(dc, &frame, look::child(w, LIST), palette.border);
    }
    crate::theme::frames(w, dc);
}
fn color(look: &Look, dc: HDC, control: HWND) -> LRESULT {
    // SAFETY: The control's ID query has no preconditions.
    let id = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetDlgCtrlID(control) };
    let ink = match id {
        NAME => look.instruction(),
        SOURCE | HINT => look::ink(true),
        // A dark link takes this colour (`LIS_DEFAULTCOLORS`).
        profiles::LINK => crate::theme::palette().link,
        _ => look::ink(false),
    };
    // Read-only documentation keeps an opaque background so it scrolls cleanly.
    crate::theme::paint_control(dc, ink, look::sys(COLOR_WINDOW), id != DOC)
}
fn is_color(key: &str) -> bool {
    matches!(
        v7_core::settings_editor::kind(key),
        v7_core::settings_editor::Kind::Color
    )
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
    } else if v7_core::settings_editor::repeatable(&row.key) && count > 1 {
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
/// Whether Apply has anything to save: keys or profile files.
fn dirty(s: &State) -> bool {
    s.model.dirty() || s.profiles.as_ref().is_some_and(|p| p.editor.dirty())
}
/// The key list and detail pane, shown or hidden for a custom category.
fn standard(w: HWND, s: &mut State, visible: bool) {
    for id in [HEADER, LIST, LEGEND, NAME, SOURCE, DOC] {
        show(w, id, visible);
    }
    if !visible {
        for id in [VALUE_LABEL, HINT, RESET] {
            show(w, id, false);
        }
        edit::load(w, &mut s.editor, None, "");
    }
}
/// The Profiles category's own editor (`Category::custom`): the profile
/// list and the selected profile's options instead of the key list.
fn custom_pane(w: HWND, s: &mut State) -> bool {
    if s.profiles.is_none() {
        match profiles::Pane::load(s.profile_loader) {
            Ok(mut pane) => {
                // Every theme, for each profile's theme drop-down.
                let catalog = &mut s.editor.themes.catalog;
                catalog.load(&themes_folder(&s.path));
                pane.themes = catalog.entries().to_vec();
                let main = staged_value(&s.model, v7_core::themes::KEY);
                pane.main_theme = v7_core::theme_picker::Choice::parse(&main)
                    .name(crate::theme::system_dark())
                    .map(|name| catalog.row(name));
                profiles::themes(w, &pane);
                s.profiles = Some(pane);
            }
            Err(error) => {
                set_status(w, s, error, true);
                return false;
            }
        }
    }
    // Coming from the key list: its controls go, the pane's come, and the
    // window repaints its frames. Already shown (a profile button, a
    // filter keystroke), only what changed repaints.
    let entering = !CUSTOM.swap(true, Ordering::Relaxed);
    if entering {
        standard(w, s, false);
        profiles::visible(w, true);
    }
    let filter = look::text_of(w, FILTER).to_lowercase();
    if let Some(pane) = &mut s.profiles {
        profiles::fill(w, pane, &s.model, &filter);
        profiles::select(w, pane, &s.model);
    }
    // SAFETY: Enabling a live child; repainting the frames' parent.
    unsafe {
        EnableWindow(look::child(w, APPLY), i32::from(dirty(s)));
        if entering {
            InvalidateRect(w, ptr::null(), 1);
        }
    }
    true
}
/// Refill the key list from the category and the filter.
fn refresh(w: HWND, s: &mut State) {
    s.updating = true;
    if s.category.custom() && custom_pane(w, s) {
        s.updating = false;
        return;
    }
    if CUSTOM.swap(false, Ordering::Relaxed) {
        profiles::visible(w, false);
        standard(w, s, true);
        // SAFETY: Repaint of the live window: the key list's frame is back.
        unsafe {
            InvalidateRect(w, ptr::null(), 1);
        }
    }
    let filter = look::text_of(w, FILTER).to_lowercase();
    s.visible.clear();
    let list = look::child(w, LIST);
    // SAFETY: Redraw is suspended around synchronous edits of the live list.
    unsafe {
        let top = SendMessageW(list, LB_GETTOPINDEX, 0, 0);
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for (i, row) in s.model.rows.iter().enumerate() {
            if !shows(s.category, &row.key, &filter) {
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
            SendMessageW(list, LB_SETCURSEL, index, 0);
        }
        SendMessageW(list, LB_SETTOPINDEX, usize::try_from(top).unwrap_or(0), 0);
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        InvalidateRect(list, ptr::null(), 1);
        // The tree's match counts follow the filter.
        InvalidateRect(look::child(w, TREE_LIST), ptr::null(), 0);
        EnableWindow(look::child(w, APPLY), i32::from(dirty(s)));
    }
    s.updating = false;
}
fn select(w: HWND, s: &mut State) {
    let index = send(w, LIST, LB_GETCURSEL, 0, 0);
    s.selected = usize::try_from(index)
        .ok()
        .and_then(|i| s.visible.get(i))
        .copied();
    s.updating = true;
    let Some(row) = s.selected.and_then(|i| s.model.rows.get(i)) else {
        look::set_text(w, NAME, s.category.label());
        look::set_text(w, SOURCE, "");
        s.doc = String::from(
            "Select a setting to see what it does and change its value. Changes are staged until you choose Apply.",
        );
        crate::doc_view::set(look::child(w, DOC), &s.look, &s.doc);
        for id in [VALUE_LABEL, HINT, RESET] {
            show(w, id, false);
        }
        edit::load(w, &mut s.editor, None, "");
        s.updating = false;
        status(w, s);
        layout(w, s);
        return;
    };
    look::set_text(w, NAME, &row.key);
    look::set_text(w, SOURCE, &source_line(row, &s.path));
    s.doc.clone_from(&row.documentation);
    crate::doc_view::set(look::child(w, DOC), &s.look, &s.doc);
    let value = row
        .staged
        .as_ref()
        .map_or(row.value.as_str(), |v| v.as_deref().unwrap_or(""));
    let key = row.key.clone();
    let value = String::from(value);
    editor(w, s, &key, &value);
    s.updating = false;
    status(w, s);
    layout(w, s);
}
/// Show the editor that fits the key, with its label and hint.
fn editor(w: HWND, s: &mut State, key: &str, value: &str) {
    for id in [VALUE_LABEL, HINT, RESET] {
        show(w, id, true);
    }
    look::set_text(w, VALUE_LABEL, edit::label(key));
    s.editor.default_fonts.clone_from(&s.model.default_fonts);
    // The theme and palette editors read the theme and the colour keys.
    s.editor.colors = configured_colors(&s.model);
    s.editor.theme = staged_value(&s.model, v7_core::themes::KEY);
    s.editor.folder = themes_folder(&s.path);
    edit::load(w, &mut s.editor, Some(key), value);
    look::set_text(w, HINT, &hint(key));
}
/// A row's value as staged, else as saved.
fn staged_value(model: &Editor, key: &str) -> String {
    model
        .rows
        .iter()
        .find(|r| r.key == key)
        .map_or_else(String::new, |row| match &row.staged {
            Some(Some(value)) => value.clone(),
            Some(None) => String::new(),
            None => row.value.clone(),
        })
}
/// The colour keys the configuration sets (staged or saved), except the
/// palette's lines, which its editor holds: what applies over the theme.
fn configured_colors(model: &Editor) -> Vec<(String, String)> {
    let mut colors = Vec::new();
    for row in &model.rows {
        if !v7_core::colors::KEYS.contains(&row.key.as_str()) || row.key == "palette" {
            continue;
        }
        let value = match &row.staged {
            Some(Some(value)) => Some(value.as_str()),
            Some(None) => None,
            None => (row.source != "default").then_some(row.value.as_str()),
        };
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            colors.push((row.key.clone(), String::from(value)));
        }
    }
    colors
}
/// Ghostty's themes folder: `themes` beside the configuration file.
fn themes_folder(path: &str) -> String {
    path.rsplit_once(['\\', '/'])
        .map_or_else(String::new, |(folder, _)| format!("{folder}\\themes"))
}
fn hint(key: &str) -> String {
    use v7_core::settings_editor::Kind;
    let kind = v7_core::settings_editor::kind(key);
    let mut hint = match kind {
        Kind::Choice
        | Kind::Toggle
        | Kind::Flags
        | Kind::Keybind
        | Kind::Fonts
        | Kind::Theme
        | Kind::Palette => String::new(),
        Kind::List => format!("Each entry is {}.", expected(key)),
        _ => {
            let expected = expected(key);
            let mut text = expected
                .get(..1)
                .map_or_else(String::new, str::to_uppercase);
            text.push_str(expected.get(1..).unwrap_or(""));
            text.push('.');
            text
        }
    };
    if let Some(extra) = edit::hint_extra(key) {
        if !hint.is_empty() {
            hint.push(' ');
        }
        hint.push_str(extra);
    }
    hint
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
    // The key list's hint never shows over the Profiles pane, which keeps
    // the key selected before it.
    let custom = CUSTOM.load(Ordering::Relaxed);
    show(w, HINT, !has_status && s.selected.is_some() && !custom);
    look::set_text(w, STATUS, &s.status.0.replace('\t', " — "));
}
fn set_status(w: HWND, s: &mut State, message: String, error: bool) {
    s.status = (message, error);
    if CUSTOM.load(Ordering::Relaxed) && !s.status.0.is_empty() {
        custom_status(w, s);
    }
    status(w, s);
    // SAFETY: Repaint request for a live child.
    unsafe {
        InvalidateRect(look::child(w, STATUS), ptr::null(), 1);
    }
}
fn command(w: HWND, s: &mut State, id: i32, notification: u32) {
    if profile_command(w, s, id, notification) {
        return;
    }
    if let Some(change) = edit::command(w, &mut s.editor, id, notification) {
        match change {
            Change::PickColour => s.dialog = Some(Dialog::Colour),
            Change::PickPalette(index, start) => s.dialog = Some(Dialog::Palette(index, start)),
            _ => {}
        }
        if matches!(change, Change::Value | Change::Layout) {
            stage(w, s);
        }
        if change == Change::Layout {
            layout(w, s);
        }
        return;
    }
    match id {
        // Typing keeps painting as it goes: a whole-window repaint per key
        // would flash the filter field itself.
        FILTER if notification == EN_CHANGE => {
            refresh(w, s);
            deselect_hidden(w, s);
        }
        TREE_LIST if notification == LBN_SELCHANGE => frozen(w, s, category),
        LIST if notification == LBN_SELCHANGE => frozen(w, s, select),
        RESET => frozen(w, s, |w, s| {
            if let Some(row) = s.selected.and_then(|i| s.model.rows.get_mut(i)) {
                row.staged = Some(None);
            }
            refresh(w, s);
            select(w, s);
        }),
        APPLY => apply_command(w, s),
        DEFTERM if notification == CBN_SELCHANGE => defterm_select(w, s),
        RELOAD if dirty(s) => s.dialog = Some(Dialog::Reload),
        RELOAD => reload_snapshot(w, s),
        OPEN => s.dialog = Some(Dialog::Open),
        // SAFETY: The close request targets this owned window.
        CLOSE => unsafe {
            PostMessageW(w, WM_CLOSE, 0, 0);
        },
        _ => {}
    }
}
/// Change the window with its painting held, then paint it once: a
/// category or key switch refills the list, moves the controls, swaps the
/// editor and the description, and each step painted on its own (a flash).
/// The one paint is queued, not forced: owner-drawn rows wait while the
/// model is borrowed, so a paint now would draw the list without them.
fn frozen(w: HWND, s: &mut State, change: impl FnOnce(HWND, &mut State)) {
    use windows_sys::Win32::Graphics::Gdi::{
        RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RedrawWindow,
    };
    // SAFETY: Redraw toggles and a repaint request for this live window.
    unsafe {
        SendMessageW(w, WM_SETREDRAW, 0, 0);
    }
    change(w, s);
    // SAFETY: As above.
    unsafe {
        SendMessageW(w, WM_SETREDRAW, 1, 0);
        RedrawWindow(
            w,
            ptr::null(),
            ptr::null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
        );
    }
}
/// A control of the Profiles pane; true when it was one.
fn profile_command(w: HWND, s: &mut State, id: i32, notification: u32) -> bool {
    if s.profiles.is_none() || !s.category.custom() {
        return false;
    }
    // Another profile shows: every field changes, painted once.
    if id == profiles::LIST && notification == LBN_SELCHANGE {
        frozen(w, s, |w, s| profile_outcome(w, s, id, notification));
    } else {
        profile_outcome(w, s, id, notification);
    }
    // Every id from 300 belongs to the pane.
    id >= 300
}
fn profile_outcome(w: HWND, s: &mut State, id: i32, notification: u32) {
    let Some(pane) = s.profiles.as_mut() else {
        return;
    };
    let mut error = None;
    let outcome = profiles::command(w, pane, &mut s.model, (id, notification), &mut |e| {
        error = Some(e);
    });
    profile_shown(w, s, outcome, error);
}
/// What a Profiles command did, shown: the rows, Apply and the status.
fn profile_shown(w: HWND, s: &mut State, outcome: profiles::Outcome, error: Option<String>) {
    match outcome {
        profiles::Outcome::Pick(id) => {
            s.dialog = Some(Dialog::Profile(id));
            return;
        }
        profiles::Outcome::None => {}
        profiles::Outcome::Edited => {
            // SAFETY: Repaint of the live list's rows (each paints all of
            // itself, so no erase); Apply follows the model.
            unsafe {
                InvalidateRect(look::child(w, profiles::LIST), ptr::null(), 0);
                EnableWindow(look::child(w, APPLY), i32::from(dirty(s)));
            }
        }
        // A button changed the list (New, Delete, a move, the default).
        profiles::Outcome::List => frozen(w, s, refresh),
        profiles::Outcome::Note(note) => {
            set_status(w, s, note.into(), false);
            return;
        }
    }
    if let Some(error) = error {
        set_status(w, s, error, true);
    } else if outcome != profiles::Outcome::None && !s.status.0.is_empty() {
        set_status(w, s, String::new(), false);
    }
}
/// A category picked in the tree: the list shows its keys.
fn category(w: HWND, s: &mut State) {
    let index = usize::try_from(send(w, TREE_LIST, LB_GETCURSEL, 0, 0)).unwrap_or(0);
    let Some(category) = TREE.get(index).copied() else {
        return;
    };
    let leaving = s.category.custom() && !category.custom();
    s.category = category;
    CATEGORY.store(u8::try_from(index).unwrap_or(0), Ordering::Relaxed);
    cue(w, category);
    refresh(w, s);
    layout(w, s);
    if s.selected.is_none() || leaving {
        // The empty detail pane names the category.
        select(w, s);
    }
    deselect_hidden(w, s);
}
/// The selected key left the list (category or filter): show the
/// category's empty detail pane instead of an editor for a hidden key.
fn deselect_hidden(w: HWND, s: &mut State) {
    if s.selected
        .is_some_and(|selected| !s.visible.contains(&selected))
    {
        send(w, LIST, LB_SETCURSEL, usize::MAX, 0);
        select(w, s);
    }
}
fn apply_command(w: HWND, s: &mut State) {
    let restart = s
        .model
        .rows
        .iter()
        .any(|r| r.key == "v7-conpty" && r.staged.is_some());
    match apply(w, s) {
        Ok(()) => {
            let mut message = String::from("Saved. The terminal is reloading the configuration.");
            if restart {
                message.push_str(" Restart Voyager7 to apply v7-conpty.");
            }
            set_status(w, s, message, false);
        }
        Err(error) => set_status(w, s, error, true),
    }
}
/// Stage what the editor holds for the selected key.
fn stage(w: HWND, s: &mut State) {
    let Some(value) = edit::value(w, &s.editor) else {
        return;
    };
    if let Some(row) = s.selected.and_then(|i| s.model.rows.get_mut(i)) {
        row.stage(value);
        look::set_text(w, SOURCE, &source_line(row, &s.path));
    }
    if !s.status.0.is_empty() {
        set_status(w, s, String::new(), false);
    }
    refresh(w, s);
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
    // Profile files first: the reload that follows reads them.
    if let Some(pane) = &mut s.profiles {
        profiles::apply(pane)?;
    }
    crate::files::replace_config(&s.path, text.as_bytes())
        .map_err(|e| format!("Save failed: Windows error {e}"))?;
    let (model, path) = (s.loader)()?;
    s.model = model;
    s.path = path;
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
            && !crate::settings_keys::captures(message.hwnd)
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

fn draw(w: HWND, s: &mut State, item: &DRAWITEMSTRUCT) {
    let look = s.look.clone();
    if edit::draw(w, &mut s.editor, &look, item) {
        return;
    }
    if let Some(pane) = &s.profiles
        && profiles::draw(w, pane, &s.model, &look, item)
    {
        return;
    }
    match i32::try_from(item.CtlID).unwrap_or(0) {
        LIST => draw_row(s, item),
        DEFTERM => {
            if let Some((choice, label)) = s.defterm.get(item.itemID as usize) {
                let info = s.defterm_info.iter().find(|i| i.choice == *choice);
                crate::defterm_list::draw(&look, item, label, info);
            }
        }
        TREE_LIST => draw_category(w, s, item),
        LEGEND => {
            look::fill(item.hDC, &item.rcItem, look::sys(COLOR_WINDOW));
            let dot = dot_rect(&look, &item.rcItem, item.rcItem.left);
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
/// A category row: the selection with an accent bar at its left, "All
/// settings" under a rule, and how many keys match while filtering.
fn draw_category(w: HWND, s: &State, item: &DRAWITEMSTRUCT) {
    if item.itemID == u32::MAX {
        return;
    }
    let look = &s.look;
    let p = crate::theme::palette();
    let selected = item.itemState & ODS_SELECTED != 0;
    let focused = item.itemState & ODS_FOCUS != 0;
    let hot = native::hot(item.hwndItem) == Some(item.itemID);
    let ink = native::row(
        item.hwndItem,
        item.hDC,
        &item.rcItem,
        selected,
        focused,
        hot,
    );
    let category = TREE.get(item.itemID as usize).copied();
    let label = native::row_text(&item.rcItem);
    if category == Some(Category::All) {
        look::rule(item.hDC, look, label.left, label.right, item.rcItem.top);
    }
    // Windows Terminal's accent bar marks the dark, flat selection.
    if selected && !native::on() && !native::aero_shapes() {
        let left = item.rcItem.left + native::row_inset();
        let bar = RECT {
            left,
            right: left + crate::app_ui::px(3),
            top: item.rcItem.top + look::space(look::TIGHT),
            bottom: item.rcItem.bottom - look::space(look::TIGHT),
        };
        look::fill(item.hDC, &bar, p.accent);
    }
    let text = category.map_or("", Category::label);
    look::text(item.hDC, look.body, ink, &label, text, look::LINE);
    let filter = look::text_of(w, FILTER).to_lowercase();
    if let Some(category) = category
        && !filter.is_empty()
    {
        let count = s
            .model
            .rows
            .iter()
            .filter(|row| shows(category, &row.key, &filter))
            .count();
        let format = look::LINE | windows_sys::Win32::Graphics::Gdi::DT_RIGHT;
        let shown = format!("{count}");
        let gray = if selected { ink } else { p.muted };
        look::text(item.hDC, look.body, gray, &label, &shown, format);
    }
    if focused && item.itemState & ODS_NOFOCUSRECT == 0 {
        // SAFETY: The DC belongs to this draw request.
        unsafe {
            windows_sys::Win32::Graphics::Gdi::DrawFocusRect(item.hDC, &raw const item.rcItem);
        }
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
    let hot = native::hot(item.hwndItem) == Some(item.itemID);
    let ink = native::row(
        item.hwndItem,
        item.hDC,
        &item.rcItem,
        selected,
        focused,
        hot,
    );
    let text = crate::grid::item_text(item.hwndItem, item.itemID);
    let mut cells = text.split('\t');
    let edges = crate::grid::edges_of(item.hwndItem, HEADER);
    // Each column's text a gap in from its edges; the outer columns also
    // clear the highlight's inset, as the header's titles do.
    let pad = look::space(look::GAP);
    let last = edges.len().saturating_sub(1);
    let cell = |index: usize| {
        let (left, right) = edges.get(index).copied().unwrap_or((0, 0));
        let outer = |at: usize| if index == at { native::row_inset() } else { 0 };
        RECT {
            left: item.rcItem.left + left + pad + outer(0),
            right: item.rcItem.left + right - pad - outer(last),
            ..item.rcItem
        }
    };
    let flags = item.itemData;
    // A classic highlight takes its own text colour for every column.
    let inks = if ink == look::ink(false) {
        [ink, look::ink(true)]
    } else {
        [ink; 2]
    };
    draw_key(
        look,
        item.hDC,
        cell(0),
        cells.next().unwrap_or(""),
        flags,
        inks,
    );
    draw_value(
        look,
        item.hDC,
        cell(1),
        cells.next().unwrap_or(""),
        flags,
        inks,
    );
    let source = cells.next().unwrap_or("");
    look::text(item.hDC, look.body, inks[1], &cell(2), source, look::LINE);
    if focused && item.itemState & ODS_NOFOCUSRECT == 0 {
        // SAFETY: The DC belongs to this draw request.
        unsafe {
            windows_sys::Win32::Graphics::Gdi::DrawFocusRect(item.hDC, &raw const item.rcItem);
        }
    }
}
/// Modified dot, key name and a restart note.
fn draw_key(look: &Look, dc: HDC, cell: RECT, key: &str, flags: usize, inks: [COLORREF; 2]) {
    if flags & MODIFIED != 0 {
        look::indicator(dc, &dot_rect(look, &cell, cell.left), true);
    }
    let mut name = RECT {
        left: dot_rect(look, &cell, cell.left).right + look::space(look::TIGHT),
        ..cell
    };
    look::text(dc, look.body, inks[0], &name, key, look::LINE);
    if flags & RESTART != 0 {
        name.left += Look::width(look.body, key) + look.x(2);
        look::text(dc, look.body, inks[1], &name, "(restart)", look::LINE);
    }
}
/// Value with a color sample for color keys; placeholders are gray.
fn draw_value(
    look: &Look,
    dc: HDC,
    mut cell: RECT,
    value: &str,
    flags: usize,
    inks: [COLORREF; 2],
) {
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
    look::text(
        dc,
        look.body,
        if gray { inks[1] } else { inks[0] },
        &cell,
        value,
        look::LINE,
    );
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

/// Reload the configuration (Reload; with edits, after `Dialog::Reload`
/// asked).
fn reload_snapshot(w: HWND, s: &mut State) {
    match (s.loader)() {
        Ok((model, path)) => {
            s.model = model;
            s.path = path;
            s.profiles = None;
            refresh(w, s);
            select(w, s);
            reload(w);
            defterm_refresh(w, s);
        }
        Err(e) => set_status(w, s, e, true),
    }
}
/// Run a dialog a command asked for (`Dialog`) with the model not
/// borrowed, so this window paints while it is up; then apply the choice
/// and paint the whole window once more.
fn run_dialog(w: HWND, state: &RefCell<State>, modal: Dialog) {
    // After the dialog: the window may be gone (the modal loop can
    // dispatch its owner's destruction), and the model is borrowed only
    // if a nested callback holds it, which then keeps the choice from it.
    let after = || {
        // SAFETY: Liveness query of this thread's window handle.
        (unsafe { IsWindow(w) } != 0)
            .then(|| state.try_borrow_mut().ok())
            .flatten()
    };
    match modal {
        Dialog::Profile(id) => {
            let picked = profiles::pick(w, id);
            let Some(mut s) = after() else { return };
            if let Some(picked) = picked
                && s.category.custom()
            {
                let s = &mut *s;
                if let Some(pane) = s.profiles.as_mut() {
                    let mut error = None;
                    let outcome = profiles::picked(w, pane, &mut s.model, picked, &mut |e| {
                        error = Some(e);
                    });
                    profile_shown(w, s, outcome, error);
                }
            }
        }
        Dialog::Colour => {
            let chosen = edit::pick_colour(w, edit::VALUE);
            let Some(mut s) = after() else { return };
            if let Some(text) = chosen {
                edit::colour_chosen(w, &text);
                stage(w, &mut s);
            }
        }
        Dialog::Palette(index, start) => {
            let chosen = edit::choose_colour(w, start);
            let Some(mut s) = after() else { return };
            if let Some(rgb) = chosen
                && edit::palette_chosen(w, &mut s.editor, index, rgb)
            {
                stage(w, &mut s);
            }
        }
        Dialog::Reload => {
            // SAFETY: The modal prompt is owned by this live Settings window.
            let answer = unsafe {
                MessageBoxW(
                    w,
                    windows_sys::core::w!("Discard edits and reload configuration?"),
                    windows_sys::core::w!("Settings"),
                    MB_YESNO,
                )
            };
            let Some(mut s) = after() else { return };
            if answer == IDYES {
                reload_snapshot(w, &mut s);
            }
        }
        Dialog::Open => {
            let Ok(open) = state.try_borrow().map(|s| s.open_file) else {
                return;
            };
            let opened = open();
            if let Err(e) = opened
                && let Some(mut s) = after()
            {
                set_status(w, &mut s, e, true);
            }
            // Nothing of Settings' own was covered.
            return;
        }
    }
    repaint(w);
}
/// Paint the whole window and its controls again: after a modal dialog.
fn repaint(w: HWND) {
    use windows_sys::Win32::Graphics::Gdi::{
        RDW_ALLCHILDREN, RDW_ERASE, RDW_INVALIDATE, RedrawWindow,
    };
    // SAFETY: Repaint request for this live window.
    unsafe {
        RedrawWindow(
            w,
            ptr::null(),
            ptr::null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN,
        );
    }
}
