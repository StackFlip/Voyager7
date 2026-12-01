//! The Settings window's Profiles category (ADR 0013): every profile in a
//! list with its icon (the default marked, hidden ones gray), and for the
//! selected one its options, written to `profiles\NAME.ghostty` on Apply.
//! The default profile, the order and the two switches are main-file keys,
//! staged as rows of the Settings model like any other key.
//!
//! The model is `v7_core::profile_editor`; this file owns the controls,
//! which are the same themed native controls as the typed editors
//! (`settings_edit`).
// Native HWND dimensions, pixel geometry and bounded control indices use
// Win32 scalar types.
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation
)]
use crate::look::{self, Look, wide};
use alloc::{format, string::String, vec::Vec};
use v7_core::profile_editor::{Field, ProfileEditor, ProfileTheme};
use v7_core::profiles::Profiles;
use v7_core::settings_editor::Editor;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED},
        Input::KeyboardAndMouse::EnableWindow,
        WindowsAndMessaging::{
            BM_GETCHECK, BM_SETCHECK, BN_CLICKED, BS_AUTOCHECKBOX, CB_ADDSTRING, CB_GETCURSEL,
            CB_RESETCONTENT, CB_SETCURSEL, CBN_SELCHANGE, DI_NORMAL, DrawIconEx, EN_CHANGE,
            ES_AUTOHSCROLL, LB_ADDSTRING, LB_GETCURSEL, LB_RESETCONTENT, LB_SETCURSEL,
            LBN_SELCHANGE, LBS_HASSTRINGS, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LBS_OWNERDRAWFIXED,
            SW_HIDE, SW_SHOW, SendDlgItemMessageW, ShowWindow, WS_TABSTOP,
        },
    },
};

/// Gets the profiles and their folder when the category opens: a fresh
/// configuration load, so it always shows what is on disk.
pub type Loader = fn() -> Result<(Profiles, String), String>;

/// The profile list; every id of the pane is from here on.
pub(crate) const LIST: i32 = 300;
const NEW: i32 = 301;
const REMOVE: i32 = 302;
const UP: i32 = 303;
const DOWN: i32 = 304;
const DEFAULT: i32 = 305;
const HEADING: i32 = 306;
const SOURCE: i32 = 307;
const ENABLED: i32 = 308;
const DETECT: i32 = 309;
const PARENT: i32 = 330;
const ELEVATE: i32 = 331;
const HIDDEN: i32 = 332;
const PICK: i32 = 333;
const SWATCH: i32 = 334;
/// "Profiles menu": the heading over the page-level switches.
const MENU_HEADING: i32 = 335;
/// The rule between the switches and the selected profile.
const RULE: i32 = 336;
/// The selected profile's file, opened in Explorer.
pub(crate) const LINK: i32 = 337;
const ICON_PREVIEW: i32 = 338;
const COMMAND_BROWSE: i32 = 339;
const DIRECTORY_BROWSE: i32 = 340;
const ICON_BROWSE: i32 = 341;
const CLEAR: i32 = 342;
/// The profile's theme (ADR 0016): a drop-down of theme rows.
const THEME_LABEL: i32 = 343;
const THEME: i32 = 344;
/// The theme drop-down's first rows: the main configuration's theme (or
/// the profile's built-in default), then Ghostty's colours.
const THEME_FIRST: usize = 2;
/// The buttons beside the fields, one width.
const SIDE_BUTTONS: [(i32, &str); 5] = [
    (COMMAND_BROWSE, "&Browse…"),
    (DIRECTORY_BROWSE, "Bro&wse…"),
    (ICON_BROWSE, "C&hange…"),
    (PICK, "Pic&k…"),
    (CLEAR, "Cl&ear"),
];
/// Width of the source text, where the file link starts.
static SOURCE_WIDTH: core::sync::atomic::AtomicI32 = core::sync::atomic::AtomicI32::new(0);
/// The text fields: (label, field, its option, label text).
const FIELDS: [(i32, i32, Field, &str); 6] = [
    (310, 311, Field::Name, "&Name:"),
    (312, 313, Field::Command, "&Command line:"),
    (314, 315, Field::Directory, "&Starting directory:"),
    (316, 317, Field::Icon, "&Icon:"),
    (318, 319, Field::Title, "Tab &title:"),
    (320, 321, Field::TabColor, "Tab co&lour:"),
];
const COLOR_FIELD: i32 = 321;
const DIRECTORY_FIELD: i32 = 315;
const COMMAND_FIELD: i32 = 313;
const ICON_FIELD: i32 = 317;
const BUTTONS: [(i32, &str); 5] = [
    (NEW, "&New"),
    (REMOVE, "De&lete"),
    (UP, "Move &Up"),
    (DOWN, "Move Dow&n"),
    (DEFAULT, "Set as de&fault"),
];
const CHECKS: [(i32, &str); 5] = [
    (ENABLED, "&Offer profiles beside the + button"),
    (DETECT, "Add &installed shells"),
    (PARENT, "Use &parent process directory"),
    (ELEVATE, "Run this profile as &Administrator"),
    (HIDDEN, "&Hide from menus"),
];

/// The pane's state while Settings is open.
#[derive(Debug)]
pub(crate) struct Pane {
    pub editor: ProfileEditor,
    /// Where profile files live.
    pub folder: String,
    /// The default when `v7-default-profile` is unset.
    fallback: String,
    selected: Option<usize>,
    /// Every theme, for the theme drop-down (`settings_theme::Catalog`).
    pub themes: Vec<v7_core::theme_picker::Entry>,
    /// The main configuration's theme, which a profile without its own
    /// shows.
    pub main_theme: Option<v7_core::theme_picker::Entry>,
}

fn send(w: HWND, id: i32, message: u32, word: usize, long: isize) -> isize {
    // SAFETY: Messages to live children of the Settings window on its thread.
    unsafe { SendDlgItemMessageW(w, id, message, word, long) }
}
fn show(w: HWND, id: i32, visible: bool) {
    // SAFETY: Visibility change of a live child on this thread.
    unsafe {
        ShowWindow(look::child(w, id), if visible { SW_SHOW } else { SW_HIDE });
    }
}
fn enable(w: HWND, id: i32, on: bool) {
    // SAFETY: Enabling a live child on this thread.
    unsafe {
        EnableWindow(look::child(w, id), i32::from(on));
    }
}
fn check(w: HWND, id: i32, on: bool) {
    send(w, id, BM_SETCHECK, usize::from(on), 0);
}
fn checked(w: HWND, id: i32) -> bool {
    send(w, id, BM_GETCHECK, 0, 0) == 1
}
/// Every control of the pane, for showing and hiding.
fn ids() -> impl Iterator<Item = i32> {
    [
        LIST,
        HEADING,
        SOURCE,
        SWATCH,
        MENU_HEADING,
        RULE,
        LINK,
        ICON_PREVIEW,
        THEME_LABEL,
        THEME,
    ]
    .into_iter()
    .chain(SIDE_BUTTONS.iter().map(|(id, _)| *id))
    .chain(BUTTONS.iter().map(|(id, _)| *id))
    .chain(CHECKS.iter().map(|(id, _)| *id))
    .chain(
        FIELDS
            .iter()
            .flat_map(|(label, field, ..)| [*label, *field]),
    )
}

