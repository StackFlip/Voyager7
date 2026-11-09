//! Bounded local Ghostty keybind actions. Unsupported syntax is diagnosed.
extern crate alloc;
use crate::input::{Event, Key};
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
    Copy,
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
    ("ctrl+shift+arrow_left", "previous_tab"),
    ("ctrl+shift+arrow_right", "next_tab"),
    ("ctrl+page_up", "previous_tab"),
    ("ctrl+page_down", "next_tab"),
    ("ctrl+shift+page_up", "move_tab:-1"),
    ("ctrl+shift+page_down", "move_tab:1"),
    ("alt+1", "goto_tab:1"),
    ("alt+2", "goto_tab:2"),
    ("alt+3", "goto_tab:3"),
    ("alt+4", "goto_tab:4"),
    ("alt+5", "goto_tab:5"),
    ("alt+6", "goto_tab:6"),
    ("alt+7", "goto_tab:7"),
    ("alt+8", "goto_tab:8"),
    ("alt+digit_1", "goto_tab:1"),
    ("alt+digit_2", "goto_tab:2"),
    ("alt+digit_3", "goto_tab:3"),
    ("alt+digit_4", "goto_tab:4"),
    ("alt+digit_5", "goto_tab:5"),
    ("alt+digit_6", "goto_tab:6"),
    ("alt+digit_7", "goto_tab:7"),
    ("alt+digit_8", "goto_tab:8"),
    ("alt+9", "last_tab"),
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
];
#[derive(Debug, Clone)]
pub struct Bindings(Vec<(Trigger, u16, Action, String)>);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Trigger {
    Physical(Key),
    Unicode(char),
    CatchAll,
}
impl Default for Bindings {
    fn default() -> Self {
        let mut b = Self(Vec::new());
        for (key, action) in DEFAULTS {
            b.set(&alloc::format!("{key}={action}"));
        }
        b
    }
}
impl Bindings {
    /// Apply a single binding; an empty value resets defaults.
    pub fn set(&mut self, value: &str) -> bool {
        if value.is_empty() {
            *self = Self::default();
            return true;
        }
        if value == "clear" {
            self.0.clear();
            return true;
        }
        let Some((trigger, name)) = value.rsplit_once('=') else {
            return false;
        };
        let Some(action) = Action::parse(name) else {
            return false;
        };
        let Some((key, mods)) = trigger_key(trigger) else {
            return false;
        };
        self.0.retain(|(k, m, _, _)| *k != key || *m != mods);
        if name != "unbind" {
            if self.0.len() >= 256 {
                return false;
            }
            self.0.push((key, mods, action, trigger.into()));
        }
        true
    }
    #[must_use]
    pub fn action(&self, event: Event<'_>) -> Option<Action> {
        // Typed text wins: a dead key or IME composition, or a character the
        // layout makes from Ctrl+Alt (AltGr on either Alt side), goes to the
        // terminal. A Ctrl+Alt chord that types nothing (German AltGr+comma)
        // stays available to Ctrl+Alt keybinds.
        if event.composing || event.ctrl_alt_text {
            return None;
        }
        let lookup = |trigger, mods| {
            self.0
                .iter()
                .find(|(k, m, _, _)| *k == trigger && *m == mods)
                .map(|(_, _, a, _)| *a)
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

    pub fn entries(&self) -> impl Iterator<Item = (&str, Action)> {
        self.0.iter().map(|(_, _, a, t)| (t.as_str(), *a))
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
            if a == action && (best.is_none_or(legacy) || !legacy(trigger)) {
                best = Some(trigger);
            }
        }
        if best.is_none() && action == Action::CloseWindow {
            let taken = trigger_key("alt+f4")
                .is_some_and(|(k, m)| self.0.iter().any(|(t, n, _, _)| *t == k && *n == m));
            return (!taken).then_some("alt+f4");
        }
        best
    }
    #[must_use]
    pub fn menu_label(&self, title: &str, action: Action) -> String {
        let Some(trigger) = self.shortcut(action) else {
            return title.into();
        };
        let mut label = format!("{title}\t");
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
                p => {
                    let mut chars = p.chars();
                    if let Some(c) = chars.next() {
                        label.extend(c.to_uppercase());
                        label.extend(chars);
                    }
                }
            }
        }
        label
    }
}
impl Action {
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        if let Some(value) = name.strip_prefix("goto_tab:") {
            return value
                .parse::<u16>()
                .ok()
                .filter(|n| *n > 0)
                .map(Self::GotoTab);
        }
        if let Some(value) = name.strip_prefix("move_tab:") {
            return value.parse().ok().map(Self::MoveTab);
        }
        if name == "unbind" {
            return Some(Self::Ignore);
        }
        Self::ALL.iter().copied().find(|a| a.name() == name)
    }
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::GotoTab(n) => format!("goto_tab:{n}"),
            Self::MoveTab(n) => format!("move_tab:{n}"),
            _ => self.name().into(),
        }
    }

    pub const ALL: &'static [Self] = &[
        Self::AppMenu,
        Self::AppMenuFocus,
        Self::Palette,
        Self::About,
        Self::Settings,
        Self::Reload,
        Self::Open,
        Self::Inspector,
        Self::Copy,
        Self::Paste,
        Self::Ignore,
        Self::NewWindow,
        Self::CloseWindow,
        Self::Quit,
        Self::NewTab,
        Self::CloseTab,
        Self::CloseSurface,
        Self::NextTab,
        Self::PreviousTab,
        Self::LastTab,
        Self::GotoTab(1),
        Self::MoveTab(1),
        Self::ClearScreen,
        Self::Reset,
    ];
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::AppMenu => "v7_app_menu",
            Self::AppMenuFocus => "v7_focus_app_menu",
            Self::Palette => "toggle_command_palette",
            Self::About => "v7_about",
            Self::Settings => "v7_open_settings",
            Self::Reload => "reload_config",
            Self::Open => "open_config",
            Self::Inspector => "inspector:toggle",
            Self::Copy => "copy_to_clipboard",
            Self::Paste => "paste_from_clipboard",
            Self::Ignore => "ignore",
            Self::CloseIndex(_) | Self::CloseTab => "close_tab",
            Self::NewWindow => "new_window",
            Self::CloseWindow => "close_window",
            Self::Quit => "quit",
            Self::NewTab => "new_tab",
            Self::CloseSurface => "close_surface",
            Self::NextTab => "next_tab",
            Self::PreviousTab => "previous_tab",
            Self::LastTab => "last_tab",
            Self::GotoTab(_) => "goto_tab",
            Self::MoveTab(_) => "move_tab",
            Self::ClearScreen => "clear_screen",
            Self::Reset => "reset",
        }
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
        let action = bindings.action(event);
        if action.is_some() {
            *pressed = true;
        }
        (*pressed, action)
    }
}
