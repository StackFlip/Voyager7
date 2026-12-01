//! The Settings window's `theme` and `palette` editors (ADR 0016).
//!
//! `theme`: a searchable list of every theme `+list-themes` knows (the
//! user's themes folder first, then the built-in collection), each row
//! drawn in that theme's background with its 16 colours as swatches and
//! its name in its foreground, as Windows Terminal's scheme picker draws
//! them; an All / Dark / Light filter; a preview of a prompt, a `git diff`
//! and the cursor in the theme's colours; and Ghostty's light/dark pair,
//! `theme = light:NAME,dark:NAME`, as two pickers. "None" clears the key.
//!
//! `palette`: the 256 colours a terminal ends up with (Ghostty's defaults,
//! then the theme, then the configuration's `palette` lines) as a grid;
//! clicking a colour picks a new one with Windows' colour picker, and the
//! colours the configuration sets are marked. Settings writes back only
//! those lines (`v7_core::theme_picker::set_palette`).
//!
//! The model is `v7_core::theme_picker`; the theme collection is read once
//! per window (`Catalog`).
// Native HWND dimensions, pixel geometry and bounded control indices use
// Win32 scalar types.
#![allow(
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss
)]
use crate::look::{self, Look, wide};
use alloc::{format, string::String, vec::Vec};
use v7_core::colors::{Colors, Rgb};
use v7_core::theme_picker::{Choice, Entry, Origin};
use v7_core::theme_preview::Filter;
use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, RECT},
    Graphics::Gdi::{HDC, InvalidateRect},
    UI::{
        Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED},
        WindowsAndMessaging::{
            BM_GETCHECK, BM_SETCHECK, BS_AUTOCHECKBOX, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL,
            CBS_DROPDOWNLIST, ES_AUTOHSCROLL, LB_ADDSTRING, LB_GETCURSEL, LB_RESETCONTENT,
            LB_SETCURSEL, LB_SETITEMDATA, LBS_HASSTRINGS, LBS_NOINTEGRALHEIGHT, LBS_NOTIFY,
            LBS_OWNERDRAWFIXED, SW_HIDE, SW_SHOW, SendDlgItemMessageW, ShowWindow, WS_TABSTOP,
            WS_VSCROLL,
        },
    },
};

pub(crate) const SEARCH: i32 = 160;
pub(crate) const FILTER: i32 = 161;
pub(crate) const LIST: i32 = 162;
pub(crate) const PREVIEW: i32 = 163;
pub(crate) const PAIR: i32 = 164;
pub(crate) const LIGHT: i32 = 165;
pub(crate) const DARK: i32 = 166;
pub(crate) const GRID: i32 = 167;
pub(crate) const INFO: i32 = 168;
pub(crate) const RESET: i32 = 169;
/// The theme editor's controls.
pub(crate) const THEME: [i32; 7] = [SEARCH, FILTER, LIST, PREVIEW, PAIR, LIGHT, DARK];
/// The palette editor's controls.
pub(crate) const PALETTE: [i32; 3] = [GRID, INFO, RESET];
/// At most this many files are read from the themes folder.
const USER_THEMES_MAX: usize = 4096;
/// The "no theme" row.
const NONE_LABEL: &str = "None (Ghostty default colours)";
/// The names of the first 16 colours, as terminals call them.
const NAMES: [&str; 16] = [
    "black",
    "red",
    "green",
    "yellow",
    "blue",
    "magenta",
    "cyan",
    "white",
    "bright black",
    "bright red",
    "bright green",
    "bright yellow",
    "bright blue",
    "bright magenta",
    "bright cyan",
    "bright white",
];
/// The help line under both editors: how the theme and the colour keys
/// combine.
pub(crate) const HELP: &str = "The theme sets every colour first. Then background, foreground, palette and the other colour keys in your configuration change single colours on top of it. A profile's own theme or colours apply to that profile's tabs.";