/// Create the pane's controls, hidden, after the Settings controls.
#[allow(clippy::too_many_lines)] // One control after another.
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
    look::control(
        w,
        look.heading,
        "STATIC",
        "Profiles menu",
        0,
        0,
        MENU_HEADING,
    );
    look::control(w, look.title, "STATIC", "", 0x80 | 0x4000, 0, HEADING);
    // SS_LEFTNOWORDWRAP | SS_NOPREFIX: one line, the link right after it.
    look::control(w, look.body, "STATIC", "", 0x0c | 0x80, 0, SOURCE);
    let link = look::control(w, look.body, "SysLink", "", WS_TABSTOP, 0, LINK);
    // In dark, the link takes the colour `WM_CTLCOLORSTATIC` gives it.
    link_colors(link);
    // SS_OWNERDRAW: the rule and the icon preview.
    look::control(w, look.body, "STATIC", "", 13, 0, RULE);
    look::control(w, look.body, "STATIC", "", 13, 0, ICON_PREVIEW);
    for (id, label) in CHECKS.iter().take(2) {
        look::control(
            w,
            look.body,
            "BUTTON",
            label,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            0,
            *id,
        );
    }
    let edit = WS_TABSTOP | ES_AUTOHSCROLL as u32;
    for (label, field, option, text) in FIELDS {
        look::control(w, look.body, "STATIC", text, 0, 0, label);
        let font = if option == Field::Command {
            look.mono
        } else {
            look.body
        };
        crate::native::field(w, font, "EDIT", edit, field, false);
        if let Some((id, label)) = SIDE_BUTTONS.iter().find(|(id, _)| match field {
            COMMAND_FIELD => *id == COMMAND_BROWSE,
            DIRECTORY_FIELD => *id == DIRECTORY_BROWSE,
            ICON_FIELD => *id == ICON_BROWSE,
            _ => false,
        }) {
            look::control(w, look.body, "BUTTON", label, WS_TABSTOP, 0, *id);
        }
        if field == DIRECTORY_FIELD {
            look::control(
                w,
                look.body,
                "BUTTON",
                CHECKS[2].1,
                WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                0,
                PARENT,
            );
        }
        if field == COLOR_FIELD {
            look::control(w, look.body, "STATIC", "", 13, 0, SWATCH);
            look::control(w, look.body, "BUTTON", "Pic&k…", WS_TABSTOP, 0, PICK);
            look::control(w, look.body, "BUTTON", "Cl&ear", WS_TABSTOP, 0, CLEAR);
        }
    }
    look::control(w, look.body, "STATIC", "The&me:", 0, 0, THEME_LABEL);
    // CBS_OWNERDRAWFIXED | CBS_HASSTRINGS: theme rows, found by typing.
    let combo = WS_TABSTOP | 0x0020_0000 | 0x0003 | 0x0010 | 0x0200;
    crate::native::field(w, look.body, "COMBOBOX", combo, THEME, false);
    crate::native::fit_combo(w, THEME, look.y(14));
    let rows = crate::settings_theme::row_height(look);
    send(w, THEME, 0x0153, 0, rows as isize); // CB_SETITEMHEIGHT
    for (id, label) in CHECKS.iter().skip(3) {
        look::control(
            w,
            look.body,
            "BUTTON",
            label,
            WS_TABSTOP | BS_AUTOCHECKBOX as u32,
            0,
            *id,
        );
    }
    // EM_SETCUEBANNER: what an empty starting directory means.
    let cue = wide("Where it opens from");
    send(w, DIRECTORY_FIELD, 0x1501, 1, cue.as_ptr() as isize);
    let cue = wide("None");
    send(w, COLOR_FIELD, 0x1501, 1, cue.as_ptr() as isize);
    let row = isize::try_from(look.unit.1 + look::space(look::SECTION)).unwrap_or(22);
    send(w, LIST, 0x01a0, 0, row); // LB_SETITEMHEIGHT
    for id in ids() {
        show(w, id, false);
    }
}

/// A link in the dark theme takes the text colour its window gives it
/// (`LIS_DEFAULTCOLORS`); in light, Windows' link blue.
fn link_colors(link: HWND) {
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
    // SAFETY: LM_SETITEM; the live link copies the item synchronously.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
            link,
            0x0702,
            0,
            (&raw const item) as isize,
        );
    }
}

impl Pane {
    /// Load the profiles and their files.
    /// # Errors
    /// The configuration could not be loaded.
    pub(crate) fn load(loader: Loader) -> Result<Self, String> {
        let (profiles, folder) = loader()?;
        let read = |key: &str| {
            let path = format!("{folder}\\{key}{}", v7_core::profiles::FILE_EXTENSION);
            let bytes = crate::read_file(&path).ok()?;
            String::from_utf8(bytes).ok()
        };
        let editor = ProfileEditor::new(&profiles, read);
        let fallback = profiles
            .list
            .iter()
            .find(|p| p.source != v7_core::profiles::Source::Config)
            .map_or_else(String::new, |p| p.key.clone());
        Ok(Self {
            editor,
            folder,
            fallback,
            selected: None,
            themes: Vec::new(),
            main_theme: None,
        })
    }
}

/// Show the pane (or hide it) instead of the key list and detail pane.
pub(crate) fn visible(w: HWND, on: bool) {
    for id in ids() {
        show(w, id, on);
    }
}

