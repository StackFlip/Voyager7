use v7_core::config::Config;
#[test]
fn deferred_includes_optional_repeatable_reset_and_diagnostics() {
    let mut config = Config::default();
    config.file("root/config", b"# comment\nv7-bidi = off\nconfig-file = child\nconfig-file = ?absent\nv7-bidi = implicit\nfont-family=A\nfont-family=B\nfont-family=\nunknown-x=y\n");
    config.includes(|path| match path {
        "root/child" => Ok(b"v7-bidi=off\nconfig-file=child\n".to_vec()),
        _ => Err(2),
    });
    config.classify(&["v7-bidi"]);
    assert_eq!(
        config.entries.last().unwrap(),
        &("v7-bidi".into(), "off".into())
    );
    assert_eq!(
        config
            .entries
            .iter()
            .filter(|(k, _)| k == "font-family")
            .count(),
        3
    );
    assert!(config.diagnostics.iter().any(|d| d.contains("cycle")));
    assert!(!config.diagnostics.iter().any(|d| d.contains("absent")));
    assert_eq!(
        config
            .diagnostics
            .iter()
            .filter(|d| d.contains("font-family"))
            .count(),
        1
    );
    assert!(
        config
            .diagnostics
            .iter()
            .any(|d| d == "unknown-x: unknown key")
    );
}
#[test]
fn comments_are_whole_lines_and_quotes_preserve_hashes() {
    let mut c = Config::default();
    c.file(
        "config",
        b"  # comment\nforeground = #abcdef\ncommand = \"hello # world\"\n",
    );
    assert_eq!(c.entries[0].1, "#abcdef");
    assert_eq!(c.entries[1].1, "hello # world");
}
#[test]
fn cli_quoted_question_mark_path_is_required() {
    let mut c = Config::default();
    c.entry("config-file=\"?literal\"", "");
    c.includes(|path| {
        assert_eq!(path, "?literal");
        Err(2)
    });
    assert!(c.diagnostics.iter().any(|d| d.contains("cannot read")));
}
#[test]
fn includes_expand_the_platform_home() {
    let mut c = Config::default();
    c.home("C:\\Users\\sal");
    c.file("C:\\config", b"config-file=~/next\n");
    c.includes(|path| {
        assert_eq!(path, "C:\\Users\\sal/next");
        Ok(b"v7-bidi=off\n".to_vec())
    });
    assert_eq!(c.entries.last().unwrap().1, "off");
}

#[test]
fn implemented_inventory_reserves_voyager7_namespace() {
    use v7_core::config::{EXTENSION_KEYS, GHOSTTY_KEYS};
    for key in EXTENSION_KEYS
        .iter()
        .chain(v7_core::interaction::KEYS)
        .chain(v7_core::colors::KEYS)
    {
        let ghostty = GHOSTTY_KEYS.binary_search(key).is_ok();
        assert_eq!(key.starts_with("v7-"), !ghostty, "namespace: {key}");
    }
    for key in GHOSTTY_KEYS {
        assert!(
            !key.starts_with("v7-"),
            "Ghostty namespace collision: {key}"
        );
    }
}

#[test]
fn unprefixed_extensions_are_unknown_without_aliases() {
    let mut config = Config::default();
    for key in ["bidi", "bidi-base", "conpty"] {
        config.entry(&format!("{key}=invalid"), "");
    }
    config.classify(v7_core::config::EXTENSION_KEYS);
    assert_eq!(
        config.diagnostics,
        [
            "bidi: unknown key",
            "bidi-base: unknown key",
            "conpty: unknown key",
        ]
    );
}

#[test]
fn legacy_color_switch_is_a_documented_extension() {
    let mut config = Config::default();
    config.file(
        "config",
        b"v7-legacy-default-colors=false\nv7-legacy-default-colors=\n",
    );
    config.classify(v7_core::config::EXTENSION_KEYS);
    assert!(config.diagnostics.is_empty());
    assert_eq!(config.entries[0].1, "false");
    assert_eq!(config.entries[1].1, "");
}

#[test]
fn entries_record_their_source_line() {
    let mut config = v7_core::config::Config::default();
    config.file(
        "C:\\v7\\config",
        b"# comment\r\n\r\nbackground = red\r\nfont-size=x\r\n",
    );
    config.entry("font-size=9", "");
    assert_eq!(
        config.location(0).as_deref(),
        Some("C:\\v7\\config, line 3")
    );
    assert_eq!(
        config.location(1).as_deref(),
        Some("C:\\v7\\config, line 4")
    );
    assert_eq!(config.location(2), None);
}

#[test]
fn nostalgia_keys_are_known_extensions_and_antialias_is_gone() {
    let mut config = Config::default();
    config.file(
        "config",
        b"v7-nostalgia=true\nv7-nostalgia-font=terminal\nnostalgia=true\nv7-font-antialias=false\n",
    );
    config.classify(v7_core::config::EXTENSION_KEYS);
    assert_eq!(
        config.diagnostics,
        ["nostalgia: unknown key", "v7-font-antialias: unknown key"]
    );
}

#[test]
fn paths_resolve_from_their_config_file_as_ghostty_does() {
    let mut config = v7_core::config::Config::default();
    config.home(r"C:\Users\Sal");
    config.file(
        r"C:\Users\Sal\AppData\Roaming\Voyager7\config",
        b"bell-audio-path = sounds\\bell.wav\nbell-audio-path = ?~/ding.wav\nbell-audio-path = D:\\x.mp3\nbell-audio-path = \"quoted dir\\y.wav\"\n",
    );
    let resolved: Vec<_> = (0..4)
        .map(|i| config.path_value(i, &config.entries[i].1.clone()))
        .collect();
    assert_eq!(
        resolved,
        [
            r"C:\Users\Sal\AppData\Roaming\Voyager7\sounds\bell.wav",
            r"?C:\Users\Sal/ding.wav",
            r"D:\x.mp3",
            r"C:\Users\Sal\AppData\Roaming\Voyager7\quoted dir\y.wav",
        ]
    );
    // An empty value stays empty (the default: no file).
    assert_eq!(config.path_value(0, ""), "");
}