/// Every theme, read when a picker first shows.
#[derive(Debug, Default)]
pub(crate) struct Catalog {
    entries: Vec<Entry>,
    collection: Option<v7_core::themes::Collection>,
    folder: String,
    loaded: bool,
}
impl Catalog {
    /// Read the themes folder and unpack the built-in collection, once.
    pub(crate) fn load(&mut self, folder: &str) {
        if self.loaded && self.folder == folder {
            return;
        }
        self.loaded = true;
        self.folder = String::from(folder);
        if self.collection.is_none() {
            self.collection = v7_core::themes::Collection::bundled().ok();
        }
        let user = crate::console_tui::file_names(folder, USER_THEMES_MAX)
            .into_iter()
            .map(|name| {
                let path = format!("{folder}\\{name}");
                let text = crate::read_file(&path)
                    .map_err(|e| format!("Windows error {e}"))
                    .and_then(|b| String::from_utf8(b).map_err(|_| String::from("not UTF-8")));
                (name, path, text)
            })
            .collect();
        let themes = v7_core::theme_preview::list(self.collection.as_ref(), user);
        self.entries = v7_core::theme_picker::entries(&themes);
    }
    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }
    /// The theme `name` names, as the lookup finds it.
    pub(crate) fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name).or_else(|| {
            self.entries
                .iter()
                .find(|e| v7_core::profiles::same(&e.name, name))
        })
    }
    /// Theme `name`'s colour entries (none when it cannot be found).
    pub(crate) fn lines(&self, name: &str) -> Vec<(String, String)> {
        let home = crate::fonts::environment("USERPROFILE");
        let mut lookup = v7_core::themes::Lookup {
            folder: &self.folder,
            home: &home,
            read: crate::read_file,
            collection: self.collection.as_ref(),
        };
        match v7_core::themes::locate(name, &mut lookup) {
            Ok(v7_core::themes::Found::File { path, text }) => {
                v7_core::themes::entries(&path, &text).entries
            }
            Ok(v7_core::themes::Found::Bundled(index)) => self
                .collection
                .as_ref()
                .map(|c| v7_core::themes::entries("", &c.text(index)).entries)
                .unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    }
    /// A row for `name`: the catalog's, else one read from where the
    /// lookup finds it (an absolute path), marked when it is not found.
    pub(crate) fn row(&self, name: &str) -> Entry {
        if let Some(entry) = self.find(name) {
            return entry.clone();
        }
        let lines = self.lines(name);
        let mut colors = Colors::default();
        for (key, value) in &lines {
            colors.set(key, value);
        }
        let mut entry = v7_core::theme_picker::entry(name, true, &colors);
        if lines.is_empty() {
            entry.error = Some(String::from("not found"));
        }
        entry
    }
}
/// Ghostty's colours, as the "None" row shows them.
pub(crate) fn none_row() -> Entry {
    v7_core::theme_picker::entry(NONE_LABEL, false, &Colors::default())
}

/// One row of the theme list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    None,
    /// The value's own theme when the catalog does not list it.
    Extra(usize),
    Theme(usize),
}

/// The theme and palette editors' state.
#[derive(Debug, Default)]
pub(crate) struct Picker {
    pub catalog: Catalog,
    pub choice: Choice,
    rows: Vec<Row>,
    /// Themes the value names that the catalog does not list.
    extra: Vec<Entry>,
    /// With a light/dark pair: the dark side is being picked.
    dark_side: bool,
    /// The palette lines as staged.
    lines: String,
    colors: Option<Colors>,
    origins: Vec<Origin>,
    selected: Option<usize>,
}
/// What the editors need from the Settings model.
#[derive(Debug)]
pub(crate) struct Context<'a> {
    /// The themes folder.
    pub folder: &'a str,
    /// The `theme` value, staged or saved.
    pub theme: &'a str,
    /// The colour keys the configuration sets (staged or saved), in order;
    /// `palette` without its lines, which the editor holds.
    pub colors: Vec<(String, String)>,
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
fn invalidate(w: HWND, id: i32) {
    // SAFETY: Repaint request for a live child.
    unsafe {
        InvalidateRect(look::child(w, id), core::ptr::null(), 1);
    }
}
/// The app mode a theme pair follows now.
fn dark_mode() -> bool {
    crate::theme::system_dark()
}

/// Create the editors' controls, hidden.
pub(crate) fn create(w: HWND, look: &Look) {
    let edit = WS_TABSTOP | ES_AUTOHSCROLL as u32;
    let search = crate::native::field(w, look.body, "EDIT", edit, SEARCH, false);
    let cue = wide("Search themes");
    // SAFETY: EM_SETCUEBANNER copies the cue synchronously.
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SendMessageW(
            search,
            0x1501,
            1,
            cue.as_ptr() as isize,
        );
    }
    let combo = WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32;
    crate::native::field(w, look.body, "COMBOBOX", combo, FILTER, false);
    crate::native::fit_combo(w, FILTER, look.y(14));
    for label in ["All themes", "Dark themes", "Light themes"] {
        send(w, FILTER, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
    }
    send(w, FILTER, CB_SETCURSEL, 0, 0);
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
    send(w, LIST, 0x01a0, 0, row_height(look) as isize); // LB_SETITEMHEIGHT
    // SS_OWNERDRAW: the preview and the palette grid (SS_NOTIFY for clicks).
    look::control(w, look.body, "STATIC", "", 13, 0, PREVIEW);
    look::control(w, look.body, "STATIC", "", 0x0d | 0x100, 0, GRID);
    let check = WS_TABSTOP | BS_AUTOCHECKBOX as u32;
    let pair = "Use &different themes for light and dark";
    look::control(w, look.body, "BUTTON", pair, check, 0, PAIR);
    // BS_OWNERDRAW: each side of the pair shows its theme.
    look::control(
        w,
        look.body,
        "BUTTON",
        "&Light",
        WS_TABSTOP | 0x0b,
        0,
        LIGHT,
    );
    look::control(w, look.body, "BUTTON", "Dar&k", WS_TABSTOP | 0x0b, 0, DARK);
    look::control(w, look.body, "STATIC", "", 0x80, 0, INFO);
    look::control(
        w,
        look.body,
        "BUTTON",
        "Reset &colour",
        WS_TABSTOP,
        0,
        RESET,
    );
    for id in THEME.iter().chain(&PALETTE) {
        show(w, *id, false);
    }
}

