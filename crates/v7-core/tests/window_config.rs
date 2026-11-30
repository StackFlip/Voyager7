use v7_core::window_config::{
    Balance, ConfirmClose, Decoration, KEYS, NewTabPosition, Padding, PaddingColor, SaveState,
    WindowConfig, client_size, grid, origin, step,
};

#[test]
fn ghostty_defaults() {
    let c = WindowConfig::default();
    assert_eq!(c.padding_x, (2, 2));
    assert_eq!(c.padding_y, (2, 2));
    assert_eq!(c.balance, Balance::False);
    assert_eq!(c.padding_color, PaddingColor::Background);
    assert_eq!((c.width, c.height), (0, 0));
    assert_eq!((c.position_x, c.position_y), (None, None));
    assert_eq!(c.decoration, Decoration::Auto);
    assert_eq!(c.new_tab_position, NewTabPosition::Current);
    assert!(!c.step_resize);
    assert!((c.opacity - 1.0).abs() < f64::EPSILON);
    assert!(!c.opacity_cells);
    assert_eq!(c.blur, 0);
    assert_eq!(c.confirm_close, ConfirmClose::True);
    assert_eq!(c.save_state, SaveState::Default);
    assert_eq!(c.undo_timeout_ms, 5_000);
    assert!(c.save_scrollback);
    assert!(!c.translucent());
    // Every key has a default entry, in KEYS order.
    let keys: Vec<String> = c.entries().into_iter().map(|(k, _)| k).collect();
    assert_eq!(keys, KEYS.map(String::from).to_vec());
}

#[test]
fn padding_takes_one_or_two_points() {
    let mut c = WindowConfig::default();
    assert!(c.set("window-padding-x", "8"));
    assert_eq!(c.padding_x, (8, 8));
    assert!(c.set("window-padding-x", " 2 , 4 "));
    assert_eq!(c.padding_x, (2, 4));
    assert!(c.set("window-padding-y", "0,10"));
    assert_eq!(c.padding_y, (0, 10));
    for bad in ["-1", "2,", ",2", "1.5", "a", "1,2,3", "99999999999"] {
        assert!(!c.set("window-padding-x", bad), "{bad}");
    }
    assert_eq!(c.padding_x, (2, 4), "an invalid value keeps the last one");
    assert!(c.set("window-padding-x", ""));
    assert_eq!(c.padding_x, (2, 2));
}

#[test]
fn padding_scales_points_by_dpi_and_floors() {
    let mut c = WindowConfig::default();
    // Ghostty's default: 2pt is 2px at 96 DPI, 3px at 120, 4px at 144, 5px at 192.
    for (dpi, px) in [(96, 2), (120, 3), (144, 4), (192, 5)] {
        let p = c.padding(dpi);
        assert_eq!(
            (p.left, p.right, p.top, p.bottom),
            (px, px, px, px),
            "{dpi}"
        );
    }
    assert!(c.set("window-padding-x", "6,12"));
    assert!(c.set("window-padding-y", "0,3"));
    let p = c.padding(96);
    assert_eq!((p.left, p.right, p.top, p.bottom), (8, 16, 0, 4));
    assert_eq!(p.horizontal(), 24);
    assert_eq!(p.vertical(), 4);
}

