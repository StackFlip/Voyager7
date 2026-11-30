use v7_core::{
    config::Config,
    settings_editor::{Editor, choices, valid},
};
fn model(source: &str) -> Editor {
    let mut config = Config::default();
    config.file("primary", source.as_bytes());
    config.includes(|_| Ok(b"foreground=blue\n".to_vec()));
    Editor::new(
        &config,
        vec![
            ("background".into(), "#282c34".into()),
            ("foreground".into(), "#ffffff".into()),
            ("font-size".into(), "12".into()),
            ("keybind".into(), String::new()),
        ],
        Some(source.as_bytes().to_vec()),
    )
}
#[test]
fn tracks_effective_values_sources_defaults_and_conflicts() {
    let m = model("background=red\nconfig-file=secondary\n");
    let row = |key: &str| m.rows.iter().find(|r| r.key == key).unwrap();
    assert_eq!(row("foreground").source, "secondary");
    assert_eq!(row("foreground").value, "#0000ff");
    assert_eq!(row("font-size").source, "default");
    assert_eq!(row("font-size").value, "12");
    assert!(!m.changed(m.original.as_deref()));
    assert!(m.changed(Some(b"background=green\n")));
    assert!(m.changed(None));
}
#[test]
fn staged_validation_and_reset_preserve_unrelated_bytes() {
    let source = "\u{feff}# owner comment\r\nbackground=red\r\nunknown = keep\r\nfont-size=12\r\n";
    let mut m = model(source);
    m.rows
        .iter_mut()
        .find(|r| r.key == "font-size")
        .unwrap()
        .staged = Some(Some("invalid".into()));
    assert_eq!(
        m.render().unwrap_err(),
        "font-size: invalid value \"invalid\". Expected a size in points, such as 12."
    );
    assert_eq!(m.original.as_deref(), Some(source.as_bytes()));
    m.rows
        .iter_mut()
        .find(|r| r.key == "font-size")
        .unwrap()
        .staged = Some(Some("18".into()));
    m.rows
        .iter_mut()
        .find(|r| r.key == "background")
        .unwrap()
        .staged = Some(None);
    assert_eq!(
        m.render().unwrap(),
        "\u{feff}# owner comment\r\nunknown = keep\r\nfont-size = 18\r\n"
    );
}
#[test]
fn validates_actual_types_and_enumerations() {
    for (key, yes, no) in [
        ("background", "#123456", "#xyz"),
        ("palette", "1=red\n2=blue", "256=red"),
        ("theme", "light:3024 Day,dark:Abandoned", "light:x"),
        ("font-size", "18", "NaN"),
        ("font-feature", "-liga\ncalt=1", "xx"),
        ("keybind", "ctrl+a=ignore", "ctrl+a=unknown"),
        ("clipboard-write-limit-bytes", "unlimited", "-1"),
        ("mouse-scroll-multiplier", "discrete:2,precision:1", "bad"),
        ("v7-conpty", "system", "bad"),
        (
            "app-notifications",
            "no-clipboard-copy,config-reload",
            "toast",
        ),
        ("progress-style", "false", "off"),
        ("v7-title-progress", "true", "yes"),
        ("v7-taskbar-tabs", "false", "off"),
    ] {
        assert!(valid(key, yes), "{key}");
        assert!(!valid(key, no), "{key}");
    }
    for key in [
        "v7-bidi",
        "v7-bidi-base",
        "v7-conpty",
        "mouse-shift-capture",
        "copy-on-select",
        "clipboard-read",
        "clipboard-write",
        "right-click-action",
        "selection-clear-on-typing",
        "v7-taskbar-tabs",
    ] {
        for choice in choices(key) {
            assert!(valid(key, choice), "{key}: {choice}");
        }
    }
    assert!(!valid("font-family", "x\0y"));
    assert!(!valid("font-size", "12\nbackground=red"));
}
#[test]
fn repeatable_list_stays_at_last_position() {
    assert_eq!(
        v7_core::config_edit::edit_list(
            "\u{feff}# a\r\nkeybind=clear\r\n# b\r\nkeybind=ctrl+x=ignore\r\nother=x",
            "keybind",
            &["clear", "ctrl+a=ignore"]
        )
        .unwrap(),
        "\u{feff}# a\r\n# b\r\nkeybind = clear\r\nkeybind = ctrl+a=ignore\r\nother=x"
    );
}

#[test]
fn defaults_cover_exactly_the_implemented_inventory() {
    let mut keys = Vec::from(v7_core::config::EXTENSION_KEYS);
    keys.extend_from_slice(v7_core::interaction::KEYS);
    keys.extend_from_slice(v7_core::colors::KEYS);
    keys.extend_from_slice(v7_core::font_config::KEYS);
    keys.extend_from_slice(&v7_core::splits::KEYS);
    keys.extend_from_slice(&v7_core::command_finish::KEYS);
    // `v7-window-save-scrollback` is an extension key, already listed.
    keys.extend(
        v7_core::window_config::KEYS
            .iter()
            .filter(|key| !v7_core::config::EXTENSION_KEYS.contains(key)),
    );
    keys.extend_from_slice(&[
        "keybind",
        "class",
        "shell-integration",
        "shell-integration-features",
        "tab-inherit-working-directory",
        "window-inherit-working-directory",
        "window-inherit-font-size",
        "quit-after-last-window-closed",
        "window-show-tab-bar",
        "window-theme",
        "app-notifications",
        "progress-style",
        "command",
        "initial-command",
        "theme",
        "scrollback-limit-bytes",
        "scrollback-limit-lines",
        v7_core::env::KEY,
    ]);
    keys.extend_from_slice(&v7_core::cursor_config::KEYS);
    keys.extend_from_slice(&v7_core::terminal_options::KEYS);
    // Profile metadata lives in profile files, not the main file's rows.
    keys.retain(|key| !v7_core::profiles::FILE_KEYS.contains(key));
    keys.sort_unstable();
    // `v7-clipboard-paste-trim` is an extension key in the interaction group.
    keys.dedup();
    let m = Editor::new(
        &Config::default(),
        v7_core::settings_editor::defaults_entries(),
        None,
    );
    assert_eq!(
        m.rows.iter().map(|r| r.key.as_str()).collect::<Vec<_>>(),
        keys
    );
    // The palette holds only the lines a file sets (none here), so
    // Settings never writes Ghostty's defaults over a theme.
    assert_eq!(
        m.rows.iter().find(|r| r.key == "palette").unwrap().value,
        ""
    );
    for row in &m.rows {
        assert!(valid(&row.key, &row.value), "{}", row.key);
    }
}

