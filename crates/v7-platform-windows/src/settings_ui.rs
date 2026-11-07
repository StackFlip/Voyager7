//! Modeless native Settings. All HWNDs and the staging model belong to the UI thread.
use alloc::{boxed::Box, format, rc::Rc, string::String, vec, vec::Vec};
use core::{cell::RefCell, ptr};
use v7_core::settings_editor::{Editor, choices};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        COLOR_BTNFACE, CreateFontIndirectW, DeleteObject, GetDC, GetSysColorBrush, GetTextMetricsW,
        HFONT, ReleaseDC, SelectObject, TEXTMETRICW,
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Input::KeyboardAndMouse::SetFocus,
        WindowsAndMessaging::{
            CB_ADDSTRING, CB_RESETCONTENT, CB_SETCURSEL, CBN_SELCHANGE, CBS_DROPDOWNLIST,
            CREATESTRUCTW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow,
            EN_CHANGE, ES_AUTOHSCROLL, ES_AUTOVSCROLL, ES_MULTILINE, ES_READONLY, ES_WANTRETURN,
            GW_OWNER, GWLP_USERDATA, GetClientRect, GetDlgItem, GetWindow, GetWindowLongPtrW,
            IDC_ARROW, IDYES, IsDialogMessageW, IsWindow, LB_ADDSTRING, LB_GETCURSEL,
            LB_RESETCONTENT, LBN_SELCHANGE, LBS_NOTIFY, LBS_USETABSTOPS, LoadCursorW,
            MB_ICONQUESTION, MB_YESNO, MINMAXINFO, MSG, MessageBoxW, MoveWindow, NONCLIENTMETRICSW,
            PostMessageW, RegisterClassW, SPI_GETNONCLIENTMETRICS, SW_HIDE, SW_RESTORE, SW_SHOW,
            SendDlgItemMessageW, SendMessageW, SetDlgItemTextW, SetForegroundWindow,
            SetWindowLongPtrW, ShowWindow, SystemParametersInfoW, WM_CLOSE, WM_COMMAND, WM_CREATE,
            WM_GETMINMAXINFO, WM_NCCREATE, WM_NCDESTROY, WM_SETFONT, WM_SIZE, WM_SYSCOMMAND,
            WNDCLASSW, WS_BORDER, WS_CHILD, WS_EX_CONTROLPARENT, WS_HSCROLL, WS_OVERLAPPEDWINDOW,
            WS_TABSTOP, WS_VISIBLE, WS_VSCROLL,
        },
    },
};
pub type Loader = fn() -> Result<(Editor, String), String>;
pub type Validator = fn(&str, &str) -> Result<(), String>;
type OpenFile = fn() -> Result<(), String>;
const FILTER: i32 = 100;
const LIST: i32 = 101;
const DOC: i32 = 102;
const VALUE: i32 = 103;
const CHOICE: i32 = 104;
const ERROR: i32 = 105;
const APPLY: i32 = 1;
const RESET: i32 = 106;
const RELOAD: i32 = 107;
const OPEN: i32 = 108;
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
    font: HFONT,
    unit: (i32, i32),
}
// A callback retains the model if an owned modal loop destroys its HWND.
struct Shared {
    state: Rc<RefCell<State>>,
    window_owns: bool,
}

