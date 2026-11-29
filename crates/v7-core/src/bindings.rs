//! Bounded local Ghostty keybind actions. Unsupported syntax is diagnosed.
extern crate alloc;
use crate::input::{Event, Key};
use crate::manual_title::TitleTarget;
use crate::split_tree::{Direction, Goto};
use alloc::{format, string::String, vec::Vec};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    AppMenu,
    /// Keyboard focus on the ☰ button, as a menu bar takes it. Alt alone does
    /// this; F10 stays a terminal key unless bound (`keybind = f10=v7_focus_app_menu`).
    AppMenuFocus,
    Palette,
    About,
    Settings,
    Reload,
    Open,
    Inspector,
    /// `copy_to_clipboard` and `copy_to_clipboard:mixed`, Ghostty's default:
    /// plain text with HTML and RTF alongside.
    Copy,
    /// `copy_to_clipboard:plain`, `:vt` or `:html`.
    CopyAs(CopyFormat),
    /// `v7_toggle_mark_mode`: select from the keyboard, starting at the
    /// cursor (Windows Terminal's mark mode, Ctrl+Shift+M by default).
    MarkMode,
    /// A key while in mark mode ([`crate::mark_mode::key`]); not a binding
    /// action, so it is not in [`Self::ALL`] and does not parse.
    Mark(crate::mark_mode::Mark),
    Paste,
    Ignore,
    CloseIndex(u16),
    NewWindow,
    CloseWindow,
    Quit,
    NewTab,
    CloseTab,
    CloseSurface,
    NextTab,
    PreviousTab,
    LastTab,
    GotoTab(u16),
    MoveTab(i16),
    ClearScreen,
    Reset,
    /// `increase_font_size:N`, in hundredths of a point.
    IncreaseFontSize(u32),
    /// `decrease_font_size:N`, in hundredths of a point.
    DecreaseFontSize(u32),
    ResetFontSize,
    /// `set_font_size:N`, in hundredths of a point.
    SetFontSize(u32),
    SelectAll,
    ScrollToTop,
    ScrollToBottom,
    ScrollPageUp,
    ScrollPageDown,
    /// `scroll_page_lines:N`; negative scrolls up.
    ScrollPageLines(i16),
    /// `scroll_page_fractional:N`, in hundredths of a page; negative scrolls up.
    ScrollPageFractional(i32),
    /// `scroll_to_row:N`, the absolute row with 0 the first scrollback row.
    ScrollToRow(u32),
    ScrollToSelection,
    /// `jump_to_prompt:N`; negative jumps back.
    JumpToPrompt(i16),
    CopyTitle,
    /// `text:`, `csi:` or `esc:`; the bytes live in [`Bindings::text`].
    Text(u16),
    CloseOtherTabs,
    CloseTabsRight,
    CloseAllWindows,
    InspectorShow,
    InspectorHide,
    ToggleMaximize,
    ToggleFullscreen,
    ToggleFloatOnTop,
    ToggleMouseReporting,
    /// `toggle_quick_terminal`: show or hide the quick terminal (ADR 0018).
    ToggleQuickTerminal,
    /// `goto_window:next` (true) or `goto_window:previous`.
    GotoWindow(bool),
    /// `write_screen_file`, `write_scrollback_file`, `write_selection_file`.
    WriteFile(WriteFile),
    /// `prompt_surface_title`, `prompt_tab_title`, `prompt_window_title`.
    PromptTitle(TitleTarget),
    /// `set_surface_title:`, `set_tab_title:`, `set_window_title:`; the title
    /// lives in [`Bindings::title`].
    SetTitle(TitleTarget, u16),
    /// `adjust_selection:DIRECTION`: move the selection's end, as with
    /// Shift+arrows in an editor. Does nothing without a selection.
    AdjustSelection(Adjust),
    /// `copy_url_to_clipboard`: the URL or OSC 8 hyperlink under the mouse.
    CopyUrl,
    /// `move_tab_to_new_window`: the active tab, its terminal and program
    /// kept running, into a new window. Does nothing with one tab.
    MoveTabToNewWindow,
    /// Ghostty's `start_search`: open the find bar without a needle.
    StartSearch,
    /// `end_search`: end the search and close the find bar.
    EndSearch,
    /// `search_selection`: search for the selected text.
    SearchSelection,
    /// `navigate_search:next` (true, toward older output) or `:previous`.
    NavigateSearch(bool),
    /// `search:TEXT`; the text lives in [`Bindings::search_text`].
    Search(u16),
    /// `new_split:right|down|left|up`; None is `auto`, Ghostty's default.
    NewSplit(Option<Direction>),
    /// `goto_split:previous|next|up|down|left|right`.
    GotoSplit(Goto),
    ToggleSplitZoom,
    /// `resize_split:direction,pixels`.
    ResizeSplit(Direction, u16),
    EqualizeSplits,
    /// The context menu's "Notify on Next Command Finish" toggle (GTK's
    /// `surface.notify-on-next-command-finish`). Ghostty has no keybind
    /// action for it, so it is not in [`Self::ALL`] and does not parse.
    NotifyOnNextCommandFinish,
    /// `v7_new_tab_profile:N`: a new tab with the Nth visible profile
    /// (ADR 0013), counting from 1.
    NewTabProfile(u16),
    /// `v7_new_split_profile:N`: a split, in Ghostty's `auto` direction.
    NewSplitProfile(u16),
    /// `v7_new_window_profile:N`: a new window.
    NewWindowProfile(u16),
    /// `v7_open_profile_menu`: the ▾ new-tab dropdown (Windows Terminal's
    /// `openNewTabDropdown`), Ctrl+Shift+Space by default.
    ProfileMenu,
    /// `v7_copy_version_info`: copy `voyager7 +version --full`'s report,
    /// for bug reports. Unbound by default; in the Command Palette.
    CopyVersionInfo,
    /// Ghostty's `undo`: bring back the tab or window closed last, within
    /// `undo-timeout`, its programs still running.
    Undo,
}
/// Ghostty's `copy_to_clipboard` formats other than `mixed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyFormat {
    /// Plain text only.
    Plain,
    /// Plain text with the styles as escape sequences.
    Vt,
    /// HTML (`CF_HTML`) only.
    Html,
}
impl Action {
    /// A copy action's format: None for `mixed`.
    #[must_use]
    pub fn copy_format(self) -> Option<CopyFormat> {
        match self {
            Self::CopyAs(format) => Some(format),
            _ => None,
        }
    }
}
impl CopyFormat {
    /// `copy_to_clipboard:VALUE`: `mixed` is plain [`Action::Copy`].
    fn parse(value: &str) -> Option<Action> {
        Some(match value {
            "mixed" => Action::Copy,
            "plain" => Action::CopyAs(Self::Plain),
            "vt" => Action::CopyAs(Self::Vt),
            "html" => Action::CopyAs(Self::Html),
            _ => return None,
        })
    }
}
/// Ghostty's `adjust_selection` directions (`Binding.zig` `AdjustSelection`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adjust {
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Home,
    End,
    BeginningOfLine,
    EndOfLine,
}
impl Adjust {
    pub const ALL: [Self; 10] = [
        Self::Left,
        Self::Right,
        Self::Up,
        Self::Down,
        Self::PageUp,
        Self::PageDown,
        Self::Home,
        Self::End,
        Self::BeginningOfLine,
        Self::EndOfLine,
    ];
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Up => "up",
            Self::Down => "down",
            Self::PageUp => "page_up",
            Self::PageDown => "page_down",
            Self::Home => "home",
            Self::End => "end",
            Self::BeginningOfLine => "beginning_of_line",
            Self::EndOfLine => "end_of_line",
        }
    }
    fn parse(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.name() == value)
    }
}
/// What a `write_*_file` action writes, what it does with the path, and the format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WriteFile {
    pub source: WriteSource,
    pub then: WriteThen,
    pub format: WriteFormat,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteSource {
    Screen,
    Scrollback,
    Selection,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteThen {
    Copy,
    Paste,
    Open,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WriteFormat {
    Plain,
    Vt,
    Html,
}
impl WriteFile {
    fn parse(source: WriteSource, value: &str) -> Option<Self> {
        let (then, format) = value.split_once(',').unwrap_or((value, "plain"));
        Some(Self {
            source,
            then: match then {
                "copy" => WriteThen::Copy,
                "paste" => WriteThen::Paste,
                "open" => WriteThen::Open,
                _ => return None,
            },
            format: match format {
                "plain" => WriteFormat::Plain,
                "vt" => WriteFormat::Vt,
                "html" => WriteFormat::Html,
                _ => return None,
            },
        })
    }
    fn name(self) -> &'static str {
        match self.source {
            WriteSource::Screen => "write_screen_file",
            WriteSource::Scrollback => "write_scrollback_file",
            WriteSource::Selection => "write_selection_file",
        }
    }
    fn label(self) -> String {
        let then = match self.then {
            WriteThen::Copy => "copy",
            WriteThen::Paste => "paste",
            WriteThen::Open => "open",
        };
        let format = match self.format {
            WriteFormat::Plain => "plain",
            WriteFormat::Vt => "vt",
            WriteFormat::Html => "html",
        };
        format!("{}:{then},{format}", self.name())
    }
}
/// Font size bounds in points. The configuration accepts 1..=128, and a
/// run-time change stays inside what a configuration could set.
pub const FONT_SIZE_MIN: f32 = 1.0;
pub const FONT_SIZE_MAX: f32 = 128.0;
/// Ghostty parses these parameters as floats; Voyager7 keeps hundredths so
/// actions stay `Copy + Eq`. Negative steps are no-ops, as Ghostty clamps them.
fn hundredths(value: &str) -> Option<u32> {
    let value: f32 = value.parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    Some((value.clamp(0.0, 25_500.0) * 100.0 + 0.5) as u32)
}
fn signed_hundredths(value: &str) -> Option<i32> {
    let value: f32 = value.parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    let scaled = value.clamp(-10_000.0, 10_000.0) * 100.0;
    #[allow(clippy::cast_possible_truncation)]
    Some(if scaled < 0.0 {
        (scaled - 0.5) as i32
    } else {
        (scaled + 0.5) as i32
    })
}
fn decimal(value: i64) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let value = value.unsigned_abs();
    let (whole, fraction) = (value / 100, value % 100);
    match fraction {
        0 => format!("{sign}{whole}"),
        f if f % 10 == 0 => format!("{sign}{whole}.{}", f / 10),
        f => format!("{sign}{whole}.{f:02}"),
    }
}
/// The bytes of a `text:`, `csi:` or `esc:` action, or None if the payload
/// is not a valid Zig string literal body (`text:`) or is too long.
#[must_use]
pub fn text_bytes(action: &str) -> Option<Vec<u8>> {
    let (name, payload) = action.split_once(':')?;
    // Ghostty sends csi:/esc: payloads verbatim after the introducer, from a
    // 128-byte buffer; text: payloads are Zig string literal bodies.
    let introducer: &[u8] = match name {
        "csi" => b"\x1b[",
        "esc" => b"\x1b",
        "text" => return zig_string(payload),
        _ => return None,
    };
    let mut bytes = Vec::with_capacity(introducer.len() + payload.len());
    bytes.extend_from_slice(introducer);
    bytes.extend_from_slice(payload.as_bytes());
    (bytes.len() <= 128).then_some(bytes)
}
/// Zig string literal escapes, as Ghostty's `text:` action parses them:
/// `\n \r \t \\ \' \" \xNN \u{N}`; `\xNN` is one byte and `\u{N}` is UTF-8.
fn zig_string(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b != b'\\' {
            out.push(b);
            i += 1;
            continue;
        }
        let kind = *bytes.get(i + 1)?;
        i += 2;
        match kind {
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'\\' | b'\'' | b'"' => out.push(kind),
            b'x' => {
                let hex = core::str::from_utf8(bytes.get(i..i + 2)?).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                i += 2;
            }
            b'u' => {
                if bytes.get(i) != Some(&b'{') {
                    return None;
                }
                let end = i + bytes.get(i..)?.iter().position(|&c| c == b'}')?;
                let hex = core::str::from_utf8(bytes.get(i + 1..end)?).ok()?;
                if hex.is_empty() {
                    return None;
                }
                let c = char::from_u32(u32::from_str_radix(hex, 16).ok()?)?;
                let mut buffer = [0; 4];
                out.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
                i = end + 1;
            }
            _ => return None,
        }
    }
    Some(out)
}
pub const DEFAULTS: &[(&str, &str)] = &[
    ("ctrl+shift+p", "toggle_command_palette"),
    ("shift+f10", "v7_app_menu"),
    ("ctrl+shift+n", "new_window"),
    ("ctrl+shift+q", "quit"),
    ("ctrl+shift+t", "new_tab"),
    ("ctrl+shift+w", "close_tab"),
    ("ctrl+tab", "next_tab"),
    ("ctrl+shift+tab", "previous_tab"),
    // Ghostty makes these tab bindings `performable:`: with no other tab to
    // go to, the keys reach the terminal. Ctrl+Tab stays a tab key.
    ("performable:ctrl+shift+arrow_left", "previous_tab"),
    ("performable:ctrl+shift+arrow_right", "next_tab"),
    ("performable:ctrl+page_up", "previous_tab"),
    ("performable:ctrl+page_down", "next_tab"),
    ("performable:ctrl+shift+page_up", "move_tab:-1"),
    ("performable:ctrl+shift+page_down", "move_tab:1"),
    ("performable:alt+1", "goto_tab:1"),
    ("performable:alt+2", "goto_tab:2"),
    ("performable:alt+3", "goto_tab:3"),
    ("performable:alt+4", "goto_tab:4"),
    ("performable:alt+5", "goto_tab:5"),
    ("performable:alt+6", "goto_tab:6"),
    ("performable:alt+7", "goto_tab:7"),
    ("performable:alt+8", "goto_tab:8"),
    ("performable:alt+digit_1", "goto_tab:1"),
    ("performable:alt+digit_2", "goto_tab:2"),
    ("performable:alt+digit_3", "goto_tab:3"),
    ("performable:alt+digit_4", "goto_tab:4"),
    ("performable:alt+digit_5", "goto_tab:5"),
    ("performable:alt+digit_6", "goto_tab:6"),
    ("performable:alt+digit_7", "goto_tab:7"),
    ("performable:alt+digit_8", "goto_tab:8"),
    ("performable:alt+9", "last_tab"),
    // Windows Terminal's profile keys (ADR 0013); Ghostty binds no
    // Ctrl+Shift+digit, and without that profile the key reaches the program.
    ("performable:ctrl+shift+digit_1", "v7_new_tab_profile:1"),
    ("performable:ctrl+shift+digit_2", "v7_new_tab_profile:2"),
    ("performable:ctrl+shift+digit_3", "v7_new_tab_profile:3"),
    ("performable:ctrl+shift+digit_4", "v7_new_tab_profile:4"),
    ("performable:ctrl+shift+digit_5", "v7_new_tab_profile:5"),
    ("performable:ctrl+shift+digit_6", "v7_new_tab_profile:6"),
    ("performable:ctrl+shift+digit_7", "v7_new_tab_profile:7"),
    ("performable:ctrl+shift+digit_8", "v7_new_tab_profile:8"),
    ("performable:ctrl+shift+digit_9", "v7_new_tab_profile:9"),
    // Windows Terminal's openNewTabDropdown key (owner decision 2026-11-29);
    // pinned Ghostty binds nothing to it.
    ("performable:ctrl+shift+space", "v7_open_profile_menu"),
    ("copy", "copy_to_clipboard"),
    ("paste", "paste_from_clipboard"),
    ("ctrl+comma", "v7_open_settings"),
    ("ctrl+shift+comma", "reload_config"),
    ("ctrl+alt+comma", "open_config"),
    ("ctrl+shift+i", "inspector:toggle"),
    ("ctrl+shift+c", "copy_to_clipboard"),
    ("ctrl+insert", "copy_to_clipboard"),
    ("ctrl+shift+v", "paste_from_clipboard"),
    ("shift+insert", "paste_from_clipboard"),
    // Ghostty's Linux and Windows defaults; `ctrl+plus` last so menus show Ctrl++.
    ("ctrl+=", "increase_font_size:1"),
    ("ctrl+plus", "increase_font_size:1"),
    ("ctrl+-", "decrease_font_size:1"),
    ("ctrl+0", "reset_font_size"),
    ("ctrl+shift+a", "select_all"),
    // Windows Terminal's mark mode key; pinned Ghostty binds nothing to it.
    ("ctrl+shift+m", "v7_toggle_mark_mode"),
    ("shift+home", "scroll_to_top"),
    ("shift+end", "scroll_to_bottom"),
    ("shift+page_up", "scroll_page_up"),
    ("shift+page_down", "scroll_page_down"),
    ("ctrl+shift+arrow_up", "jump_to_prompt:-1"),
    ("ctrl+shift+arrow_down", "jump_to_prompt:1"),
    ("ctrl+enter", "toggle_fullscreen"),
    // Ghostty's Linux split defaults (Config.zig), `performable:` where
    // Ghostty's are; Super combinations the Windows shell takes for itself
    // never arrive.
    ("ctrl+shift+o", "new_split:right"),
    ("ctrl+shift+e", "new_split:down"),
    ("performable:ctrl+super+[", "goto_split:previous"),
    ("performable:ctrl+super+]", "goto_split:next"),
    ("performable:ctrl+alt+arrow_up", "goto_split:up"),
    ("performable:ctrl+alt+arrow_down", "goto_split:down"),
    ("performable:ctrl+alt+arrow_left", "goto_split:left"),
    ("performable:ctrl+alt+arrow_right", "goto_split:right"),
    (
        "performable:super+ctrl+shift+arrow_up",
        "resize_split:up,10",
    ),
    (
        "performable:super+ctrl+shift+arrow_down",
        "resize_split:down,10",
    ),
    (
        "performable:super+ctrl+shift+arrow_left",
        "resize_split:left,10",
    ),
    (
        "performable:super+ctrl+shift+arrow_right",
        "resize_split:right,10",
    ),
    // Windows addition: Windows 10 and later take Win+Ctrl+arrows for
    // virtual desktops, so Windows Terminal's Alt+Shift+arrows resize too.
    ("performable:alt+shift+arrow_up", "resize_split:up,10"),
    ("performable:alt+shift+arrow_down", "resize_split:down,10"),
    ("performable:alt+shift+arrow_left", "resize_split:left,10"),
    ("performable:alt+shift+arrow_right", "resize_split:right,10"),
    ("ctrl+shift+enter", "toggle_split_zoom"),
    ("ctrl+shift+j", "write_screen_file:paste"),
    ("ctrl+shift+alt+j", "write_screen_file:open"),
    ("ctrl+shift+super+j", "write_screen_file:copy"),
    // Ghostty extends a selection with Shift+arrows only while there is one;
    // otherwise the keys reach the terminal. Its Shift+Home/End/PgUp/PgDn
    // adjust bindings are replaced by the scrolling ones above.
    ("performable:shift+arrow_left", "adjust_selection:left"),
    ("performable:shift+arrow_right", "adjust_selection:right"),
    ("performable:shift+arrow_up", "adjust_selection:up"),
    ("performable:shift+arrow_down", "adjust_selection:down"),
    // Ghostty's search bindings act only when they can, so Escape reaches
    // the program while no search is open.
    ("performable:ctrl+shift+f", "start_search"),
    ("performable:escape", "end_search"),
];
#[derive(Debug, Clone)]
pub struct Bindings {
    /// Trigger, modifiers, action, the trigger as written (flags included)
    /// and its Ghostty flags.
    table: Vec<(Trigger, u16, Action, String, Flags)>,
    /// `text:`/`csi:`/`esc:` bytes and `set_*_title:` titles, each with the
    /// action as written.
    /// `search:` needles share this table.
    texts: Vec<(Vec<u8>, String)>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trigger {
    Physical(Key),
    Unicode(char),
    CatchAll,
}
/// The Ghostty flags Voyager7 implements on a binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Flags {
    performable: bool,
    /// `global:`: the binding works from any program (ADR 0018).
    global: bool,
}
/// The key of a `global:` binding, for the platform to register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlobalKey {
    /// A physical key (`key_a`, `f12`): its position on the keyboard.
    Physical(Key),
    /// A character on the current layout (`a`, `` ` ``).
    Unicode(char),
}
impl Default for Bindings {
    fn default() -> Self {
        Self::defaults()
    }
}
impl Bindings {
    /// No bindings at all, as after `keybind = clear`.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            table: Vec::new(),
            texts: Vec::new(),
        }
    }
    /// Ghostty's defaults, as `keybind =` with an empty value restores them.
    #[must_use]
    pub fn defaults() -> Self {
        let mut b = Self {
            table: Vec::new(),
            texts: Vec::new(),
        };
        for (key, action) in DEFAULTS {
            b.set(&alloc::format!("{key}={action}"));
        }
        b
    }
}
/// The `=` that separates trigger and action: the first one not followed by
/// `+` or `=`, so `ctrl+==action` and `=+ctrl` keep `=` keys (Ghostty's rule).
fn split_binding(value: &str) -> Option<(&str, &str)> {
    let bytes = value.as_bytes();
    let mut offset = 0;
    while let Some(found) = bytes.get(offset..)?.iter().position(|&b| b == b'=') {
        let index = offset + found;
        if matches!(bytes.get(index + 1), Some(b'+' | b'=')) {
            offset = index + 1;
            continue;
        }
        return Some((value.get(..index)?, value.get(index + 1..)?));
    }
    None
}
impl Bindings {
    /// Apply a single binding; an empty value resets defaults.
    pub fn set(&mut self, value: &str) -> bool {
        if value.is_empty() {
            *self = Self::defaults();
            return true;
        }
        if value == "clear" {
            self.table.clear();
            self.texts.clear();
            return true;
        }
        let Some((written, name)) = split_binding(value) else {
            return false;
        };
        let Some((flags, trigger)) = flags(written) else {
            return false;
        };
        let Some(mut action) = Action::parse(name) else {
            return false;
        };
        let Some((key, mods)) = trigger_key(trigger) else {
            return false;
        };
        // A global key is a single real key (Ghostty rejects sequences too).
        if flags.global && key == Trigger::CatchAll {
            return false;
        }
        if let Action::Text(_) | Action::SetTitle(..) | Action::Search(_) = action {
            let bytes = if let Action::SetTitle(..) | Action::Search(_) = action {
                name.split_once(':')
                    .map_or_else(Vec::new, |(_, t)| t.as_bytes().to_vec())
            } else if let Some(bytes) = text_bytes(name) {
                bytes
            } else {
                return false;
            };
            let index = if let Some(i) = self.texts.iter().position(|(_, n)| n == name) {
                i
            } else {
                if self.texts.len() >= 256 {
                    return false;
                }
                self.texts.push((bytes, name.into()));
                self.texts.len() - 1
            };
            let index = u16::try_from(index).unwrap_or(u16::MAX);
            action = match action {
                Action::SetTitle(target, _) => Action::SetTitle(target, index),
                Action::Search(_) => Action::Search(index),
                _ => Action::Text(index),
            };
        }
        self.table.retain(|(k, m, ..)| *k != key || *m != mods);
        if name != "unbind" {
            if self.table.len() >= 256 {
                return false;
            }
            self.table
                .push((key, mods, action, written.into(), flags));
        }
        true
    }
    #[must_use]
    pub fn action(&self, event: Event<'_>) -> Option<Action> {
        self.lookup(event).map(|(action, _)| action)
    }
    /// The bound action and whether its binding is `performable:`.
    #[must_use]
    pub fn lookup(&self, event: Event<'_>) -> Option<(Action, bool)> {
        // Typed text wins: a dead key or IME composition, or a character the
        // layout makes from Ctrl+Alt (AltGr on either Alt side), goes to the
        // terminal. A Ctrl+Alt chord that types nothing (German AltGr+comma)
        // stays available to Ctrl+Alt keybinds.
        if event.composing || event.ctrl_alt_text {
            return None;
        }
        let lookup = |trigger, mods| {
            self.table
                .iter()
                .find(|(k, m, ..)| *k == trigger && *m == mods)
                .map(|(_, _, a, _, flags)| (*a, flags.performable))
        };
        let mods = event.mods & 15;
        if let Some(action) = lookup(Trigger::Physical(event.key), mods) {
            return Some(action);
        }
        let mut chars = event.text.chars();
        if let Some(c) = chars.next()
            && chars.next().is_none()
            && let Some(action) = lookup(Trigger::Unicode(c), mods)
        {
            return Some(action);
        }
        event
            .unshifted
            .and_then(|c| lookup(Trigger::Unicode(c), mods))
            .or_else(|| lookup(Trigger::CatchAll, mods))
            .or_else(|| lookup(Trigger::CatchAll, 0))
    }