/// A theme row: two rows of swatches and the name, with padding, and a
/// gap to the next row.
pub(crate) fn row_height(look: &Look) -> i32 {
    let swatches = 2 * swatch_size();
    swatches.max(look.unit.1) + 2 * look::space(look::GAP) + look::space(look::TIGHT)
}
fn swatch_size() -> i32 {
    crate::app_ui::px(7)
}

/// Show the theme editor for `value`.
pub(crate) fn load_theme(w: HWND, picker: &mut Picker, context: &Context<'_>) {
    picker.catalog.load(context.folder);
    picker.choice = Choice::parse(context.theme);
    picker.dark_side = dark_mode();
    let pair = matches!(picker.choice, Choice::Pair { .. });
    send(w, PAIR, BM_SETCHECK, usize::from(pair), 0);
    show(w, LIGHT, pair);
    show(w, DARK, pair);
    extras(picker);
    fill(w, picker);
}
/// Rows for the themes the value names that the catalog does not list.
fn extras(picker: &mut Picker) {
    picker.extra.clear();
    for dark in [false, true] {
        if let Some(name) = picker.choice.name(dark)
            && picker.catalog.find(name).is_none()
            && !picker.extra.iter().any(|e| e.name == name)
        {
            let row = picker.catalog.row(name);
            picker.extra.push(row);
        }
    }
}
/// The name the list edits now: the pair's side, else the one theme.
fn current(picker: &Picker) -> Option<&str> {
    let dark = if matches!(picker.choice, Choice::Pair { .. }) {
        picker.dark_side
    } else {
        dark_mode()
    };
    picker.choice.name(dark)
}
fn filter_of(w: HWND) -> Filter {
    match send(w, FILTER, CB_GETCURSEL, 0, 0) {
        1 => Filter::Dark,
        2 => Filter::Light,
        _ => Filter::All,
    }
}
/// Refill the list from the search and the filter; select the current one.
fn fill(w: HWND, picker: &mut Picker) {
    let search = look::text_of(w, SEARCH);
    let filter = filter_of(w);
    picker.rows.clear();
    let none = none_row();
    if none.shows(filter, &search) || search.trim().eq_ignore_ascii_case("none") {
        picker.rows.push(Row::None);
    }
    for (index, entry) in picker.extra.iter().enumerate() {
        if entry.shows(filter, &search) {
            picker.rows.push(Row::Extra(index));
        }
    }
    for (index, entry) in picker.catalog.entries().iter().enumerate() {
        if entry.shows(filter, &search) {
            picker.rows.push(Row::Theme(index));
        }
    }
    let list = look::child(w, LIST);
    // SAFETY: Redraw is suspended around synchronous edits of the live list.
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageW, WM_SETREDRAW};
        SendMessageW(list, WM_SETREDRAW, 0, 0);
        SendMessageW(list, LB_RESETCONTENT, 0, 0);
        for (index, row) in picker.rows.iter().enumerate() {
            let name = entry_of(picker, *row).name;
            let at = SendMessageW(list, LB_ADDSTRING, 0, wide(&name).as_ptr() as isize);
            SendMessageW(list, LB_SETITEMDATA, at as usize, index as isize);
        }
        SendMessageW(list, WM_SETREDRAW, 1, 0);
    }
    select_current(w, picker);
}
/// The entry a row draws.
fn entry_of(picker: &Picker, row: Row) -> Entry {
    match row {
        Row::None => none_row(),
        Row::Extra(index) => picker.extra.get(index).cloned().unwrap_or_else(none_row),
        Row::Theme(index) => picker
            .catalog
            .entries()
            .get(index)
            .cloned()
            .unwrap_or_else(none_row),
    }
}
/// The row of `name` (None: the "None" row), if shown.
fn row_of(picker: &Picker, name: Option<&str>) -> Option<usize> {
    picker.rows.iter().position(|row| match (row, name) {
        (Row::None, None) => true,
        (Row::Extra(i), Some(name)) => picker.extra.get(*i).is_some_and(|e| e.name == name),
        (Row::Theme(i), Some(name)) => picker
            .catalog
            .entries()
            .get(*i)
            .is_some_and(|e| v7_core::profiles::same(&e.name, name)),
        _ => false,
    })
}
fn select_current(w: HWND, picker: &Picker) {
    let row = if matches!(picker.choice, Choice::Invalid(_)) {
        None
    } else {
        row_of(picker, current(picker))
    };
    send(w, LIST, LB_SETCURSEL, row.unwrap_or(usize::MAX), 0);
    for id in [PREVIEW, LIGHT, DARK] {
        invalidate(w, id);
    }
}

