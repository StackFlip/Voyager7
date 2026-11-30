//! `+list-actions` (ADR 0010): the keybind actions Voyager7 implements,
//! derived from [`Action::ALL`] and the parser so the list cannot go stale.
//! Ghostty's actions keep Ghostty's order; Voyager7's own `v7_` actions follow.
extern crate alloc;
use crate::bindings::Action;
use alloc::{string::String, vec::Vec};

#[path = "ghostty_actions.rs"]
mod ghostty;
pub use ghostty::GHOSTTY_ACTIONS;

/// Actions whose parameter is free text, so [`Action::ALL`] holds no
/// sample of them; their text lives in `Bindings`.
pub const TEXT_ACTIONS: [&str; 7] = [
    "text",
    "csi",
    "esc",
    "search",
    "set_surface_title",
    "set_tab_title",
    "set_window_title",
];

/// Every action name a keybinding accepts, without its `:parameter`, in
/// `+list-actions` order.
#[must_use]
pub fn implemented() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = Vec::from(["unbind"]);
    for action in Action::ALL {
        let name = action.name();
        names.push(name.split_once(':').map_or(name, |(base, _)| base));
    }
    names.extend(TEXT_ACTIONS);
    let mut listed: Vec<&'static str> = GHOSTTY_ACTIONS
        .iter()
        .copied()
        .filter(|name| names.contains(name))
        .collect();
    for name in names {
        if !listed.contains(&name) {
            listed.push(name);
        }
    }
    listed
}

/// Ghostty's actions that Voyager7 does not implement yet, in Ghostty's order.
#[must_use]
pub fn missing() -> Vec<&'static str> {
    let implemented = implemented();
    GHOSTTY_ACTIONS
        .iter()
        .copied()
        .filter(|name| !implemented.contains(name))
        .collect()
}

/// Documentation for Voyager7's own actions; Ghostty's come from its source.
#[must_use]
pub fn documentation(name: &str) -> Option<&'static str> {
    Some(match name {
        "v7_app_menu" => {
            "Open the ☰ menu at the left of the tab bar, as clicking it does.\n\
             Shift+F10 by default."
        }
        "v7_focus_app_menu" => {
            "Give the ☰ menu button the keyboard focus, as a menu bar takes it.\n\
             Alt alone does this; F10 stays a terminal key unless bound."
        }
        "v7_about" => "Open the About Voyager7 window.",
        "v7_open_settings" => "Open the Settings window. Ctrl+, by default.",
        "v7_new_tab_profile" => {
            "Open a new tab with the Nth visible profile, counting from 1 in menu\n\
             order: v7_new_tab_profile:2. Ctrl+Shift+1 to 9 by default."
        }
        "v7_new_split_profile" => {
            "Split the focused pane with the Nth visible profile, in Ghostty's\n\
             auto direction: v7_new_split_profile:1."
        }
        "v7_new_window_profile" => {
            "Open a new window with the Nth visible profile: v7_new_window_profile:1."
        }
        "v7_open_profile_menu" => {
            "Open the new tab profile menu (the ▾ button beside +).\n\
             Ctrl+Shift+Space by default."
        }
        "v7_copy_version_info" => {
            "Copy the report of voyager7 +version --full to the clipboard, for a\n\
             bug report. Unbound by default; it is in the command palette."
        }
        "v7_toggle_mark_mode" => {
            "Select text with the keyboard (Windows Terminal's mark mode), starting\n\
             at the cursor or with the current selection. Arrows, Home, End, PgUp\n\
             and PgDn move the mark; with Shift they extend the selection, with\n\
             Ctrl+Left/Right by word, with Alt+Shift as a block. Enter copies,\n\
             Esc cancels. Ctrl+Shift+M by default."
        }
        _ => return None,
    })
}

