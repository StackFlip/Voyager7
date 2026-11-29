//! The `keybind` editor of the Settings detail pane (owner request
//! 2026-11-29): every effective binding as its shortcut and a readable
//! action, the ones that differ from Ghostty's defaults marked and listed
//! first, and the selected one edited through a box that records the
//! shortcut as it is pressed, an action drop-down with its parameter, and
//! the binding as written (for what the other fields cannot say, such as
//! `global:` or sequences). The model is `v7_core::keybind_editor`; Settings
//! writes only the differences from the defaults.
// Native HWND dimensions, pixel geometry and bounded control indices use
// Win32 scalar types.
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]
use crate::look::{self, Look, wide};
use alloc::{string::String, vec::Vec};
use v7_core::keybind_editor::{self as model, Parts, State};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    UI::{
        Controls::DRAWITEMSTRUCT,
        Input::KeyboardAndMouse::{EnableWindow, GetKeyState, SetFocus},
        WindowsAndMessaging::{
            BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT,
            CB_SETCURSEL, CBS_DROPDOWNLIST, CallWindowProcW, ES_AUTOHSCROLL, GWLP_WNDPROC,
            GetPropW, GetWindowLongPtrW, LB_ADDSTRING, LB_GETCURSEL, LB_RESETCONTENT, LB_SETCURSEL,
            LBS_HASSTRINGS, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LBS_OWNERDRAWFIXED, RemovePropW,
            SendDlgItemMessageW, SendMessageW, SetPropW, SetWindowLongPtrW, WM_SETREDRAW,
            WS_TABSTOP, WS_VSCROLL,
        },
    },
};

pub(crate) const LIST: i32 = 142;
pub(crate) const NEW: i32 = 143;
pub(crate) const DELETE: i32 = 144;
pub(crate) const RESTORE: i32 = 145;
pub(crate) const KEY_LABEL: i32 = 146;
pub(crate) const KEY: i32 = 147;
pub(crate) const PERFORMABLE: i32 = 148;
pub(crate) const ACTION_LABEL: i32 = 149;
pub(crate) const ACTION: i32 = 150;
pub(crate) const PARAMETER_LABEL: i32 = 151;
pub(crate) const PARAMETER: i32 = 152;
pub(crate) const RAW_LABEL: i32 = 153;
pub(crate) const RAW: i32 = 154;
/// Every control of this editor.
pub(crate) const CONTROLS: [i32; 13] = [
    LIST,
    NEW,
    DELETE,
    RESTORE,
    KEY_LABEL,
    KEY,
    PERFORMABLE,
    ACTION_LABEL,
    ACTION,
    PARAMETER_LABEL,
    PARAMETER,
    RAW_LABEL,
    RAW,
];
/// The window message the shortcut box sends its window with a pressed
/// key: the key's code and the modifier bits.
pub(crate) const CAPTURED: u32 = 0x8032;
const BUTTONS: [(i32, &str); 3] = [
    (NEW, "&New"),
    (DELETE, "De&lete"),
    (RESTORE, "&Restore default"),
];
const LABELS: [(i32, &str); 4] = [
    (KEY_LABEL, "&Shortcut:"),
    (ACTION_LABEL, "Ac&tion:"),
    (PARAMETER_LABEL, "Para&meter:"),
    (RAW_LABEL, "As &written:"),
];

/// What the editor holds: the effective bindings and the rows shown.
#[derive(Debug, Default)]
pub(crate) struct Keys {
    pub entries: Vec<String>,
    rows: Vec<(Option<usize>, String, State)>,
    catalog: Vec<model::Choice>,
    /// The parts of the selected binding.
    parts: Parts,
    /// The shortcut column's width: the widest shortcut shown.
    column: i32,
}

fn send(w: HWND, id: i32, message: u32, word: usize, long: isize) -> isize {
    // SAFETY: Messages to live children of the Settings window on its thread.
    unsafe { SendDlgItemMessageW(w, id, message, word, long) }
}
fn enable(w: HWND, id: i32, on: bool) {
    // SAFETY: Enabling a live child on this thread.
    unsafe {
        EnableWindow(look::child(w, id), i32::from(on));
    }
}