/// Show the palette editor: the theme's colours under the configuration's.
pub(crate) fn load_palette(w: HWND, picker: &mut Picker, context: &Context<'_>, lines: &str) {
    picker.catalog.load(context.folder);
    picker.choice = Choice::parse(context.theme);
    picker.lines = String::from(lines);
    picker.selected = None;
    recompute(picker, &context.colors);
    info(w, picker);
}
fn recompute(picker: &mut Picker, colors: &[(String, String)]) {
    let theme = picker
        .choice
        .name(dark_mode())
        .map(|name| picker.catalog.lines(name))
        .unwrap_or_default();
    let mut config: Vec<(String, String)> = colors.to_vec();
    config.extend(
        picker
            .lines
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| (String::from("palette"), String::from(l))),
    );
    let (effective, origins) = v7_core::theme_picker::effective(&theme, &config);
    picker.colors = Some(effective);
    picker.origins = origins.to_vec();
}
/// The line under the grid: the selected colour and where it comes from.
fn info(w: HWND, picker: &Picker) {
    let text = match (picker.selected, &picker.colors) {
        (Some(index), Some(colors)) => {
            let [r, g, b] = colors.palette.get(index).copied().unwrap_or_default();
            let name = NAMES.get(index).copied().unwrap_or(if index < 232 {
                "colour cube"
            } else {
                "grey ramp"
            });
            let from = match picker.origins.get(index) {
                Some(Origin::Config) => "set in your configuration",
                Some(Origin::Theme) => "from the theme",
                _ => "Ghostty's default",
            };
            format!("Colour {index}, {name}: #{r:02x}{g:02x}{b:02x}, {from}.")
        }
        _ => String::from(
            "Click a colour to change it. Marked colours are set in your configuration.",
        ),
    };
    look::set_text(w, INFO, &text);
    let changed = picker
        .selected
        .is_some_and(|i| picker.origins.get(i) == Some(&Origin::Config));
    // SAFETY: Enabling a live child on this thread.
    unsafe {
        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
            look::child(w, RESET),
            i32::from(changed),
        );
    }
    invalidate(w, GRID);
}

/// The value the editors hold now.
pub(crate) fn theme_value(picker: &Picker) -> String {
    picker.choice.value()
}
pub(crate) fn palette_value(picker: &Picker) -> String {
    picker.lines.clone()
}