/// `+list-actions` output. With `docs`, each name is followed by its
/// documentation, indented two spaces, and entries are separated by a blank
/// line, as Ghostty's plain-text help generator writes them. `ghostty_docs`
/// looks up the documentation Ghostty's source gives an action.
#[must_use]
pub fn text<'a>(docs: bool, ghostty_docs: impl Fn(&str) -> Option<&'a str>) -> String {
    let mut out = String::new();
    for (index, name) in implemented().into_iter().enumerate() {
        if !docs {
            out.push_str(name);
            out.push('\n');
            continue;
        }
        if index > 0 {
            out.push('\n');
        }
        out.push_str(name);
        out.push_str(":\n");
        let doc = documentation(name)
            .or_else(|| ghostty_docs(name))
            .unwrap_or_default();
        let doc = doc.strip_suffix('\n').unwrap_or(doc);
        for line in doc.split('\n').filter(|_| !doc.is_empty()) {
            out.push_str("  ");
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::{format, string::ToString};

    /// Parameters that cover every parameterized action Voyager7 parses.
    const PROBES: [&str; 13] = [
        "", "1", "-1", "0.5", "x", "next", "right", "right,10", "toggle", "this", "copy", "plain",
        "left",
    ];

    fn parses(name: &str) -> bool {
        PROBES.iter().any(|probe| {
            let text = if probe.is_empty() {
                name.to_string()
            } else {
                format!("{name}:{probe}")
            };
            Action::parse(&text).is_some()
        })
    }

    #[test]
    fn lists_exactly_the_ghostty_actions_that_parse() {
        let listed = implemented();
        for name in GHOSTTY_ACTIONS {
            assert_eq!(listed.contains(name), parses(name), "{name}");
        }
        for name in &listed {
            assert!(parses(name), "{name}");
            if !GHOSTTY_ACTIONS.contains(name) {
                assert!(name.starts_with("v7_"), "{name}");
                assert!(documentation(name).is_some(), "{name}");
            }
        }
        let mut unique = listed.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), listed.len());
    }

    #[test]
    fn keeps_ghostty_order_then_voyager7_actions() {
        let listed = implemented();
        assert_eq!(listed.first(), Some(&"ignore"));
        let positions: Vec<usize> = listed
            .iter()
            .filter_map(|n| GHOSTTY_ACTIONS.iter().position(|g| g == n))
            .collect();
        assert!(positions.is_sorted());
        let first_v7 = listed.iter().position(|n| n.starts_with("v7_")).unwrap();
        assert!(listed[first_v7..].iter().all(|n| n.starts_with("v7_")));
        let missing = missing();
        assert!(missing.contains(&"crash"));
        assert!(!missing.contains(&"copy_to_clipboard"));
        assert_eq!(missing.len() + first_v7, GHOSTTY_ACTIONS.len());
    }

    #[test]
    fn the_settings_drop_down_offers_the_same_actions() {
        let mut catalog: Vec<String> = crate::keybind_editor::catalog()
            .into_iter()
            .map(|c| String::from(c.name.split(':').next().unwrap()))
            .collect();
        catalog.push("unbind".into());
        catalog.sort_unstable();
        catalog.dedup();
        let mut listed: Vec<String> = implemented().into_iter().map(String::from).collect();
        listed.sort_unstable();
        assert_eq!(catalog, listed);
    }

    #[test]
    fn writes_ghostty_plain_text_docs() {
        let docs = text(true, |name| {
            (name == "ignore").then_some("Ignore it.\n\nReally.\n")
        });
        assert!(docs.starts_with("ignore:\n  Ignore it.\n  \n  Really.\n\nunbind:\n"));
        assert!(docs.contains("\nv7_about:\n  Open the About Voyager7 window.\n"));
        assert!(!docs.ends_with("\n\n"));
        let plain = text(false, |_| None);
        assert!(plain.starts_with("ignore\nunbind\n"));
        assert!(plain.contains("\ncopy_to_clipboard\n"));
        assert!(!plain.contains(':'));
    }
}