/// Create the editor's controls (hidden by `settings_edit::create`).
pub(crate) fn create(w: HWND, look: &Look) {
    let list = WS_TABSTOP | (LBS_NOTIFY | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT) as u32;
    let list = crate::native::field(
        w,
        look.body,
        "LISTBOX",
        list | LBS_OWNERDRAWFIXED as u32,
        LIST,
        true,
    );
    crate::native::track(list);
    for (id, label) in BUTTONS {
        look::control(w, look.body, "BUTTON", label, WS_TABSTOP, 0, id);
    }
    let edit = WS_TABSTOP | ES_AUTOHSCROLL as u32;
    for (id, label) in LABELS {
        look::control(w, look.body, "STATIC", label, 0, 0, id);
        match id {
            KEY_LABEL => {
                let key = crate::native::field(w, look.body, "EDIT", edit, KEY, false);
                capture(key);
                // EM_SETCUEBANNER, shown even while focused.
                let cue = wide("Press the keys");
                // SAFETY: The live edit copies the cue synchronously.
                unsafe {
                    SendMessageW(key, 0x1501, 1, cue.as_ptr() as isize);
                }
                let check = WS_TABSTOP | BS_AUTOCHECKBOX as u32;
                look::control(
                    w,
                    look.body,
                    "BUTTON",
                    "Only when it can &act",
                    check,
                    0,
                    PERFORMABLE,
                );
            }
            ACTION_LABEL => {
                let combo = WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32;
                crate::native::field(w, look.body, "COMBOBOX", combo, ACTION, false);
                crate::native::fit_combo(w, ACTION, look.y(14));
            }
            PARAMETER_LABEL => {
                crate::native::field(w, look.body, "EDIT", edit, PARAMETER, false);
            }
            _ => {
                crate::native::field(w, look.mono, "EDIT", edit, RAW, false);
                // EM_SETLIMITTEXT: one binding is one config line.
                send(w, RAW, 0x00c5, 4096, 0);
            }
        }
    }
    let row = isize::try_from(look.unit.1 + look::space(look::GAP)).unwrap_or(20);
    send(w, LIST, 0x01a0, 0, row); // LB_SETITEMHEIGHT
}

/// Fill the editor from a `keybind` value.
pub(crate) fn load(w: HWND, keys: &mut Keys, value: &str) {
    keys.entries = model::effective(value);
    if keys.catalog.is_empty() {
        keys.catalog = model::catalog();
    }
    send(w, ACTION, CB_RESETCONTENT, 0, 0);
    for choice in &keys.catalog {
        send(
            w,
            ACTION,
            CB_ADDSTRING,
            0,
            wide(&choice.title).as_ptr() as isize,
        );
    }
    // CB_SETMINVISIBLE
    send(w, ACTION, 0x1701, 16, 0);
    refill(w, keys, Some(0));
}
/// The `keybind` value: only what differs from the defaults.
pub(crate) fn value(keys: &Keys) -> String {
    let entries: Vec<String> = keys
        .entries
        .iter()
        .filter(|e| !e.trim().is_empty())
        .cloned()
        .collect();
    model::value(&entries)
}