#[test]
fn boolean_aliases_display_the_effective_value() {
    let mut c = Config::default();
    c.file("alias", b"mouse-reporting=0\nselection-clear-on-copy=T\n");
    let m = Editor::new(&c, v7_core::settings_editor::defaults_entries(), None);
    assert_eq!(
        m.rows
            .iter()
            .find(|r| r.key == "mouse-reporting")
            .unwrap()
            .value,
        "false"
    );
    assert_eq!(
        m.rows
            .iter()
            .find(|r| r.key == "selection-clear-on-copy")
            .unwrap()
            .value,
        "true"
    );
}

#[test]
fn palette_keeps_only_the_lines_written_and_writes_back_only_those() {
    let original = b"theme = Dracula\npalette = 1=red\npalette = 4=#abcdef\n";
    let mut c = Config::default();
    c.file("config", original);
    let mut m = Editor::new(
        &c,
        v7_core::settings_editor::defaults_entries(),
        Some(original.to_vec()),
    );
    let row = m.rows.iter_mut().find(|r| r.key == "palette").unwrap();
    assert_eq!(row.value, "1=red\n4=#abcdef");
    let lines = v7_core::theme_picker::set_palette(&row.value, 1, Some([0, 0x11, 0x22]));
    row.stage(lines);
    let text = m.render().unwrap();
    assert!(
        text.contains("palette = 1=#001122\npalette = 4=#abcdef\n"),
        "{text}"
    );
    assert_eq!(text.matches("palette").count(), 2, "{text}");
}

#[test]
fn edited_text_round_trips_whitespace_and_literal_quotes() {
    let mut m = Editor::new(
        &Config::default(),
        v7_core::settings_editor::defaults_entries(),
        None,
    );
    let value = m
        .rows
        .iter()
        .find(|r| r.key == "selection-word-chars")
        .unwrap()
        .value
        .clone();
    let mut interaction = v7_core::interaction::Interaction::default();
    assert!(interaction.set("selection-word-chars", &value));
    assert_eq!(
        interaction.boundaries,
        v7_core::interaction::Interaction::default().boundaries
    );
    for value in [" space ", "\"quote\"", "\\t '"] {
        m.rows
            .iter_mut()
            .find(|r| r.key == "selection-word-chars")
            .unwrap()
            .staged = Some(Some(value.into()));
        m.rows
            .iter_mut()
            .find(|r| r.key == "font-family")
            .unwrap()
            .staged = Some(Some(format!("{value}\nConsolas")));
        let mut c = Config::default();
        c.file("round-trip", m.render().unwrap().as_bytes());
        assert!(
            c.entries
                .contains(&("selection-word-chars".into(), value.into()))
        );
        assert!(c.entries.contains(&("font-family".into(), value.into())));
        assert!(
            c.entries
                .contains(&("font-family".into(), "Consolas".into()))
        );
    }
}

#[test]
fn source_labels_and_expectations_are_human() {
    use v7_core::settings_editor::{expected, invalid, source_label};
    assert_eq!(source_label("default"), "Default");
    assert_eq!(source_label("CLI override"), "Command line");
    assert_eq!(source_label("C:\\v7\\config"), "config");
    assert_eq!(source_label("C:\\a\\config; C:\\a\\theme"), "config, theme");
    assert_eq!(expected("v7-bidi"), "one of: implicit, off");
    assert!(invalid("palette", &"x".repeat(100)).contains(&format!("\"{}…\"", "x".repeat(64))));
}

#[test]
fn window_theme_offers_four_labelled_choices_and_accepts_all() {
    use v7_core::settings_editor::selected;
    let options = v7_core::settings_editor::options("window-theme");
    assert_eq!(
        options,
        [
            ("auto", "Automatic"),
            ("system", "Windows theme"),
            ("dark", "Dark"),
            ("light", "Light")
        ]
    );
    for value in ["auto", "system", "light", "dark", "ghostty", ""] {
        assert!(valid("window-theme", value), "{value}");
    }
    assert!(!valid("window-theme", "windows"));
    // The default, its empty reset and `ghostty` (auto on Windows) show as
    // Automatic; the rest as themselves.
    for (value, index) in [
        ("auto", 0),
        ("", 0),
        ("ghostty", 0),
        ("system", 1),
        ("dark", 2),
        ("light", 3),
    ] {
        assert_eq!(selected("window-theme", value), Some(index), "{value}");
    }
    assert_eq!(selected("window-theme", "windows"), None);
    assert_eq!(selected("v7-bidi", "off"), Some(1));
    assert_eq!(
        v7_core::settings_editor::options("v7-bidi"),
        [("implicit", "implicit"), ("off", "off")]
    );
}
