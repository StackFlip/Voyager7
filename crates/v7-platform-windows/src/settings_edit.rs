//! The typed editors of the Settings detail pane (layout A): a text field,
//! a colour (swatch, hex field, Windows' colour picker), a drop-down, a
//! check box, a number or duration with a spin button, and for repeatable
//! keys an ordered list edited like Windows' Path dialog (New, Edit, Delete,
//! Move Up, Move Down, with the selected entry in a field below), which for
//! `font-family` adds a picker of installed fonts with a preview.
//!
//! `v7_core::settings_editor::kind` picks the editor; every control is a
//! native Win32 control in the app UI theme (`crate::theme`).
// Native HWND dimensions, pixel geometry and bounded control indices use
// Win32 scalar types.
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]
use crate::look::{self, Look, wide};
use alloc::{string::String, vec::Vec};
use core::ptr;
use v7_core::settings_editor::{Kind, kind, options};
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, RECT},
    Graphics::Gdi::HFONT,
    UI::{
        Controls::DRAWITEMSTRUCT,
        Input::KeyboardAndMouse::{EnableWindow, SetFocus},
        WindowsAndMessaging::{
            BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, CB_ADDSTRING, CB_GETCURSEL, CB_RESETCONTENT,
            CB_SETCURSEL, CBS_DROPDOWNLIST, ES_AUTOHSCROLL, LB_ADDSTRING, LB_DELETESTRING,
            LB_GETCURSEL, LB_INSERTSTRING, LB_RESETCONTENT, LB_SETCURSEL, LBS_HASSTRINGS,
            LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LBS_OWNERDRAWFIXED, SendDlgItemMessageW, WS_TABSTOP,
            WS_VSCROLL,
        },
    },
};

pub(crate) const VALUE: i32 = 103;
pub(crate) const CHOICE: i32 = 104;
pub(crate) const SWATCH: i32 = 109;
pub(crate) const CHECK: i32 = 122;
pub(crate) const SPIN: i32 = 123;
pub(crate) const PICK: i32 = 124;
pub(crate) const ITEMS: i32 = 125;
pub(crate) const ENTRY: i32 = 126;
pub(crate) const NEW: i32 = 127;
pub(crate) const EDIT: i32 = 128;
pub(crate) const DELETE: i32 = 129;
pub(crate) const UP: i32 = 130;
pub(crate) const DOWN: i32 = 131;
pub(crate) const FONTS: i32 = 132;
pub(crate) const PREVIEW: i32 = 133;
pub(crate) const ENTRY_LABEL: i32 = 134;
pub(crate) const FONTS_LABEL: i32 = 135;
/// One check box per flag (`Kind::Flags`), at most `FLAGS_MAX`.
pub(crate) const FLAG: i32 = 136;
const FLAGS_MAX: i32 = 6;
/// The search box over the installed fonts.
pub(crate) const FONT_FILTER: i32 = 155;
/// Every editor control, hidden unless the selected key's kind uses it.
pub(crate) const CONTROLS: [i32; 24] = [
    FLAG,
    FLAG + 1,
    FLAG + 2,
    FLAG + 3,
    FLAG + 4,
    FLAG + 5,
    FONT_FILTER,
    VALUE,
    CHOICE,
    SWATCH,
    CHECK,
    SPIN,
    PICK,
    ITEMS,
    ENTRY,
    NEW,
    EDIT,
    DELETE,
    UP,
    DOWN,
    FONTS,
    PREVIEW,
    ENTRY_LABEL,
    FONTS_LABEL,
];
const LIST_BUTTONS: [(i32, &str); 5] = [
    (NEW, "&New"),
    (EDIT, "&Edit"),
    (DELETE, "De&lete"),
    (UP, "Move &Up"),
    (DOWN, "Move Do&wn"),
];
/// Installed font families listed at most.
const FAMILIES_MAX: usize = 4096;
/// Text the font preview draws.
const SAMPLE: &str = "The quick brown fox  0O 1lI {}[] => != 0123456789";

/// The editor of one selected key: its kind and, for repeatable keys, the
/// entries being edited.
#[derive(Debug, Default)]
pub(crate) struct Editor {
    pub key: String,
    pub entries: Vec<String>,
    /// Installed font families (name, fixed pitch), read on first use.
    pub families: Vec<(String, bool)>,
    /// The preview font and the family it shows.
    pub preview: Option<(HFONT, String)>,
    /// What an empty `font-family` uses, shown in its place.
    pub default_fonts: Vec<String>,
    /// The `keybind` editor's state.
    pub keys: crate::settings_keys::Keys,
    /// The `theme` and `palette` editors' state.
    pub themes: crate::settings_theme::Picker,
    /// What those editors need from the model, set before `load`.
    pub colors: Vec<(String, String)>,
    pub theme: String,
    pub folder: String,
}
impl Drop for Editor {
    fn drop(&mut self) {
        if let Some((font, _)) = self.preview.take() {
            // SAFETY: The preview font is owned here and no longer selected.
            unsafe {
                windows_sys::Win32::Graphics::Gdi::DeleteObject(font);
            }
        }
    }
}