/// Fill the theme drop-down from `pane.themes`.
pub(crate) fn themes(w: HWND, pane: &Pane) {
    send(w, THEME, CB_RESETCONTENT, 0, 0);
    let first = [
        "Same as the main configuration",
        "None (Ghostty default colours)",
    ];
    for name in first
        .into_iter()
        .chain(pane.themes.iter().map(|t| t.name.as_str()))
    {
        send(w, THEME, CB_ADDSTRING, 0, wide(name).as_ptr() as isize);
    }
    // CB_SETMINVISIBLE: a good part of the list at once.
    send(w, THEME, 0x1701, 8, 0);
}
/// A main-file row's value, staged or not.
fn row_value<'a>(model: &'a Editor, key: &str) -> &'a str {
    model
        .rows
        .iter()
        .find(|r| r.key == key)
        .map_or("", |row| match &row.staged {
            Some(Some(value)) => value.as_str(),
            Some(None) => "",
            None => row.value.as_str(),
        })
}
/// Stage a main-file row.
fn stage_row(model: &mut Editor, key: &str, value: &str) {
    if let Some(row) = model.rows.iter_mut().find(|r| r.key == key) {
        row.stage(value.into());
    }
}
/// Which profile is the default now (staged or configured, else the
/// fallback).
fn default_key(pane: &Pane, model: &Editor) -> String {
    let named = row_value(model, "v7-default-profile").trim();
    let found = pane.editor.entries.iter().find(|e| {
        v7_core::profiles::same(&e.key, named) || v7_core::profiles::same(&e.effective.name, named)
    });
    found.map_or_else(|| pane.fallback.clone(), |e| e.key.clone())
}

/// Refill the list, keeping the selection, and the switches.
pub(crate) fn fill(w: HWND, pane: &mut Pane, model: &Editor, filter: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{LB_GETCOUNT, SendMessageW, WM_SETREDRAW};
    let list = look::child(w, LIST);
    let entries = &pane.editor.entries;
    let same = usize::try_from(send(w, LIST, LB_GETCOUNT, 0, 0)) == Ok(entries.len())
        && entries
            .iter()
            .enumerate()
            .all(|(i, e)| item_text(w, i) == e.key);
    if same {
        // Same rows (a filter keystroke, a new default): only their look
        // may have changed, and each row paints all of itself.
        // SAFETY: Repaint request for the live list.
        unsafe {
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(list, core::ptr::null(), 0);
        }
    } else {
        // SAFETY: Synchronous edits of the live list, its painting held.
        unsafe {
            SendMessageW(list, WM_SETREDRAW, 0, 0);
        }
        send(w, LIST, LB_RESETCONTENT, 0, 0);
        for entry in entries {
            // The row's data is drawn from the model; the string is for
            // search and accessibility.
            send(w, LIST, LB_ADDSTRING, 0, wide(&entry.key).as_ptr() as isize);
        }
        // SAFETY: As above, then one repaint of the refilled list.
        unsafe {
            SendMessageW(list, WM_SETREDRAW, 1, 0);
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(list, core::ptr::null(), 1);
        }
    }
    if let Some(index) = pane.selected.filter(|i| *i < pane.editor.entries.len()) {
        send(w, LIST, LB_SETCURSEL, index, 0);
    }
    if !filter.is_empty() {
        let found = pane
            .editor
            .entries
            .iter()
            .position(|e| e.key.to_lowercase().contains(filter));
        if let Some(index) = found {
            send(w, LIST, LB_SETCURSEL, index, 0);
            pane.selected = Some(index);
        }
    }
    let enabled = row_value(model, "v7-profiles");
    check(
        w,
        ENABLED,
        enabled == "true" || (enabled.is_empty() && v7_core::profiles::ENABLED_DEFAULT),
    );
    check(w, DETECT, row_value(model, "v7-profile-detect") != "false");
}