#[test]
fn enums_parse_ghostty_values() {
    let mut c = WindowConfig::default();
    for (value, want) in [
        ("true", Balance::True),
        ("equal", Balance::Equal),
        ("false", Balance::False),
        ("", Balance::False),
    ] {
        assert!(c.set("window-padding-balance", value));
        assert_eq!(c.balance, want);
    }
    assert!(!c.set("window-padding-balance", "center"));
    for (value, want) in [
        ("extend", PaddingColor::Extend),
        ("extend-always", PaddingColor::ExtendAlways),
        ("background", PaddingColor::Background),
    ] {
        assert!(c.set("window-padding-color", value));
        assert_eq!(c.padding_color, want);
    }
    assert!(!c.set("window-padding-color", "black"));
    for (value, want) in [
        ("none", Decoration::None),
        ("client", Decoration::Client),
        ("server", Decoration::Server),
        ("false", Decoration::None),
        ("true", Decoration::Auto),
        ("auto", Decoration::Auto),
    ] {
        assert!(c.set("window-decoration", value));
        assert_eq!(c.decoration, want);
    }
    assert!(c.set("window-new-tab-position", "end"));
    assert_eq!(c.new_tab_position, NewTabPosition::End);
    assert!(!c.set("window-new-tab-position", "start"));
    for (value, want) in [
        ("always", ConfirmClose::Always),
        ("false", ConfirmClose::False),
        ("true", ConfirmClose::True),
        ("", ConfirmClose::True),
    ] {
        assert!(c.set("confirm-close-surface", value));
        assert_eq!(c.confirm_close, want);
    }
    assert!(!c.set("confirm-close-surface", "never"));
    for (value, want) in [
        ("never", SaveState::Never),
        ("always", SaveState::Always),
        ("default", SaveState::Default),
    ] {
        assert!(c.set("window-save-state", value));
        assert_eq!(c.save_state, want);
    }
    assert!(!c.set("window-save-state", "true"));
}

#[test]
fn size_needs_both_and_clamps_to_ghostty_minimum() {
    let mut c = WindowConfig::default();
    assert!(c.set("window-width", "120"));
    assert_eq!(c.initial_grid(), None, "one alone is ignored");
    assert!(c.set("window-height", "2"));
    assert_eq!(c.initial_grid(), Some((120, 4)), "at least 4 rows");
    assert!(c.set("window-width", "3"));
    assert_eq!(c.initial_grid(), Some((10, 4)), "at least 10 columns");
    assert!(!c.set("window-width", "-5"));
    assert!(!c.set("window-width", "1e3"));
    assert!(c.set("window-width", "0"));
    assert_eq!(c.initial_grid(), None);
}

#[test]
fn position_is_a_signed_16_bit_pair() {
    let mut c = WindowConfig::default();
    assert!(c.set("window-position-x", "-200"));
    assert_eq!(c.initial_position(), None);
    assert!(c.set("window-position-y", "40"));
    assert_eq!(c.initial_position(), Some((-200, 40)));
    assert!(!c.set("window-position-x", "40000"));
    assert!(!c.set("window-position-x", "-"));
    assert!(!c.set("window-position-x", "+5"));
    assert!(c.set("window-position-x", ""));
    assert_eq!(c.initial_position(), None);
}

#[test]
fn opacity_and_blur_parse_like_ghostty() {
    let mut c = WindowConfig::default();
    assert!(c.set("background-opacity", "0.85"));
    assert!((c.opacity - 0.85).abs() < 1e-9);
    assert!(c.translucent());
    assert!(c.set("background-opacity", "4"));
    assert!((c.opacity - 1.0).abs() < f64::EPSILON, "clamped to 1");
    assert!(c.set("background-opacity", "-1"));
    assert!(c.opacity.abs() < f64::EPSILON, "clamped to 0");
    assert!(!c.set("background-opacity", "nan"));
    assert!(!c.set("background-opacity", "half"));
    assert!(c.set("background-blur", "true"));
    assert_eq!(c.blur, 20);
    assert!(c.set("background-blur", "35"));
    assert_eq!(c.blur, 35);
    assert!(c.set("background-blur", "macos-glass-clear"));
    assert_eq!(c.blur, 20, "macOS glass is a blur elsewhere");
    assert!(c.set("background-blur", "false"));
    assert_eq!(c.blur, 0);
    assert!(!c.set("background-blur", "300"));
    assert!(c.set("background-opacity-cells", "true"));
    assert!(c.opacity_cells);
}