fn send(w: HWND, id: i32, message: u32, word: usize, long: isize) -> isize {
    // SAFETY: Messages to live children of the Settings window on its thread.
    unsafe { SendDlgItemMessageW(w, id, message, word, long) }
}
fn show(w: HWND, id: i32, visible: bool) {
    // SAFETY: Visibility change of a live child on this thread.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::ShowWindow(
            crate::look::child(w, id),
            if visible { 5 } else { 0 },
        );
    }
}
fn enable(w: HWND, id: i32, on: bool) {
    // SAFETY: Enabling a live child on this thread.
    unsafe {
        EnableWindow(crate::look::child(w, id), i32::from(on));
    }
}

/// Create every editor control, hidden.
pub(crate) fn create(w: HWND, look: &Look) {
    let edit = WS_TABSTOP | ES_AUTOHSCROLL as u32;
    crate::native::field(w, look.body, "EDIT", edit, VALUE, false);
    let combo = WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32;
    crate::native::field(w, look.body, "COMBOBOX", combo, CHOICE, false);
    crate::native::fit_combo(w, CHOICE, look.y(14));
    look::control(w, look.body, "STATIC", "", 13, 0, SWATCH);
    let check = WS_TABSTOP | BS_AUTOCHECKBOX as u32;
    look::control(w, look.body, "BUTTON", "&Enabled", check, 0, CHECK);
    let spin = look::control(w, look.body, "msctls_updown32", "", 0, 0, SPIN);
    crate::theme::subclass(spin);
    // UDM_SETRANGE32 and UDM_SETPOS32: the position never moves (UDN_DELTAPOS
    // refuses it); only the direction of a click matters.
    send(w, SPIN, 0x046f, 0, 100);
    send(w, SPIN, 0x0471, 0, 50);
    look::control(w, look.body, "BUTTON", "&Pick colour…", WS_TABSTOP, 0, PICK);
    let list = WS_TABSTOP | (LBS_NOTIFY | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT) as u32;
    let list = list | LBS_OWNERDRAWFIXED as u32;
    for id in [ITEMS, FONTS] {
        let font = if id == ITEMS { look.mono } else { look.body };
        let control = crate::native::field(w, font, "LISTBOX", list, id, true);
        crate::native::track(control);
    }
    look::control(w, look.body, "STATIC", "E&ntry:", 0, 0, ENTRY_LABEL);
    crate::native::field(w, look.mono, "EDIT", edit, ENTRY, false);
    // EM_SETLIMITTEXT: one entry is one config line.
    send(w, ENTRY, 0x00c5, 4096, 0);
    for (id, label) in LIST_BUTTONS {
        look::control(w, look.body, "BUTTON", label, WS_TABSTOP, 0, id);
    }
    look::control(
        w,
        look.body,
        "STATIC",
        "&Installed fonts, fixed-pitch first (double-click adds one):",
        0,
        0,
        FONTS_LABEL,
    );
    let filter = crate::native::field(w, look.body, "EDIT", edit, FONT_FILTER, false);
    let cue = wide("Search installed fonts");
    // SAFETY: EM_SETCUEBANNER copies the cue synchronously.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
            filter,
            0x1501,
            1,
            cue.as_ptr() as isize,
        );
    }
    for index in 0..FLAGS_MAX {
        let check = WS_TABSTOP | BS_AUTOCHECKBOX as u32;
        look::control(w, look.body, "BUTTON", "", check, 0, FLAG + index);
    }
    crate::settings_keys::create(w, look);
    crate::settings_theme::create(w, look);
    look::control(w, look.body, "STATIC", "", 13, 0, PREVIEW);
    let row = isize::try_from(look.unit.1 + look::space(look::GAP)).unwrap_or(18);
    for id in [ITEMS, FONTS] {
        // LB_SETITEMHEIGHT: WM_MEASUREITEM arrived while the state was borrowed.
        send(w, id, 0x01a0, 0, row);
    }
    for id in all_controls() {
        show(w, *id, false);
    }
}