/// Show the selected profile's options.
pub(crate) fn select(w: HWND, pane: &mut Pane, model: &Editor) {
    // Whether the options showed already: the field's own style, as
    // `IsWindowVisible` is false for all of them while `frozen` holds
    // the window's painting.
    // SAFETY: Style query of a live child.
    let shown = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
            look::child(w, FIELDS[0].1),
            windows_sys::Win32::UI::WindowsAndMessaging::GWL_STYLE,
        )
    } & windows_sys::Win32::UI::WindowsAndMessaging::WS_VISIBLE as isize
        != 0;
    let index = usize::try_from(send(w, LIST, LB_GETCURSEL, 0, 0)).ok();
    pane.selected = index.filter(|i| *i < pane.editor.entries.len());
    let Some(index) = pane.selected else {
        look::set_text(w, HEADING, "Profiles");
        no_selection_hint(w);
        for (label, field, ..) in FIELDS {
            show(w, label, false);
            show(w, field, false);
        }
        for id in [
            PARENT,
            ELEVATE,
            HIDDEN,
            SWATCH,
            REMOVE,
            UP,
            DOWN,
            DEFAULT,
            LINK,
            ICON_PREVIEW,
            THEME_LABEL,
            THEME,
        ]
        .into_iter()
        .chain(SIDE_BUTTONS.iter().map(|(id, _)| *id))
        {
            show(w, id, false);
        }
        return;
    };
    for id in ids() {
        show(w, id, true);
    }
    let editor = &pane.editor;
    heading(w, pane, model, index);
    source(w, pane, index);
    for (_, field, option, _) in FIELDS {
        // A field being typed in keeps its caret: setting the same text
        // again (the list refresh after each renaming keystroke) would put
        // it back at the start, so the next letter went first. Names are
        // stored trimmed: the space typed between two words stays.
        let value = editor.value(index, option);
        if look::text_of(w, field).trim() != value.trim() {
            look::set_text(w, field, &value);
        }
    }
    let inherit = editor.value(index, Field::Directory).is_empty();
    check(w, PARENT, inherit);
    enable(w, DIRECTORY_FIELD, !inherit);
    enable(w, DIRECTORY_BROWSE, !inherit);
    select_theme(w, pane, index);
    check(w, ELEVATE, editor.value(index, Field::Elevate) == "true");
    check(w, HIDDEN, editor.value(index, Field::Hidden) == "true");
    list_buttons(w, pane, model, index);
    if shown {
        // Same controls, new values: each field repaints its own text.
        invalidate(w, SWATCH);
        invalidate(w, ICON_PREVIEW);
    } else {
        repaint(w);
    }
}
/// Text set only when it differs: setting a static's text repaints it
/// (a flash per keystroke), and a field's puts its caret first.
fn set_changed(w: HWND, id: i32, text: &str) {
    if look::text_of(w, id) != text {
        look::set_text(w, id, text);
    }
}
/// The selected profile's name over its options, marked when it is the
/// default.
fn heading(w: HWND, pane: &Pane, model: &Editor, index: usize) {
    let name = pane.editor.value(index, Field::Name);
    let default = pane
        .editor
        .entries
        .get(index)
        .is_some_and(|e| e.key == default_key(pane, model));
    let heading = if default {
        format!("{name} (default)")
    } else {
        name
    };
    set_changed(w, HEADING, &heading);
}
/// The buttons under the list, for profile `index`.
fn list_buttons(w: HWND, pane: &Pane, model: &Editor, index: usize) {
    let editor = &pane.editor;
    let entry = editor.entries.get(index);
    let base = entry.is_some_and(|e| e.base);
    set_changed(w, REMOVE, if base { "Hi&de" } else { "De&lete" });
    enable(
        w,
        REMOVE,
        !base || editor.value(index, Field::Hidden) != "true",
    );
    enable(w, UP, index > 0);
    enable(w, DOWN, index + 1 < editor.entries.len());
    let default = default_key(pane, model);
    enable(w, DEFAULT, entry.is_some_and(|e| e.key != default));
}
/// Profile `index` has a new name or look in the same place: its row's
/// string (read by search and screen readers), the heading and the
/// buttons. The caller repaints the list's rows.
fn row_changed(w: HWND, pane: &Pane, model: &Editor, index: usize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        LB_DELETESTRING, LB_INSERTSTRING, SendMessageW, WM_SETREDRAW,
    };
    if let Some(entry) = pane.editor.entries.get(index)
        && item_text(w, index) != entry.key
    {
        let list = look::child(w, LIST);
        // SAFETY: Synchronous edits of the live list, its painting held.
        unsafe {
            SendMessageW(list, WM_SETREDRAW, 0, 0);
            SendMessageW(list, LB_DELETESTRING, index, 0);
            SendMessageW(
                list,
                LB_INSERTSTRING,
                index,
                wide(&entry.key).as_ptr() as isize,
            );
            SendMessageW(list, LB_SETCURSEL, index, 0);
            SendMessageW(list, WM_SETREDRAW, 1, 0);
        }
    }
    heading(w, pane, model, index);
    list_buttons(w, pane, model, index);
}
/// The string of the list's row `index`.
fn item_text(w: HWND, index: usize) -> String {
    use windows_sys::Win32::UI::WindowsAndMessaging::{LB_GETTEXT, LB_GETTEXTLEN};
    let length = send(w, LIST, LB_GETTEXTLEN, index, 0);
    let Ok(length) = usize::try_from(length) else {
        return String::new();
    };
    if length > 1024 {
        return String::new();
    }
    let mut buffer = alloc::vec![0_u16; length + 1];
    send(w, LIST, LB_GETTEXT, index, buffer.as_mut_ptr() as isize);
    String::from_utf16_lossy(buffer.get(..length).unwrap_or_default())
}
/// The source line while no profile is selected: the whole sentence
/// shows, as no file link follows it.
fn no_selection_hint(w: HWND) {
    let hint = "Select a profile to change it, or choose New.";
    look::set_text(w, SOURCE, hint);
    let font = send(w, SOURCE, 0x0031, 0, 0) as windows_sys::Win32::Graphics::Gdi::HFONT;
    SOURCE_WIDTH.store(
        Look::width(font, hint) + 4,
        core::sync::atomic::Ordering::Relaxed,
    );
}
/// Show profile `index`'s theme in the drop-down.
fn select_theme(w: HWND, pane: &Pane, index: usize) {
    let row = match pane.editor.theme(index) {
        ProfileTheme::Inherit => Some(0),
        ProfileTheme::None => Some(1),
        ProfileTheme::Named(name) => pane
            .themes
            .iter()
            .position(|t| v7_core::profiles::same(&t.name, &name))
            .map(|i| i + THEME_FIRST),
    };
    send(w, THEME, CB_SETCURSEL, row.unwrap_or(usize::MAX), 0);
}
/// The fields' frames are painted by the window (`theme::frames`) and the
/// swatch draws the colour field: both follow a newly shown profile.
fn repaint(w: HWND) {
    // SAFETY: Repaint requests for this live window and its child.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(w, core::ptr::null(), 1);
        for id in [SWATCH, ICON_PREVIEW] {
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(
                look::child(w, id),
                core::ptr::null(),
                1,
            );
        }
    }
}
/// The selected profile's kind and file: a sentence, then the file's name
/// as a link to it (the whole path never fits).
fn source_line(pane: &Pane, index: usize) -> (String, String) {
    let Some(entry) = pane.editor.entries.get(index) else {
        return (String::new(), String::new());
    };
    let kind = match entry.effective.source {
        v7_core::profiles::Source::Detected => "Installed shell",
        v7_core::profiles::Source::Command => "Ghostty's command",
        v7_core::profiles::Source::Config => "Your profile",
    };
    let sentence = if pane.editor.modified(index) {
        format!("{kind}. Apply saves it to")
    } else if entry.text.is_some() {
        format!("{kind}, set in")
    } else {
        format!("{kind}. Changes go to")
    };
    let file = format!("{}{}", entry.key, v7_core::profiles::FILE_EXTENSION);
    (sentence, file)
}
/// Show the source sentence and, right after it, the link to the file.
fn source(w: HWND, pane: &Pane, index: usize) {
    let (sentence, file) = source_line(pane, index);
    // Each field keystroke comes here: unchanged text is not set again.
    set_changed(w, SOURCE, &sentence);
    let link = format!("<a>{file}</a>");
    let shown = look::text_of(w, LINK);
    if shown != link && shown != file {
        look::set_text(w, LINK, &link);
    }
    let font = send(w, SOURCE, 0x0031, 0, 0) as windows_sys::Win32::Graphics::Gdi::HFONT;
    let width = Look::width(font, &sentence);
    SOURCE_WIDTH.store(width, core::sync::atomic::Ordering::Relaxed);
    // SAFETY: Moves children of this live window on its thread.
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, SetWindowPos};
        let mut rect = RECT::default();
        GetWindowRect(look::child(w, SOURCE), &raw mut rect);
        // The link keeps the right edge `layout` gave it.
        let mut link = RECT::default();
        GetWindowRect(look::child(w, LINK), &raw mut link);
        let mut corner = windows_sys::Win32::Foundation::POINT {
            x: rect.left,
            y: rect.top,
        };
        windows_sys::Win32::Graphics::Gdi::ScreenToClient(w, &raw mut corner);
        let full = link.right - rect.left;
        let gap = Look::width(font, " ") + 2;
        SetWindowPos(
            look::child(w, SOURCE),
            core::ptr::null_mut(),
            0,
            0,
            width + gap,
            rect.bottom - rect.top,
            0x0016,
        );
        SetWindowPos(
            look::child(w, LINK),
            core::ptr::null_mut(),
            corner.x + width + gap,
            corner.y,
            (full - width - gap).max(1),
            rect.bottom - rect.top,
            0x0014,
        );
    }
}
/// Show the selected profile's file in Explorer (its folder when it has
/// no file yet).
pub(crate) fn open_file(w: HWND, pane: &Pane) {
    let Some(entry) = pane.selected.and_then(|i| pane.editor.entries.get(i)) else {
        return;
    };
    let path = format!(
        "{}\\{}{}",
        pane.folder,
        entry.key,
        v7_core::profiles::FILE_EXTENSION
    );
    let parameters = if crate::read_file(&path).is_ok() {
        format!("/select,\"{path}\"")
    } else {
        crate::fonts::create_directory(&pane.folder);
        format!("\"{}\"", pane.folder)
    };
    // SAFETY: Terminated strings that outlive the synchronous call.
    unsafe {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            w,
            windows_sys::core::w!("open"),
            windows_sys::core::w!("explorer.exe"),
            wide(&parameters).as_ptr(),
            core::ptr::null(),
            1,
        );
    }
}