    /// Each binding's trigger as written, flags such as `performable:`
    /// included, so a listing reads back as the same configuration.
    pub fn entries(&self) -> impl Iterator<Item = (&str, Action)> {
        self.table.iter().map(|(_, _, a, t, _)| (t.as_str(), *a))
    }
    /// The `global:` bindings: key, modifiers (shift 1, ctrl 2, alt 4,
    /// super 8), action and the trigger as written.
    pub fn globals(&self) -> impl Iterator<Item = (GlobalKey, u16, Action, &str)> {
        self.table
            .iter()
            .filter(|(.., flags)| flags.global)
            .filter_map(|(trigger, mods, action, written, _)| {
                let key = match *trigger {
                    Trigger::Physical(key) => GlobalKey::Physical(key),
                    Trigger::Unicode(c) => GlobalKey::Unicode(c),
                    Trigger::CatchAll => return None,
                };
                Some((key, *mods, *action, written.as_str()))
            })
    }
    /// The bytes a `text:`, `csi:` or `esc:` action sends.
    #[must_use]
    pub fn text(&self, action: Action) -> Option<&[u8]> {
        let Action::Text(index) = action else {
            return None;
        };
        self.texts
            .get(usize::from(index))
            .map(|(b, _)| b.as_slice())
    }
    /// The needle a `search:` action searches for; empty ends the search.
    #[must_use]
    pub fn search_text(&self, action: Action) -> Option<&str> {
        let Action::Search(index) = action else {
            return None;
        };
        self.texts
            .get(usize::from(index))
            .and_then(|(b, _)| core::str::from_utf8(b).ok())
    }
    /// The title a `set_*_title:` action sets; it may be empty.
    #[must_use]
    pub fn title(&self, action: Action) -> Option<&str> {
        let Action::SetTitle(_, index) = action else {
            return None;
        };
        self.texts
            .get(usize::from(index))
            .and_then(|(b, _)| core::str::from_utf8(b).ok())
    }
    /// The action as a configuration would write it, `text:` and
    /// `set_*_title:` payloads included.
    #[must_use]
    pub fn action_label(&self, action: Action) -> String {
        if let Action::Text(index) | Action::SetTitle(_, index) | Action::Search(index) = action
            && let Some((_, name)) = self.texts.get(usize::from(index))
        {
            return name.clone();
        }
        action.label()
    }
    /// The trigger a menu shows for `action`, from the live table. A user's
    /// newest binding wins, except that the legacy Insert-key and dedicated
    /// Copy/Paste key variants yield to any other binding (Ctrl+Shift+C over
    /// Ctrl+Insert). An unbound Close Window shows Windows' own Alt+F4, unless
    /// Alt+F4 is bound to something else.
    #[must_use]
    pub fn shortcut(&self, action: Action) -> Option<&str> {
        let legacy =
            |t: &str| matches!(t, "ctrl+insert" | "shift+insert" | "copy" | "paste" | "cut");
        let mut best = None;
        for (trigger, a) in self.entries() {
            let trigger = trigger.strip_prefix("performable:").unwrap_or(trigger);
            if a == action && (best.is_none_or(legacy) || !legacy(trigger)) {
                best = Some(trigger);
            }
        }
        if best.is_none() && action == Action::CloseWindow {
            let taken = trigger_key("alt+f4")
                .is_some_and(|(k, m)| self.table.iter().any(|(t, n, ..)| *t == k && *n == m));
            return (!taken).then_some("alt+f4");
        }
        best
    }
    #[must_use]
    pub fn menu_label(&self, title: &str, action: Action) -> String {
        let Some(trigger) = self.shortcut(action) else {
            return title.into();
        };
        format!("{title}\t{}", readable(trigger))
    }
}
/// A trigger as menus and Settings show it: `ctrl+shift+arrow_left` is
/// `Ctrl+Shift+Left`. Flags such as `performable:` are left out.
#[must_use]
pub fn readable(trigger: &str) -> String {
    let trigger = flags(trigger).map_or(trigger, |(_, rest)| rest);
    let mut label = String::new();
    {
        for (i, part) in trigger.split('+').enumerate() {
            if i > 0 {
                label.push('+');
            }
            match part {
                "ctrl" | "control" => label.push_str("Ctrl"),
                "shift" => label.push_str("Shift"),
                "alt" => label.push_str("Alt"),
                "super" => label.push_str("Super"),
                "comma" => label.push(','),
                // Windows menu conventions for named keys.
                "page_up" => label.push_str("PgUp"),
                "page_down" => label.push_str("PgDn"),
                "arrow_up" => label.push_str("Up"),
                "arrow_down" => label.push_str("Down"),
                "arrow_left" => label.push_str("Left"),
                "arrow_right" => label.push_str("Right"),
                "escape" => label.push_str("Esc"),
                "delete" => label.push_str("Del"),
                "plus" => label.push('+'),
                "minus" => label.push('-'),
                "equal" => label.push('='),
                "period" => label.push('.'),
                p if p.starts_with("digit_") => label.push_str(p.get(6..).unwrap_or(p)),
                p => {
                    let mut chars = p.chars();
                    if let Some(c) = chars.next() {
                        label.extend(c.to_uppercase());
                        label.extend(chars);
                    }
                }
            }
        }
    }
    label
}
/// Whether two written triggers (flags allowed) are the same keys.
#[must_use]
pub fn same_trigger(a: &str, b: &str) -> bool {
    let key = |t: &str| flags(t).and_then(|(_, t)| trigger_key(t));
    matches!((key(a), key(b)), (Some(x), Some(y)) if x == y)
}
/// A binding's trigger and action as written: `trigger=action`, split at
/// Ghostty's separator (`ctrl+==action` keeps its `=` key).
#[must_use]
pub fn split(binding: &str) -> Option<(&str, &str)> {
    split_binding(binding)
}
/// The trigger a key press names: modifier bits (1 Shift, 2 Ctrl, 4 Alt,
/// 8 Super) and the physical key; letters by their character as Ghostty's
/// defaults write them (`ctrl+shift+t`). None for a modifier key alone.
#[must_use]
pub fn trigger_text(key: Key, mods: u16) -> Option<String> {
    let name = key_name(key)?;
    if matches!(
        name,
        "shift_left"
            | "shift_right"
            | "control_left"
            | "control_right"
            | "alt_left"
            | "alt_right"
            | "meta_left"
            | "meta_right"
    ) {
        return None;
    }
    let mut text = String::new();
    for (bit, word) in [(2, "ctrl+"), (4, "alt+"), (1, "shift+"), (8, "super+")] {
        if mods & bit != 0 {
            text.push_str(word);
        }
    }
    match name.strip_prefix("key_") {
        Some(letter) if letter.len() == 1 => text.push_str(letter),
        _ => text.push_str(name),
    }
    Some(text)
}
impl Action {
    /// A Ghostty action name with its `:parameter`, or None for an unknown
    /// action or an invalid parameter. `text:`, `csi:` and `esc:` parse to
    /// `Text(0)`; [`Bindings::set`] stores their bytes.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        if name == "unbind" {
            return Some(Self::Ignore);
        }
        if let Some(found) = Self::ALL
            .iter()
            .copied()
            .find(|a| !a.parameterized() && a.name() == name)
        {
            return Some(found);
        }
        let (name, value) = name.split_once(':')?;
        Some(match name {
            "goto_tab" => Self::GotoTab(value.parse::<u16>().ok().filter(|n| *n > 0)?),
            "v7_new_tab_profile" => Self::NewTabProfile(ordinal(value)?),
            "v7_new_split_profile" => Self::NewSplitProfile(ordinal(value)?),
            "v7_new_window_profile" => Self::NewWindowProfile(ordinal(value)?),
            "move_tab" => Self::MoveTab(value.parse().ok()?),
            "increase_font_size" => Self::IncreaseFontSize(hundredths(value)?),
            "decrease_font_size" => Self::DecreaseFontSize(hundredths(value)?),
            "set_font_size" => Self::SetFontSize(hundredths(value)?),
            "scroll_page_lines" => Self::ScrollPageLines(value.parse().ok()?),
            "scroll_page_fractional" => Self::ScrollPageFractional(signed_hundredths(value)?),
            "scroll_to_row" => Self::ScrollToRow(value.parse().ok()?),
            "jump_to_prompt" => Self::JumpToPrompt(value.parse().ok()?),
            "text" | "csi" | "esc" => {
                text_bytes(&format!("{name}:{value}"))?;
                Self::Text(0)
            }
            "close_tab" => match value {
                "this" => Self::CloseTab,
                "other" => Self::CloseOtherTabs,
                "right" => Self::CloseTabsRight,
                _ => return None,
            },
            "inspector" => match value {
                "show" => Self::InspectorShow,
                "hide" => Self::InspectorHide,
                _ => return None,
            },
            "copy_to_clipboard" => CopyFormat::parse(value)?,
            "open_config" if value == "os_open" => Self::Open,
            "goto_window" => match value {
                "next" => Self::GotoWindow(true),
                "previous" => Self::GotoWindow(false),
                _ => return None,
            },
            "write_screen_file" => Self::WriteFile(WriteFile::parse(WriteSource::Screen, value)?),
            "write_scrollback_file" => {
                Self::WriteFile(WriteFile::parse(WriteSource::Scrollback, value)?)
            }
            "write_selection_file" => {
                Self::WriteFile(WriteFile::parse(WriteSource::Selection, value)?)
            }
            // Ghostty takes the text after the colon verbatim, even empty.
            "set_surface_title" => Self::SetTitle(TitleTarget::Surface, 0),
            "set_tab_title" => Self::SetTitle(TitleTarget::Tab, 0),
            "set_window_title" => Self::SetTitle(TitleTarget::Window, 0),
            "adjust_selection" => Self::AdjustSelection(Adjust::parse(value)?),
            "search" => Self::Search(0),
            "navigate_search" => match value {
                "next" => Self::NavigateSearch(true),
                "previous" => Self::NavigateSearch(false),
                _ => return None,
            },
            "new_split" | "goto_split" | "resize_split" => Self::parse_split(name, value)?,
            _ => return None,
        })
    }
    /// Whether the action takes a `:parameter`.
    #[must_use]
    pub fn parameterized(self) -> bool {
        matches!(
            self,
            Self::GotoTab(_)
                | Self::MoveTab(_)
                | Self::IncreaseFontSize(_)
                | Self::DecreaseFontSize(_)
                | Self::SetFontSize(_)
                | Self::ScrollPageLines(_)
                | Self::ScrollPageFractional(_)
                | Self::ScrollToRow(_)
                | Self::JumpToPrompt(_)
                | Self::Text(_)
                | Self::GotoWindow(_)
                | Self::WriteFile(_)
                | Self::SetTitle(..)
                | Self::AdjustSelection(_)
                | Self::CopyAs(_)
                | Self::NavigateSearch(_)
                | Self::Search(_)
                | Self::GotoSplit(_)
                | Self::ResizeSplit(..)
                | Self::NewTabProfile(_)
                | Self::NewSplitProfile(_)
                | Self::NewWindowProfile(_)
        ) || matches!(self, Self::NewSplit(Some(_)))
    }
    /// The action as a configuration writes it. `Text` needs
    /// [`Bindings::action_label`] for its payload.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::GotoTab(n) => format!("goto_tab:{n}"),
            Self::NewTabProfile(n) | Self::NewSplitProfile(n) | Self::NewWindowProfile(n) => {
                format!("{}:{n}", self.name())
            }
            Self::MoveTab(n) => format!("move_tab:{n}"),
            Self::IncreaseFontSize(n) => format!("increase_font_size:{}", decimal(n.into())),
            Self::DecreaseFontSize(n) => format!("decrease_font_size:{}", decimal(n.into())),
            Self::SetFontSize(n) => format!("set_font_size:{}", decimal(n.into())),
            Self::ScrollPageLines(n) => format!("scroll_page_lines:{n}"),
            Self::ScrollPageFractional(n) => {
                format!("scroll_page_fractional:{}", decimal(n.into()))
            }
            Self::ScrollToRow(n) => format!("scroll_to_row:{n}"),
            Self::JumpToPrompt(n) => format!("jump_to_prompt:{n}"),
            Self::CloseOtherTabs => "close_tab:other".into(),
            Self::CloseTabsRight => "close_tab:right".into(),
            Self::GotoWindow(true) => "goto_window:next".into(),
            Self::GotoWindow(false) => "goto_window:previous".into(),
            Self::WriteFile(w) => w.label(),
            Self::AdjustSelection(a) => format!("adjust_selection:{}", a.name()),
            Self::CopyAs(CopyFormat::Plain) => "copy_to_clipboard:plain".into(),
            Self::CopyAs(CopyFormat::Vt) => "copy_to_clipboard:vt".into(),
            Self::CopyAs(CopyFormat::Html) => "copy_to_clipboard:html".into(),
            Self::NavigateSearch(true) => "navigate_search:next".into(),
            Self::NavigateSearch(false) => "navigate_search:previous".into(),
            Self::NewSplit(direction) => {
                format!("new_split:{}", direction.map_or("auto", direction_name))
            }
            Self::GotoSplit(Goto::Previous) => "goto_split:previous".into(),
            Self::GotoSplit(Goto::Next) => "goto_split:next".into(),
            Self::GotoSplit(Goto::Direction(d)) => format!("goto_split:{}", direction_name(d)),
            Self::ResizeSplit(d, amount) => format!("resize_split:{},{amount}", direction_name(d)),
            _ => self.name().into(),
        }
    }

    /// Every action kind once; parameterized kinds with a typical parameter.
    pub const ALL: &'static [Self] = &[
        Self::AppMenu,
        Self::AppMenuFocus,
        Self::Palette,
        Self::About,
        Self::Settings,
        Self::Reload,
        Self::Open,
        Self::Inspector,
        Self::InspectorShow,
        Self::InspectorHide,
        Self::Copy,
        Self::CopyAs(CopyFormat::Plain),
        Self::CopyAs(CopyFormat::Vt),
        Self::CopyAs(CopyFormat::Html),
        Self::MarkMode,
        Self::Paste,
        Self::Ignore,
        Self::NewWindow,
        Self::CloseWindow,
        Self::CloseAllWindows,
        Self::Quit,
        Self::NewTab,
        Self::CloseTab,
        Self::CloseOtherTabs,
        Self::CloseTabsRight,
        Self::CloseSurface,
        Self::NextTab,
        Self::PreviousTab,
        Self::LastTab,
        Self::GotoTab(1),
        Self::MoveTab(1),
        Self::MoveTabToNewWindow,
        Self::GotoWindow(true),
        Self::ClearScreen,
        Self::Reset,
        Self::IncreaseFontSize(100),
        Self::DecreaseFontSize(100),
        Self::ResetFontSize,
        Self::SetFontSize(1200),
        Self::SelectAll,
        Self::AdjustSelection(Adjust::Left),
        Self::CopyUrl,
        Self::ScrollToTop,
        Self::ScrollToBottom,
        Self::ScrollToSelection,
        Self::ScrollToRow(0),
        Self::ScrollPageUp,
        Self::ScrollPageDown,
        Self::ScrollPageFractional(50),
        Self::ScrollPageLines(1),
        Self::JumpToPrompt(-1),
        Self::CopyTitle,
        Self::PromptTitle(TitleTarget::Surface),
        Self::PromptTitle(TitleTarget::Tab),
        Self::PromptTitle(TitleTarget::Window),
        Self::ToggleMaximize,
        Self::ToggleFullscreen,
        Self::ToggleFloatOnTop,
        Self::ToggleMouseReporting,
        Self::ToggleQuickTerminal,
        Self::NewSplit(None),
        Self::GotoSplit(Goto::Next),
        Self::ToggleSplitZoom,
        Self::ResizeSplit(Direction::Right, 10),
        Self::EqualizeSplits,
        Self::WriteFile(WriteFile {
            source: WriteSource::Screen,
            then: WriteThen::Paste,
            format: WriteFormat::Plain,
        }),
        Self::WriteFile(WriteFile {
            source: WriteSource::Scrollback,
            then: WriteThen::Paste,
            format: WriteFormat::Plain,
        }),
        Self::WriteFile(WriteFile {
            source: WriteSource::Selection,
            then: WriteThen::Paste,
            format: WriteFormat::Plain,
        }),
        Self::StartSearch,
        Self::EndSearch,
        Self::SearchSelection,
        Self::NavigateSearch(true),
        Self::NavigateSearch(false),
        Self::NewTabProfile(1),
        Self::NewSplitProfile(1),
        Self::NewWindowProfile(1),
        Self::ProfileMenu,
        Self::CopyVersionInfo,
        Self::Undo,
    ];
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::AppMenu => "v7_app_menu",
            Self::NotifyOnNextCommandFinish => "notify-on-next-command-finish",
            Self::AppMenuFocus => "v7_focus_app_menu",
            Self::Palette => "toggle_command_palette",
            Self::About => "v7_about",
            Self::Settings => "v7_open_settings",
            Self::Reload => "reload_config",
            Self::Open => "open_config",
            Self::Inspector => "inspector:toggle",
            Self::InspectorShow => "inspector:show",
            Self::InspectorHide => "inspector:hide",
            Self::Copy | Self::CopyAs(_) => "copy_to_clipboard",
            Self::MarkMode | Self::Mark(_) => "v7_toggle_mark_mode",
            Self::Paste => "paste_from_clipboard",
            Self::Ignore => "ignore",
            Self::CloseIndex(_) | Self::CloseTab | Self::CloseOtherTabs | Self::CloseTabsRight => {
                "close_tab"
            }
            Self::NewWindow => "new_window",
            Self::CloseWindow => "close_window",
            Self::CloseAllWindows => "close_all_windows",
            Self::Quit => "quit",
            Self::NewTab => "new_tab",
            Self::CloseSurface => "close_surface",
            Self::NextTab => "next_tab",
            Self::PreviousTab => "previous_tab",
            Self::LastTab => "last_tab",
            Self::GotoTab(_) => "goto_tab",
            Self::MoveTab(_) => "move_tab",
            Self::GotoWindow(_) => "goto_window",
            Self::ClearScreen => "clear_screen",
            Self::Reset => "reset",
            Self::IncreaseFontSize(_) => "increase_font_size",
            Self::DecreaseFontSize(_) => "decrease_font_size",
            Self::ResetFontSize => "reset_font_size",
            Self::SetFontSize(_) => "set_font_size",
            Self::SelectAll => "select_all",
            Self::ScrollToTop => "scroll_to_top",
            Self::ScrollToBottom => "scroll_to_bottom",
            Self::ScrollToSelection => "scroll_to_selection",
            Self::ScrollToRow(_) => "scroll_to_row",
            Self::ScrollPageUp => "scroll_page_up",
            Self::ScrollPageDown => "scroll_page_down",
            Self::ScrollPageFractional(_) => "scroll_page_fractional",
            Self::ScrollPageLines(_) => "scroll_page_lines",
            Self::JumpToPrompt(_) => "jump_to_prompt",
            Self::CopyTitle => "copy_title_to_clipboard",
            Self::Text(_) => "text",
            Self::ToggleMaximize => "toggle_maximize",
            Self::ToggleFullscreen => "toggle_fullscreen",
            Self::ToggleQuickTerminal => "toggle_quick_terminal",
            Self::ToggleFloatOnTop => "toggle_window_float_on_top",
            Self::ToggleMouseReporting => "toggle_mouse_reporting",
            Self::WriteFile(w) => w.name(),
            Self::PromptTitle(target) => title_name("prompt", target),
            Self::SetTitle(target, _) => title_name("set", target),
            Self::AdjustSelection(_) => "adjust_selection",
            Self::CopyUrl => "copy_url_to_clipboard",
            Self::MoveTabToNewWindow => "move_tab_to_new_window",
            Self::StartSearch => "start_search",
            Self::EndSearch => "end_search",
            Self::SearchSelection => "search_selection",
            Self::NavigateSearch(_) => "navigate_search",
            Self::Search(_) => "search",
            // Splits and the profile actions.
            _ => self.split_name(),
        }
    }
    fn split_name(self) -> &'static str {
        match self {
            Self::NewTabProfile(_) => "v7_new_tab_profile",
            Self::NewSplitProfile(_) => "v7_new_split_profile",
            Self::NewWindowProfile(_) => "v7_new_window_profile",
            Self::ProfileMenu => "v7_open_profile_menu",
            Self::CopyVersionInfo => "v7_copy_version_info",
            Self::Undo => "undo",
            Self::NewSplit(_) => "new_split",
            Self::GotoSplit(_) => "goto_split",
            Self::ToggleSplitZoom => "toggle_split_zoom",
            Self::ResizeSplit(..) => "resize_split",
            _ => "equalize_splits",
        }
    }
    /// `new_split:`, `goto_split:` and `resize_split:` with their parameter.
    fn parse_split(name: &str, value: &str) -> Option<Self> {
        Some(match name {
            "new_split" if value == "auto" => Self::NewSplit(None),
            "new_split" => Self::NewSplit(Some(split_direction(value)?)),
            "goto_split" => Self::GotoSplit(match value {
                "previous" => Goto::Previous,
                "next" => Goto::Next,
                // Ghostty's backwards-compatible names.
                "top" => Goto::Direction(Direction::Up),
                "bottom" => Goto::Direction(Direction::Down),
                _ => Goto::Direction(split_direction(value)?),
            }),
            _ => {
                let (direction, amount) = value.split_once(',')?;
                Self::ResizeSplit(split_direction(direction)?, amount.parse().ok()?)
            }
        })
    }
}
/// A profile position: a whole number from 1.
fn ordinal(value: &str) -> Option<u16> {
    value.parse::<u16>().ok().filter(|n| *n > 0)
}
/// Ghostty's binding flags before the trigger. Voyager7 implements
/// `performable:` and `global:` (ADR 0018); `all:` and `unconsumed:` are not
/// supported yet and reject the binding, as does a repeated flag. Returns the
/// flags and the trigger after them.
fn flags(trigger: &str) -> Option<(Flags, &str)> {
    let mut flags = Flags::default();
    let mut rest = trigger;
    while let Some((prefix, after)) = rest.split_once(':') {
        match prefix {
            "performable" if !flags.performable => flags.performable = true,
            "global" if !flags.global => flags.global = true,
            "performable" | "all" | "global" | "unconsumed" => return None,
            // Not a flag: `physical:` and keys are the trigger's own.
            _ => break,
        }
        rest = after;
    }
    Some((flags, rest))
}
/// `prompt_*_title` or `set_*_title` for `target`.
fn title_name(kind: &str, target: TitleTarget) -> &'static str {
    match (kind, target) {
        ("prompt", TitleTarget::Surface) => "prompt_surface_title",
        ("prompt", TitleTarget::Tab) => "prompt_tab_title",
        ("prompt", TitleTarget::Window) => "prompt_window_title",
        (_, TitleTarget::Surface) => "set_surface_title",
        (_, TitleTarget::Tab) => "set_tab_title",
        (_, TitleTarget::Window) => "set_window_title",
    }
}
/// A split direction parameter (`right`, `down`, `left`, `up`).
fn split_direction(value: &str) -> Option<Direction> {
    Some(match value {
        "right" => Direction::Right,
        "down" => Direction::Down,
        "left" => Direction::Left,
        "up" => Direction::Up,
        _ => return None,
    })
}
fn direction_name(direction: Direction) -> &'static str {
    match direction {
        Direction::Right => "right",
        Direction::Down => "down",
        Direction::Left => "left",
        Direction::Up => "up",
    }
}
fn trigger_key(value: &str) -> Option<(Trigger, u16)> {
    if value.is_empty() {
        return None;
    }
    let literal_plus = value == "+" || value.ends_with("++");
    let value = if literal_plus {
        value.strip_suffix('+')?
    } else {
        value
    };
    let mut mods = 0;
    let mut key = None;
    for part in value.split('+') {
        let bit = match part {
            "ctrl" | "control" => 2,
            "shift" => 1,
            "alt" | "opt" | "option" => 4,
            "super" | "cmd" | "command" => 8,
            _ => 0,
        };
        if bit != 0 {
            if mods & bit != 0 {
                return None;
            }
            mods |= bit;
            continue;
        }
        if key.is_some() || (part.is_empty() && !literal_plus) {
            return None;
        }
        key = if part == "catch_all" {
            Some(Trigger::CatchAll)
        } else {
            physical(part).map(Trigger::Physical)
        }
        .or_else(|| {
            let name = match part {
                "plus" | "" => "+",
                "apostrophe" => "'",
                "zero" => "0",
                "one" => "1",
                "two" => "2",
                "three" => "3",
                "four" => "4",
                "five" => "5",
                "six" => "6",
                "seven" => "7",
                "eight" => "8",
                "nine" => "9",
                p => p,
            };
            let mut chars = name.chars();
            let c = chars.next()?;
            if chars.next().is_none() {
                Some(Trigger::Unicode(c))
            } else {
                None
            }
        });
        key?;
    }
    Some((key?, mods))
}
fn physical(name: &str) -> Option<Key> {
    let prefixed = name.starts_with("physical:");
    let name = name.strip_prefix("physical:").unwrap_or(name);
    if prefixed && name.len() == 1 && name.as_bytes().first().is_some_and(u8::is_ascii_lowercase) {
        return Key::from_code(Key::A.code() + u32::from(*name.as_bytes().first()? - b'a'));
    }
    KEY_NAMES.iter().find(|(n, _)| *n == name).map(|(_, k)| *k)
}
/// Configuration name of a physical key, such as `key_a`.
#[must_use]
pub fn key_name(key: Key) -> Option<&'static str> {
    KEY_NAMES
        .iter()
        .find(|(_, candidate)| *candidate == key)
        .map(|(name, _)| *name)
}
const KEY_NAMES: &[(&str, Key)] = &[
    ("backquote", Key::BACKQUOTE),
    ("backslash", Key::BACKSLASH),
    ("bracket_left", Key::BRACKET_LEFT),
    ("bracket_right", Key::BRACKET_RIGHT),
    ("comma", Key::COMMA),
    ("digit_0", Key::DIGIT_0),
    ("digit_1", Key::DIGIT_1),
    ("digit_2", Key::DIGIT_2),
    ("digit_3", Key::DIGIT_3),
    ("digit_4", Key::DIGIT_4),
    ("digit_5", Key::DIGIT_5),
    ("digit_6", Key::DIGIT_6),
    ("digit_7", Key::DIGIT_7),
    ("digit_8", Key::DIGIT_8),
    ("digit_9", Key::DIGIT_9),
    ("equal", Key::EQUAL),
    ("intl_backslash", Key::INTL_BACKSLASH),
    ("intl_ro", Key::INTL_RO),
    ("intl_yen", Key::INTL_YEN),
    ("key_a", Key::A),
    ("key_b", Key::B),
    ("key_c", Key::C),
    ("key_d", Key::D),
    ("key_e", Key::E),
    ("key_f", Key::F),
    ("key_g", Key::G),
    ("key_h", Key::H),
    ("key_i", Key::I),
    ("key_j", Key::J),
    ("key_k", Key::K),
    ("key_l", Key::L),
    ("key_m", Key::M),
    ("key_n", Key::N),
    ("key_o", Key::O),
    ("key_p", Key::P),
    ("key_q", Key::Q),
    ("key_r", Key::R),
    ("key_s", Key::S),
    ("key_t", Key::T),
    ("key_u", Key::U),
    ("key_v", Key::V),
    ("key_w", Key::W),
    ("key_x", Key::X),
    ("key_y", Key::Y),
    ("key_z", Key::Z),
    ("minus", Key::MINUS),
    ("period", Key::PERIOD),
    ("quote", Key::QUOTE),
    ("semicolon", Key::SEMICOLON),
    ("slash", Key::SLASH),
    ("alt_left", Key::ALT_LEFT),
    ("alt_right", Key::ALT_RIGHT),
    ("backspace", Key::BACKSPACE),
    ("caps_lock", Key::CAPS_LOCK),
    ("context_menu", Key::CONTEXT_MENU),
    ("control_left", Key::CONTROL_LEFT),
    ("control_right", Key::CONTROL_RIGHT),
    ("enter", Key::ENTER),
    ("meta_left", Key::META_LEFT),
    ("meta_right", Key::META_RIGHT),
    ("shift_left", Key::SHIFT_LEFT),
    ("shift_right", Key::SHIFT_RIGHT),
    ("space", Key::SPACE),
    ("tab", Key::TAB),
    ("convert", Key::CONVERT),
    ("kana_mode", Key::KANA_MODE),
    ("non_convert", Key::NON_CONVERT),
    ("delete", Key::DELETE),
    ("end", Key::END),
    ("help", Key::HELP),
    ("home", Key::HOME),
    ("insert", Key::INSERT),
    ("page_down", Key::PAGE_DOWN),
    ("page_up", Key::PAGE_UP),
    ("arrow_down", Key::ARROW_DOWN),
    ("arrow_left", Key::ARROW_LEFT),
    ("arrow_right", Key::ARROW_RIGHT),
    ("arrow_up", Key::ARROW_UP),
    ("num_lock", Key::NUM_LOCK),
    ("numpad_0", Key::NUMPAD_0),
    ("numpad_1", Key::NUMPAD_1),
    ("numpad_2", Key::NUMPAD_2),
    ("numpad_3", Key::NUMPAD_3),
    ("numpad_4", Key::NUMPAD_4),
    ("numpad_5", Key::NUMPAD_5),
    ("numpad_6", Key::NUMPAD_6),
    ("numpad_7", Key::NUMPAD_7),
    ("numpad_8", Key::NUMPAD_8),
    ("numpad_9", Key::NUMPAD_9),
    ("numpad_add", Key::NUMPAD_ADD),
    ("numpad_backspace", Key::NUMPAD_BACKSPACE),
    ("numpad_clear", Key::NUMPAD_CLEAR),
    ("numpad_clear_entry", Key::NUMPAD_CLEAR_ENTRY),
    ("numpad_comma", Key::NUMPAD_COMMA),
    ("numpad_decimal", Key::NUMPAD_DECIMAL),
    ("numpad_divide", Key::NUMPAD_DIVIDE),
    ("numpad_enter", Key::NUMPAD_ENTER),
    ("numpad_equal", Key::NUMPAD_EQUAL),
    ("numpad_memory_add", Key::NUMPAD_MEMORY_ADD),
    ("numpad_memory_clear", Key::NUMPAD_MEMORY_CLEAR),
    ("numpad_memory_recall", Key::NUMPAD_MEMORY_RECALL),
    ("numpad_memory_store", Key::NUMPAD_MEMORY_STORE),
    ("numpad_memory_subtract", Key::NUMPAD_MEMORY_SUBTRACT),
    ("numpad_multiply", Key::NUMPAD_MULTIPLY),
    ("numpad_paren_left", Key::NUMPAD_PAREN_LEFT),
    ("numpad_paren_right", Key::NUMPAD_PAREN_RIGHT),
    ("numpad_subtract", Key::NUMPAD_SUBTRACT),
    ("numpad_separator", Key::NUMPAD_SEPARATOR),
    ("numpad_up", Key::NUMPAD_UP),
    ("numpad_down", Key::NUMPAD_DOWN),
    ("numpad_right", Key::NUMPAD_RIGHT),
    ("numpad_left", Key::NUMPAD_LEFT),
    ("numpad_begin", Key::NUMPAD_BEGIN),
    ("numpad_home", Key::NUMPAD_HOME),
    ("numpad_end", Key::NUMPAD_END),
    ("numpad_insert", Key::NUMPAD_INSERT),
    ("numpad_delete", Key::NUMPAD_DELETE),
    ("numpad_page_up", Key::NUMPAD_PAGE_UP),
    ("numpad_page_down", Key::NUMPAD_PAGE_DOWN),
    ("escape", Key::ESCAPE),
    ("f1", Key::F1),
    ("f2", Key::F2),
    ("f3", Key::F3),
    ("f4", Key::F4),
    ("f5", Key::F5),
    ("f6", Key::F6),
    ("f7", Key::F7),
    ("f8", Key::F8),
    ("f9", Key::F9),
    ("f10", Key::F10),
    ("f11", Key::F11),
    ("f12", Key::F12),
    ("f13", Key::F13),
    ("f14", Key::F14),
    ("f15", Key::F15),
    ("f16", Key::F16),
    ("f17", Key::F17),
    ("f18", Key::F18),
    ("f19", Key::F19),
    ("f20", Key::F20),
    ("f21", Key::F21),
    ("f22", Key::F22),
    ("f23", Key::F23),
    ("f24", Key::F24),
    ("f25", Key::F25),
    ("fn", Key::FN),
    ("fn_lock", Key::FN_LOCK),
    ("print_screen", Key::PRINT_SCREEN),
    ("scroll_lock", Key::SCROLL_LOCK),
    ("pause", Key::PAUSE),
    ("browser_back", Key::BROWSER_BACK),
    ("browser_favorites", Key::BROWSER_FAVORITES),
    ("browser_forward", Key::BROWSER_FORWARD),
    ("browser_home", Key::BROWSER_HOME),
    ("browser_refresh", Key::BROWSER_REFRESH),
    ("browser_search", Key::BROWSER_SEARCH),
    ("browser_stop", Key::BROWSER_STOP),
    ("eject", Key::EJECT),
    ("launch_app_1", Key::LAUNCH_APP_1),
    ("launch_app_2", Key::LAUNCH_APP_2),
    ("launch_mail", Key::LAUNCH_MAIL),
    ("media_play_pause", Key::MEDIA_PLAY_PAUSE),
    ("media_select", Key::MEDIA_SELECT),
    ("media_stop", Key::MEDIA_STOP),
    ("media_track_next", Key::MEDIA_TRACK_NEXT),
    ("media_track_previous", Key::MEDIA_TRACK_PREVIOUS),
    ("power", Key::POWER),
    ("sleep", Key::SLEEP),
    ("audio_volume_down", Key::AUDIO_VOLUME_DOWN),
    ("audio_volume_mute", Key::AUDIO_VOLUME_MUTE),
    ("audio_volume_up", Key::AUDIO_VOLUME_UP),
    ("wake_up", Key::WAKE_UP),
    ("copy", Key::COPY),
    ("cut", Key::CUT),
    ("paste", Key::PASTE),
    ("up", Key::ARROW_UP),
    ("down", Key::ARROW_DOWN),
    ("left", Key::ARROW_LEFT),
    ("right", Key::ARROW_RIGHT),
    ("Backquote", Key::BACKQUOTE),
    ("Backslash", Key::BACKSLASH),
    ("BracketLeft", Key::BRACKET_LEFT),
    ("BracketRight", Key::BRACKET_RIGHT),
    ("Comma", Key::COMMA),
    ("Digit0", Key::DIGIT_0),
    ("Digit1", Key::DIGIT_1),
    ("Digit2", Key::DIGIT_2),
    ("Digit3", Key::DIGIT_3),
    ("Digit4", Key::DIGIT_4),
    ("Digit5", Key::DIGIT_5),
    ("Digit6", Key::DIGIT_6),
    ("Digit7", Key::DIGIT_7),
    ("Digit8", Key::DIGIT_8),
    ("Digit9", Key::DIGIT_9),
    ("Equal", Key::EQUAL),
    ("IntlBackslash", Key::INTL_BACKSLASH),
    ("IntlRo", Key::INTL_RO),
    ("IntlYen", Key::INTL_YEN),
    ("KeyA", Key::A),
    ("KeyB", Key::B),
    ("KeyC", Key::C),
    ("KeyD", Key::D),
    ("KeyE", Key::E),
    ("KeyF", Key::F),
    ("KeyG", Key::G),
    ("KeyH", Key::H),
    ("KeyI", Key::I),
    ("KeyJ", Key::J),
    ("KeyK", Key::K),
    ("KeyL", Key::L),
    ("KeyM", Key::M),
    ("KeyN", Key::N),
    ("KeyO", Key::O),
    ("KeyP", Key::P),
    ("KeyQ", Key::Q),
    ("KeyR", Key::R),
    ("KeyS", Key::S),
    ("KeyT", Key::T),
    ("KeyU", Key::U),
    ("KeyV", Key::V),
    ("KeyW", Key::W),
    ("KeyX", Key::X),
    ("KeyY", Key::Y),
    ("KeyZ", Key::Z),
    ("Minus", Key::MINUS),
    ("Period", Key::PERIOD),
    ("Quote", Key::QUOTE),
    ("Semicolon", Key::SEMICOLON),
    ("Slash", Key::SLASH),
    ("AltLeft", Key::ALT_LEFT),
    ("AltRight", Key::ALT_RIGHT),
    ("Backspace", Key::BACKSPACE),
    ("CapsLock", Key::CAPS_LOCK),
    ("ContextMenu", Key::CONTEXT_MENU),
    ("ControlLeft", Key::CONTROL_LEFT),
    ("ControlRight", Key::CONTROL_RIGHT),
    ("Enter", Key::ENTER),
    ("MetaLeft", Key::META_LEFT),
    ("MetaRight", Key::META_RIGHT),
    ("ShiftLeft", Key::SHIFT_LEFT),
    ("ShiftRight", Key::SHIFT_RIGHT),
    ("Space", Key::SPACE),
    ("Tab", Key::TAB),
    ("Convert", Key::CONVERT),
    ("KanaMode", Key::KANA_MODE),
    ("NonConvert", Key::NON_CONVERT),
    ("Delete", Key::DELETE),
    ("End", Key::END),
    ("Help", Key::HELP),
    ("Home", Key::HOME),
    ("Insert", Key::INSERT),
    ("PageDown", Key::PAGE_DOWN),
    ("PageUp", Key::PAGE_UP),
    ("ArrowDown", Key::ARROW_DOWN),
    ("ArrowLeft", Key::ARROW_LEFT),
    ("ArrowRight", Key::ARROW_RIGHT),
    ("ArrowUp", Key::ARROW_UP),
    ("NumLock", Key::NUM_LOCK),
    ("Numpad0", Key::NUMPAD_0),
    ("Numpad1", Key::NUMPAD_1),
    ("Numpad2", Key::NUMPAD_2),
    ("Numpad3", Key::NUMPAD_3),
    ("Numpad4", Key::NUMPAD_4),
    ("Numpad5", Key::NUMPAD_5),
    ("Numpad6", Key::NUMPAD_6),
    ("Numpad7", Key::NUMPAD_7),
    ("Numpad8", Key::NUMPAD_8),
    ("Numpad9", Key::NUMPAD_9),
    ("NumpadAdd", Key::NUMPAD_ADD),
    ("NumpadBackspace", Key::NUMPAD_BACKSPACE),
    ("NumpadClear", Key::NUMPAD_CLEAR),
    ("NumpadClearEntry", Key::NUMPAD_CLEAR_ENTRY),
    ("NumpadComma", Key::NUMPAD_COMMA),
    ("NumpadDecimal", Key::NUMPAD_DECIMAL),
    ("NumpadDivide", Key::NUMPAD_DIVIDE),
    ("NumpadEnter", Key::NUMPAD_ENTER),
    ("NumpadEqual", Key::NUMPAD_EQUAL),
    ("NumpadMemoryAdd", Key::NUMPAD_MEMORY_ADD),
    ("NumpadMemoryClear", Key::NUMPAD_MEMORY_CLEAR),
    ("NumpadMemoryRecall", Key::NUMPAD_MEMORY_RECALL),
    ("NumpadMemoryStore", Key::NUMPAD_MEMORY_STORE),
    ("NumpadMemorySubtract", Key::NUMPAD_MEMORY_SUBTRACT),
    ("NumpadMultiply", Key::NUMPAD_MULTIPLY),
    ("NumpadParenLeft", Key::NUMPAD_PAREN_LEFT),
    ("NumpadParenRight", Key::NUMPAD_PAREN_RIGHT),
    ("NumpadSubtract", Key::NUMPAD_SUBTRACT),
    ("NumpadSeparator", Key::NUMPAD_SEPARATOR),
    ("NumpadUp", Key::NUMPAD_UP),
    ("NumpadDown", Key::NUMPAD_DOWN),
    ("NumpadRight", Key::NUMPAD_RIGHT),
    ("NumpadLeft", Key::NUMPAD_LEFT),
    ("NumpadBegin", Key::NUMPAD_BEGIN),
    ("NumpadHome", Key::NUMPAD_HOME),
    ("NumpadEnd", Key::NUMPAD_END),
    ("NumpadInsert", Key::NUMPAD_INSERT),
    ("NumpadDelete", Key::NUMPAD_DELETE),
    ("NumpadPageUp", Key::NUMPAD_PAGE_UP),
    ("NumpadPageDown", Key::NUMPAD_PAGE_DOWN),
    ("Escape", Key::ESCAPE),
    ("F1", Key::F1),
    ("F2", Key::F2),
    ("F3", Key::F3),
    ("F4", Key::F4),
    ("F5", Key::F5),
    ("F6", Key::F6),
    ("F7", Key::F7),
    ("F8", Key::F8),
    ("F9", Key::F9),
    ("F10", Key::F10),
    ("F11", Key::F11),
    ("F12", Key::F12),
    ("F13", Key::F13),
    ("F14", Key::F14),
    ("F15", Key::F15),
    ("F16", Key::F16),
    ("F17", Key::F17),
    ("F18", Key::F18),
    ("F19", Key::F19),
    ("F20", Key::F20),
    ("F21", Key::F21),
    ("F22", Key::F22),
    ("F23", Key::F23),
    ("F24", Key::F24),
    ("F25", Key::F25),
    ("Fn", Key::FN),
    ("FnLock", Key::FN_LOCK),
    ("PrintScreen", Key::PRINT_SCREEN),
    ("ScrollLock", Key::SCROLL_LOCK),
    ("Pause", Key::PAUSE),
    ("BrowserBack", Key::BROWSER_BACK),
    ("BrowserFavorites", Key::BROWSER_FAVORITES),
    ("BrowserForward", Key::BROWSER_FORWARD),
    ("BrowserHome", Key::BROWSER_HOME),
    ("BrowserRefresh", Key::BROWSER_REFRESH),
    ("BrowserSearch", Key::BROWSER_SEARCH),
    ("BrowserStop", Key::BROWSER_STOP),
    ("Eject", Key::EJECT),
    ("LaunchApp1", Key::LAUNCH_APP_1),
    ("LaunchApp2", Key::LAUNCH_APP_2),
    ("LaunchMail", Key::LAUNCH_MAIL),
    ("MediaPlayPause", Key::MEDIA_PLAY_PAUSE),
    ("MediaSelect", Key::MEDIA_SELECT),
    ("MediaStop", Key::MEDIA_STOP),
    ("MediaTrackNext", Key::MEDIA_TRACK_NEXT),
    ("MediaTrackPrevious", Key::MEDIA_TRACK_PREVIOUS),
    ("Power", Key::POWER),
    ("Sleep", Key::SLEEP),
    ("AudioVolumeDown", Key::AUDIO_VOLUME_DOWN),
    ("AudioVolumeMute", Key::AUDIO_VOLUME_MUTE),
    ("AudioVolumeUp", Key::AUDIO_VOLUME_UP),
    ("WakeUp", Key::WAKE_UP),
    ("Copy", Key::COPY),
    ("Cut", Key::CUT),
    ("Paste", Key::PASTE),
    ("Up", Key::ARROW_UP),
    ("Down", Key::ARROW_DOWN),
    ("Left", Key::ARROW_LEFT),
    ("Right", Key::ARROW_RIGHT),
];