/// Rebuild the rows and select `row` (an index into the rows).
fn refill(w: HWND, keys: &mut Keys, row: Option<usize>) {
    keys.rows = model::rows(&keys.entries);
    keys.column = 0;
    let font = send(w, LIST, 0x0031, 0, 0) as windows_sys::Win32::Graphics::Gdi::HFONT;
    for (_, line, _) in &keys.rows {
        let trigger = v7_core::bindings::split(line).map_or("", |(t, _)| t);
        let readable = v7_core::bindings::readable(trigger);
        keys.column = keys.column.max(Look::width(font, &readable));
    }
    keys.column += crate::app_ui::px(12);
    let list = look::child(w, LIST);
    // SAFETY: Redraw is suspended around synchronous edits of the live list.
    unsafe {
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for (_, line, _) in &keys.rows {
            SendMessageW(list, LB_ADDSTRING, 0, wide(line).as_ptr() as isize);
        }
        let row = row.filter(|r| *r < keys.rows.len());
        SendMessageW(list, LB_SETCURSEL, row.unwrap_or(usize::MAX), 0);
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(list, core::ptr::null(), 1);
    }
    selected(w, keys);
}
/// Refill and keep the entry `index` selected (its row may move).
fn follow(w: HWND, keys: &mut Keys, index: usize) {
    keys.rows = model::rows(&keys.entries);
    let row = keys.rows.iter().position(|(i, ..)| *i == Some(index));
    refill(w, keys, row);
}
fn current(w: HWND, keys: &Keys) -> Option<usize> {
    usize::try_from(send(w, LIST, LB_GETCURSEL, 0, 0))
        .ok()
        .filter(|r| *r < keys.rows.len())
}
/// Show the selected binding in the fields; enable what applies to it.
fn selected(w: HWND, keys: &mut Keys) {
    let row = current(w, keys).and_then(|r| keys.rows.get(r)).cloned();
    let (index, line, state) = row.unwrap_or((None, String::new(), State::Default));
    keys.parts = model::parts(&line).unwrap_or_default();
    show_parts(w, keys);
    look::set_text(w, RAW, &line);
    let editable = index.is_some();
    for id in [KEY, PERFORMABLE, ACTION, PARAMETER, RAW] {
        enable(w, id, editable);
    }
    enable(w, DELETE, editable);
    enable(w, RESTORE, matches!(state, State::Changed | State::Removed));
}
/// The shortcut, flag, action and parameter fields from `keys.parts`.
fn show_parts(w: HWND, keys: &Keys) {
    let parts = &keys.parts;
    let readable = if parts.trigger.is_empty() {
        String::new()
    } else {
        v7_core::bindings::readable(&parts.trigger)
    };
    look::set_text(w, KEY, &readable);
    send(
        w,
        PERFORMABLE,
        BM_SETCHECK,
        usize::from(parts.performable),
        0,
    );
    let choice = keys.catalog.iter().position(|c| c.name == parts.name);
    send(w, ACTION, CB_SETCURSEL, choice.unwrap_or(usize::MAX), 0);
    let hint = choice
        .and_then(|c| keys.catalog.get(c))
        .map_or("", |c| c.hint);
    let takes = choice
        .and_then(|c| keys.catalog.get(c))
        .is_some_and(|c| c.parameter.is_some())
        || parts.parameter.is_some();
    look::set_text(w, PARAMETER, parts.parameter.as_deref().unwrap_or(""));
    enable(w, PARAMETER, takes);
    // The parameter's meaning as its cue.
    let cue = wide(hint);
    send(w, PARAMETER, 0x1501, 1, cue.as_ptr() as isize);
}
/// Write the fields back into the selected entry; true when it changed.
fn store(w: HWND, keys: &mut Keys, line: String) -> bool {
    let Some(index) = current(w, keys)
        .and_then(|r| keys.rows.get(r))
        .and_then(|(i, ..)| *i)
    else {
        return false;
    };
    let Some(slot) = keys.entries.get_mut(index) else {
        return false;
    };
    if *slot == line {
        return false;
    }
    *slot = line;
    follow(w, keys, index);
    true
}
fn compose_and_store(w: HWND, keys: &mut Keys) -> bool {
    let line = model::compose(&keys.parts);
    let changed = store(w, keys, line.clone());
    look::set_text(w, RAW, &line);
    changed
}

/// A key pressed in the shortcut box: `code` is the key's `Key` code.
pub(crate) fn captured(w: HWND, keys: &mut Keys, code: u32, mods: u16) -> bool {
    let Some(key) = v7_core::input::Key::from_code(code) else {
        return false;
    };
    let Some(trigger) = v7_core::bindings::trigger_text(key, mods) else {
        return false;
    };
    keys.parts.trigger = trigger;
    look::set_text(w, KEY, &v7_core::bindings::readable(&keys.parts.trigger));
    compose_and_store(w, keys)
}

