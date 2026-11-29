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
use v7_core::profile_editor::{Field, ProfileEditor};
use v7_core::profiles::Profiles;
use v7_core::settings_editor::Editor;
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED},
        Input::KeyboardAndMouse::EnableWindow,
        WindowsAndMessaging::{
            BM_GETCHECK, BM_SETCHECK, BN_CLICKED, BS_AUTOCHECKBOX, DI_NORMAL, DrawIconEx,
            EN_CHANGE, ES_AUTOHSCROLL, LB_ADDSTRING, LB_GETCURSEL, LB_RESETCONTENT, LB_SETCURSEL,
            LBN_SELCHANGE, LBS_HASSTRINGS, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY, LBS_OWNERDRAWFIXED,
            SW_HIDE, SW_SHOW, SendDlgItemMessageW, ShowWindow, WS_TABSTOP,
        },
    },
};

/// Gets the profiles and their folder when the category opens: a fresh
/// configuration load, so it always shows what is on disk.
pub type Loader = fn() -> Result<(Profiles, String), String>;

const LIST: i32 = 300;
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
const BUTTONS: [(i32, &str); 5] = [
    (NEW, "&New profile"),
    (REMOVE, "De&lete"),
    (UP, "Move &Up"),
    (DOWN, "Move Do&wn"),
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
    [LIST, HEADING, SOURCE, PICK, SWATCH]
        .into_iter()
        .chain(BUTTONS.iter().map(|(id, _)| *id))
        .chain(CHECKS.iter().map(|(id, _)| *id))
        .chain(
            FIELDS
                .iter()
                .flat_map(|(label, field, ..)| [*label, *field]),
        )
}

/// Create the pane's controls, hidden, after the Settings controls.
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
    look::control(w, look.title, "STATIC", "", 0x80 | 0x4000, 0, HEADING);
    look::control(w, look.body, "STATIC", "", 0x80 | 0x8000, 0, SOURCE);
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
            look::control(w, look.body, "BUTTON", "Pic&k colour…", WS_TABSTOP, 0, PICK);
        }
    }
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
    let row = isize::try_from(look.unit.1 + look.y(8)).unwrap_or(22);
    send(w, LIST, 0x01a0, 0, row); // LB_SETITEMHEIGHT
    for id in ids() {
        show(w, id, false);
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
        })
    }
}

