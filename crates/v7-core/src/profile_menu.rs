//! Profile rows for the ▾ dropdown, the terminal context menu and the
//! Command Palette (ADR 0013, "Interface").
extern crate alloc;
use crate::app_menu::{Item, Menu};
use crate::bindings::{Action, Bindings};
use crate::profiles::Profiles;
use alloc::{string::String, vec::Vec};

/// The palette's "New Tab…": it lists the profiles instead of running.
/// Position 0 never names a profile, so no key binding can produce it.
pub const PICK_TAB: Action = Action::NewTabProfile(0);
/// The palette's "Split…".
pub const PICK_SPLIT: Action = Action::NewSplitProfile(0);

/// One row per visible profile; `make(n)` is the action for the Nth.
/// Menu labels escape `&`; palette labels are shown as written.
#[must_use]
pub fn rows(
    bindings: &Bindings,
    profiles: &Profiles,
    make: fn(u16) -> Action,
    menu: bool,
) -> Vec<Item> {
    let mut items = Vec::new();
    if !profiles.enabled {
        return items;
    }
    for (position, (_, profile)) in profiles.visible().enumerate() {
        let Ok(n) = u16::try_from(position + 1) else {
            break;
        };
        let action = make(n);
        let name = if menu {
            profile.name.replace('&', "&&")
        } else {
            profile.name.clone()
        };
        items.push(Item {
            action: Some(action),
            label: bindings.menu_label(&name, action),
            enabled: true,
            checked: false,
        });
    }
    items
}
/// The ▾ beside + (Windows Terminal's new-tab dropdown): the profiles, then
/// Settings, Command Palette and About.
#[must_use]
pub fn dropdown(bindings: &Bindings, profiles: &Profiles) -> Vec<Item> {
    let mut items = rows(bindings, profiles, Action::NewTabProfile, true);
    items.push(Item {
        action: None,
        label: String::new(),
        enabled: false,
        checked: false,
    });
    for (action, title) in [
        (Action::Settings, "&Settings…"),
        (Action::Palette, "Co&mmand Palette"),
        (Action::About, "&About Voyager7"),
    ] {
        items.push(Item {
            action: Some(action),
            label: bindings.menu_label(title, action),
            enabled: true,
            checked: false,
        });
    }
    items
}
/// End the context menu's Tab and Split submenus with one row per profile.
pub fn extend_context(menu: &mut Menu, bindings: &Bindings, profiles: &Profiles) {
    let targets = [
        (Action::NewTab, Action::NewTabProfile as fn(u16) -> Action),
        (crate::app_menu::SPLIT_MENU, Action::NewSplitProfile),
    ];
    for (opener, make) in targets {
        let Some(at) = menu.items.iter().position(|i| i.action == Some(opener)) else {
            continue;
        };
        let rows = rows(bindings, profiles, make, true);
        if rows.is_empty() {
            continue;
        }
        if let Some((_, submenu)) = menu.submenus.iter_mut().find(|(row, _)| *row == at) {
            submenu.push(Item {
                action: None,
                label: String::new(),
                enabled: false,
                checked: false,
            });
            submenu.extend(rows);
        }
    }
}
/// The palette's "New Tab…" and "Split…" rows, when there are profiles.
#[must_use]
pub fn palette_entries(profiles: &Profiles, query: &str) -> Vec<Item> {
    let mut items = Vec::new();
    if !profiles.enabled || profiles.visible().next().is_none() {
        return items;
    }
    let query = query.trim().to_lowercase();
    for (action, title) in [(PICK_TAB, "New Tab…"), (PICK_SPLIT, "Split…")] {
        let matched = query.is_empty()
            || title.to_lowercase().contains(&query)
            || description(action).to_lowercase().contains(&query);
        if matched {
            items.push(Item {
                action: Some(action),
                label: String::from(title),
                enabled: true,
                checked: false,
            });
        }
    }
    items
}
/// The profiles a palette pick lists, matching `query` by name.
#[must_use]
pub fn palette_rows(
    bindings: &Bindings,
    profiles: &Profiles,
    pick: Action,
    query: &str,
) -> Vec<Item> {
    let make = if pick == PICK_SPLIT {
        Action::NewSplitProfile
    } else {
        Action::NewTabProfile
    };
    let query = query.trim().to_lowercase();
    rows(bindings, profiles, make, false)
        .into_iter()
        .filter(|item| query.is_empty() || item.label.to_lowercase().contains(&query))
        .collect()
}
/// The palette description of a pick row.
#[must_use]
pub fn description(action: Action) -> &'static str {
    match action {
        Action::NewTabProfile(0) => "Choose a profile and open a new tab with it.",
        Action::NewSplitProfile(0) => "Choose a profile and split the terminal with it.",
        Action::NewTabProfile(_) => "Open a new tab with this profile.",
        Action::NewSplitProfile(_) => "Split the terminal with this profile.",
        Action::NewWindowProfile(_) => "Open a new window with this profile.",
        Action::ProfileMenu => "Show the profiles beside the new tab button.",
        _ => "Run this command.",
    }
}
/// The profile a profile action starts, for its icon and command line.
#[must_use]
pub fn profile(profiles: &Profiles, action: Action) -> Option<&crate::profiles::Profile> {
    match action {
        Action::NewTabProfile(n) | Action::NewSplitProfile(n) | Action::NewWindowProfile(n) => {
            profiles.nth(n)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{Detected, Directory, ProfileConfig};
    use alloc::vec;

    fn profiles() -> Profiles {
        let mut config = ProfileConfig::default();
        assert!(config.set("v7-profiles", "true"));

        let detected = vec![Detected {
            name: "Command Prompt".into(),
            command: "cmd.exe".into(),
            icon: None,
            directory: Directory::Inherit,
        }];
        let files = [
            crate::profiles::ProfileFile {
                key: "Hidden".into(),
                hidden: Some(true),
                ..Default::default()
            },
            crate::profiles::ProfileFile {
                key: "R&D".into(),
                command: Some("pwsh.exe".into()),
                ..Default::default()
            },
        ];
        Profiles::resolve(&config, &detected, &files, "cmd.exe")
    }
    fn labels(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.label.as_str()).collect()
    }

    #[test]
    fn dropdown_lists_visible_profiles_with_their_keys() {
        let b = Bindings::default();
        let items = dropdown(&b, &profiles());
        assert_eq!(
            labels(&items),
            [
                "Command Prompt\tCtrl+Shift+1",
                "R&&D\tCtrl+Shift+2",
                "",
                "&Settings…\tCtrl+,",
                "Co&mmand Palette\tCtrl+Shift+P",
                "&About Voyager7",
            ]
        );
        assert_eq!(items[1].action, Some(Action::NewTabProfile(2)));
        let p = profiles();
        assert_eq!(profile(&p, Action::NewTabProfile(2)).unwrap().key, "R&D");
        assert!(profile(&p, Action::NewTabProfile(3)).is_none());
    }

    #[test]
    fn context_submenus_end_with_profiles() {
        let b = Bindings::default();
        let mut menu = crate::app_menu::context(&b, false, false);
        extend_context(&mut menu, &b, &profiles());
        let tab = menu.items.iter().position(|i| i.label == "&Tab").unwrap();
        let (_, rows) = menu.submenus.iter().find(|(at, _)| *at == tab).unwrap();
        assert_eq!(
            labels(rows),
            [
                "Chan&ge Tab Title…",
                "New &Tab\tCtrl+Shift+T",
                "Close Ta&b\tCtrl+Shift+W",
                "",
                "Command Prompt\tCtrl+Shift+1",
                "R&&D\tCtrl+Shift+2",
            ]
        );
        let split = menu.items.iter().position(|i| i.label == "&Split").unwrap();
        let (_, rows) = menu.submenus.iter().find(|(at, _)| *at == split).unwrap();
        assert_eq!(
            rows.last().unwrap().action,
            Some(Action::NewSplitProfile(2))
        );
        // Without profiles the menu is Ghostty's.
        let mut plain = crate::app_menu::context(&b, false, false);
        let off = Profiles::default();
        extend_context(&mut plain, &b, &off);
        assert!(
            plain
                .submenus
                .iter()
                .all(|(_, r)| r.iter().all(|i| i.action.is_some()))
        );
    }

    #[test]
    fn the_palette_picks_a_profile_in_two_steps() {
        let b = Bindings::default();
        let p = profiles();
        assert_eq!(labels(&palette_entries(&p, "")), ["New Tab…", "Split…"]);
        assert_eq!(labels(&palette_entries(&p, "split")), ["Split…"]);
        assert_eq!(
            labels(&palette_entries(&p, "profile")),
            ["New Tab…", "Split…"]
        );
        assert!(palette_entries(&Profiles::default(), "").is_empty());
        let rows = palette_rows(&b, &p, PICK_SPLIT, "r&d");
        assert_eq!(labels(&rows), ["R&D"]);
        assert_eq!(rows[0].action, Some(Action::NewSplitProfile(2)));
        assert_eq!(palette_rows(&b, &p, PICK_TAB, "").len(), 2);
        assert_eq!(Action::parse("v7_new_tab_profile:0"), None);
    }
}