const APPLIED_GHOSTTY_KEYS: &[&str] = &[
    "app-notifications",
    "background",
    "background-blur",
    "background-opacity",
    "background-opacity-cells",
    "bell-audio-path",
    "bell-audio-volume",
    "bell-features",
    "class",
    "click-repeat-interval",
    "clipboard-paste-bracketed-safe",
    "clipboard-paste-protection",
    "clipboard-read",
    "clipboard-trim-trailing-spaces",
    "clipboard-write",
    "clipboard-write-limit-bytes",
    "command",
    "config-file",
    "confirm-close-surface",
    "copy-on-select",
    "cursor-color",
    "cursor-opacity",
    "cursor-style",
    "cursor-style-blink",
    "cursor-text",
    "env",
    "focus-follows-mouse",
    "font-family",
    "font-feature",
    "font-size",
    "font-style",
    "font-style-bold",
    "font-style-bold-italic",
    "font-style-italic",
    "font-variation",
    "font-variation-bold",
    "font-variation-bold-italic",
    "font-variation-italic",
    "foreground",
    "gtk-quick-terminal-layer",
    "gtk-quick-terminal-namespace",
    "image-storage-limit",
    "initial-command",
    "keybind",
    "link-osc8",
    "link-previews",
    "link-url",
    "mouse-hide-while-typing",
    "mouse-reporting",
    "mouse-scroll-multiplier",
    "mouse-shift-capture",
    "notify-on-command-finish",
    "notify-on-command-finish-action",
    "notify-on-command-finish-after",
    "palette",
    "progress-style",
    "quick-terminal-animation-duration",
    "quick-terminal-autohide",
    "quick-terminal-keyboard-interactivity",
    "quick-terminal-position",
    "quick-terminal-screen",
    "quick-terminal-size",
    "quick-terminal-space-behavior",
    "quit-after-last-window-closed",
    "resize-overlay",
    "resize-overlay-duration",
    "resize-overlay-position",
    "right-click-action",
    "scroll-to-bottom",
    "scrollback-limit",
    "scrollback-limit-bytes",
    "scrollback-limit-lines",
    "scrollbar",
    "search-background",
    "search-foreground",
    "search-selected-background",
    "search-selected-foreground",
    "selection-background",
    "selection-clear-on-copy",
    "selection-clear-on-typing",
    "selection-foreground",
    "selection-word-chars",
    "shell-integration",
    "shell-integration-features",
    "split-divider-color",
    "split-inherit-working-directory",
    "split-preserve-zoom",
    "tab-inherit-working-directory",
    "term",
    "theme",
    "title",
    "title-report",
    "undo-timeout",
    "unfocused-split-fill",
    "unfocused-split-opacity",
    "vt-xt-checksum-extension",
    "vt-xt-checksum-report",
    "window-decoration",
    "window-height",
    "window-inherit-font-size",
    "window-inherit-working-directory",
    "window-new-tab-position",
    "window-padding-balance",
    "window-padding-color",
    "window-padding-x",
    "window-padding-y",
    "window-position-x",
    "window-position-y",
    "window-save-state",
    "window-show-tab-bar",
    "window-step-resize",
    "window-theme",
    "window-width",
];

/// Every Ghostty config key that Voyager7 implements (including `config-file`,
/// `title` and `window-theme`) must load and classify without any
/// `not supported yet` or `unknown key` diagnostic.
#[test]
fn implemented_ghostty_keys_never_produce_false_warnings() {
    use v7_core::config::{EXTENSION_KEYS, GHOSTTY_KEYS, implemented_keys};

    let implemented = implemented_keys();
    let mut unique = implemented.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(
        unique.len(),
        implemented.len(),
        "duplicate implemented keys"
    );
    for &key in &implemented {
        let in_ghostty = GHOSTTY_KEYS.binary_search(&key).is_ok();
        let in_extensions = EXTENSION_KEYS.contains(&key);
        assert!(in_ghostty ^ in_extensions, "bad namespace: {key}");
    }

    let mut text = String::new();
    for &key in APPLIED_GHOSTTY_KEYS {
        if key == "config-file" {
            text.push_str("config-file = ?optional.ghostty\n");
        } else {
            text.push_str(key);
            text.push_str(" = \n");
        }
    }
    let mut config = Config::default();
    config.file("C:\\v7\\config", text.as_bytes());
    config.includes(|_| Err(2));
    config.classify(&implemented);
    assert!(
        config.diagnostics.is_empty(),
        "false warnings for implemented keys: {:?}",
        config.diagnostics
    );

    // Every implemented Ghostty key must be accounted for in the test list too.
    let mut implemented_ghostty: Vec<&str> = implemented
        .iter()
        .copied()
        .filter(|k| !k.starts_with("v7-"))
        .collect();
    implemented_ghostty.sort_unstable();
    assert_eq!(implemented_ghostty, APPLIED_GHOSTTY_KEYS);

    // Genuinely unimplemented keys in the main file still report "not supported yet".
    let mut pending = Config::default();
    pending.file(
        "C:\\v7\\pending",
        b"bold-color = bright\nfont-family-bold = Consolas\nworking-directory = C:\\\n",
    );
    pending.classify(&implemented);
    assert_eq!(
        pending.diagnostics,
        [
            "bold-color: not supported yet",
            "font-family-bold: not supported yet",
            "working-directory: not supported yet",
        ]
    );
}