/// `WM_COMMAND` from an editor control; None when it is not one, else
/// whether the value changed.
pub(crate) fn command(w: HWND, keys: &mut Keys, id: i32, code: u32) -> Option<bool> {
    const EN_CHANGE: u32 = 0x0300;
    const BN_CLICKED: u32 = 0;
    const LBN_SELCHANGE: u32 = 1;
    const CBN_SELCHANGE: u32 = 1;
    Some(match (id, code) {
        (LIST, LBN_SELCHANGE) => {
            selected(w, keys);
            false
        }
        (PERFORMABLE, BN_CLICKED) => {
            keys.parts.performable = send(w, PERFORMABLE, BM_GETCHECK, 0, 0) == 1;
            compose_and_store(w, keys)
        }
        (ACTION, CBN_SELCHANGE) => {
            let Some(choice) = usize::try_from(send(w, ACTION, CB_GETCURSEL, 0, 0))
                .ok()
                .and_then(|i| keys.catalog.get(i))
            else {
                return Some(false);
            };
            keys.parts.name.clone_from(&choice.name);
            keys.parts.parameter = choice.parameter.map(String::from);
            show_parts(w, keys);
            compose_and_store(w, keys)
        }
        (PARAMETER, EN_CHANGE) => {
            let text = look::text_of(w, PARAMETER);
            keys.parts.parameter = Some(text);
            compose_and_store(w, keys)
        }
        (RAW, EN_CHANGE) => {
            let line = look::text_of(w, RAW).replace(['\r', '\n'], "");
            let changed = store(w, keys, line.clone());
            keys.parts = model::parts(&line).unwrap_or_default();
            show_parts(w, keys);
            changed
        }
        (NEW, BN_CLICKED) => {
            keys.entries.push(String::new());
            follow(w, keys, keys.entries.len() - 1);
            // SAFETY: Focus moves to a live child of this window.
            unsafe {
                SetFocus(look::child(w, KEY));
            }
            false
        }
        (DELETE, BN_CLICKED) => {
            let Some(index) = current(w, keys)
                .and_then(|r| keys.rows.get(r))
                .and_then(|(i, ..)| *i)
            else {
                return Some(false);
            };
            let row = current(w, keys);
            keys.entries.remove(index);
            refill(w, keys, row);
            true
        }
        (RESTORE, BN_CLICKED) => restore(w, keys),
        _ => return None,
    })
}
/// Restore default: a removed default comes back; a changed one runs its
/// default action again.
fn restore(w: HWND, keys: &mut Keys) -> bool {
    let Some((index, line, state)) = current(w, keys).and_then(|r| keys.rows.get(r)).cloned()
    else {
        return false;
    };
    let trigger = v7_core::bindings::split(&line).map_or("", |(t, _)| t);
    let Some(default) = model::effective("").into_iter().find(|d| {
        v7_core::bindings::split(d)
            .is_some_and(|(t, _)| v7_core::bindings::same_trigger(t, trigger))
    }) else {
        return false;
    };
    let index = match (state, index) {
        (State::Removed, _) => {
            keys.entries.push(default);
            keys.entries.len() - 1
        }
        (_, Some(index)) => {
            if let Some(slot) = keys.entries.get_mut(index) {
                *slot = default;
            }
            index
        }
        _ => return false,
    };
    follow(w, keys, index);
    true
}

