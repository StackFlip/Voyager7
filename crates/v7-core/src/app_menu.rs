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
/// One accurate line per command, shown under its title in the palette and
/// searched by the filter. Every palette command has its own text.
#[must_use]
pub fn description(action: Action) -> &'static str {
    match action {
        Action::Copy => "Copy the selected text to the clipboard.",
        Action::Paste => "Paste the clipboard text into the terminal.",
        Action::NewWindow => "Open a new Voyager7 window.",
        Action::CloseWindow => "Close this window and every tab in it.",
        Action::NewTab => "Open a new tab in this window.",
        Action::CloseTab => "Close the current tab.",
        Action::ClearScreen => "Erase the screen and scrollback (not in full-screen apps).",
        Action::Reset => "Reset the terminal's modes, colors and screen.",
        Action::Palette => "Search for a command and run it.",
        Action::Inspector => "Show or hide the Terminal Inspector.",
        Action::Settings => "View and change settings in the Settings window.",
        Action::Open => "Open the configuration file in your text editor.",
        Action::Reload => "Reload the configuration file in every window.",
        Action::About => "Show the version, credits and project links.",
        Action::Quit => "Close every window and quit Voyager7.",
        Action::NextTab => "Switch to the tab on the right, wrapping to the first.",
        Action::PreviousTab => "Switch to the tab on the left, wrapping to the last.",
        Action::LastTab => "Switch to the rightmost tab.",
        Action::MoveTab(offset) if offset < 0 => "Move the current tab one place to the left.",
        Action::MoveTab(_) => "Move the current tab one place to the right.",
        Action::AppMenu => "Open the application menu.",
        Action::GotoTab(_) => "Switch to the tab with this number.",
        _ => "Run this command.",
    }
}
#[must_use]
pub fn filter(bindings: &Bindings, selection: bool, query: &str) -> Vec<Item> {
    let query = query.trim().to_lowercase();
    let items = ITEMS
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
        .collect::<Vec<_>>();
    // Title matches first; description and action-name matches after, in order.
    let (mut first, rest): (Vec<Item>, Vec<Item>) = items.into_iter().partition(|item| {
        item.label
            .split('\t')
            .next()
            .unwrap_or_default()
            .to_lowercase()
            .contains(&query)
    });
    first.extend(rest);
    first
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
        // "Close Window" matches "tab" only through its description.
        let tabs = filter(&b, false, "tab");
        assert_eq!(tabs[0].action, Some(Action::NewTab));
        assert_eq!(tabs.last().unwrap().action, Some(Action::CloseWindow));
        assert!(tabs.iter().any(|i| i.label == "Next Tab\tCtrl+PgDn"));
        // Every palette command has its own description.
        let all = filter(&b, true, "");
        let mut seen: Vec<&str> = all
            .iter()
            .filter_map(|i| i.action)
            .map(description)
            .collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), all.len());
        assert!(!seen.contains(&"Run this command."));
    }
}
