extern crate alloc;
#[path = "../../crates/voyager7/src/settings_values.rs"]
#[allow(dead_code)]
mod settings;
use settings::Settings;
use v7_core::config::Config;
/// Invalid values do not make this an error; they are in `errors`.
fn load(text: &[u8]) -> Result<Settings, String> {
    let mut config = Config::default();
    config.file("config", text);
    Settings::from_config(config)
}
/// The configuration, or its invalid values as the Settings editor sees them.
fn parse(text: &[u8]) -> Result<Settings, String> {
    let settings = load(text)?;
    if settings.errors.is_empty() {
        Ok(settings)
    } else {
        Err(settings.errors)
    }
}
#[test]
fn invalid_values_are_ignored_and_reported() {
    // Ghostty: the rest of the configuration applies, the bad key keeps its
    // previous value, and the problem is a diagnostic.
    let applied = load(b"background=#aabbcc\nfont-size=14\nfont-size=invalid\n").unwrap();
    assert_eq!(applied.colors.background, [0xaa, 0xbb, 0xcc]);
    assert_eq!(applied.font.size.to_bits(), 14.0_f32.to_bits());
    assert!(applied.errors.contains("font-size"), "{}", applied.errors);
    assert!(applied.diagnostics.contains("font-size"));
    assert!(parse(b"foreground=bad-color").is_err());
    assert!(parse(b"clipboard-read=bad").is_err());
    assert!(parse(b"keybind=ctrl+madeup=reload_config").is_err());
    let warnings = parse(b"keybind=ctrl+x=new_action\nunknown-key=yes\n").unwrap();
    assert!(warnings.diagnostics.contains("unsupported action"));
    assert!(warnings.diagnostics.contains("unknown key"));
}
#[test]
fn font_change_changes_grid_without_using_goldens() {
    use v7_core::{
        ColumnCount, DisplayScale, FontMetrics, Geometry, GridSize, LogicalPx, RowCount,
        ViewportOrigin,
    };
    let font = parse(b"font-family=Consolas\nfont-size=24\nfont-feature=-liga\n")
        .unwrap()
        .font;
    assert_eq!(font.family, "Consolas");
    assert_eq!(font.features, [("liga".into(), 0)]);
    let grid = |size: f32| {
        Geometry::new(
            FontMetrics {
                advance: LogicalPx(f64::from(size) / 2.0),
                ascent: LogicalPx(f64::from(size)),
                descent: LogicalPx(0.0),
                line_gap: LogicalPx(0.0),
                underline_offset: LogicalPx(1.0),
                strikethrough_offset: LogicalPx(-5.0),
                decoration_thickness: LogicalPx(1.0),
            },
            GridSize {
                columns: ColumnCount(80),
                rows: RowCount(24),
            },
            DisplayScale(1.0),
            ViewportOrigin {
                x: LogicalPx(0.0),
                y: LogicalPx(0.0),
            },
        )
    };
    assert!(grid(font.size).cell_width_px().0 > grid(12.0).cell_width_px().0);
    assert!(parse(b"font-size=NaN").is_err());
}
#[test]
fn nostalgia_is_a_reloadable_font_setting() {
    use v7_core::font_config::NostalgiaFont;
    let default = parse(b"").unwrap();
    assert!(!default.font.nostalgia);
    assert_eq!(default.font.nostalgia_font, NostalgiaFont::Anakron);
    let on = parse(b"v7-nostalgia = true\nv7-nostalgia-font = terminal\n").unwrap();
    assert!(on.font.nostalgia);
    assert_eq!(on.font.nostalgia_font, NostalgiaFont::Terminal);
    assert!(on.diagnostics.is_empty(), "{}", on.diagnostics);
    // Empty resets to the default; anything else is an error.
    let reset = parse(
        b"v7-nostalgia=true\nv7-nostalgia=\nv7-nostalgia-font=terminal\nv7-nostalgia-font=\n",
    )
    .unwrap();
    assert!(!reset.font.nostalgia);
    assert_eq!(reset.font.nostalgia_font, NostalgiaFont::Anakron);
    for (key, bad) in [("v7-nostalgia", "on"), ("v7-nostalgia-font", "vga")] {
        let error = parse(format!("{key} = {bad}\n").as_bytes()).err().unwrap();
        assert!(error.contains(key), "{error}");
        assert!(!v7_core::settings_editor::valid(key, bad));
    }
    assert!(v7_core::settings_editor::valid("v7-nostalgia", "true"));
    assert!(v7_core::settings_editor::valid(
        "v7-nostalgia-font",
        "terminal"
    ));
    let defaults = v7_core::settings_editor::defaults_entries();
    assert!(defaults.contains(&("v7-nostalgia".into(), "false".into())));
    assert!(defaults.contains(&("v7-nostalgia-font".into(), "anakron".into())));
    assert!(!defaults.iter().any(|(key, _)| key == "v7-font-antialias"));
    // The removed key is now unknown: a warning, not a setting.
    let old = parse(b"v7-font-antialias = false\n").unwrap();
    assert!(
        old.diagnostics.contains("unknown key"),
        "{}",
        old.diagnostics
    );
}
#[test]
fn window_theme_is_ghosttys_key_and_reloads() {
    use v7_core::window_theme::WindowTheme;
    assert_eq!(parse(b"").unwrap().window_theme, WindowTheme::Auto);
    for (text, theme) in [
        ("window-theme = system", WindowTheme::System),
        ("window-theme = dark", WindowTheme::Dark),
        ("window-theme = light", WindowTheme::Light),
        ("window-theme = ghostty", WindowTheme::Ghostty),
        ("window-theme = dark\nwindow-theme =", WindowTheme::Auto),
    ] {
        let settings = parse(text.as_bytes()).unwrap();
        assert_eq!(settings.window_theme, theme, "{text}");
        // Implemented: no "not supported yet" diagnostic.
        assert!(!settings.diagnostics.contains("window-theme"), "{text}");
    }
    assert!(
        parse(b"window-theme = windows")
            .unwrap_err()
            .contains("window-theme")
    );
}