/// The controls `kind` shows.
fn uses(kind: Kind) -> &'static [i32] {
    match kind {
        Kind::Text => &[VALUE],
        Kind::Color => &[VALUE, SWATCH, PICK],
        Kind::Choice => &[CHOICE],
        Kind::Toggle => &[CHECK],
        Kind::Number(_) | Kind::Duration => &[VALUE, SPIN],
        Kind::List => &[ITEMS, ENTRY_LABEL, ENTRY, NEW, EDIT, DELETE, UP, DOWN],
        Kind::Fonts => &[
            ITEMS,
            NEW,
            EDIT,
            DELETE,
            UP,
            DOWN,
            FONTS_LABEL,
            FONT_FILTER,
            FONTS,
            PREVIEW,
        ],
        Kind::Flags => &[FLAG, FLAG + 1, FLAG + 2, FLAG + 3, FLAG + 4, FLAG + 5],
        Kind::Keybind => &crate::settings_keys::CONTROLS,
        Kind::Theme => &crate::settings_theme::THEME,
        Kind::Palette => &crate::settings_theme::PALETTE,
    }
}
/// Every editor control, for hiding the ones a kind does not use.
fn all_controls() -> impl Iterator<Item = &'static i32> {
    CONTROLS
        .iter()
        .chain(&crate::settings_keys::CONTROLS)
        .chain(&crate::settings_theme::THEME)
        .chain(&crate::settings_theme::PALETTE)
}
/// Show only the editor of `key` (None: no key selected) and fill it with
/// `value`.
pub(crate) fn load(w: HWND, editor: &mut Editor, key: Option<&str>, value: &str) {
    let current = key.map(kind);
    let flags = key.map_or(0, |k| v7_core::settings_editor::flags(k).len());
    for id in all_controls() {
        let used = current.is_some_and(|k| uses(k).contains(id));
        let spare = (FLAG..FLAG + FLAGS_MAX).contains(id) && *id - FLAG >= flags as i32;
        show(w, *id, used && !spare);
    }
    let Some(key) = key else {
        editor.key.clear();
        return;
    };
    editor.key = String::from(key);
    let kind = kind(key);
    match kind {
        Kind::Choice => choice(w, key, value),
        Kind::Toggle => {
            send(w, CHECK, BM_SETCHECK, usize::from(value == "true"), 0);
        }
        Kind::List | Kind::Fonts => {
            editor.entries = value
                .lines()
                .filter(|line| !line.is_empty())
                .map(String::from)
                .collect();
            let fonts = kind == Kind::Fonts;
            for (id, list, font) in [(NEW, "&New", "&Add"), (EDIT, "&Edit", "&Replace")] {
                look::set_text(w, id, if fonts { font } else { list });
            }
            entries(w, editor, 0);
            if fonts {
                families(w, editor);
            }
        }
        Kind::Flags => {
            let states = v7_core::settings_editor::flag_states(key, value.trim());
            for (index, (name, _)) in v7_core::settings_editor::flags(key).iter().enumerate() {
                let id = FLAG + index as i32;
                look::set_text(w, id, name);
                let on = states.get(index).copied().unwrap_or(false);
                send(w, id, BM_SETCHECK, usize::from(on), 0);
            }
        }
        Kind::Keybind => crate::settings_keys::load(w, &mut editor.keys, value),
        Kind::Theme | Kind::Palette => {
            let context = crate::settings_theme::Context {
                folder: &editor.folder,
                theme: if kind == Kind::Theme {
                    value
                } else {
                    &editor.theme
                },
                colors: editor.colors.clone(),
            };
            if kind == Kind::Theme {
                crate::settings_theme::load_theme(w, &mut editor.themes, &context);
            } else {
                crate::settings_theme::load_palette(w, &mut editor.themes, &context, value);
            }
        }
        _ => crate::look::set_text(w, VALUE, value),
    }
    // SAFETY: Repaint request for a live child.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(
            crate::look::child(w, SWATCH),
            ptr::null(),
            1,
        );
    }
}
fn choice(w: HWND, key: &str, value: &str) {
    let options = options(key);
    send(w, CHOICE, CB_RESETCONTENT, 0, 0);
    for (_, label) in &options {
        send(w, CHOICE, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
    }
    // CB_SETMINVISIBLE: every value shows without a scroll bar.
    send(w, CHOICE, 0x1701, options.len().max(1), 0);
    let index = v7_core::settings_editor::selected(key, value).unwrap_or(usize::MAX);
    send(w, CHOICE, CB_SETCURSEL, index, 0);
}
/// Refill the entry list, select `index` and show it in the entry field.
fn entries(w: HWND, editor: &Editor, index: usize) {
    send(w, ITEMS, LB_RESETCONTENT, 0, 0);
    for entry in &editor.entries {
        send(w, ITEMS, LB_ADDSTRING, 0, wide(entry).as_ptr() as isize);
    }
    // An empty font-family shows the fonts it uses, marked as the default.
    if editor.entries.is_empty() && editor.key == "font-family" {
        for family in &editor.default_fonts {
            let row = send(w, ITEMS, LB_ADDSTRING, 0, wide(family).as_ptr() as isize);
            // LB_SETITEMDATA: a default row, not an entry.
            send(w, ITEMS, 0x019a, row as usize, 1);
        }
    }
    let index = index.min(editor.entries.len().saturating_sub(1));
    if editor.entries.is_empty() {
        send(w, ITEMS, LB_SETCURSEL, usize::MAX, 0);
    } else {
        send(w, ITEMS, LB_SETCURSEL, index, 0);
    }
    selected_entry(w, editor);
}
fn selected(w: HWND) -> Option<usize> {
    let index = usize::try_from(send(w, ITEMS, LB_GETCURSEL, 0, 0)).ok()?;
    // LB_GETITEMDATA: default rows are not entries.
    (send(w, ITEMS, 0x0199, index, 0) != 1).then_some(index)
}
/// Show the selected entry in the field and enable the buttons that apply.
pub(crate) fn selected_entry(w: HWND, editor: &Editor) {
    let index = selected(w);
    let text = index
        .and_then(|i| editor.entries.get(i))
        .map_or("", String::as_str);
    crate::look::set_text(w, ENTRY, text);
    let count = editor.entries.len();
    enable(w, ENTRY, index.is_some());
    enable(w, EDIT, index.is_some());
    enable(w, DELETE, index.is_some());
    enable(w, UP, index.is_some_and(|i| i > 0));
    enable(w, DOWN, index.is_some_and(|i| i + 1 < count));
    if editor.key == "font-family" {
        preview_changed(w);
    }
}

/// The value the editor holds now, as the configuration writes it.
pub(crate) fn value(w: HWND, editor: &Editor) -> Option<String> {
    match kind(&editor.key) {
        Kind::Choice => {
            let index = usize::try_from(send(w, CHOICE, CB_GETCURSEL, 0, 0)).ok()?;
            options(&editor.key)
                .get(index)
                .map(|(value, _)| String::from(*value))
        }
        Kind::Toggle => Some(String::from(if send(w, CHECK, BM_GETCHECK, 0, 0) == 1 {
            "true"
        } else {
            "false"
        })),
        Kind::Flags => {
            let count = v7_core::settings_editor::flags(&editor.key).len();
            let states: Vec<bool> = (0..count)
                .map(|i| send(w, FLAG + i as i32, BM_GETCHECK, 0, 0) == 1)
                .collect();
            Some(v7_core::settings_editor::flag_value(&editor.key, &states))
        }
        Kind::Keybind => Some(crate::settings_keys::value(&editor.keys)),
        Kind::Theme => Some(crate::settings_theme::theme_value(&editor.themes)),
        Kind::Palette => Some(crate::settings_theme::palette_value(&editor.themes)),
        // An empty entry would reset the whole list in the file: left out.
        Kind::List | Kind::Fonts => Some(
            editor
                .entries
                .iter()
                .filter(|entry| !entry.trim().is_empty())
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join("\n"),
        ),
        _ => Some(crate::look::text_of(w, VALUE)),
    }
}

/// What a command from an editor control did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// The value changed: stage it.
    Value,
    /// Only the editor's own state changed.
    None,
    /// The editor's controls moved: lay the pane out again.
    Layout,
    /// Windows' colour picker for the value (Pick colour…). It is modal,
    /// so Settings runs it once the model is no longer borrowed
    /// (`settings_ui::run_dialog`), then calls `colour_chosen`.
    PickColour,
    /// Windows' colour picker for palette entry `index`, starting at its
    /// colour; then `palette_chosen`.
    PickPalette(usize, Option<[u8; 3]>),
}
/// `WM_COMMAND` from an editor control; None when it is not one.
pub(crate) fn command(w: HWND, editor: &mut Editor, id: i32, code: u32) -> Option<Change> {
    const EN_CHANGE: u32 = 0x0300;
    const BN_CLICKED: u32 = 0;
    const LBN_SELCHANGE: u32 = 1;
    const LBN_DBLCLK: u32 = 2;
    const CBN_SELCHANGE: u32 = 1;
    if editor.key == "keybind"
        && let Some(changed) = crate::settings_keys::command(w, &mut editor.keys, id, code)
    {
        return Some(if changed { Change::Value } else { Change::None });
    }
    if matches!(kind(&editor.key), Kind::Theme | Kind::Palette)
        && let Some(outcome) =
            crate::settings_theme::command(w, &mut editor.themes, &editor.colors, id, code)
    {
        use crate::settings_theme::Outcome;
        return Some(match outcome {
            Outcome::Value => Change::Value,
            Outcome::Layout => Change::Layout,
            Outcome::None => Change::None,
            Outcome::Pick(index, start) => Change::PickPalette(index, start),
        });
    }
    Some(match (id, code) {
        (id, BN_CLICKED) if (FLAG..FLAG + FLAGS_MAX).contains(&id) => Change::Value,
        (FONT_FILTER, EN_CHANGE) => {
            filter_families(w, editor);
            Change::None
        }
        (VALUE, EN_CHANGE) => {
            invalidate(w, SWATCH);
            Change::Value
        }
        (CHOICE, CBN_SELCHANGE) | (CHECK, BN_CLICKED) => Change::Value,
        (PICK, BN_CLICKED) => Change::PickColour,
        (ITEMS, LBN_SELCHANGE) => {
            selected_entry(w, editor);
            Change::None
        }
        (ITEMS, LBN_DBLCLK) => {
            focus_entry(w);
            Change::None
        }
        (ENTRY, EN_CHANGE) => entry_changed(w, editor),
        (FONTS, LBN_SELCHANGE) => {
            preview_changed(w);
            Change::None
        }
        (FONTS, LBN_DBLCLK) => list_command(w, editor, NEW),
        (NEW | EDIT | DELETE | UP | DOWN, BN_CLICKED) => list_command(w, editor, id),
        _ => return None,
    })
}
fn invalidate(w: HWND, id: i32) {
    // SAFETY: Repaint request for a live child.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(
            crate::look::child(w, id),
            ptr::null(),
            1,
        );
    }
}
fn focus_entry(w: HWND) {
    // SAFETY: Focus and selection of a live child on this thread.
    unsafe {
        SetFocus(crate::look::child(w, ENTRY));
    }
    // EM_SETSEL: all of it.
    send(w, ENTRY, 0x00b1, 0, -1);
}
fn entry_changed(w: HWND, editor: &mut Editor) -> Change {
    let Some(index) = selected(w) else {
        return Change::None;
    };
    let text = crate::look::text_of(w, ENTRY).replace(['\r', '\n'], "");
    let Some(slot) = editor.entries.get_mut(index) else {
        return Change::None;
    };
    if *slot == text {
        return Change::None;
    }
    slot.clone_from(&text);
    send(w, ITEMS, LB_DELETESTRING, index, 0);
    send(
        w,
        ITEMS,
        LB_INSERTSTRING,
        index,
        wide(&text).as_ptr() as isize,
    );
    send(w, ITEMS, LB_SETCURSEL, index, 0);
    Change::Value
}
/// The family picked in the installed-font list, if any.
fn picked_family(w: HWND, editor: &Editor) -> Option<String> {
    if editor.key != "font-family" {
        return None;
    }
    let Some(index) = usize::try_from(send(w, FONTS, LB_GETCURSEL, 0, 0)).ok() else {
        // Nothing installed matches: the name as typed in the search box.
        let typed = look::text_of(w, FONT_FILTER);
        let typed = typed.trim();
        return (!typed.is_empty()).then(|| String::from(typed));
    };
    // LB_GETITEMDATA: the family's index, whatever the search shows.
    let family = usize::try_from(send(w, FONTS, 0x0199, index, 0)).ok()?;
    editor.families.get(family).map(|(name, _)| name.clone())
}
/// New, Edit, Delete, Move Up and Move Down, as in Windows' Path editor.
/// For `font-family`, New and Edit take the family picked below.
fn list_command(w: HWND, editor: &mut Editor, id: i32) -> Change {
    let index = selected(w);
    let count = editor.entries.len();
    match id {
        NEW => {
            let at = index.map_or(count, |i| i + 1).min(count);
            let family = picked_family(w, editor);
            let filled = family.is_some();
            editor.entries.insert(at, family.unwrap_or_default());
            entries(w, editor, at);
            if !filled {
                focus_entry(w);
                return Change::None;
            }
        }
        EDIT => {
            let Some(index) = index else {
                return Change::None;
            };
            let Some(family) = picked_family(w, editor) else {
                focus_entry(w);
                return Change::None;
            };
            if let Some(slot) = editor.entries.get_mut(index) {
                *slot = family;
            }
            entries(w, editor, index);
        }
        DELETE => {
            let Some(index) = index.filter(|i| *i < count) else {
                return Change::None;
            };
            editor.entries.remove(index);
            entries(w, editor, index);
        }
        UP | DOWN => {
            let Some(index) = index else {
                return Change::None;
            };
            let other = if id == UP {
                index.checked_sub(1)
            } else {
                Some(index + 1).filter(|i| *i < count)
            };
            let Some(other) = other else {
                return Change::None;
            };
            editor.entries.swap(index, other);
            entries(w, editor, other);
        }
        _ => return Change::None,
    }
    Change::Value
}