/// `WM_DRAWITEM` for the binding list.
#[allow(clippy::too_many_lines)] // Dot, shortcut, action and tag of one row.
pub(crate) fn draw(keys: &Keys, look: &Look, item: &DRAWITEMSTRUCT) {
    use windows_sys::Win32::UI::Controls::{ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED};
    if item.itemID == u32::MAX {
        return;
    }
    let Some((_, line, state)) = keys.rows.get(item.itemID as usize) else {
        return;
    };
    let p = crate::theme::palette();
    let selected = item.itemState & ODS_SELECTED != 0;
    let focused = item.itemState & ODS_FOCUS != 0;
    let hot = crate::native::hot(item.hwndItem) == Some(item.itemID);
    let ink = crate::native::row(
        item.hwndItem,
        item.hDC,
        &item.rcItem,
        selected,
        focused,
        hot,
    );
    let strong = ink != look::ink(false);
    let gray = if strong { ink } else { p.muted };
    // Text and marks inside the highlight's padding (`native::row_text`).
    let r = crate::native::row_text(&item.rcItem);
    let dot = (look.unit.1 / 2).max(8);
    if matches!(state, State::Added | State::Changed) {
        let top = i32::midpoint(r.top, r.bottom) - dot / 2;
        let rect = RECT {
            left: r.left,
            top,
            right: r.left + dot,
            bottom: top + dot,
        };
        look::indicator(item.hDC, &rect, true);
    }
    let (trigger, action) = v7_core::bindings::split(line).unwrap_or((line, ""));
    let shortcut = if trigger.is_empty() {
        String::from("(press the keys)")
    } else {
        v7_core::bindings::readable(trigger)
    };
    let main = if *state == State::Removed { gray } else { ink };
    let left = r.left + dot + look::space(look::TIGHT);
    let width = r.right - left;
    let split = left + keys.column.min(width * 2 / 5);
    let first = RECT {
        left,
        right: split - look::space(look::GAP),
        ..r
    };
    look::text(item.hDC, look.body, main, &first, &shortcut, look::LINE);
    let incomplete = trigger.is_empty() || action.is_empty();
    let tag = match state {
        State::Invalid if incomplete => "incomplete",
        State::Default => "",
        State::Changed => "changed",
        State::Added => "added",
        State::Removed => "removed",
        State::Invalid => "not supported",
    };
    let tag_width = if tag.is_empty() {
        0
    } else {
        Look::width(look.body, tag) + look::space(look::GAP)
    };
    let second = RECT {
        left: split,
        right: r.right - tag_width,
        ..r
    };
    let title = if action.is_empty() {
        String::new()
    } else {
        model::title(action)
    };
    look::text(item.hDC, look.body, main, &second, &title, look::LINE);
    if !tag.is_empty() {
        let right = r;
        let color = if *state == State::Invalid && !strong {
            p.error
        } else {
            gray
        };
        let format = look::LINE | windows_sys::Win32::Graphics::Gdi::DT_RIGHT;
        look::text(item.hDC, look.body, color, &right, tag, format);
    }
    if focused && item.itemState & ODS_NOFOCUSRECT == 0 {
        // SAFETY: The DC belongs to this draw request.
        unsafe {
            windows_sys::Win32::Graphics::Gdi::DrawFocusRect(item.hDC, &raw const item.rcItem);
        }
    }
}

/// Place the editor in `[left, top, width, bottom]`; returns the y below it.
pub(crate) fn layout(
    look: &Look,
    [left, top, width, bottom]: [i32; 4],
    positions: &mut Vec<(i32, [i32; 4])>,
) -> i32 {
    let field = look.y(14);
    let gap = look::space(look::GAP);
    // The list takes the full width; its buttons run under it.
    let fields = 5 * (field + gap) + field;
    let list_height = (bottom - top - fields - gap).max(field * 4);
    positions.push((LIST, [left, top, width, list_height]));
    let mut x = left;
    let row = top + list_height + gap;
    for (id, label) in BUTTONS {
        let size = (Look::width(look.body, &label.replace('&', "")) + look.x(16)).max(look.x(50));
        positions.push((id, [x, row, size, field]));
        x += size + gap;
    }
    let label = LABELS
        .iter()
        .map(|(_, l)| Look::width(look.body, &l.replace('&', "")))
        .max()
        .unwrap_or(0)
        + gap;
    let text = (field - look.unit.1) / 2;
    let x = left + label;
    let rest = width - label;
    let mut y = row + field + look::space(look::GUTTER);
    // The shortcut box, with the performable flag beside it.
    let key = (rest / 2).max(look.x(60)).min(rest);
    positions.push((KEY_LABEL, [left, y + text, label, look.unit.1]));
    positions.push((KEY, [x, y, key, field]));
    positions.push((
        PERFORMABLE,
        [x + key + gap, y, (rest - key - gap).max(1), field],
    ));
    y += field + gap;
    for (id, label_id) in [
        (ACTION, ACTION_LABEL),
        (PARAMETER, PARAMETER_LABEL),
        (RAW, RAW_LABEL),
    ] {
        positions.push((label_id, [left, y + text, label, look.unit.1]));
        let height = if id == ACTION {
            field + look.unit.1 * 16
        } else {
            field
        };
        positions.push((id, [x, y, rest, height]));
        y += field + gap;
    }
    y - gap
}