impl Drop for State {
    fn drop(&mut self) {
        // SAFETY: This State owns its system font on the creating UI thread.
        unsafe {
            DeleteObject(self.font);
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn text(w: HWND, id: i32, s: &str) {
    // SAFETY: The live child copies this terminated string synchronously.
    unsafe {
        SetDlgItemTextW(w, id, wide(s).as_ptr());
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
pub(crate) fn open(
    owner: HWND,
    previous: HWND,
    loader: Loader,
    open_file: OpenFile,
    validate: Validator,
) -> Result<HWND, String> {
    // SAFETY: Called only on the terminal UI thread; strings are copied by Win32.
    unsafe {
        if !previous.is_null() && IsWindow(previous) != 0 {
            ShowWindow(previous, SW_RESTORE);
            SetForegroundWindow(previous);
            return Ok(previous);
        }
        let (model, path) = loader()?;
        let (font, unit) = look(owner)?;
        let state = Rc::new(RefCell::new(State {
            model,
            path,
            loader,
            open_file,
            validate,
            selected: None,
            visible: Vec::new(),
            updating: false,
            font,
            unit,
        }));
        let mut shared = Box::new(Shared {
            state,
            window_owns: false,
        });
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(ptr::null()),
            lpszClassName: windows_sys::core::w!("Voyager7Settings"),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            hbrBackground: GetSysColorBrush(COLOR_BTNFACE),
            ..core::mem::zeroed()
        };
        RegisterClassW(&raw const class);
        let data = ptr::from_mut(shared.as_mut());
        let w = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            class.lpszClassName,
            windows_sys::core::w!("Voyager7 Settings"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            unit.0 * 125,
            unit.1 * 38,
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
        ShowWindow(w, SW_SHOW);
        SetForegroundWindow(w);
        SetFocus(GetDlgItem(w, FILTER));
        Ok(w)
    }
}
fn look(owner: HWND) -> Result<(HFONT, (i32, i32)), String> {
    // SAFETY: The system metrics and DC are queried on the owning UI thread.
    unsafe {
        let mut metrics: NONCLIENTMETRICSW = core::mem::zeroed();
        metrics.cbSize = u32::try_from(core::mem::size_of_val(&metrics)).unwrap_or(0);
        if SystemParametersInfoW(
            SPI_GETNONCLIENTMETRICS,
            metrics.cbSize,
            (&raw mut metrics).cast(),
            0,
        ) == 0
        {
            return Err("Cannot query system font".into());
        }
        let font = CreateFontIndirectW(&raw const metrics.lfMessageFont);
        let dc = GetDC(owner);
        let old = SelectObject(dc, font);
        let mut tm: TEXTMETRICW = core::mem::zeroed();
        GetTextMetricsW(dc, &raw mut tm);
        SelectObject(dc, old);
        ReleaseDC(owner, dc);
        let unit = (tm.tmAveCharWidth.max(4), tm.tmHeight.max(8));
        Ok((font, unit))
    }
}

unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: State is installed before child creation, used only on this thread,
    // and reclaimed at WM_NCDESTROY after all outstanding borrows have ended.
    unsafe {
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
        let Ok(mut s) = state.try_borrow_mut() else {
            return DefWindowProcW(w, msg, wp, lp);
        };
        match msg {
            WM_CREATE => {
                controls(w, &s);
                refresh(w, &mut s);
                layout(w, &s);
                0
            }
            WM_SIZE => {
                layout(w, &s);
                0
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(lp as *mut MINMAXINFO);
                info.ptMinTrackSize.x = s.unit.0 * 110;
                info.ptMinTrackSize.y = s.unit.1 * 30;
                0
            }
            0x002b => {
                swatch(w, &s, lp);
                1
            }
            WM_COMMAND if !s.updating => {
                command(
                    w,
                    &mut s,
                    i32::try_from(wp & 0xffff).unwrap_or(0),
                    u32::try_from((wp >> 16) & 0xffff).unwrap_or(0),
                );
                0
            }
            _ => DefWindowProcW(w, msg, wp, lp),
        }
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

fn control(w: HWND, s: &State, class: &str, label: &str, style: u32, id: i32) {
    // SAFETY: Parent owns each child; strings are copied synchronously.
    unsafe {
        let c = CreateWindowExW(
            0,
            wide(class).as_ptr(),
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
        SendMessageW(c, WM_SETFONT, s.font as usize, 1);
    }
}
fn controls(w: HWND, s: &State) {
    control(w, s, "STATIC", "&Filter keys:", 0, 110);
    control(
        w,
        s,
        "EDIT",
        "",
        WS_TABSTOP | WS_BORDER | ES_AUTOHSCROLL as u32,
        FILTER,
    );
    control(
        w,
        s,
        "STATIC",
        "Key (* modified; † restart required)",
        0,
        111,
    );
    control(
        w,
        s,
        "LISTBOX",
        "",
        WS_TABSTOP
            | WS_BORDER
            | WS_VSCROLL
            | WS_HSCROLL
            | LBS_NOTIFY as u32
            | LBS_USETABSTOPS as u32,
        LIST,
    );
    control(w, s, "STATIC", "Effective value", 0, 113);
    control(w, s, "STATIC", "Source", 0, 114);
    editor_controls(w, s);
    initialize_controls(w);
    buttons(w, s);
}
fn editor_controls(w: HWND, s: &State) {
    control(
        w,
        s,
        "EDIT",
        "",
        WS_TABSTOP | WS_VSCROLL | ES_MULTILINE as u32 | ES_READONLY as u32,
        DOC,
    );
    control(
        w,
        s,
        "STATIC",
        "&Value (repeatable entries: one per line):",
        0,
        112,
    );
    control(
        w,
        s,
        "EDIT",
        "",
        WS_TABSTOP
            | WS_BORDER
            | WS_VSCROLL
            | ES_MULTILINE as u32
            | ES_AUTOVSCROLL as u32
            | ES_WANTRETURN as u32,
        VALUE,
    );
    control(
        w,
        s,
        "COMBOBOX",
        "",
        WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
        CHOICE,
    );
    control(w, s, "STATIC", "", 0, ERROR);
    control(w, s, "STATIC", "", 13, 109);
}
fn initialize_controls(w: HWND) {
    // SAFETY: The child controls are live; tab positions are copied synchronously.
    unsafe {
        let tabs = [180_i32, 340];
        SendDlgItemMessageW(w, LIST, 0x0192, tabs.len(), tabs.as_ptr() as isize);
        SendDlgItemMessageW(w, LIST, 0x0194, 1800, 0);
        SendDlgItemMessageW(w, VALUE, 0x00c5, v7_core::config::FILE_BYTES_MAX, 0);
        ShowWindow(GetDlgItem(w, CHOICE), SW_HIDE);
    }
}
fn buttons(w: HWND, s: &State) {
    for (id, label) in [
        (APPLY, "&Apply"),
        (RESET, "Reset to &default"),
        (RELOAD, "&Reload configuration"),
        (OPEN, "&Open configuration file"),
    ] {
        control(w, s, "BUTTON", label, WS_TABSTOP, id);
    }
}
fn layout(window: HWND, state: &State) {
    let mut rect = RECT::default();
    // SAFETY: Window geometry and child layout are queried on their owning UI thread.
    unsafe {
        GetClientRect(window, &raw mut rect);
    }
    let (unit_x, unit_y) = state.unit;
    let width = rect.right - 4 * unit_x;
    let list_height = (rect.bottom - 20 * unit_y).max(5 * unit_y);
    let base = column_units(window, state.font);
    let positions = [
        (110, 2 * unit_x, unit_y, 16 * unit_x, unit_y),
        (FILTER, 19 * unit_x, unit_y, width - 17 * unit_x, unit_y + 6),
        (111, 2 * unit_x, 3 * unit_y, 180 * base / 4, unit_y),
        (
            113,
            2 * unit_x + 180 * base / 4,
            3 * unit_y,
            160 * base / 4,
            unit_y,
        ),
        (
            114,
            2 * unit_x + 340 * base / 4,
            3 * unit_y,
            (width - 340 * base / 4).max(0),
            unit_y,
        ),
        (LIST, 2 * unit_x, 4 * unit_y, width, list_height),
        (DOC, 2 * unit_x, 5 * unit_y + list_height, width, 5 * unit_y),
        (112, 2 * unit_x, 10 * unit_y + list_height, width, unit_y),
        (
            VALUE,
            2 * unit_x,
            11 * unit_y + list_height,
            width,
            3 * unit_y,
        ),
        (
            CHOICE,
            2 * unit_x,
            11 * unit_y + list_height,
            width,
            10 * unit_y,
        ),
        (
            109,
            width - 4 * unit_x,
            10 * unit_y + list_height,
            4 * unit_x,
            unit_y,
        ),
        (
            ERROR,
            2 * unit_x,
            14 * unit_y + list_height,
            width,
            2 * unit_y,
        ),
    ];
    for (id, left, top, width_px, height_px) in positions {
        // SAFETY: Window geometry and child layout are queried on their owning UI thread.
        unsafe {
            MoveWindow(GetDlgItem(window, id), left, top, width_px, height_px, 1);
        }
    }
    footer_layout(window, state, &rect);
}
fn footer_layout(window: HWND, state: &State, rect: &RECT) {
    let (unit_x, unit_y) = state.unit;
    for (id, left, top, width_px, height_px) in [
        (
            APPLY,
            2 * unit_x,
            rect.bottom - 2 * unit_y,
            12 * unit_x,
            unit_y + 8,
        ),
        (
            RESET,
            16 * unit_x,
            rect.bottom - 2 * unit_y,
            20 * unit_x,
            unit_y + 8,
        ),
        (
            RELOAD,
            38 * unit_x,
            rect.bottom - 2 * unit_y,
            27 * unit_x,
            unit_y + 8,
        ),
        (
            OPEN,
            67 * unit_x,
            rect.bottom - 2 * unit_y,
            29 * unit_x,
            unit_y + 8,
        ),
    ] {
        // SAFETY: The footer children belong to the live parent on this thread.
        unsafe {
            MoveWindow(GetDlgItem(window, id), left, top, width_px, height_px, 1);
        }
    }
}
fn refresh(w: HWND, s: &mut State) {
    s.updating = true;
    let filter = read(w, FILTER).to_lowercase();
    s.visible.clear();
    // SAFETY: The list control copies each string during the synchronous send.
    unsafe {
        SendDlgItemMessageW(w, LIST, LB_RESETCONTENT, 0, 0);
    }
    for (i, row) in s
        .model
        .rows
        .iter()
        .enumerate()
        .filter(|(_, r)| r.key.contains(&filter))
    {
        s.visible.push(i);
        let label = format!(
            "{}{}{}\t{}\t{}",
            if row.staged.is_some() { "* " } else { "" },
            row.key,
            if row.key == "v7-conpty" { " †" } else { "" },
            row.staged
                .as_ref()
                .map_or(row.value.as_str(), |v| v.as_deref().unwrap_or("(default)"))
                .replace('\n', "; ")
                .chars()
                .take(32)
                .collect::<String>(),
            row.source
        );
        // SAFETY: The list control copies each string during the synchronous send.
        unsafe {
            SendDlgItemMessageW(w, LIST, LB_ADDSTRING, 0, wide(&label).as_ptr() as isize);
        }
    }
    if let Some(index) = s
        .selected
        .and_then(|selected| s.visible.iter().position(|i| *i == selected))
    {
        // SAFETY: The list control copies each string during the synchronous send.
        unsafe {
            SendDlgItemMessageW(w, LIST, 0x0186, index, 0);
        }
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
    let Some(row) = s.selected.and_then(|i| s.model.rows.get(i)) else {
        return;
    };
    s.updating = true;
    text(w, DOC, &row.documentation.replace('\n', "\r\n"));
    let value = row
        .staged
        .as_ref()
        .map_or(row.value.as_str(), |v| v.as_deref().unwrap_or(""));
    text(w, VALUE, &value.replace('\n', "\r\n"));
    let options = choices(&row.key);
    // SAFETY: Selection and editor controls belong to this window and thread.
    unsafe {
        ShowWindow(
            GetDlgItem(w, VALUE),
            if options.is_empty() { SW_SHOW } else { SW_HIDE },
        );
        ShowWindow(
            GetDlgItem(w, CHOICE),
            if options.is_empty() { SW_HIDE } else { SW_SHOW },
        );
        SendDlgItemMessageW(w, CHOICE, CB_RESETCONTENT, 0, 0);
        for option in options {
            SendDlgItemMessageW(w, CHOICE, CB_ADDSTRING, 0, wide(option).as_ptr() as isize);
        }
        let index = options.iter().position(|v| *v == value).unwrap_or(0);
        SendDlgItemMessageW(w, CHOICE, CB_SETCURSEL, index, 0);
    }
    s.updating = false;
    // SAFETY: Selection and editor controls belong to this window and thread.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(GetDlgItem(w, 109), ptr::null(), 1);
    }
}
fn command(w: HWND, s: &mut State, id: i32, notification: u32) {
    match id {
        FILTER if notification == EN_CHANGE => refresh(w, s),
        LIST if notification == LBN_SELCHANGE => select(w, s),
        VALUE | CHOICE if notification == EN_CHANGE || notification == CBN_SELCHANGE => {
            if let Some(row) = s.selected.and_then(|i| s.model.rows.get_mut(i)) {
                let value = read(w, id).replace("\r\n", "\n");
                row.staged = if value == row.value {
                    None
                } else {
                    Some(Some(value))
                };
            }
            refresh(w, s);
            // SAFETY: The child repaint or close request targets this owned window.
            unsafe {
                windows_sys::Win32::Graphics::Gdi::InvalidateRect(
                    GetDlgItem(w, 109),
                    ptr::null(),
                    1,
                );
            }
        }
        RESET => {
            if let Some(row) = s.selected.and_then(|i| s.model.rows.get_mut(i)) {
                row.staged = Some(None);
            }
            refresh(w, s);
            select(w, s);
        }
        APPLY => {
            let result = apply(w, s);
            text(
                w,
                ERROR,
                &result.err().unwrap_or_else(|| {
                    "Saved. Live reload requested; v7-conpty requires restart.".into()
                }),
            );
        }
        RELOAD => reload_snapshot(w, s),
        OPEN => {
            if let Err(e) = (s.open_file)() {
                text(w, ERROR, &e);
            }
        }
        // SAFETY: The child repaint or close request targets this owned window.
        2 => unsafe {
            PostMessageW(w, WM_CLOSE, 0, 0);
        },
        _ => {}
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
            SendMessageW(window, WM_COMMAND, 1, 0);
            return true;
        }
        IsDialogMessageW(window, message) != 0
    }
}

fn swatch(w: HWND, s: &State, lp: LPARAM) {
    use windows_sys::Win32::{
        Graphics::Gdi::{CreateSolidBrush, FillRect},
        UI::Controls::DRAWITEMSTRUCT,
    };
    // SAFETY: WM_DRAWITEM supplies a live structure and drawing DC for this call.
    unsafe {
        let draw = &*(lp as *const DRAWITEMSTRUCT);
        if draw.CtlID != 109 {
            return;
        }
        let color = s
            .selected
            .and_then(|i| s.model.rows.get(i))
            .filter(|r| v7_core::colors::KEYS.contains(&r.key.as_str()))
            .and_then(|_| v7_core::colors::rgb(&read(w, VALUE)));
        if let Some([red, green, blue]) = color {
            let brush =
                CreateSolidBrush(u32::from(red) | u32::from(green) << 8 | u32::from(blue) << 16);
            FillRect(draw.hDC, &raw const draw.rcItem, brush);
            DeleteObject(brush);
        } else {
            FillRect(
                draw.hDC,
                &raw const draw.rcItem,
                GetSysColorBrush(COLOR_BTNFACE),
            );
        }
    }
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
                reload(w);
            }
            Err(e) => text(w, ERROR, &e),
        }
    }
}

// List-box tab stops use dialog units for their own font, rather than the
// process default GUI font. Match the setup dialog's alphabet measurement.
fn column_units(window: HWND, font: HFONT) -> i32 {
    use windows_sys::Win32::{Foundation::SIZE, Graphics::Gdi::GetTextExtentPoint32W};
    let alphabet = wide("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz");
    // SAFETY: This UI thread borrows the DC, restores its font and releases it.
    unsafe {
        let dc = GetDC(window);
        let old = SelectObject(dc, font);
        let mut size = SIZE::default();
        GetTextExtentPoint32W(dc, alphabet.as_ptr(), 52, &raw mut size);
        SelectObject(dc, old);
        ReleaseDC(window, dc);
        ((size.cx / 26 + 1) / 2).max(4)
    }
}