/// A spin-button click (`UDN_DELTAPOS`): step the number or duration.
pub(crate) fn spin(w: HWND, editor: &Editor, delta: i32) -> Change {
    let current = crate::look::text_of(w, VALUE);
    match v7_core::settings_editor::step(&editor.key, &current, delta) {
        Some(next) if next != current => {
            crate::look::set_text(w, VALUE, &next);
            Change::Value
        }
        _ => Change::None,
    }
}

/// `ChooseColorW` (comdlg32, loaded when first used) as `windows-sys`
/// declares it under a feature this crate does not enable.
#[repr(C)]
struct ChooseColor {
    size: u32,
    owner: HWND,
    instance: HWND,
    result: COLORREF,
    custom: *mut COLORREF,
    flags: u32,
    data: LPARAM,
    hook: usize,
    template: *const u16,
}
/// Windows' colour picker for the colour in field `id`: the colour
/// chosen, as `#rrggbb`. Modal: call it with the model not borrowed.
pub(crate) fn pick_colour(w: HWND, id: i32) -> Option<String> {
    let start = v7_core::colors::rgb(&crate::look::text_of(w, id));
    let [r, g, b] = choose_colour(w, start)?;
    Some(alloc::format!("#{r:02x}{g:02x}{b:02x}"))
}
/// The colour picked for the value (`Change::PickColour`): written to the
/// field, for the caller to stage.
pub(crate) fn colour_chosen(w: HWND, text: &str) {
    crate::look::set_text(w, VALUE, text);
    invalidate(w, SWATCH);
}
/// The colour picked for palette entry `index` (`Change::PickPalette`);
/// true when the palette editor still shows and took it, for the caller
/// to stage.
pub(crate) fn palette_chosen(w: HWND, editor: &mut Editor, index: usize, rgb: [u8; 3]) -> bool {
    if kind(&editor.key) != Kind::Palette {
        return false;
    }
    crate::settings_theme::colour_chosen(w, &mut editor.themes, &editor.colors, index, rgb);
    true
}
/// Windows' colour picker over `w`, starting at `start`; the colour chosen,
/// if any.
pub(crate) fn choose_colour(w: HWND, start: Option<[u8; 3]>) -> Option<[u8; 3]> {
    use core::sync::atomic::{AtomicU32, Ordering};
    // The picker's 16 custom colours, kept for the process like Paint does.
    static CUSTOM: [AtomicU32; 16] = [const { AtomicU32::new(0x00ff_ffff) }; 16];
    let start = start.map_or(0, look::rgb);
    let mut custom: [COLORREF; 16] = core::array::from_fn(|i| {
        CUSTOM
            .get(i)
            .map_or(0x00ff_ffff, |c| c.load(Ordering::Relaxed))
    });
    let mut dialog = ChooseColor {
        size: u32::try_from(core::mem::size_of::<ChooseColor>()).unwrap_or(0),
        owner: w,
        instance: ptr::null_mut(),
        result: start,
        custom: custom.as_mut_ptr(),
        flags: 0x1 | 0x2 | 0x100, // CC_RGBINIT | CC_FULLOPEN | CC_ANYCOLOR
        data: 0,
        hook: 0,
        template: ptr::null(),
    };
    // SAFETY: comdlg32 stays loaded; the structure and custom colours outlive
    // the modal call; the signature is ChooseColorW's.
    let chosen = unsafe {
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
        let dll = LoadLibraryW(windows_sys::core::w!("comdlg32.dll"));
        if dll.is_null() {
            return None;
        }
        let address = GetProcAddress(dll, c"ChooseColorW".as_ptr().cast())?;
        let choose: unsafe extern "system" fn(*mut ChooseColor) -> i32 =
            core::mem::transmute(address);
        choose(&raw mut dialog) != 0
    };
    for (slot, value) in CUSTOM.iter().zip(custom) {
        slot.store(value, Ordering::Relaxed);
    }
    // SAFETY: A modal dialog can dispatch the destruction of its owner.
    if !chosen || unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(w) } == 0 {
        return None;
    }
    let [r, g, b, _] = dialog.result.to_le_bytes();
    Some([r, g, b])
}