/// What a command did: a new value to stage, the layout changed, or only
/// the editor's own state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Value,
    Layout,
    None,
    /// Pick a new colour for palette entry `index`, starting at its colour
    /// (Windows' modal picker, run once the model is not borrowed); the
    /// choice comes back through `colour_chosen`.
    Pick(usize, Option<[u8; 3]>),
}
/// `WM_COMMAND` from an editor control; None when it is not one.
pub(crate) fn command(
    w: HWND,
    picker: &mut Picker,
    colors: &[(String, String)],
    id: i32,
    code: u32,
) -> Option<Outcome> {
    const EN_CHANGE: u32 = 0x0300;
    const BN_CLICKED: u32 = 0;
    const LBN_SELCHANGE: u32 = 1;
    const CBN_SELCHANGE: u32 = 1;
    const STN_CLICKED: u32 = 0;
    Some(match (id, code) {
        (SEARCH, EN_CHANGE) | (FILTER, CBN_SELCHANGE) => {
            fill(w, picker);
            Outcome::None
        }
        (LIST, LBN_SELCHANGE) => {
            let Some(row) = usize::try_from(send(w, LIST, LB_GETCURSEL, 0, 0))
                .ok()
                .and_then(|i| picker.rows.get(i).copied())
            else {
                return Some(Outcome::None);
            };
            let name = match row {
                Row::None => None,
                row => Some(entry_of(picker, row).name),
            };
            let pair = matches!(picker.choice, Choice::Pair { .. }).then_some(picker.dark_side);
            picker.choice = picker.choice.pick(name.as_deref(), pair);
            for id in [PREVIEW, LIGHT, DARK] {
                invalidate(w, id);
            }
            Outcome::Value
        }
        (PAIR, BN_CLICKED) => {
            let pair = send(w, PAIR, BM_GETCHECK, 0, 0) == 1;
            picker.choice = picker.choice.split(pair, dark_mode());
            picker.dark_side = dark_mode();
            show(w, LIGHT, pair);
            show(w, DARK, pair);
            select_current(w, picker);
            Outcome::Layout
        }
        (LIGHT | DARK, BN_CLICKED) => {
            picker.dark_side = id == DARK;
            select_current(w, picker);
            Outcome::None
        }
        (GRID, STN_CLICKED) => grid_click(w, picker),
        (RESET, BN_CLICKED) => {
            let Some(index) = picker.selected else {
                return Some(Outcome::None);
            };
            picker.lines = v7_core::theme_picker::set_palette(&picker.lines, index, None);
            recompute(picker, colors);
            info(w, picker);
            Outcome::Value
        }
        _ => return None,
    })
}
/// A click on the grid: select the colour under the pointer and ask for
/// a new one for it.
fn grid_click(w: HWND, picker: &mut Picker) -> Outcome {
    let grid = look::child(w, GRID);
    let mut client = RECT::default();
    // SAFETY: Queries of the live grid and the message's pointer position.
    let point = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(grid, &raw mut client);
        let position = windows_sys::Win32::UI::WindowsAndMessaging::GetMessagePos();
        let mut point = windows_sys::Win32::Foundation::POINT {
            x: i32::from(position as i16),
            y: i32::from((position >> 16) as i16),
        };
        windows_sys::Win32::Graphics::Gdi::ScreenToClient(grid, &raw mut point);
        point
    };
    let Some(index) = cells(&client).iter().position(|cell| {
        point.x >= cell.left && point.x < cell.right && point.y >= cell.top && point.y < cell.bottom
    }) else {
        return Outcome::None;
    };
    picker.selected = Some(index);
    info(w, picker);
    let start = picker
        .colors
        .as_ref()
        .and_then(|c| c.palette.get(index).copied());
    Outcome::Pick(index, start)
}
/// Colour `rgb` picked for palette entry `index` (`Outcome::Pick`).
pub(crate) fn colour_chosen(
    w: HWND,
    picker: &mut Picker,
    colors: &[(String, String)],
    index: usize,
    rgb: [u8; 3],
) {
    picker.lines = v7_core::theme_picker::set_palette(&picker.lines, index, Some(rgb));
    recompute(picker, colors);
    info(w, picker);
}

/// Place the theme editor in `[left, top, width, bottom]`; returns the y
/// below it.
pub(crate) fn layout_theme(
    look: &Look,
    pair: bool,
    [left, top, width, bottom]: [i32; 4],
    positions: &mut Vec<(i32, [i32; 4])>,
) -> i32 {
    let field = look.y(14);
    let gap = look::space(look::GAP);
    let tight = look::space(look::TIGHT);
    let filter = ["All themes", "Dark themes", "Light themes"]
        .iter()
        .map(|l| Look::width(look.body, l))
        .max()
        .unwrap_or(0)
        + look::space(look::GAP) * 2
        + crate::app_ui::px(16);
    let mut y = top;
    positions.push((SEARCH, [left, y, width - filter - gap, field]));
    positions.push((
        FILTER,
        [left + width - filter, y, filter, field + look.unit.1 * 6],
    ));
    y += field + gap;
    let check = look.unit.1 + tight;
    let preview = preview_height(look);
    let sides = if pair { field * 2 + tight } else { 0 };
    let below = gap + preview + gap + check + if pair { tight + sides } else { 0 };
    let list = (bottom - y - below).max(row_height(look) * 2);
    positions.push((LIST, [left, y, width, list]));
    y += list + gap;
    positions.push((PREVIEW, [left, y, width, preview]));
    y += preview + gap;
    positions.push((PAIR, [left, y, width, check]));
    y += check;
    if pair {
        y += tight;
        let half = (width - gap) / 2;
        positions.push((LIGHT, [left, y, half, sides]));
        positions.push((DARK, [left + width - half, y, half, sides]));
        y += sides;
    }
    y
}
fn preview_height(look: &Look) -> i32 {
    mono_line(look) * SAMPLE_LINES + 2 * look::space(look::GAP)
}
fn mono_line(look: &Look) -> i32 {
    Look::extent(look.mono, "Ag").1.max(look.unit.1)
}
/// Place the palette editor; returns the y below it.
pub(crate) fn layout_palette(
    look: &Look,
    [left, top, width, _]: [i32; 4],
    positions: &mut Vec<(i32, [i32; 4])>,
) -> i32 {
    let field = look.y(14);
    let gap = look::space(look::GAP);
    let height = grid_height(width);
    positions.push((GRID, [left, top, width, height]));
    let mut y = top + height + gap;
    positions.push((INFO, [left, y, width, look.unit.1 * 2]));
    y += look.unit.1 * 2 + gap;
    let reset = Look::width(look.body, "Reset colour") + look.x(16);
    positions.push((RESET, [left, y, reset.max(look.x(50)), field]));
    y + field
}