#[test]
fn undo_timeout_is_a_ghostty_duration() {
    let mut c = WindowConfig::default();
    assert!(c.set("undo-timeout", "1m30s"));
    assert_eq!(c.undo_timeout_ms, 90_000);
    assert!(c.set("undo-timeout", "0"));
    assert_eq!(c.undo_timeout_ms, 0);
    assert!(!c.set("undo-timeout", "5"));
    assert!(c.set("undo-timeout", ""));
    assert_eq!(c.undo_timeout_ms, 5_000);
}

#[test]
fn grid_fits_inside_the_padding() {
    let p = Padding {
        left: 4,
        right: 4,
        top: 4,
        bottom: 4,
    };
    // Ghostty's size.zig test: 1050x850, cells 10x20, 4 each side.
    assert_eq!(grid((1050, 850), (10, 20), p, (256, 1000)), (104, 42));
    // Never below one cell, never above the cap.
    assert_eq!(grid((3, 3), (10, 20), p, (256, 1000)), (1, 1));
    assert_eq!(grid((100_000, 850), (10, 20), p, (256, 1000)), (256, 42));
    // Asymmetric padding counts both sides.
    let wide = Padding {
        left: 0,
        right: 50,
        top: 10,
        bottom: 0,
    };
    assert_eq!(grid((1050, 850), (10, 20), wide, (256, 1000)), (100, 42));
}

#[test]
fn balance_follows_ghostty() {
    let p = Padding {
        left: 4,
        right: 4,
        top: 4,
        bottom: 4,
    };
    let g = grid((1050, 850), (10, 20), p, (256, 1000));
    assert_eq!(origin((1050, 850), (10, 20), g, p, Balance::False), (4, 4));
    // `equal`: leftover 10 and 10 split evenly (size.zig's test).
    assert_eq!(origin((1050, 850), (10, 20), g, p, Balance::Equal), (5, 5));
    // `true` caps the top at (4 + 4 + 10) / 2 = 9.
    let tall = (1050, 879);
    let g = grid(tall, (10, 20), p, (256, 1000));
    assert_eq!(g, (104, 43));
    assert_eq!(origin(tall, (10, 20), g, p, Balance::Equal), (5, 9));
    let tall = (1050, 899);
    let g = grid(tall, (10, 20), p, (256, 1000));
    assert_eq!(g, (104, 44));
    assert_eq!(origin(tall, (10, 20), g, p, Balance::Equal), (5, 9));
    let tall = (1050, 898);
    let g = grid(tall, (10, 20), p, (256, 1000));
    assert_eq!(g, (104, 44));
    assert_eq!(origin(tall, (10, 20), g, p, Balance::Equal), (5, 9));
    let g = grid((1050, 897), (10, 20), p, (256, 1000));
    // Leftover 17: equal puts 8 on top, true caps it at 9 (no change).
    assert_eq!(origin((1050, 897), (10, 20), g, p, Balance::True), (5, 8));
    // A big leftover under a cap of 9.
    let wide_cell = (10, 40);
    let g = grid((1050, 875), wide_cell, p, (256, 1000));
    assert_eq!(g, (104, 21));
    assert_eq!(
        origin((1050, 875), wide_cell, g, p, Balance::Equal),
        (5, 17)
    );
    assert_eq!(origin((1050, 875), wide_cell, g, p, Balance::True), (5, 9));
}

#[test]
fn window_size_is_cells_plus_padding() {
    let p = Padding {
        left: 2,
        right: 3,
        top: 4,
        bottom: 5,
    };
    assert_eq!(client_size((80, 24), (9, 18), p), (725, 441));
    // Step resizing snaps a dragged size down to whole cells.
    assert_eq!(step((730, 450), (9, 18), p), (725, 441));
    assert_eq!(step((725, 441), (9, 18), p), (725, 441));
    assert_eq!(step((1, 1), (9, 18), p), (14, 27));
}