/// Show the pane (or hide it) instead of the key list and detail pane.
pub(crate) fn visible(w: HWND, on: bool) {
    for id in ids() {
        show(w, id, on);
    }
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
    send(w, LIST, LB_RESETCONTENT, 0, 0);
    for entry in &pane.editor.entries {
        // The row's data is drawn from the model; the string is for search
        // and accessibility.
        send(w, LIST, LB_ADDSTRING, 0, wide(&entry.key).as_ptr() as isize);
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
    let index = usize::try_from(send(w, LIST, LB_GETCURSEL, 0, 0)).ok();
    pane.selected = index.filter(|i| *i < pane.editor.entries.len());
    let Some(index) = pane.selected else {
        look::set_text(w, HEADING, "Profiles");
        look::set_text(
            w,
            SOURCE,
            "Select a profile to change it, or choose New profile.",
        );
        for (label, field, ..) in FIELDS {
            show(w, label, false);
            show(w, field, false);
        }
        for id in [
            PARENT, ELEVATE, HIDDEN, PICK, SWATCH, REMOVE, UP, DOWN, DEFAULT,
        ] {
            show(w, id, false);
        }
        return;
    };
    for id in ids() {
        show(w, id, true);
    }
    let editor = &pane.editor;
    let entry = editor.entries.get(index);
    let default = default_key(pane, model);
    let name = editor.value(index, Field::Name);
    let heading = if entry.is_some_and(|e| e.key == default) {
        format!("{name} (default)")
    } else {
        name
    };
    look::set_text(w, HEADING, &heading);
    look::set_text(w, SOURCE, &source_line(pane, index));
    for (_, field, option, _) in FIELDS {
        look::set_text(w, field, &editor.value(index, option));
    }
    let inherit = editor.value(index, Field::Directory).is_empty();
    check(w, PARENT, inherit);
    enable(w, DIRECTORY_FIELD, !inherit);
    check(w, ELEVATE, editor.value(index, Field::Elevate) == "true");
    check(w, HIDDEN, editor.value(index, Field::Hidden) == "true");
    let base = entry.is_some_and(|e| e.base);
    look::set_text(w, REMOVE, if base { "&Hide" } else { "De&lete" });
    enable(
        w,
        REMOVE,
        !base || editor.value(index, Field::Hidden) != "true",
    );
    enable(w, UP, index > 0);
    enable(w, DOWN, index + 1 < editor.entries.len());
    enable(w, DEFAULT, entry.is_some_and(|e| e.key != default));
    repaint(w);
}
/// The fields' frames are painted by the window (`theme::frames`) and the
/// swatch draws the colour field: both follow a newly shown profile.
fn repaint(w: HWND) {
    // SAFETY: Repaint requests for this live window and its child.
    unsafe {
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(w, core::ptr::null(), 1);
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(
            look::child(w, SWATCH),
            core::ptr::null(),
            1,
        );
    }
}
fn source_line(pane: &Pane, index: usize) -> String {
    let Some(entry) = pane.editor.entries.get(index) else {
        return String::new();
    };
    let file = format!(
        "{}\\{}{}",
        pane.folder,
        entry.key,
        v7_core::profiles::FILE_EXTENSION
    );
    let kind = match entry.effective.source {
        v7_core::profiles::Source::Detected => "Installed shell",
        v7_core::profiles::Source::Command => "Ghostty's command",
        v7_core::profiles::Source::Config => "Your profile",
    };
    if pane.editor.modified(index) {
        format!("{kind}. Changed; Apply saves {file}")
    } else if entry.text.is_some() {
        format!("{kind}, set in {file}")
    } else {
        format!("{kind}. Changes are saved to {file}")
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
}

/// A control of the pane was used. Errors go to `status`.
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
        return edited(w, pane, model, *field, &look::text_of(w, id), status);
    }
    if code != BN_CLICKED && id != LIST {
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
        PICK => {
            if crate::settings_edit::pick_into(w, COLOR_FIELD) {
                let value = look::text_of(w, COLOR_FIELD);
                return edited(w, pane, model, Field::TabColor, &value, status);
            }
            Outcome::None
        }
        _ => list_command(pane, model, id, status),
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
    let before = pane.editor.entries.get(index).map(|e| e.key.clone());
    match pane.editor.set(index, field, value) {
        Ok(()) => {
            if renames {
                renamed(pane, model, before.as_deref().unwrap_or(""), index);
            }
            look::set_text(w, SOURCE, &source_line(pane, index));
            if field == Field::TabColor {
                // SAFETY: Repaint request for a live child.
                unsafe {
                    windows_sys::Win32::Graphics::Gdi::InvalidateRect(
                        look::child(w, SWATCH),
                        core::ptr::null(),
                        1,
                    );
                }
            }
            if renames || field == Field::Hidden {
                Outcome::List
            } else {
                Outcome::Edited
            }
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

/// Lay the pane out: the list and its buttons where the key list is, the
/// options where the detail pane is.
/// Returns where the options end: the outcome text goes below them.
pub(crate) fn layout(
    look: &Look,
    list: [i32; 4],
    detail: [i32; 4],
    positions: &mut Vec<(i32, [i32; 4])>,
) -> i32 {
    let field = look.y(14);
    let gap = look.y(4);
    let [left, top, width, height] = list;
    let buttons = field * 2 + gap * 2;
    positions.push((LIST, [left, top, width, (height - buttons).max(field)]));
    let row = top + height - buttons + gap;
    let half = (width - look.x(4)) / 2;
    let small = (width - look.x(8)) / 3;
    positions.push((NEW, [left, row, half, field]));
    positions.push((
        REMOVE,
        [
            left + half + look.x(4),
            row,
            width - half - look.x(4),
            field,
        ],
    ));
    let row = row + field + gap;
    for (n, id) in [UP, DOWN, DEFAULT].into_iter().enumerate() {
        let x = left + (small + look.x(4)) * n as i32;
        let w = if n == 2 {
            width - (small + look.x(4)) * 2
        } else {
            small
        };
        positions.push((id, [x, row, w, field]));
    }
    detail_layout(look, detail, positions)
}
fn detail_layout(
    look: &Look,
    [left, top, width, _]: [i32; 4],
    positions: &mut Vec<(i32, [i32; 4])>,
) -> i32 {
    let field = look.y(14);
    let line = look.unit.1;
    let mut y = top;
    for id in [ENABLED, DETECT] {
        positions.push((id, [left, y, width, line + look.y(2)]));
        y += line + look.y(4);
    }
    y += look.y(4);
    positions.push((HEADING, [left, y, width, look.title_height]));
    y += look.title_height + look.y(2);
    positions.push((SOURCE, [left, y, width, line]));
    y += line + look.y(8);
    let label = FIELDS
        .iter()
        .map(|(.., text)| Look::width(look.body, &text.replace('&', "")))
        .max()
        .unwrap_or(0)
        + look.x(6);
    for (label_id, field_id, option, _) in FIELDS {
        positions.push((label_id, [left, y + (field - line) / 2, label, line]));
        let mut width = width - label;
        if option == Field::TabColor {
            let pick = Look::width(look.body, "Pick colour…") + look.x(16);
            positions.push((SWATCH, [left + label, y, field, field]));
            positions.push((PICK, [left + width + label - pick, y, pick, field]));
            positions.push((
                field_id,
                [
                    left + label + field + look.x(4),
                    y,
                    width - pick - field - look.x(8),
                    field,
                ],
            ));
        } else {
            width = width.max(look.x(20));
            positions.push((field_id, [left + label, y, width, field]));
        }
        y += field + look.y(5);
        if option == Field::Directory {
            positions.push((PARENT, [left + label, y, width, line + look.y(2)]));
            y += line + look.y(6);
        }
    }
    y += look.y(2);
    for id in [ELEVATE, HIDDEN] {
        positions.push((id, [left, y, width, line + look.y(2)]));
        y += line + look.y(4);
    }
    y + look.y(4)
}

/// Draw a profile row (icon, name, default and source) or the colour swatch.
pub(crate) fn draw(
    w: HWND,
    pane: &Pane,
    model: &Editor,
    look: &Look,
    item: &DRAWITEMSTRUCT,
) -> bool {
    match item.CtlID as i32 {
        LIST => {
            draw_row(pane, model, look, item);
            true
        }
        SWATCH => {
            let p = crate::theme::palette();
            look::fill(item.hDC, &item.rcItem, p.window);
            if let Some(rgb) = v7_core::colors::rgb(&look::text_of(w, COLOR_FIELD)) {
                look::swatch(item.hDC, &item.rcItem, rgb);
            }
            true
        }
        _ => false,
    }
}
/// A profile's icon at `size` pixels, when it can be read.
fn draw_icon(
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    entry: &v7_core::profile_editor::Entry,
    (x, y): (i32, i32),
    size: i32,
) {
    let icon = entry
        .effective
        .icon
        .as_ref()
        .map_or(core::ptr::null_mut(), |i| crate::profiles::icon(i, size));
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
    let r = item.rcItem;
    let hidden = pane.editor.value(index, Field::Hidden) == "true";
    let mut x = r.left + look.x(3);
    if pane.editor.modified(index) {
        let size = (look.unit.1 / 2).max(8);
        let top = i32::midpoint(r.top, r.bottom) - size / 2;
        let dot = RECT {
            left: x,
            top,
            right: x + size,
            bottom: top + size,
        };
        look::indicator(item.hDC, &dot, true);
    }
    x += look.x(6);
    let size = crate::app_ui::px(16);
    draw_icon(
        item.hDC,
        entry,
        (x, i32::midpoint(r.top, r.bottom) - size / 2),
        size,
    );
    x += size + look.x(4);
    let ink = if hidden { p.muted } else { ink };
    let default = entry.key == default_key(pane, model);
    let mut name = pane.editor.value(index, Field::Name);
    if default {
        name.push_str("  (default)");
    }
    let label = RECT { left: x, ..r };
    look::text(item.hDC, look.body, ink, &label, &name, look::LINE);
    let tag = if hidden {
        "hidden"
    } else if entry.base {
        "installed"
    } else {
        ""
    };
    let format = look::LINE | windows_sys::Win32::Graphics::Gdi::DT_RIGHT;
    let right = RECT {
        right: r.right - look.x(4),
        ..label
    };
    look::text(
        item.hDC,
        look.body,
        if selected { ink } else { p.muted },
        &right,
        tag,
        format,
    );
    if focused && item.itemState & ODS_NOFOCUSRECT == 0 {
        // SAFETY: The DC belongs to this draw request.
        unsafe {
            windows_sys::Win32::Graphics::Gdi::DrawFocusRect(item.hDC, &raw const item.rcItem);
        }
    }
}