/// The 16 colours as two rows of eight large swatches, then the other 240
/// as a compact grid of 24 columns.
const COLUMNS: i32 = 24;
fn base_size(width: i32) -> (i32, i32) {
    let gap = look::space(look::TIGHT);
    let cell = (width - 7 * gap) / 8;
    (
        cell,
        (cell * 3 / 5).clamp(crate::app_ui::px(18), crate::app_ui::px(32)),
    )
}
fn grid_height(width: i32) -> i32 {
    let gap = look::space(look::TIGHT);
    let (_, base) = base_size(width);
    let small = (width + 1) / COLUMNS;
    2 * base + gap + look::space(look::GUTTER) + 10 * small
}
/// The 256 cells of a grid `client`.
fn cells(client: &RECT) -> Vec<RECT> {
    let width = client.right - client.left;
    let gap = look::space(look::TIGHT);
    let (cell, base) = base_size(width);
    let mut out = Vec::with_capacity(256);
    for index in 0..16 {
        let (row, column) = (index / 8, index % 8);
        let left = client.left + column * (cell + gap);
        let top = client.top + row * (base + gap);
        out.push(RECT {
            left,
            top,
            right: left + cell,
            bottom: top + base,
        });
    }
    let small = (width + 1) / COLUMNS;
    let start = client.top + 2 * base + gap + look::space(look::GUTTER);
    for index in 0..240 {
        let (row, column) = (index / COLUMNS, index % COLUMNS);
        let left = client.left + column * small;
        let top = start + row * small;
        out.push(RECT {
            left,
            top,
            right: left + small - 1,
            bottom: top + small - 1,
        });
    }
    out
}

