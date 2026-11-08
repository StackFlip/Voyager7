//! Shared app menu and command inventory. Built from the live bindings at use time.
extern crate alloc;
use crate::bindings::{Action, Bindings};
use alloc::{string::String, vec::Vec};

pub const ITEMS: &[Option<(Action, &str)>] = &[
    Some((Action::Copy, "Copy")),
    Some((Action::Paste, "Paste")),
    None,
    Some((Action::NewWindow, "New Window")),
    Some((Action::CloseWindow, "Close Window")),
    Some((Action::NewTab, "New Tab")),
    Some((Action::CloseTab, "Close Tab")),
    None,
    Some((Action::ClearScreen, "Clear")),
    Some((Action::Reset, "Reset")),
    None,
    Some((Action::Palette, "Command Palette")),
    Some((Action::Inspector, "Terminal Inspector")),
    None,
    Some((Action::Settings, "Settings…")),
    Some((Action::Open, "Open Configuration")),
    Some((Action::Reload, "Reload Configuration")),
    None,
    Some((Action::About, "About Voyager7")),
    Some((Action::Quit, "Quit")),
];
#[derive(Debug)]
pub struct Item {
    pub action: Option<Action>,
    pub label: String,
    pub enabled: bool,
}
#[must_use]
pub fn build(bindings: &Bindings, selection: bool) -> Vec<Item> {
    ITEMS
        .iter()
        .map(|item| match item {
            Some((action, title)) => Item {
                action: Some(*action),
                label: bindings.menu_label(title, *action),
                enabled: *action != Action::Copy || selection,
            },
            None => Item {
                action: None,
                label: String::new(),
                enabled: false,
            },
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_menu_and_live_shortcuts() {
        let mut b = Bindings::default();
        let menu = build(&b, false);
        assert_eq!(menu.len(), 20);
        assert_eq!(menu[0].action, Some(Action::Copy));
        assert!(!menu[0].enabled);
        assert!(menu[1].enabled);
        assert_eq!(menu[14].label, "Settings…\tCtrl+,");
        b.set("ctrl+comma=unbind");
        assert_eq!(build(&b, true)[14].label, "Settings…");
        b.set("alt+s=v7_open_settings");
        assert_eq!(build(&b, true)[14].label, "Settings…\tAlt+S");
        assert!(build(&b, true)[0].enabled);
        assert_eq!(menu.last().unwrap().action, Some(Action::Quit));
    }
}

/// Only implemented, user-facing commands; parameterized tab commands use useful defaults.
pub const EXTRA: &[(Action, &str)] = &[
    (Action::NextTab, "Next Tab"),
    (Action::PreviousTab, "Previous Tab"),
    (Action::LastTab, "Last Tab"),
    (Action::MoveTab(-1), "Move Tab Left"),
    (Action::MoveTab(1), "Move Tab Right"),
    (Action::AppMenu, "Application Menu"),
];
#[must_use]
pub fn description(action: Action) -> &'static str {
    match action {
        Action::Copy => "Copy selected text to the clipboard.",
        Action::Paste => "Paste from the clipboard into the terminal.",
        Action::NewWindow => "Open a new terminal window.",
        Action::CloseWindow => "Close this window and its tabs.",
        Action::NewTab => "Open a new terminal tab.",
        Action::CloseTab => "Close the current tab.",
        Action::ClearScreen => "Clear the screen and scrollback.",
        Action::Reset => "Reset the terminal to a clean state.",
        Action::Palette => "Search and run a command.",
        Action::Inspector => "Toggle the terminal inspector.",
        Action::Settings => "Edit Voyager7 settings.",
        Action::Open => "Open the configuration file in an editor.",
        Action::Reload => "Reload configuration in all windows.",
        Action::About => "Version, credits and project links.",
        Action::Quit => "Close all windows and quit Voyager7.",
        _ => "Navigate or arrange terminal tabs.",
    }
}
#[must_use]
pub fn filter(bindings: &Bindings, selection: bool, query: &str) -> Vec<Item> {
    let query = query.trim().to_lowercase();
    ITEMS
        .iter()
        .flatten()
        .chain(EXTRA.iter())
        .filter(|(a, title)| {
            (*a != Action::Copy || selection)
                && (title.to_lowercase().contains(&query)
                    || description(*a).to_lowercase().contains(&query)
                    || a.name().contains(&query))
        })
        .map(|(action, title)| Item {
            action: Some(*action),
            label: bindings.menu_label(title, *action),
            enabled: true,
        })
        .collect()
}
#[cfg(test)]
mod filter_tests {
    use super::*;
    #[test]
    fn substring_case_description_and_applicability() {
        let b = Bindings::default();
        assert_eq!(filter(&b, false, "  nEw tAb  ").len(), 1);
        assert_eq!(
            filter(&b, false, "scrollback")[0].action,
            Some(Action::ClearScreen)
        );
        assert!(filter(&b, false, "copy").is_empty());
        assert_eq!(filter(&b, true, "copy").len(), 1);
        assert!(filter(&b, true, "no such command").is_empty());
        assert!(filter(&b, true, "").len() > 16);
    }
}