/// What a command changed, for the caller to refresh.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Not the pane's control.
    None,
    /// A field changed: the row and Apply's state.
    Edited,
    /// The list changed: refill it.
    List,
    /// Nothing was staged; the text says why, calmly (not an error).
    Note(&'static str),
    /// Browse…, Change… or Pick… (the button's id): Windows' modal
    /// picker, which Settings runs with the model not borrowed (`pick`),
    /// then hands the choice to `picked`.
    Pick(i32),
}

/// A control of the pane was used. Errors go to `status`.
#[allow(clippy::too_many_lines)] // One control after another.
pub(crate) fn command(
    w: HWND,
    pane: &mut Pane,
    model: &mut Editor,
    (id, code): (i32, u32),
    status: &mut dyn FnMut(String),
) -> Outcome {
    if let Some((_, _, field, _)) = FIELDS.iter().find(|(_, f, ..)| *f == id) {
        if code != EN_CHANGE {
            return Outcome::None;
        }
        if id == ICON_FIELD {
            invalidate(w, ICON_PREVIEW);
        }
        return edited(w, pane, model, *field, &look::text_of(w, id), status);
    }
    if code != BN_CLICKED && id != LIST && id != THEME {
        return Outcome::None;
    }
    match id {
        LIST if code == LBN_SELCHANGE => {
            select(w, pane, model);
            Outcome::None
        }
        ENABLED => {
            stage_row(
                model,
                "v7-profiles",
                if checked(w, ENABLED) { "true" } else { "false" },
            );
            Outcome::Edited
        }
        DETECT => {
            stage_row(
                model,
                "v7-profile-detect",
                if checked(w, DETECT) { "true" } else { "false" },
            );
            Outcome::Edited
        }
        PARENT => {
            let inherit = checked(w, PARENT);
            enable(w, DIRECTORY_FIELD, !inherit);
            enable(w, DIRECTORY_BROWSE, !inherit);
            let value = if inherit {
                String::new()
            } else {
                look::text_of(w, DIRECTORY_FIELD)
            };
            edited(w, pane, model, Field::Directory, &value, status)
        }
        ELEVATE | HIDDEN => {
            let field = if id == ELEVATE {
                Field::Elevate
            } else {
                Field::Hidden
            };
            let value = if checked(w, id) { "true" } else { "false" };
            edited(w, pane, model, field, value, status)
        }
        THEME if code == CBN_SELCHANGE => {
            let Some(index) = pane.selected else {
                return Outcome::None;
            };
            let row = usize::try_from(send(w, THEME, CB_GETCURSEL, 0, 0)).unwrap_or(0);
            let theme = match row {
                0 => ProfileTheme::Inherit,
                1 => ProfileTheme::None,
                row => pane
                    .themes
                    .get(row - THEME_FIRST)
                    .map_or(ProfileTheme::Inherit, |t| {
                        ProfileTheme::Named(t.name.clone())
                    }),
            };
            match pane.editor.set_theme(index, &theme) {
                Ok(()) => Outcome::Edited,
                Err(error) => {
                    status(error);
                    Outcome::None
                }
            }
        }
        PICK | COMMAND_BROWSE | DIRECTORY_BROWSE | ICON_BROWSE => Outcome::Pick(id),
        CLEAR => {
            look::set_text(w, COLOR_FIELD, "");
            invalidate(w, SWATCH);
            edited(w, pane, model, Field::TabColor, "", status)
        }
        _ => list_command(pane, model, id, status),
    }
}
/// Repaint an owner-drawn child (the swatch, the icon preview): its
/// drawing fills all of it, so no erase first, which flashed it per
/// keystroke.
fn invalidate(w: HWND, id: i32) {
    // SAFETY: Repaint request for a live child.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(look::child(w, id), core::ptr::null(), 0);
    }
}
/// The value a picker chose, for `picked`.
pub(crate) struct Picked(Field, String);
/// A Browse…, Change… or Pick… button (`Outcome::Pick`): Windows' picker
/// for that field, and the value it gives. The pickers are modal: call
/// this with the model not borrowed, so Settings paints behind them.
pub(crate) fn pick(w: HWND, id: i32) -> Option<Picked> {
    let (field, value) = match id {
        PICK => (
            Field::TabColor,
            crate::settings_edit::pick_colour(w, COLOR_FIELD)?,
        ),
        _ => browse(w, id)?,
    };
    Some(Picked(field, value))
}
/// A picker's choice (`pick`): written to its field and staged.
pub(crate) fn picked(
    w: HWND,
    pane: &mut Pane,
    model: &mut Editor,
    Picked(field, value): Picked,
    status: &mut dyn FnMut(String),
) -> Outcome {
    let target = match field {
        Field::Command => COMMAND_FIELD,
        Field::Directory => DIRECTORY_FIELD,
        Field::TabColor => COLOR_FIELD,
        _ => ICON_FIELD,
    };
    look::set_text(w, target, &value);
    if field != Field::TabColor {
        // The preview shows the icon, else the command line's.
        invalidate(w, ICON_PREVIEW);
    }
    edited(w, pane, model, field, &value, status)
}
/// A Browse… or Change… button: Windows' picker for that field, and the
/// value it gives.
fn browse(w: HWND, id: i32) -> Option<(Field, String)> {
    match id {
        COMMAND_BROWSE => {
            let path = crate::pickers::open(
                w,
                "Choose the program this profile runs",
                &[
                    ("Programs", "*.exe;*.com;*.cmd;*.bat"),
                    ("All files", "*.*"),
                ],
                "",
            )?;
            let quoted = if path.contains(' ') {
                format!("\"{path}\"")
            } else {
                path
            };
            Some((Field::Command, quoted))
        }
        DIRECTORY_BROWSE => {
            let path = crate::pickers::folder(w, "Choose the directory this profile starts in.")?;
            Some((Field::Directory, path))
        }
        _ => {
            let current = v7_core::profiles::Icon::parse(&look::text_of(w, ICON_FIELD));
            let (path, index) = current.map_or((String::new(), 0), |i| (i.path, i.index));
            let path = if path.is_empty() {
                crate::profiles::expand("%SystemRoot%\\System32\\shell32.dll")
            } else {
                crate::profiles::expand(&path)
            };
            let (path, index) = crate::pickers::icon(w, &path, index)?;
            let path = crate::profiles::expand(&path);
            let value = if index == 0 && !path.to_lowercase().ends_with(".dll") {
                path
            } else {
                format!("{path},{index}")
            };
            Some((Field::Icon, value))
        }
    }
}
/// The buttons under the list.
fn list_command(
    pane: &mut Pane,
    model: &mut Editor,
    id: i32,
    status: &mut dyn FnMut(String),
) -> Outcome {
    let selected = pane.selected;
    match (id, selected) {
        (NEW, _) => {
            let name = (1..=v7_core::profiles::PROFILES_MAX)
                .map(|n| {
                    if n == 1 {
                        String::from("New profile")
                    } else {
                        format!("New profile {n}")
                    }
                })
                .find(|name| {
                    !pane
                        .editor
                        .entries
                        .iter()
                        .any(|e| v7_core::profiles::same(&e.key, name))
                })
                .unwrap_or_default();
            let shell = crate::shell();
            match pane.editor.add(&name, v7_core::profiles::program(&shell)) {
                Ok(index) => pane.selected = Some(index),
                Err(error) => status(error),
            }
            order(pane, model);
        }
        (REMOVE, Some(index)) => {
            if pane.editor.remove(index) {
                pane.selected = index.checked_sub(1).or(Some(0));
            } else {
                // An installed shell is hidden, not deleted.
                let _ = pane.editor.set(index, Field::Hidden, "true");
            }
            order(pane, model);
        }
        (UP | DOWN, Some(index)) => {
            if pane.editor.shift(index, id == UP) {
                pane.selected = Some(if id == UP { index - 1 } else { index + 1 });
                order(pane, model);
            }
        }
        (DEFAULT, Some(index)) => {
            if let Some(entry) = pane.editor.entries.get(index) {
                stage_row(model, "v7-default-profile", &entry.key.clone());
            }
        }
        _ => return Outcome::None,
    }
    Outcome::List
}
/// A renamed profile keeps its place in `v7-profile-order` and stays the
/// default if it was.
fn renamed(pane: &Pane, model: &mut Editor, before: &str, index: usize) {
    let Some(key) = pane.editor.entries.get(index).map(|e| e.key.clone()) else {
        return;
    };
    if v7_core::profiles::same(row_value(model, "v7-default-profile").trim(), before) {
        stage_row(model, "v7-default-profile", &key);
    }
    if !row_value(model, "v7-profile-order").is_empty() {
        order(pane, model);
    }
}
/// The list's order as `v7-profile-order`, once something moved or came.
fn order(pane: &Pane, model: &mut Editor) {
    let current = String::from(row_value(model, "v7-profile-order"));
    let order = pane.editor.order().join("\n");
    if (!current.is_empty() || pane.editor.order().len() > 1) && current != order {
        stage_row(model, "v7-profile-order", &order);
    }
}
fn edited(
    w: HWND,
    pane: &mut Pane,
    model: &mut Editor,
    field: Field,
    value: &str,
    status: &mut dyn FnMut(String),
) -> Outcome {
    let Some(index) = pane.selected else {
        return Outcome::None;
    };
    let renames = field == Field::Name && pane.editor.renames(index);
    if renames && value.trim().is_empty() {
        // Retyping a name empties the field for a moment: the profile
        // keeps its last name until there is a new one.
        return Outcome::Note("A profile needs a name. Type one to rename it.");
    }
    let before = pane.editor.entries.get(index).map(|e| e.key.clone());
    match pane.editor.set(index, field, value) {
        Ok(()) => {
            if renames {
                renamed(pane, model, before.as_deref().unwrap_or(""), index);
            }
            source(w, pane, index);
            if field == Field::TabColor {
                invalidate(w, SWATCH);
            }
            if renames || field == Field::Hidden {
                // The row's name or look changed, not its place: refilling
                // the list on each keystroke flashed it and the fields.
                row_changed(w, pane, model, index);
            }
            Outcome::Edited
        }
        Err(error) => {
            status(error);
            Outcome::None
        }
    }
}