/// `WM_DRAWITEM` for an editor control; false when it is not one.
pub(crate) fn draw(picker: &Picker, look: &Look, item: &DRAWITEMSTRUCT) -> bool {
    match item.CtlID as i32 {
        LIST => list_row(picker, look, item),
        PREVIEW => preview(picker, look, item),
        LIGHT | DARK => side(picker, look, item),
        GRID => grid(picker, look, item),
        _ => return false,
    }
    true
}
fn list_row(picker: &Picker, look: &Look, item: &DRAWITEMSTRUCT) {
    if item.itemID == u32::MAX {
        return;
    }
    let Some(row) = picker.rows.get(item.itemData).copied() else {
        return;
    };
    let p = crate::theme::palette();
    let back = if crate::native::on() {
        look::sys(windows_sys::Win32::Graphics::Gdi::COLOR_WINDOW)
    } else {
        p.well
    };
    look::fill(item.hDC, &item.rcItem, back);
    let selected = item.itemState & ODS_SELECTED != 0;
    let focused = item.itemState & ODS_FOCUS != 0;
    let hot = crate::native::hot(item.hwndItem) == Some(item.itemID);
    let inset = crate::native::row_inset();
    let half = look::space(look::TIGHT) / 2;
    let chip = RECT {
        left: item.rcItem.left + inset,
        top: item.rcItem.top + half,
        right: item.rcItem.right - inset,
        bottom: item.rcItem.bottom - half,
    };
    let edge = match (selected, focused, hot) {
        (true, true, _) => Edge::Focus,
        (true, false, _) => Edge::Selected,
        (false, _, true) => Edge::Hot,
        _ => Edge::Plain,
    };
    let entry = entry_of(picker, row);
    chip_draw(look, item.hDC, &chip, &entry, back, edge, row == Row::None);
}
/// How a theme chip's edge shows its state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    Plain,
    Hot,
    Selected,
    Focus,
}
/// A theme drawn as Windows Terminal draws a scheme: its background, its
/// 16 colours as two rows of swatches, and its name in its foreground.
pub(crate) fn chip_draw(
    look: &Look,
    dc: HDC,
    chip: &RECT,
    entry: &Entry,
    under: COLORREF,
    edge: Edge,
    none: bool,
) {
    let p = crate::theme::palette();
    let back = look::rgb(entry.background);
    let fore = look::rgb(entry.foreground);
    let (border, stroke) = match edge {
        Edge::Focus => (p.accent, 2.0),
        Edge::Selected => (look::blend(p.accent, p.muted, 50), 2.0),
        Edge::Hot => (p.thumb_hot, 1.0),
        Edge::Plain => (look::blend(fore, back, 18), 1.0),
    };
    let radius = if crate::native::aero_shapes() {
        look::space(look::RADIUS) as f32
    } else {
        0.0
    };
    look::rounded(dc, chip, radius, under, [back; 2], border, stroke);
    let pad = look::space(look::GAP);
    let size = swatch_size();
    let top = i32::midpoint(chip.top, chip.bottom) - size;
    let left = chip.left + pad + 2;
    for (index, color) in entry.palette.iter().enumerate() {
        let (row, column) = ((index / 8) as i32, (index % 8) as i32);
        let cell = RECT {
            left: left + column * size,
            top: top + row * size,
            right: left + (column + 1) * size,
            bottom: top + (row + 1) * size,
        };
        look::fill(dc, &cell, look::rgb(*color));
    }
    let mut text = RECT {
        left: left + 8 * size + pad,
        right: chip.right - pad - 2,
        ..*chip
    };
    let tag = if let Some(error) = &entry.error {
        error.clone()
    } else if entry.user && !none {
        String::from("yours")
    } else {
        String::new()
    };
    if !tag.is_empty() {
        let width = Look::width(look.body, &tag);
        let right = RECT {
            left: text.right - width,
            ..text
        };
        look::text(
            dc,
            look.body,
            look::blend(fore, back, 60),
            &right,
            &tag,
            look::LINE,
        );
        text.right -= width + pad;
    }
    let font = if none { look.body } else { look.mono };
    look::text(dc, font, fore, &text, &entry.name, look::LINE);
}
/// Lines the preview shows.
const SAMPLE_LINES: i32 = 6;
/// A prompt, a `git diff` that changes the theme, and the cursor, in the
/// theme's colours (palette indices as programs use them).
fn preview(picker: &Picker, look: &Look, item: &DRAWITEMSTRUCT) {
    let p = crate::theme::palette();
    let entry = match current(picker) {
        None => none_row(),
        Some(name) => picker
            .extra
            .iter()
            .find(|e| e.name == name)
            .cloned()
            .unwrap_or_else(|| picker.catalog.row(name)),
    };
    let under = if crate::native::on() {
        look::sys(windows_sys::Win32::Graphics::Gdi::COLOR_WINDOW)
    } else {
        p.window
    };
    let back = look::rgb(entry.background);
    let radius = if crate::native::aero_shapes() {
        look::space(look::RADIUS) as f32
    } else {
        0.0
    };
    let border = look::blend(look::rgb(entry.foreground), back, 18);
    look::rounded(
        item.hDC,
        &item.rcItem,
        radius,
        under,
        [back; 2],
        border,
        1.0,
    );
    let name = if current(picker).is_none() {
        "Ghostty"
    } else {
        entry.name.as_str()
    };
    let lines = sample(&entry, name);
    let pad = look::space(look::GAP);
    let line = mono_line(look);
    let mut y = item.rcItem.top + pad;
    let mut cursor = (0, 0);
    for spans in &lines {
        let mut x = item.rcItem.left + pad;
        for (text, ink) in spans {
            let rect = RECT {
                left: x,
                top: y,
                right: item.rcItem.right - pad,
                bottom: y + line,
            };
            look::text(item.hDC, look.mono, *ink, &rect, text, look::LINE);
            x += Look::width(look.mono, text);
        }
        cursor = (x, y);
        y += line;
    }
    // The cursor: a block in the theme's cursor colour after the last line.
    let block = RECT {
        left: cursor.0,
        top: cursor.1,
        right: cursor.0 + Look::width(look.mono, "M"),
        bottom: cursor.1 + line,
    };
    if block.right < item.rcItem.right - pad {
        look::fill(item.hDC, &block, look::rgb(entry.cursor));
    }
}
/// The preview's lines: a prompt, a `git diff` that changes the theme, and
/// a command, each span in the colour programs use for it.
fn sample(entry: &Entry, name: &str) -> [Vec<(String, COLORREF)>; 6] {
    let c = |index: usize| {
        look::rgb(
            entry
                .palette
                .get(index)
                .copied()
                .unwrap_or(entry.foreground),
        )
    };
    let fore = look::rgb(entry.foreground);
    let span = |text: &str, ink: COLORREF| (String::from(text), ink);
    [
        alloc::vec![
            span("C:\\> ", fore),
            span("git diff", c(3)),
            span(" -w", c(8))
        ],
        alloc::vec![span("diff --git a/config b/config", fore)],
        alloc::vec![span("@@ -1 +1 @@", c(6))],
        alloc::vec![span("-theme = Campbell", c(1))],
        alloc::vec![(format!("+theme = {name}"), c(2))],
        alloc::vec![
            span("C:\\> ", fore),
            span("voyager7", c(3)),
            span(" +list-themes", c(4)),
        ],
    ]
}
/// One side of a light/dark pair: its label and its theme.
fn side(picker: &Picker, look: &Look, item: &DRAWITEMSTRUCT) {
    let p = crate::theme::palette();
    let dark = item.CtlID as i32 == DARK;
    let under = if crate::native::on() {
        look::sys(windows_sys::Win32::Graphics::Gdi::COLOR_WINDOW)
    } else {
        p.window
    };
    look::fill(item.hDC, &item.rcItem, under);
    let label = if dark { "Dark mode" } else { "Light mode" };
    let line = look.unit.1;
    let caption = RECT {
        bottom: item.rcItem.top + line,
        ..item.rcItem
    };
    let ink = if picker.dark_side == dark {
        crate::theme::palette().text
    } else {
        p.muted
    };
    look::text(item.hDC, look.body, ink, &caption, label, look::LINE);
    let chip = RECT {
        top: item.rcItem.top + line + look::space(look::TIGHT),
        ..item.rcItem
    };
    let entry = picker.choice.name(dark).map_or_else(none_row, |name| {
        picker
            .extra
            .iter()
            .find(|e| e.name == name)
            .cloned()
            .unwrap_or_else(|| picker.catalog.row(name))
    });
    let edge = if picker.dark_side == dark {
        if item.itemState & ODS_FOCUS != 0 {
            Edge::Focus
        } else {
            Edge::Selected
        }
    } else {
        Edge::Plain
    };
    chip_draw(
        look,
        item.hDC,
        &chip,
        &entry,
        under,
        edge,
        picker.choice.name(dark).is_none(),
    );
}
fn grid(picker: &Picker, look: &Look, item: &DRAWITEMSTRUCT) {
    let p = crate::theme::palette();
    let under = if crate::native::on() {
        look::sys(windows_sys::Win32::Graphics::Gdi::COLOR_WINDOW)
    } else {
        p.window
    };
    look::fill(item.hDC, &item.rcItem, under);
    let Some(colors) = &picker.colors else {
        return;
    };
    for (index, cell) in cells(&item.rcItem).iter().enumerate() {
        let color = colors.palette.get(index).copied().unwrap_or_default();
        look::swatch(item.hDC, cell, color);
        let ink = contrast(color);
        if index < 16 {
            let number = format!("{index}");
            let format = look::LINE | windows_sys::Win32::Graphics::Gdi::DT_CENTER;
            look::text(item.hDC, look.body, ink, cell, &number, format);
        }
        if picker.origins.get(index) == Some(&Origin::Config) {
            // A corner mark on the colours the configuration sets.
            let size = if index < 16 {
                look::space(look::GAP)
            } else {
                crate::app_ui::px(4)
            };
            let mark = RECT {
                left: cell.right - size - 1,
                top: cell.top + 1,
                right: cell.right - 1,
                bottom: cell.top + size + 1,
            };
            look::fill(item.hDC, &mark, ink);
        }
        if picker.selected == Some(index) {
            let ring = RECT {
                left: cell.left - 2,
                top: cell.top - 2,
                right: cell.right + 2,
                bottom: cell.bottom + 2,
            };
            frame_ring(item.hDC, &ring, p.accent);
        }
    }
}
/// Black or white, whichever reads on `color`.
fn contrast(color: Rgb) -> COLORREF {
    if v7_core::themes::dark_background(color) {
        0x00ff_ffff
    } else {
        0
    }
}
/// A two-pixel ring inside `rect`.
fn frame_ring(dc: HDC, rect: &RECT, color: COLORREF) {
    for (left, top, right, bottom) in [
        (rect.left, rect.top, rect.right, rect.top + 2),
        (rect.left, rect.bottom - 2, rect.right, rect.bottom),
        (rect.left, rect.top, rect.left + 2, rect.bottom),
        (rect.right - 2, rect.top, rect.right, rect.bottom),
    ] {
        look::fill(
            dc,
            &RECT {
                left,
                top,
                right,
                bottom,
            },
            color,
        );
    }
}