/// Fill the installed-font list once: fixed-pitch families first.
fn families(w: HWND, editor: &mut Editor) {
    if editor.families.is_empty() {
        editor.families = installed_families();
    }
    filter_families(w, editor);
}
/// List the installed families whose name contains the search text.
fn filter_families(w: HWND, editor: &Editor) {
    let filter = look::text_of(w, FONT_FILTER).to_lowercase();
    let list = look::child(w, FONTS);
    // SAFETY: Redraw is suspended around synchronous edits of the live list.
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_SETREDRAW};
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for (index, (name, _)) in editor.families.iter().enumerate() {
            if !filter.is_empty() && !name.to_lowercase().contains(&filter) {
                continue;
            }
            let row = SendMessageW(list, LB_ADDSTRING, 0, wide(name).as_ptr() as isize);
            SendMessageW(list, 0x019a, row as usize, index as isize); // LB_SETITEMDATA
        }
        if !filter.is_empty() {
            SendMessageW(list, LB_SETCURSEL, 0, 0);
        }
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(list, ptr::null(), 1);
    }
    preview_changed(w);
}
fn installed_families() -> Vec<(String, bool)> {
    use windows_sys::Win32::Graphics::Gdi::{
        DEFAULT_CHARSET, EnumFontFamiliesExW, GetDC, LOGFONTW, ReleaseDC, TEXTMETRICW,
    };
    unsafe extern "system" fn each(
        font: *const LOGFONTW,
        _: *const TEXTMETRICW,
        _: u32,
        list: LPARAM,
    ) -> i32 {
        // SAFETY: The callback gets a live LOGFONT and our list for this call.
        unsafe {
            let list = &mut *(list as *mut Vec<(String, bool)>);
            let face = &(*font).lfFaceName;
            let length = face.iter().position(|c| *c == 0).unwrap_or(face.len());
            let name = String::from_utf16_lossy(face.get(..length).unwrap_or_default());
            // Vertical (`@`) faces are the same family turned for CJK.
            if !name.is_empty() && !name.starts_with('@') && !list.iter().any(|(n, _)| *n == name) {
                list.push((name, (*font).lfPitchAndFamily & 3 == 1));
            }
            i32::from(list.len() < FAMILIES_MAX)
        }
    }
    let mut list: Vec<(String, bool)> = Vec::new();
    // SAFETY: The screen DC is borrowed and released; the callback writes
    // only to `list`, which outlives the synchronous enumeration.
    unsafe {
        let dc = GetDC(ptr::null_mut());
        let mut query: LOGFONTW = core::mem::zeroed();
        query.lfCharSet = DEFAULT_CHARSET;
        EnumFontFamiliesExW(
            dc,
            &raw const query,
            Some(each),
            (&raw mut list) as LPARAM,
            0,
        );
        ReleaseDC(ptr::null_mut(), dc);
    }
    v7_core::sort::by(&mut list, |a, b| {
        b.1.cmp(&a.1)
            .then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase()))
    });
    list
}
fn preview_changed(w: HWND) {
    invalidate(w, PREVIEW);
}
/// The family the preview shows: the one picked below, else the entry.
fn previewed(w: HWND, editor: &Editor) -> String {
    picked_family(w, editor)
        .or_else(|| selected(w).and_then(|i| editor.entries.get(i).cloned()))
        .or_else(|| editor.entries.first().cloned())
        .or_else(|| editor.default_fonts.first().cloned())
        .unwrap_or_default()
}