/// Write the staged profile files: new and changed ones, then deletions.
/// # Errors
/// The first file Windows refused, with its error.
pub(crate) fn apply(pane: &mut Pane) -> Result<usize, String> {
    let changes = pane.editor.changes();
    if changes.is_empty() {
        return Ok(0);
    }
    crate::fonts::create_directory(&pane.folder);
    for (key, text) in &changes {
        let path = format!(
            "{}\\{key}{}",
            pane.folder,
            v7_core::profiles::FILE_EXTENSION
        );
        match text {
            Some(text) => crate::files::replace_config(&path, text.as_bytes())
                .map_err(|e| format!("{path}: save failed (Windows error {e})"))?,
            None => {
                delete(&path).map_err(|e| format!("{path}: delete failed (Windows error {e})"))?;
            }
        }
    }
    pane.editor.committed();
    Ok(changes.len())
}
fn delete(path: &str) -> Result<(), u32> {
    use windows_sys::Win32::{Foundation::GetLastError, Storage::FileSystem::DeleteFileW};
    // SAFETY: A terminated path; the call only reads it.
    if unsafe { DeleteFileW(wide(path).as_ptr()) } != 0 {
        return Ok(());
    }
    // SAFETY: No preconditions.
    match unsafe { GetLastError() } {
        2 | 3 => Ok(()),
        error => Err(error),
    }
}

