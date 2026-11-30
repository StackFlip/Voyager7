//! Settings layout A: the category tree and the typed editors.
use v7_core::{
    settings_category::{Category, TERMINAL, TREE, category, shows},
    settings_editor::{Kind, defaults_entries, kind, options, step},
};

#[test]
fn every_key_settings_edits_has_a_named_category() {
    let mut seen = Vec::new();
    for (key, _) in defaults_entries() {
        if seen.contains(&key) {
            continue;
        }
        let place = category(&key);
        assert_ne!(place, Category::All, "{key}");
        // Terminal is also the fallback; keys there must be listed on purpose.
        if place == Category::Terminal {
            assert!(
                TERMINAL.contains(&key.as_str()),
                "{key} falls back to Terminal"
            );
        }
        seen.push(key);
    }
    for key in ["window-theme", "background", "palette"] {
        assert_eq!(category(key), Category::Appearance);
    }
    assert_eq!(category("font-family"), Category::Font);
    assert_eq!(category("keybind"), Category::Keybinds);
    assert_eq!(category("v7-default-profile"), Category::Profiles);
    assert_eq!(category("copy-on-select"), Category::Clipboard);
    assert_eq!(category("link-url"), Category::Mouse);
    assert_eq!(category("a-key-added-later"), Category::Terminal);
}

#[test]
fn tree_order_and_the_all_settings_view() {
    let labels: Vec<_> = TREE.iter().map(|c| c.label()).collect();
    assert_eq!(
        labels,
        [
            "Appearance",
            "Font",
            "Window",
            "Tabs",
            "Splits",
            "Keybinds",
            "Profiles",
            "Notifications",
            "Clipboard",
            "Mouse",
            "Terminal",
            "All settings"
        ]
    );
    // Every category but All lists something; Profiles has its own editor.
    for c in TREE {
        assert!(
            defaults_entries().iter().any(|(k, _)| c.contains(k)),
            "{}",
            c.label()
        );
        assert_eq!(c.custom(), c == Category::Profiles);
    }
    // The filter searches within the category, or everything under All.
    assert!(shows(Category::Appearance, "background", "back"));
    assert!(!shows(Category::Font, "background", "back"));
    assert!(shows(Category::All, "background", "back"));
    assert!(shows(Category::Font, "font-size", ""));
    assert!(!shows(Category::All, "font-size", "color"));
}

#[test]
fn typed_editors() {
    assert_eq!(kind("background"), Kind::Color);
    assert_eq!(kind("split-divider-color"), Kind::Color);
    assert_eq!(kind("palette"), Kind::Palette);
    assert_eq!(kind("theme"), Kind::Theme);
    assert_eq!(kind("keybind"), Kind::Keybind);
    assert_eq!(kind("app-notifications"), Kind::Flags);
    assert_eq!(kind("bell-features"), Kind::Flags);
    assert_eq!(kind("split-preserve-zoom"), Kind::Flags);
    assert_eq!(kind("font-feature"), Kind::List);
    assert_eq!(kind("font-family"), Kind::Fonts);
    assert_eq!(kind("window-theme"), Kind::Choice);
    assert_eq!(kind("mouse-reporting"), Kind::Toggle);
    assert_eq!(kind("v7-profiles"), Kind::Toggle);
    assert_eq!(kind("notify-on-command-finish-after"), Kind::Duration);
    assert!(matches!(kind("font-size"), Kind::Number(_)));
    assert!(matches!(kind("unfocused-split-opacity"), Kind::Number(_)));
    assert_eq!(kind("selection-word-chars"), Kind::Text);
    assert_eq!(kind("mouse-scroll-multiplier"), Kind::Text);
    // Every choice editor has options to offer.
    for (key, _) in defaults_entries() {
        if kind(&key) == Kind::Choice {
            assert!(!options(&key).is_empty(), "{key}");
        }
    }
}