/// Press ownership survives modifier changes and configuration reloads.
#[derive(Debug)]
pub struct Presses([bool; 256]);
impl Default for Presses {
    fn default() -> Self {
        Self([false; 256])
    }
}
impl Presses {
    pub fn dispatch(&mut self, bindings: &Bindings, event: Event<'_>) -> (bool, Option<Action>) {
        self.dispatch_performable(bindings, event, |_| true)
    }
    /// As [`Self::dispatch`], with Ghostty's `performable:` flag: when
    /// `performable` says the bound action cannot run now, the binding acts
    /// as if it did not exist and the key reaches the terminal.
    pub fn dispatch_performable(
        &mut self,
        bindings: &Bindings,
        event: Event<'_>,
        performable: impl Fn(Action) -> bool,
    ) -> (bool, Option<Action>) {
        self.dispatch_overlay(bindings, event, None, performable)
    }
    /// As [`Self::dispatch_performable`], with `overlay` (a mark-mode key)
    /// taking the key before any binding; its release is consumed too.
    pub fn dispatch_overlay(
        &mut self,
        bindings: &Bindings,
        event: Event<'_>,
        overlay: Option<Action>,
        performable: impl Fn(Action) -> bool,
    ) -> (bool, Option<Action>) {
        let Some(pressed) = usize::try_from(event.key.code())
            .ok()
            .and_then(|k| self.0.get_mut(k))
        else {
            return (false, None);
        };
        if event.action == crate::input::Action::Release {
            let consumed = *pressed;
            *pressed = false;
            return (consumed, None);
        }
        // A shortcut can move focus before its key-up reaches this window.
        // A fresh press starts a new sequence; only repeats inherit consumption.
        if event.action == crate::input::Action::Press {
            *pressed = false;
        }
        let action = overlay.or_else(|| match bindings.lookup(event) {
            Some((action, true)) if !performable(action) => None,
            found => found.map(|(action, _)| action),
        });
        if action.is_some() {
            *pressed = true;
        }
        (*pressed, action)
    }
}
