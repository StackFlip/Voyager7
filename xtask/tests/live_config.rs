extern crate alloc;
#[path = "../../crates/voyager7/src/settings_values.rs"]
#[allow(dead_code)]
mod settings;
use settings::Settings;
use v7_core::config::Config;
fn parse(text: &[u8]) -> Result<Settings, String> {
    let mut config = Config::default();
    config.file("config", text);
    Settings::from_config(config)
}
#[test]
fn reload_rejects_whole_candidate_and_keeps_good_config() {
    let mut active = parse(b"background=#112233\nfont-size=14\n").unwrap();
    let candidate = parse(b"background=#aabbcc\nfont-size=invalid\n");
    assert!(candidate.as_ref().err().unwrap().contains("font-size"));
    if let Ok(candidate) = candidate {
        active = candidate;
    }
    assert_eq!(active.colors.background, [0x11, 0x22, 0x33]);
    assert_eq!(active.font.size.to_bits(), 14.0_f32.to_bits());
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
fn font_antialias_switch_is_a_reloadable_font_setting() {
    assert!(parse(b"").unwrap().font.antialias);
    let off = parse(b"v7-font-antialias = false\n").unwrap();
    assert!(!off.font.antialias);
    assert!(off.diagnostics.is_empty(), "{}", off.diagnostics);
    // Empty resets to the default; anything but a boolean rejects the reload.
    assert!(
        parse(b"v7-font-antialias=false\nv7-font-antialias=\n")
            .unwrap()
            .font
            .antialias
    );
    let error = parse(b"v7-font-antialias = off\n").err().unwrap();
    assert!(error.contains("v7-font-antialias"), "{error}");
    assert!(v7_core::settings_editor::valid(
        "v7-font-antialias",
        "false"
    ));
    assert!(!v7_core::settings_editor::valid("v7-font-antialias", "no"));
    assert!(
        v7_core::settings_editor::defaults_entries()
            .contains(&("v7-font-antialias".into(), "true".into()))
    );
}