/// Record shortcuts in the edit `control`: every key press (Tab and
/// Shift+Tab still move the focus) goes to its window as `CAPTURED`.
fn capture(control: HWND) {
    // SAFETY: Replaces the procedure of a live control of this thread; the
    // previous one is kept in a property for chaining.
    unsafe {
        let previous = GetWindowLongPtrW(control, GWLP_WNDPROC);
        SetPropW(
            control,
            windows_sys::core::w!("V7KeyProc"),
            previous as *mut core::ffi::c_void,
        );
        SetWindowLongPtrW(
            control,
            GWLP_WNDPROC,
            capture_procedure as *const () as usize as isize,
        );
    }
}
/// Whether `control` records shortcuts (Enter and Escape are keys there).
pub(crate) fn captures(control: HWND) -> bool {
    // SAFETY: Read-only property of a window of this thread.
    unsafe { !GetPropW(control, windows_sys::core::w!("V7KeyProc")).is_null() }
}
fn down(key: i32) -> bool {
    // SAFETY: Reading the thread's key state has no preconditions.
    unsafe { GetKeyState(key) < 0 }
}
unsafe extern "system" fn capture_procedure(
    window: HWND,
    message: u32,
    word: WPARAM,
    long: LPARAM,
) -> LRESULT {
    let _dpi = crate::dpi::Scope::enter(window);
    // SAFETY: The property holds the control's original procedure; messages
    // go to this control's live parent on its thread.
    unsafe {
        let previous = GetPropW(window, windows_sys::core::w!("V7KeyProc"));
        let previous: windows_sys::Win32::UI::WindowsAndMessaging::WNDPROC =
            core::mem::transmute(previous);
        match message {
            0x0082 => {
                // WM_NCDESTROY
                SetWindowLongPtrW(
                    window,
                    GWLP_WNDPROC,
                    previous.map_or(0, |p| p as usize as isize),
                );
                RemovePropW(window, windows_sys::core::w!("V7KeyProc"));
            }
            0x0087 => {
                // WM_GETDLGCODE: every key but Tab and Shift+Tab.
                let message = long as *const windows_sys::Win32::UI::WindowsAndMessaging::MSG;
                let tab = !message.is_null()
                    && (*message).message == 0x0100
                    && (*message).wParam == 0x09
                    && !down(0x11)
                    && !down(0x12);
                if !tab {
                    return 0x0004 | 0x0080 | 0x0001; // ALLKEYS | CHARS | ARROWS
                }
            }
            0x0100 | 0x0104 => {
                // WM_KEYDOWN, WM_SYSKEYDOWN
                let key = v7_core::input::physical(
                    word as u16,
                    ((long >> 16) & 0xff) as u8,
                    long & (1 << 24) != 0,
                );
                let mods = u16::from(down(0x10))
                    | u16::from(down(0x11)) << 1
                    | u16::from(down(0x12)) << 2
                    | u16::from(down(0x5b) || down(0x5c)) << 3;
                let parent = windows_sys::Win32::UI::WindowsAndMessaging::GetParent(window);
                SendMessageW(parent, CAPTURED, key.code() as usize, mods as isize);
                return 0;
            }
            // Typed characters, key releases (Alt alone opens no menu) and
            // pasting never change the recorded shortcut.
            0x0101 | 0x0102 | 0x0103 | 0x0105 | 0x0106 | 0x0107 | 0x0302 | 0x0300 | 0x0303 => {
                return 0;
            }
            _ => {}
        }
        CallWindowProcW(previous, window, message, word, long)
    }
}
