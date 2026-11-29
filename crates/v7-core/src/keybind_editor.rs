//! The Settings editor for `keybind` (owner request 2026-11-29): the
//! effective bindings as readable shortcuts and action names, marked where
//! they differ from Ghostty's defaults, and the value Settings writes back,
//! which holds only those differences (`trigger=unbind` for a default the
//! user removed), so the file stays as short as a hand-written one.
extern crate alloc;
use crate::app_menu;
use crate::bindings::{self, Action, Bindings};
use alloc::{format, string::String, vec::Vec};

/// How a binding relates to the defaults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// One of Ghostty's defaults, unchanged.
    Default,
    /// A default shortcut that runs another action (or lost or gained
    /// `performable:`).
    Changed,
    /// A shortcut the defaults do not have.
    Added,
    /// A default shortcut the user removed (`trigger=unbind`).
    Removed,
    /// A line Voyager7 cannot read (a flag such as `unconsumed:`, a sequence,
    /// an unknown action); kept as written.
    Invalid,
}

/// The effective bindings for a `keybind` value applied over the defaults
/// (Settings' own form or any `keybind` lines, `clear` included), each as
/// `trigger=action`; lines Voyager7 cannot read are kept after them.
#[must_use]
pub fn effective(value: &str) -> Vec<String> {
    let mut bindings = Bindings::defaults();
    let mut unread = Vec::new();
    for line in value.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !bindings.set(line) {
            unread.push(String::from(line));
        }
    }
    let mut out: Vec<String> = bindings
        .entries()
        .map(|(trigger, action)| format!("{trigger}={}", bindings.action_label(action)))
        .collect();
    out.extend(unread);
    out
}
/// The default bindings, each as `trigger=action`.
fn defaults() -> Vec<String> {
    effective("")
}
/// The parsed action of a binding line, and whether it is `performable:`.
fn parsed(line: &str) -> Option<(&str, Action, bool)> {
    let (trigger, _) = bindings::split(line)?;
    let mut probe = Bindings::empty();
    probe.set(line).then_some(())?;
    let (_, found) = probe.entries().next()?;
    Some((trigger, found, trigger.starts_with("performable:")))
}
/// How one effective binding relates to the defaults.
#[must_use]
pub fn state(line: &str) -> State {
    state_in(line, &defaults())
}
fn state_in(line: &str, defaults: &[String]) -> State {
    let Some((trigger, action, performable)) = parsed(line) else {
        return State::Invalid;
    };
    let Some(default) = defaults
        .iter()
        .find(|d| bindings::split(d).is_some_and(|(t, _)| bindings::same_trigger(t, trigger)))
    else {
        return State::Added;
    };
    let same = parsed(default).is_some_and(|(_, a, p)| {
        a == action
            && p == performable
            && bindings::split(default).map(|(_, a)| a) == bindings::split(line).map(|(_, a)| a)
    });
    if same { State::Default } else { State::Changed }
}
/// The rows Settings lists for `entries` (the effective bindings): what
/// the user changed first (in their order), then the defaults they removed,
/// then the unchanged defaults. Each row is the index in `entries` (None
/// for a removed default), the binding and its state.
#[must_use]
pub fn rows(entries: &[String]) -> Vec<(Option<usize>, String, State)> {
    let defaults = defaults();
    let states: Vec<State> = entries.iter().map(|e| state_in(e, &defaults)).collect();
    let mut out = Vec::new();
    for ((index, entry), state) in entries.iter().enumerate().zip(&states) {
        if *state != State::Default {
            out.push((Some(index), entry.clone(), *state));
        }
    }
    for line in removed(entries) {
        out.push((None, line, State::Removed));
    }
    for (index, entry) in entries.iter().enumerate() {
        if states.get(index) == Some(&State::Default) {
            out.push((Some(index), entry.clone(), State::Default));
        }
    }
    out
}
fn trigger(line: &str) -> &str {
    bindings::split(line).map_or(line, |(t, _)| t)
}
/// The default bindings whose shortcut `entries` no longer has.
#[must_use]
pub fn removed(entries: &[String]) -> Vec<String> {
    defaults()
        .into_iter()
        .filter(|d| {
            !entries
                .iter()
                .any(|e| bindings::same_trigger(trigger(e), trigger(d)))
        })
        .collect()
}
/// The `keybind` value for `entries`: what differs from the defaults, with
/// `trigger=unbind` for each removed default; `clear` and every binding
/// when that is shorter. Empty when nothing differs.
#[must_use]
pub fn value(entries: &[String]) -> String {
    let removed = removed(entries);
    let defaults = defaults();
    let changed: Vec<&String> = entries
        .iter()
        .filter(|e| state_in(e, &defaults) != State::Default)
        .collect();
    let mut lines: Vec<String> = Vec::new();
    if removed.len() > entries.len() {
        lines.push(String::from("clear"));
        lines.extend(entries.iter().cloned());
    } else {
        lines.extend(removed.iter().map(|d| format!("{}=unbind", trigger(d))));
        lines.extend(changed.into_iter().cloned());
    }
    lines.join("\n")
}