/// `WM_DRAWITEM` for an editor control; false when it is not one.
pub(crate) fn draw(w: HWND, editor: &mut Editor, look: &Look, item: &DRAWITEMSTRUCT) -> bool {
    match i32::try_from(item.CtlID).unwrap_or(0) {
        SWATCH => {
            let p = crate::theme::palette();
            look::fill(item.hDC, &item.rcItem, p.window);
            match v7_core::colors::rgb(&crate::look::text_of(w, VALUE)) {
                Some(rgb) => look::swatch(item.hDC, &item.rcItem, rgb),
                None => look::frame(item.hDC, &item.rcItem),
            }
        }
        ITEMS | FONTS => row(editor, look, item),
        crate::settings_keys::LIST => crate::settings_keys::draw(&editor.keys, look, item),
        PREVIEW => preview(w, editor, look, item),
        _ => return crate::settings_theme::draw(&editor.themes, look, item),
    }
    true
}
fn row(editor: &Editor, look: &Look, item: &DRAWITEMSTRUCT) {
    use windows_sys::Win32::UI::Controls::{ODS_FOCUS, ODS_SELECTED};
    if item.itemID == u32::MAX {
        return;
    }
    let p = crate::theme::palette();
    let selected = item.itemState & ODS_SELECTED != 0;
    let hot = crate::native::hot(item.hwndItem) == Some(item.itemID);
    let focused = item.itemState & ODS_FOCUS != 0;
    let ink = crate::native::row(
        item.hwndItem,
        item.hDC,
        &item.rcItem,
        selected,
        focused,
        hot,
    );
    let text = crate::grid::item_text(item.hwndItem, item.itemID);
    let mut cell = crate::native::row_text(&item.rcItem);
    let gray = if ink == look::ink(false) {
        p.muted
    } else {
        ink
    };
    let format = look::LINE | windows_sys::Win32::Graphics::Gdi::DT_RIGHT;
    if i32::try_from(item.CtlID).unwrap_or(0) == FONTS {
        let fixed = editor
            .families
            .get(item.itemData)
            .is_some_and(|(_, fixed)| *fixed);
        look::text(item.hDC, look.body, ink, &cell, &text, look::LINE);
        if fixed {
            look::text(item.hDC, look.body, gray, &cell, "fixed pitch", format);
        }
        return;
    }
    if editor.key == "font-family" {
        // The fonts an empty list uses are gray and marked.
        let default = item.itemData == 1 && editor.entries.is_empty();
        let main = if default { gray } else { ink };
        look::text(item.hDC, look.body, main, &cell, &text, look::LINE);
        if default {
            look::text(item.hDC, look.body, gray, &cell, "default", format);
        }
        return;
    }
    // Palette entries show their colour.
    if editor.key == "palette"
        && let Some(rgb) = text
            .split_once('=')
            .and_then(|(_, color)| v7_core::colors::rgb(color.trim()))
    {
        let size = look.unit.1 - look.y(3);
        let top = i32::midpoint(cell.top, cell.bottom) - size / 2;
        let sample = RECT {
            left: cell.left,
            top,
            right: cell.left + size,
            bottom: top + size,
        };
        look::swatch(item.hDC, &sample, rgb);
        cell.left = sample.right + look.x(3);
    }
    look::text(item.hDC, look.mono, ink, &cell, &text, look::LINE);
}
fn preview(w: HWND, editor: &mut Editor, look: &Look, item: &DRAWITEMSTRUCT) {
    let p = crate::theme::palette();
    crate::theme::outline(item.hDC, &item.rcItem, p.border, p.input);
    let family = previewed(w, editor);
    if family.is_empty() {
        let inner = inset(&item.rcItem, look.x(4));
        look::text(
            item.hDC,
            look.body,
            p.muted,
            &inner,
            "No font chosen",
            look::LINE,
        );
        return;
    }
    let font = preview_font(editor, look, &family);
    let mut inner = inset(&item.rcItem, look.x(4));
    // The family's name, then the sample set in it.
    look::text(item.hDC, look.body, p.muted, &inner, &family, look::LINE);
    inner.left += Look::width(look.body, &family) + look.x(6);
    look::text(item.hDC, font, p.text, &inner, SAMPLE, look::LINE);
}
fn inset(rect: &RECT, by: i32) -> RECT {
    RECT {
        left: rect.left + by,
        top: rect.top + 1,
        right: rect.right - by,
        bottom: rect.bottom - 1,
    }
}
/// The preview font for `family`, made once per family shown.
fn preview_font(editor: &mut Editor, look: &Look, family: &str) -> HFONT {
    use windows_sys::Win32::Graphics::Gdi::{CreateFontIndirectW, DeleteObject, LOGFONTW};
    if let Some((font, name)) = &editor.preview
        && name == family
    {
        return *font;
    }
    let mut logfont: LOGFONTW = unsafe_zeroed();
    logfont.lfHeight = -(look.unit.1 * 5 / 4);
    for (slot, unit) in logfont
        .lfFaceName
        .iter_mut()
        .zip(family.encode_utf16().take(31))
    {
        *slot = unit;
    }
    // SAFETY: Font creation copies the LOGFONT; the previous font is no
    // longer selected into any DC.
    let font = unsafe { CreateFontIndirectW(&raw const logfont) };
    if let Some((previous, _)) = editor.preview.replace((font, String::from(family))) {
        // SAFETY: See above.
        unsafe {
            DeleteObject(previous);
        }
    }
    font
}
fn unsafe_zeroed() -> windows_sys::Win32::Graphics::Gdi::LOGFONTW {
    // SAFETY: LOGFONTW is plain data; zero is a valid value.
    unsafe { core::mem::zeroed() }
}