/// Lay the pane out: the list and a row of buttons under it where the key
/// list is, the switches and the selected profile's options where the
/// detail pane is. Returns where the options end: the outcome text goes
/// below them.
pub(crate) fn layout(
    look: &Look,
    list: [i32; 4],
    detail: [i32; 4],
    positions: &mut Vec<(i32, [i32; 4])>,
) -> i32 {
    let field = look.y(14);
    let gap = look::space(look::GAP);
    let [left, top, width, height] = list;
    // One row of buttons under the list, as wide as the list: the spare
    // width is shared out, so the buttons keep even padding.
    let count = BUTTONS.len() as i32;
    let texts: Vec<i32> = BUTTONS
        .iter()
        .map(|(_, label)| Look::width(look.body, &label.replace('&', "")) + look.x(12))
        .collect();
    let used: i32 = texts.iter().sum::<i32>() + gap * (count - 1);
    let spare = (width - used).max(0);
    positions.push((LIST, [left, top, width, (height - field - gap).max(field)]));
    let row = top + height - field;
    let mut x = left;
    for (index, ((id, _), text)) in BUTTONS.iter().zip(&texts).enumerate() {
        // The last button takes what rounding left, so the row ends flush
        // with the list.
        let extra = if index as i32 == count - 1 {
            left + width - x - text
        } else {
            spare / count
        };
        positions.push((*id, [x, row, text + extra.max(0), field]));
        x += text + extra.max(0) + gap;
    }
    detail_layout(look, detail, positions)
}
#[allow(clippy::too_many_lines)] // One control after another.
fn detail_layout(
    look: &Look,
    [left, top, width, _]: [i32; 4],
    positions: &mut Vec<(i32, [i32; 4])>,
) -> i32 {
    let field = look.y(14);
    let line = look.unit.1;
    let tight = look::space(look::TIGHT);
    let gap = look::space(look::GAP);
    let gutter = look::space(look::GUTTER);
    let check = line + tight;
    let mut y = top;
    // The switches for every profile, under their own heading.
    positions.push((MENU_HEADING, [left, y, width, line]));
    y += line + tight;
    for id in [ENABLED, DETECT] {
        positions.push((id, [left, y, width, check]));
        y += check;
    }
    y += gutter;
    positions.push((RULE, [left, y, width, look.line.max(1)]));
    y += look.line.max(1) + gutter;
    positions.push((HEADING, [left, y, width, look.title_height]));
    y += look.title_height + tight;
    let source =
        SOURCE_WIDTH.load(core::sync::atomic::Ordering::Relaxed) + Look::width(look.body, " ") + 2;
    positions.push((SOURCE, [left, y, source.min(width), line + 2]));
    positions.push((LINK, [left + source, y, (width - source).max(1), line + 2]));
    y += line + gutter;
    let label = FIELDS
        .iter()
        .map(|(.., text)| *text)
        .chain(["Theme:"])
        .map(|text| Look::width(look.body, &text.replace('&', "")))
        .max()
        .unwrap_or(0)
        + gap;
    let button = SIDE_BUTTONS
        .iter()
        .map(|(_, text)| Look::width(look.body, &text.replace('&', "")))
        .max()
        .unwrap_or(0)
        + look.x(12);
    let x = left + label;
    let rest = (width - label).max(look.x(20));
    let side = |id: i32, y: i32, positions: &mut Vec<(i32, [i32; 4])>| {
        positions.push((id, [left + width - button, y, button, field]));
    };
    // A text box never touches its button: a gap between them.
    let beside = rest - button - gap;
    for (label_id, field_id, option, _) in FIELDS {
        positions.push((label_id, [left, y + (field - line) / 2, label, line]));
        match option {
            Field::Command => {
                positions.push((field_id, [x, y, beside, field]));
                side(COMMAND_BROWSE, y, positions);
            }
            Field::Directory => {
                // The choice first: the folder applies only without it.
                positions.push((PARENT, [x, y + (field - check) / 2, rest, check]));
                y += field + tight;
                positions.push((field_id, [x, y, beside, field]));
                side(DIRECTORY_BROWSE, y, positions);
            }
            Field::Icon => {
                // The icon as it shows in menus, then its file.
                let preview = field;
                positions.push((ICON_PREVIEW, [x, y, preview, field]));
                let start = x + preview + gap;
                positions.push((field_id, [start, y, beside - preview - gap, field]));
                side(ICON_BROWSE, y, positions);
            }
            Field::TabColor => {
                // A swatch (or "None"), the colour as written, Pick and Clear.
                let swatch = field * 2;
                positions.push((SWATCH, [x, y, swatch, field]));
                let start = x + swatch + gap;
                let hex = (beside - swatch - gap - button - gap).max(look.x(30));
                positions.push((field_id, [start, y, hex, field]));
                positions.push((PICK, [start + hex + gap, y, button, field]));
                side(CLEAR, y, positions);
            }
            _ => positions.push((field_id, [x, y, rest, field])),
        }
        y += field + gap;
    }
    positions.push((THEME_LABEL, [left, y + (field - line) / 2, label, line]));
    positions.push((THEME, [x, y, rest, field + look.unit.1 * 20]));
    y += field + gap;
    for id in [ELEVATE, HIDDEN] {
        positions.push((id, [left, y, width, check]));
        y += check;
    }
    y + gap
}