/// The parts of a binding as the editor shows them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    pub performable: bool,
    /// The trigger without its flags.
    pub trigger: String,
    /// The catalog name (`new_tab`, `goto_tab`, `close_tab:other`).
    pub name: String,
    /// The parameter after `name:`, for a parameterized action.
    pub parameter: Option<String>,
}
/// Split a binding into its parts; None when it has no `=`.
#[must_use]
pub fn parts(line: &str) -> Option<Parts> {
    let (trigger, action) = bindings::split(line)?;
    let performable = trigger.starts_with("performable:");
    let trigger = trigger.strip_prefix("performable:").unwrap_or(trigger);
    let catalog = catalog();
    let (name, parameter) = if catalog.iter().any(|c| c.name == action) {
        (String::from(action), None)
    } else if let Some((name, parameter)) = action.split_once(':') {
        (String::from(name), Some(String::from(parameter)))
    } else {
        (String::from(action), None)
    };
    Some(Parts {
        performable,
        trigger: String::from(trigger),
        name,
        parameter,
    })
}
/// A binding from its parts.
#[must_use]
pub fn compose(parts: &Parts) -> String {
    let flag = if parts.performable {
        "performable:"
    } else {
        ""
    };
    match &parts.parameter {
        Some(parameter) => format!("{flag}{}={}:{parameter}", parts.trigger, parts.name),
        None => format!("{flag}{}={}", parts.trigger, parts.name),
    }
}

/// One entry of the action drop-down.
#[derive(Clone, Debug)]
pub struct Choice {
    /// As written before any `:parameter`.
    pub name: String,
    pub title: String,
    /// A typical parameter, for actions that take one.
    pub parameter: Option<&'static str>,
    /// What the parameter is.
    pub hint: &'static str,
}
/// Actions the drop-down offers beyond `Action::ALL`: the ones whose
/// parameter is free text.
const TEXT_ACTIONS: [(&str, &str, &str); 7] = [
    (
        "text",
        "hello\\n",
        "text to send; \\n, \\t and \\x1b escapes work",
    ),
    ("csi", "A", "a CSI sequence without ESC ["),
    ("esc", "d", "an escape sequence without ESC"),
    ("search", "error", "the text to search for"),
    ("set_surface_title", "Build", "the title"),
    ("set_tab_title", "Build", "the title"),
    ("set_window_title", "Build", "the title"),
];
/// What each parameterized action's parameter is.
fn hint(name: &str) -> &'static str {
    match name {
        "goto_tab" => "a tab number from 1",
        "move_tab" => "places to move, such as -1 or 1",
        "increase_font_size" | "decrease_font_size" | "set_font_size" => "points, such as 1 or 1.5",
        "scroll_page_lines" => "lines; negative scrolls up",
        "scroll_page_fractional" => "pages, such as 0.5; negative scrolls up",
        "scroll_to_row" => "a row number from 0",
        "jump_to_prompt" => "-1 for the previous prompt, 1 for the next",
        "goto_window" | "navigate_search" => "next or previous",
        "write_screen_file" | "write_scrollback_file" | "write_selection_file" => {
            "copy, paste or open; add ,html or ,vt for formatting"
        }
        "adjust_selection" => {
            "left, right, up, down, page_up, page_down, home, end, beginning_of_line or end_of_line"
        }
        "new_split" => "right, down, left, up or auto",
        "goto_split" => "previous, next, up, down, left or right",
        "resize_split" => "a direction and an amount, such as up,10",
        "v7_new_tab_profile" | "v7_new_split_profile" | "v7_new_window_profile" => {
            "a profile number from 1, in menu order"
        }
        _ => "",
    }
}
/// Every action the drop-down offers, by title.
#[must_use]
pub fn catalog() -> Vec<Choice> {
    let mut out: Vec<Choice> = Vec::new();
    for action in Action::ALL {
        let label = action.label();
        let (name, parameter) = if action.parameterized() {
            match label.split_once(':') {
                Some((name, parameter)) => (String::from(name), Some(parameter)),
                None => (label.clone(), None),
            }
        } else {
            (label.clone(), None)
        };
        if out.iter().any(|c| c.name == name) {
            continue;
        }
        let title = if parameter.is_some() {
            kind_title(&name)
        } else {
            title(&label)
        };
        let parameter = parameter.map(|p| leak(*action, p));
        out.push(Choice {
            hint: hint(&name),
            name,
            title,
            parameter,
        });
    }
    for (name, parameter, hint) in TEXT_ACTIONS {
        out.push(Choice {
            name: String::from(name),
            title: kind_title(name),
            parameter: Some(parameter),
            hint,
        });
    }
    out.sort_unstable_by(|a, b| a.title.cmp(&b.title));
    out
}
/// The typical parameter of an `Action::ALL` entry, as static text.
fn leak(action: Action, parameter: &str) -> &'static str {
    match action {
        Action::GotoTab(_)
        | Action::MoveTab(_)
        | Action::ScrollPageLines(_)
        | Action::JumpToPrompt(_)
            if parameter.starts_with('-') =>
        {
            "-1"
        }
        Action::ScrollToRow(_) => "0",
        Action::SetFontSize(_) => "12",
        Action::ScrollPageFractional(_) => "0.5",
        Action::GotoWindow(_) | Action::GotoSplit(_) | Action::NavigateSearch(_) => "next",
        Action::WriteFile(_) => "paste",
        Action::AdjustSelection(_) => "left",
        Action::NewSplit(_) => "right",
        Action::ResizeSplit(..) => "right,10",
        _ => "1",
    }
}