/// Place the editor of `key` in `[left, top, width, bottom]`; returns the y
/// below it.
pub(crate) fn layout(
    look: &Look,
    editor: &Editor,
    key: &str,
    [left, top, width, bottom]: [i32; 4],
    positions: &mut Vec<(i32, [i32; 4])>,
) -> i32 {
    let field = look.y(14);
    let gap = look::space(look::GAP);
    match kind(key) {
        Kind::Text => {
            positions.push((VALUE, [left, top, width, field]));
            top + field
        }
        Kind::Choice => {
            positions.push((CHOICE, [left, top, width, field + look.unit.1 * 12]));
            top + field
        }
        Kind::Toggle => {
            positions.push((CHECK, [left, top, width, field]));
            top + field
        }
        Kind::Color => {
            let swatch = field * 2;
            positions.push((SWATCH, [left, top, swatch, field]));
            let x = left + swatch + gap;
            positions.push((VALUE, [x, top, width - (x - left), field]));
            let label = "Pick colour…";
            let button = Look::width(look.body, label) + look.x(16);
            positions.push((PICK, [left, top + field + gap, button, field]));
            top + 2 * field + gap
        }
        Kind::Number(_) | Kind::Duration => {
            let spin = look.x(10);
            let edit = look.x(70).min(width - spin);
            // The arrows stand beside the box, apart from it.
            positions.push((VALUE, [left, top, edit, field]));
            positions.push((
                SPIN,
                [left + edit + look::space(look::TIGHT), top, spin, field],
            ));
            top + field
        }
        Kind::List | Kind::Fonts => list_layout(look, key, [left, top, width, bottom], positions),
        Kind::Keybind => crate::settings_keys::layout(look, [left, top, width, bottom], positions),
        Kind::Theme => {
            let pair = matches!(
                editor.themes.choice,
                v7_core::theme_picker::Choice::Pair { .. }
            );
            crate::settings_theme::layout_theme(look, pair, [left, top, width, bottom], positions)
        }
        Kind::Palette => {
            crate::settings_theme::layout_palette(look, [left, top, width, bottom], positions)
        }
        Kind::Flags => {
            let count = v7_core::settings_editor::flags(key).len() as i32;
            let row = look.unit.1 + look::space(look::TIGHT);
            for index in 0..count {
                positions.push((FLAG + index, [left, top + row * index, width, row]));
            }
            top + row * count.max(1)
        }
    }
}
fn list_layout(
    look: &Look,
    key: &str,
    [left, top, width, bottom]: [i32; 4],
    positions: &mut Vec<(i32, [i32; 4])>,
) -> i32 {
    let field = look.y(14);
    let gap = look::space(look::GAP);
    let tight = look::space(look::TIGHT);
    let button = LIST_BUTTONS
        .iter()
        .map(|(_, label)| Look::width(look.body, &label.replace('&', "")))
        .max()
        .unwrap_or(0)
        + look.x(16);
    let fonts = kind(key) == Kind::Fonts;
    // The buttons run down beside the entries and the entry field.
    let column = (field + tight) * 5 - tight;
    // Fonts are added from the installed list (or typed in its search box),
    // so they need no entry field.
    let entry_rows = if fonts {
        0
    } else {
        gap + look.unit.1 + tight + field
    };
    let preview = look.unit.1 * 2 + gap;
    let picker = look.unit.1 + tight + field * 4 + tight + gap + preview + gap;
    let room = if fonts {
        // Entries are a handful of families; the picker takes the rest.
        (bottom - top - picker - gap).min((look.unit.1 + look.y(3)) * 4 + 2 + entry_rows)
    } else {
        bottom - top
    };
    let items = (room.max(column) - entry_rows).max(field * 2);
    let list_width = width - button - gap;
    positions.push((ITEMS, [left, top, list_width, items]));
    let mut y = top;
    for (id, _) in LIST_BUTTONS {
        positions.push((id, [left + list_width + gap, y, button, field]));
        y += field + tight;
    }
    let mut y = top + items + gap;
    if !fonts {
        positions.push((ENTRY_LABEL, [left, y, list_width, look.unit.1]));
        y += look.unit.1 + tight;
        positions.push((ENTRY, [left, y, list_width, field]));
        y += field;
    }
    y = y.max(top + column) + gap;
    if fonts {
        positions.push((FONTS_LABEL, [left, y, width, look.unit.1]));
        y += look.unit.1 + tight;
        positions.push((FONT_FILTER, [left, y, width, field]));
        y += field + tight;
        let list = (bottom - y - preview - gap).max(field * 2);
        positions.push((FONTS, [left, y, width, list]));
        y += list + gap;
        positions.push((PREVIEW, [left, y, width, preview]));
        y += preview;
    }
    y
}
/// Whether `key`'s editor stretches to the bottom of the pane.
pub(crate) fn tall(key: &str) -> bool {
    matches!(
        kind(key),
        Kind::List | Kind::Fonts | Kind::Keybind | Kind::Theme | Kind::Palette
    )
}
/// Label above the editor.
pub(crate) fn label(key: &str) -> &'static str {
    match kind(key) {
        Kind::List => "&Entries, in order:",
        Kind::Fonts => "Font &families, in order of preference:",
        Kind::Keybind => "Key &bindings, your changes first:",
        Kind::Flags => "Turned on:",
        Kind::Color => "&Colour:",
        Kind::Theme => "&Theme:",
        Kind::Palette => "Colours, with the theme and your changes:",
        _ => "&Value:",
    }
}
/// A line the hint adds for some editors.
pub(crate) fn hint_extra(key: &str) -> Option<&'static str> {
    match kind(key) {
        Kind::Duration => Some("Use the arrows to step a second (50 ms below one second)."),
        Kind::Fonts => Some("Add uses the font picked below, or the name typed in the search box."),
        Kind::Keybind => Some(
            "Click Shortcut and press the keys. Marked bindings differ from the defaults; Delete on a default binding removes it.",
        ),
        Kind::Theme | Kind::Palette => Some(crate::settings_theme::HELP),
        _ => None,
    }
}
