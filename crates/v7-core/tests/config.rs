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