/// An action's name as words: `toggle_split_zoom` is "Toggle Split Zoom".
fn words(name: &str) -> String {
    let name = name.strip_prefix("v7_").unwrap_or(name);
    let mut out = String::new();
    for word in name.split(['_', ':', '-']).filter(|w| !w.is_empty()) {
        if !out.is_empty() {
            out.push(' ');
        }
        let mut chars = word.chars();
        if let Some(c) = chars.next() {
            out.push(c.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    out
}
/// The title of an action kind, before its parameter.
fn kind_title(name: &str) -> String {
    String::from(match name {
        "goto_tab" => "Go to Tab",
        "move_tab" => "Move Tab",
        "increase_font_size" => "Increase Font Size",
        "decrease_font_size" => "Decrease Font Size",
        "set_font_size" => "Set Font Size",
        "scroll_page_lines" => "Scroll by Lines",
        "scroll_page_fractional" => "Scroll by Pages",
        "scroll_to_row" => "Scroll to Row",
        "jump_to_prompt" => "Jump to Prompt",
        "goto_window" => "Focus Window",
        "navigate_search" => "Go to Search Result",
        "write_screen_file" => "Write Screen to File",
        "write_scrollback_file" => "Write Scrollback to File",
        "write_selection_file" => "Write Selection to File",
        "adjust_selection" => "Adjust Selection",
        "new_split" => "New Split",
        "goto_split" => "Focus Split",
        "resize_split" => "Resize Split",
        "v7_new_tab_profile" => "New Tab with Profile",
        "v7_new_split_profile" => "New Split with Profile",
        "v7_new_window_profile" => "New Window with Profile",
        "text" => "Send Text",
        "csi" => "Send CSI Sequence",
        "esc" => "Send Escape Sequence",
        "search" => "Search for Text",
        "set_surface_title" => "Set Terminal Title",
        "set_tab_title" => "Set Tab Title",
        "set_window_title" => "Set Window Title",
        _ => return words(name),
    })
}
/// A readable title for an action as written (`new_tab`, `goto_tab:3`):
/// the menu or command palette title where it has one, else its kind and
/// parameter.
#[must_use]
pub fn title(action: &str) -> String {
    if action == "unbind" {
        return String::from("Unbind");
    }
    if action == "ignore" {
        return String::from("Ignore (Pass Nothing On)");
    }
    if let Some(parsed) = Action::parse(action)
        && !matches!(
            parsed,
            Action::Text(_) | Action::SetTitle(..) | Action::Search(_)
        )
    {
        let menus = app_menu::ITEMS
            .iter()
            .flatten()
            .chain(app_menu::SPLIT)
            .chain(app_menu::EXTRA)
            .filter(|(a, _)| *a != app_menu::SPLIT_MENU);
        for (candidate, title) in menus {
            if *candidate == parsed {
                return app_menu::plain(title).replace('…', "");
            }
        }
        if parsed == Action::NewSplit(None) {
            return String::from("New Split");
        }
    }
    match action.split_once(':') {
        Some((name, parameter)) => format!("{}: {parameter}", kind_title(name)),
        None => kind_title(action),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_have_no_value_and_round_trip() {
        let entries = effective("");
        assert!(entries.len() > 50);
        assert_eq!(value(&entries), "");
        assert!(entries.iter().all(|e| state(e) == State::Default));
        assert!(removed(&entries).is_empty());
    }
    #[test]
    fn changes_are_the_value() {
        let value_in = "ctrl+shift+t=unbind\nf9=v7_open_settings\nctrl+shift+n=new_tab";
        let entries = effective(value_in);
        let states: Vec<(String, State)> = rows(&entries)
            .into_iter()
            .filter(|(_, _, s)| *s != State::Default)
            .map(|(_, l, s)| (l, s))
            .collect();
        assert_eq!(
            states,
            [
                ("f9=v7_open_settings".into(), State::Added),
                ("ctrl+shift+n=new_tab".into(), State::Changed),
                ("ctrl+shift+t=new_tab".into(), State::Removed),
            ]
        );
        assert_eq!(
            value(&entries),
            "ctrl+shift+t=unbind\nf9=v7_open_settings\nctrl+shift+n=new_tab"
        );
        // A full list written by an earlier Settings reads the same.
        let mut full = String::from("clear\n");
        full.push_str(&entries.join("\n"));
        assert_eq!(value(&effective(&full)), value(&entries));
    }
    #[test]
    fn clear_wins_when_shorter() {
        let entries = effective("clear\nctrl+a=select_all");
        assert_eq!(value(&entries), "clear\nctrl+a=select_all");
    }
    #[test]
    fn performable_and_spelling() {
        assert_eq!(
            state("performable:ctrl+page_up=previous_tab"),
            State::Default
        );
        assert_eq!(state("ctrl+page_up=previous_tab"), State::Changed);
        // The same keys spelled differently are still the default.
        assert_eq!(state("shift+ctrl+t=new_tab"), State::Default);
        assert_eq!(state("unconsumed:ctrl+a=new_tab"), State::Invalid);
        let entries = effective("unconsumed:ctrl+a=new_tab");
        assert_eq!(
            entries.last().map(String::as_str),
            Some("unconsumed:ctrl+a=new_tab")
        );
        assert_eq!(value(&entries), "unconsumed:ctrl+a=new_tab");
        // `global:` reads (ADR 0018) and keeps its flag.
        assert_eq!(state("global:ctrl+a=new_tab"), State::Added);
        assert_eq!(
            value(&effective("global:ctrl+a=new_tab")),
            "global:ctrl+a=new_tab"
        );
    }
    #[test]
    fn titles_and_parts() {
        assert_eq!(title("new_tab"), "New Tab");
        assert_eq!(title("toggle_command_palette"), "Command Palette");
        assert_eq!(title("goto_tab:3"), "Go to Tab: 3");
        assert_eq!(title("new_split:right"), "Split Right");
        assert_eq!(title("close_tab:other"), "Close Other Tabs");
        assert_eq!(title("text:\\x1b"), "Send Text: \\x1b");
        assert_eq!(title("inspector:toggle"), "Terminal Inspector");
        assert_eq!(title("v7_open_settings"), "Settings");
        assert_eq!(
            bindings::readable("performable:ctrl+shift+arrow_left"),
            "Ctrl+Shift+Left"
        );
        let p = parts("performable:ctrl+shift+page_up=move_tab:-1").unwrap();
        assert_eq!(
            p,
            Parts {
                performable: true,
                trigger: "ctrl+shift+page_up".into(),
                name: "move_tab".into(),
                parameter: Some("-1".into()),
            }
        );
        assert_eq!(compose(&p), "performable:ctrl+shift+page_up=move_tab:-1");
        let fixed = parts("ctrl+shift+i=inspector:toggle").unwrap();
        assert_eq!(
            (fixed.name.as_str(), fixed.parameter),
            ("inspector:toggle", None)
        );
        let catalog = catalog();
        assert!(
            catalog
                .iter()
                .any(|c| c.name == "goto_tab" && c.parameter == Some("1"))
        );
        assert!(catalog.iter().any(|c| c.name == "close_tab:other"));
        assert!(catalog.iter().all(|c| !c.title.is_empty()));
        // Every catalog entry composes into a binding Voyager7 reads.
        for choice in &catalog {
            let line = compose(&Parts {
                performable: false,
                trigger: "f12".into(),
                name: choice.name.clone(),
                parameter: choice.parameter.map(String::from),
            });
            assert_ne!(state(&line), State::Invalid, "{line}");
        }
    }
    #[test]
    fn captured_triggers() {
        use crate::input::Key;
        assert_eq!(
            bindings::trigger_text(Key::T, 3).as_deref(),
            Some("ctrl+shift+t")
        );
        assert_eq!(
            bindings::trigger_text(Key::ARROW_LEFT, 4).as_deref(),
            Some("alt+arrow_left")
        );
        assert_eq!(bindings::trigger_text(Key::SHIFT_LEFT, 1), None);
        assert!(bindings::same_trigger("ctrl+shift+t", "shift+ctrl+t"));
        assert!(bindings::same_trigger("performable:ctrl+a", "ctrl+a"));
    }
}