/// Draw a profile row (icon, name, default and source), the colour swatch,
/// the icon preview or the rule.
pub(crate) fn draw(
    w: HWND,
    pane: &Pane,
    model: &Editor,
    look: &Look,
    item: &DRAWITEMSTRUCT,
) -> bool {
    let p = crate::theme::palette();
    match item.CtlID as i32 {
        LIST => draw_row(pane, model, look, item),
        THEME => draw_theme(pane, look, item),
        SWATCH => {
            look::fill(item.hDC, &item.rcItem, p.window);
            if let Some(rgb) = v7_core::colors::rgb(&look::text_of(w, COLOR_FIELD)) {
                look::swatch(item.hDC, &item.rcItem, rgb);
            } else {
                no_colour(item.hDC, &item.rcItem);
            }
        }
        ICON_PREVIEW => {
            look::fill(item.hDC, &item.rcItem, p.window);
            let size = crate::app_ui::px(16);
            let r = item.rcItem;
            if let Some(icon) = v7_core::profiles::Icon::parse(&look::text_of(w, ICON_FIELD)) {
                let handle = crate::profiles::icon(&icon, size);
                if !handle.is_null() {
                    // SAFETY: The cache's live icon, drawn into this item's DC.
                    unsafe {
                        DrawIconEx(
                            item.hDC,
                            i32::midpoint(r.left, r.right) - size / 2,
                            i32::midpoint(r.top, r.bottom) - size / 2,
                            handle,
                            size,
                            size,
                            0,
                            core::ptr::null_mut(),
                            DI_NORMAL,
                        );
                    }
                }
            }
        }
        RULE => look::fill(
            item.hDC,
            &item.rcItem,
            look::sys(windows_sys::Win32::Graphics::Gdi::COLOR_3DLIGHT),
        ),
        _ => return false,
    }
    true
}
/// A row of the theme drop-down, or its closed face: the theme drawn as
/// the Settings theme list draws it.
fn draw_theme(pane: &Pane, look: &Look, item: &DRAWITEMSTRUCT) {
    use crate::settings_theme::Edge;
    if item.itemID == u32::MAX {
        return;
    }
    let p = crate::theme::palette();
    let under = if crate::native::on() {
        look::sys(windows_sys::Win32::Graphics::Gdi::COLOR_WINDOW)
    } else {
        p.input
    };
    look::fill(item.hDC, &item.rcItem, under);
    let row = item.itemID as usize;
    let entry = theme_entry(pane, row);
    let closed = item.itemState & windows_sys::Win32::UI::Controls::ODS_COMBOBOXEDIT != 0;
    let selected = item.itemState & ODS_SELECTED != 0;
    let edge = if selected && !closed {
        Edge::Focus
    } else {
        Edge::Plain
    };
    let inset = if closed {
        1
    } else {
        crate::native::row_inset()
    };
    let half = if closed {
        0
    } else {
        look::space(look::TIGHT) / 2
    };
    let chip = RECT {
        left: item.rcItem.left + inset,
        top: item.rcItem.top + half,
        right: item.rcItem.right - inset,
        bottom: item.rcItem.bottom - half,
    };
    crate::settings_theme::chip_draw(
        look,
        item.hDC,
        &chip,
        &entry,
        under,
        edge,
        row < THEME_FIRST,
    );
}
/// The theme drop-down's row `row`.
fn theme_entry(pane: &Pane, row: usize) -> v7_core::theme_picker::Entry {
    let mut entry = match row {
        0 => {
            // The profile's built-in default, else the main theme.
            let default = pane.selected.and_then(|i| pane.editor.default_theme(i));
            let base = default
                .and_then(|name| {
                    pane.themes
                        .iter()
                        .find(|t| v7_core::profiles::same(&t.name, name))
                })
                .or(pane.main_theme.as_ref())
                .cloned()
                .unwrap_or_else(crate::settings_theme::none_row);
            let mut entry = base;
            entry.name = match default {
                Some(name) => format!("Built-in default ({name})"),
                None => String::from("Same as the main configuration"),
            };
            entry
        }
        1 => crate::settings_theme::none_row(),
        row => pane
            .themes
            .get(row - THEME_FIRST)
            .cloned()
            .unwrap_or_else(crate::settings_theme::none_row),
    };
    entry.user = false;
    entry
}
/// No colour: an empty sample crossed by a diagonal, as Windows' own
/// "no colour" swatches.
#[allow(clippy::cast_precision_loss)] // Bounded pixel geometry.
fn no_colour(dc: windows_sys::Win32::Graphics::Gdi::HDC, rect: &RECT) {
    look::frame(dc, rect);
    let scale = crate::app_ui::scale();
    let inner = RECT {
        left: rect.left + 1,
        top: rect.top + 1,
        right: rect.right - 1,
        bottom: rect.bottom - 1,
    };
    let width = (inner.right - inner.left) as f32;
    let height = (inner.bottom - inner.top) as f32;
    let ink = crate::theme::palette().error;
    let under = look::sys(windows_sys::Win32::Graphics::Gdi::COLOR_WINDOW);
    look::raster(dc, &inner, under, &|x, y| {
        let distance = look::segment_distance(x, y, (0.0, height), (width, 0.0));
        ((0.6 * scale + 0.5 - distance).clamp(0.0, 1.0), ink)
    });
}
/// A profile's icon at `size` pixels, when it can be read.
/// The staged fields decide it (`ProfileEditor::icon`): a new icon or
/// command shows in the list as it is typed, not after Settings reopens.
fn draw_icon(
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    pane: &Pane,
    index: usize,
    (x, y): (i32, i32),
    size: i32,
) {
    let icon = pane
        .editor
        .icon(index)
        .map_or(core::ptr::null_mut(), |i| crate::profiles::icon(&i, size));
    if !icon.is_null() {
        // SAFETY: The cache's live icon, drawn into this item's DC.
        unsafe {
            DrawIconEx(
                dc,
                x,
                y,
                icon,
                size,
                size,
                0,
                core::ptr::null_mut(),
                DI_NORMAL,
            );
        }
    }
}
#[allow(clippy::too_many_lines)] // Dot, icon, name and tag of one row.
fn draw_row(pane: &Pane, model: &Editor, look: &Look, item: &DRAWITEMSTRUCT) {
    let Some(entry) = pane.editor.entries.get(item.itemID as usize) else {
        return;
    };
    let index = item.itemID as usize;
    let selected = item.itemState & ODS_SELECTED != 0;
    let focused = item.itemState & ODS_FOCUS != 0;
    let p = crate::theme::palette();
    let hot = crate::native::hot(item.hwndItem) == Some(item.itemID);
    let ink = crate::native::row(
        item.hwndItem,
        item.hDC,
        &item.rcItem,
        selected,
        focused,
        hot,
    );
    // The modified dot, the icon and the text inside the highlight's
    // padding; the dot's place is kept so that the icons line up.
    let r = crate::native::row_text(&item.rcItem);
    let hidden = pane.editor.value(index, Field::Hidden) == "true";
    let mut x = r.left;
    let dot = (look.unit.1 / 2).max(8);
    if pane.editor.modified(index) {
        let top = i32::midpoint(r.top, r.bottom) - dot / 2;
        let rect = RECT {
            left: x,
            top,
            right: x + dot,
            bottom: top + dot,
        };
        look::indicator(item.hDC, &rect, true);
    }
    x += dot + look::space(look::TIGHT);
    let size = crate::app_ui::px(16);
    draw_icon(
        item.hDC,
        pane,
        index,
        (x, i32::midpoint(r.top, r.bottom) - size / 2),
        size,
    );
    x += size + look::space(look::GAP);
    let ink = if hidden { p.muted } else { ink };
    let default = entry.key == default_key(pane, model);
    let name = pane.editor.value(index, Field::Name);
    let label = RECT { left: x, ..r };
    look::text(item.hDC, look.body, ink, &label, &name, look::LINE);
    // Only what sets a row apart is tagged: hidden, default, or its default
    // theme and where that comes from (ADR 0016, 0019), never over the name.
    let tag = if hidden {
        String::from("hidden")
    } else if default {
        String::from("default")
    } else {
        entry
            .effective
            .default_theme
            .as_ref()
            .map(v7_core::profiles::DefaultTheme::tag)
            .unwrap_or_default()
    };
    let format = look::LINE | windows_sys::Win32::Graphics::Gdi::DT_RIGHT;
    let right = RECT {
        left: (x + Look::width(look.body, &name) + look::space(look::GAP)).min(r.right),
        right: r.right,
        ..label
    };
    look::text(
        item.hDC,
        look.body,
        if selected { ink } else { p.muted },
        &right,
        &tag,
        format,
    );
    if focused && item.itemState & ODS_NOFOCUSRECT == 0 {
        // SAFETY: The DC belongs to this draw request.
        unsafe {
            windows_sys::Win32::Graphics::Gdi::DrawFocusRect(item.hDC, &raw const item.rcItem);
        }
    }
}
