use v7_core::notifications::{Notifications, Toast};

#[test]
fn defaults_enable_every_toast_and_progress_surface() {
    let n = Notifications::default();
    assert!(n.clipboard_copy);
    assert!(n.config_reload);
    assert!(n.progress);
    assert!(n.taskbar);
    assert!(n.title_progress);
}

#[test]
fn app_notifications_parses_like_a_ghostty_packed_struct() {
    let mut n = Notifications::default();
    assert!(n.set("app-notifications", "no-clipboard-copy"));
    assert!(!n.clipboard_copy);
    assert!(n.config_reload);
    // Each value starts from the defaults, as a repeated Ghostty key does.
    assert!(n.set("app-notifications", "no-config-reload"));
    assert!(n.clipboard_copy);
    assert!(!n.config_reload);
    assert!(n.set("app-notifications", " no-clipboard-copy , config-reload "));
    assert!(!n.clipboard_copy);
    assert!(n.config_reload);
    assert!(n.set("app-notifications", "false"));
    assert!(!n.clipboard_copy && !n.config_reload);
    assert!(n.set("app-notifications", "true"));
    assert!(n.clipboard_copy && n.config_reload);
    assert!(n.set("app-notifications", "f"));
    assert!(!n.clipboard_copy);
    assert!(n.set("app-notifications", ""));
    assert!(n.clipboard_copy && n.config_reload);
}

#[test]
fn invalid_app_notifications_keep_the_previous_value() {
    let mut n = Notifications::default();
    assert!(n.set("app-notifications", "no-clipboard-copy"));
    for value in [
        "bell",
        "clipboard-copy,bogus",
        "no-",
        "yes",
        "CLIPBOARD-COPY",
    ] {
        assert!(!n.set("app-notifications", value), "{value}");
        assert!(!n.clipboard_copy, "{value}");
    }
}

/// Progress keys, all booleans that default to true.
const PROGRESS_KEYS: [&str; 3] = ["progress-style", "v7-taskbar-progress", "v7-title-progress"];

#[test]
fn progress_keys_are_booleans_with_true_defaults() {
    let mut n = Notifications::default();
    for key in PROGRESS_KEYS {
        assert!(n.set(key, "false"), "{key}");
        assert!(!n.set(key, "maybe"), "{key}");
    }
    assert!(!n.progress && !n.taskbar && !n.title_progress);
    for key in PROGRESS_KEYS {
        assert!(n.set(key, ""), "{key}");
    }
    assert!(n.progress && n.taskbar && n.title_progress);
    assert!(n.set("progress-style", "0"));
    assert!(!n.progress);
    assert!(!n.set("unrelated", "true"));
}

#[test]
fn toasts_follow_their_switch_and_use_ghostty_text() {
    let mut n = Notifications::default();
    assert_eq!(n.toast(Toast::Copied), Some("Copied to clipboard"));
    assert_eq!(n.toast(Toast::Cleared), Some("Cleared clipboard"));
    assert_eq!(n.toast(Toast::Reloaded), Some("Reloaded the configuration"));
    assert!(n.set("app-notifications", "no-clipboard-copy"));
    assert_eq!(n.toast(Toast::Copied), None);
    assert_eq!(n.toast(Toast::Cleared), None);
    assert_eq!(n.toast(Toast::Reloaded), Some("Reloaded the configuration"));
}

#[test]
fn progress_switches_gate_each_surface() {
    let mut n = Notifications::default();
    assert!(n.set("progress-style", "false"));
    // Ghostty ignores every report when progress-style is false.
    assert!(!n.bar() && !n.taskbar_mirror() && !n.titles());
    assert!(n.set("progress-style", "true"));
    assert!(n.set("v7-taskbar-progress", "false"));
    assert!(n.bar() && !n.taskbar_mirror() && n.titles());
    assert!(n.set("v7-title-progress", "false"));
    assert!(!n.titles());
}