#[test]
fn number_steps_snap_clamp_and_keep_ghostty_syntax() {
    assert_eq!(step("font-size", "12", 1).as_deref(), Some("13"));
    assert_eq!(step("font-size", "12", -1).as_deref(), Some("11"));
    assert_eq!(step("font-size", "12.5", 1).as_deref(), Some("13"));
    assert_eq!(step("font-size", "12.5", -1).as_deref(), Some("12"));
    assert_eq!(step("font-size", "1", -1).as_deref(), Some("1"));
    assert_eq!(step("font-size", "nonsense", 1).as_deref(), Some("2"));
    assert_eq!(
        step("unfocused-split-opacity", "0.7", 1).as_deref(),
        Some("0.75")
    );
    assert_eq!(
        step("unfocused-split-opacity", "1", 1).as_deref(),
        Some("1")
    );
    assert_eq!(
        step("unfocused-split-opacity", "0.15", -1).as_deref(),
        Some("0.15")
    );
    assert_eq!(step("bell-audio-volume", "0.5", -2).as_deref(), Some("0.4"));
    assert_eq!(
        step("clipboard-write-limit-bytes", "67108864", 1).as_deref(),
        Some("68157440")
    );
    assert_eq!(step("background", "#000000", 1), None);
    for value in ["13", "11", "0.75"] {
        let key = if value.contains('.') {
            "unfocused-split-opacity"
        } else {
            "font-size"
        };
        assert!(v7_core::settings_editor::valid(key, value), "{value}");
    }
}

#[test]
fn duration_steps_use_seconds_then_milliseconds() {
    let at = |value, delta| step("notify-on-command-finish-after", value, delta);
    assert_eq!(at("5s", 1).as_deref(), Some("6s"));
    assert_eq!(at("5s", -1).as_deref(), Some("4s"));
    assert_eq!(at("1m", 1).as_deref(), Some("1m 1s"));
    assert_eq!(at("1s", -1).as_deref(), Some("950ms"));
    assert_eq!(at("950ms", 1).as_deref(), Some("1s"));
    assert_eq!(at("1s", 1).as_deref(), Some("2s"));
    assert_eq!(at("50ms", -1).as_deref(), Some("0"));
    assert_eq!(at("0", -1).as_deref(), Some("0"));
    assert_eq!(
        step("resize-overlay-duration", "750ms", 1).as_deref(),
        Some("800ms")
    );
    for value in ["6s", "1m 1s", "950ms", "0"] {
        assert!(
            v7_core::settings_editor::valid("notify-on-command-finish-after", value),
            "{value}"
        );
    }
}

#[test]
fn flag_lists_are_check_boxes() {
    use v7_core::settings_editor::{flag_states, flag_value, flags};
    let key = "app-notifications";
    assert_eq!(flags(key).len(), 2);
    assert_eq!(flag_states(key, ""), [true, true]);
    assert_eq!(flag_states(key, "false"), [false, false]);
    assert_eq!(flag_states(key, "no-clipboard-copy"), [false, true]);
    assert_eq!(
        flag_value(key, &[false, true]),
        "no-clipboard-copy,config-reload"
    );
    assert_eq!(
        flag_states("bell-features", "audio,no-title"),
        [false, true, true, false, false]
    );
    // Every key with flags writes a value its parser accepts.
    for key in [
        "app-notifications",
        "bell-features",
        "notify-on-command-finish-action",
        "split-preserve-zoom",
        "shell-integration-features",
    ] {
        let defaults: Vec<bool> = flags(key).iter().map(|(_, on)| *on).collect();
        let value = flag_value(key, &defaults);
        assert!(
            v7_core::settings_editor::valid(key, &value),
            "{key}={value}"
        );
        assert_eq!(flag_states(key, &value), defaults);
        let flipped: Vec<bool> = defaults.iter().map(|on| !on).collect();
        assert!(
            v7_core::settings_editor::valid(key, &flag_value(key, &flipped)),
            "{key}"
        );
    }
}
