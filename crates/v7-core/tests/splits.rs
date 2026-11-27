use v7_core::splits::{KEYS, Splits};

#[test]
fn ghostty_defaults() {
    let s = Splits::default();
    assert!((s.opacity - 0.7).abs() < 1e-6);
    assert_eq!(s.fill, None);
    assert_eq!(s.divider, None);
    assert!(!s.follow_mouse);
    assert!(s.inherit_directory);
    assert!(!s.preserve_zoom_navigation);
    assert_eq!(KEYS.len(), 9);
    let entries = s.entries();
    assert_eq!(
        entries[..6],
        [
            ("unfocused-split-opacity".into(), "0.7".into()),
            ("unfocused-split-fill".into(), String::new()),
            ("split-divider-color".into(), String::new()),
            ("focus-follows-mouse".into(), "false".into()),
            ("split-inherit-working-directory".into(), "true".into()),
            ("split-preserve-zoom".into(), "no-navigation".into()),
        ]
    );
}

#[test]
fn opacity_parses_floats_and_clamps_like_finalize() {
    let mut s = Splits::default();
    assert!(s.set("unfocused-split-opacity", "0.5"));
    assert!((s.opacity - 0.5).abs() < 1e-6);
    assert!(s.set("unfocused-split-opacity", "0"));
    assert!((s.opacity - 0.15).abs() < 1e-6);
    assert!(s.set("unfocused-split-opacity", "3"));
    assert!((s.opacity - 1.0).abs() < 1e-6);
    assert!(!s.set("unfocused-split-opacity", "half"));
    assert!(!s.set("unfocused-split-opacity", "NaN"));
    assert!((s.opacity - 1.0).abs() < 1e-6);
    assert!(s.set("unfocused-split-opacity", ""));
    assert!((s.opacity - 0.7).abs() < 1e-6);
}

#[test]
fn colors_accept_ghostty_forms_and_empty_resets() {
    let mut s = Splits::default();
    assert!(s.set("unfocused-split-fill", "#102030"));
    assert_eq!(s.fill, Some([0x10, 0x20, 0x30]));
    assert!(s.set("split-divider-color", "red"));
    assert_eq!(s.divider, Some([255, 0, 0]));
    assert!(!s.set("split-divider-color", "not-a-color"));
    assert_eq!(s.divider, Some([255, 0, 0]));
    assert!(s.set("unfocused-split-fill", ""));
    assert_eq!(s.fill, None);
}

#[test]
fn booleans_and_preserve_zoom() {
    let mut s = Splits::default();
    assert!(s.set("focus-follows-mouse", "true"));
    assert!(s.follow_mouse);
    assert!(s.set("focus-follows-mouse", ""));
    assert!(!s.follow_mouse);
    assert!(s.set("split-inherit-working-directory", "false"));
    assert!(!s.inherit_directory);
    assert!(!s.set("split-inherit-working-directory", "maybe"));
    assert!(s.set("split-preserve-zoom", "navigation"));
    assert!(s.preserve_zoom_navigation);
    assert!(s.set("split-preserve-zoom", "no-navigation"));
    assert!(!s.preserve_zoom_navigation);
    assert!(s.set("split-preserve-zoom", "true"));
    assert!(s.preserve_zoom_navigation);
    assert!(s.set("split-preserve-zoom", ""));
    assert!(!s.preserve_zoom_navigation);
    assert!(!s.set("split-preserve-zoom", "sideways"));
    assert!(!s.set("unknown-key", "true"));
}

#[test]
fn dimming_and_divider_follow_the_background() {
    let s = Splits::default();
    // Fill defaults to the background; alpha is 1 - opacity.
    let (fill, alpha) = s.dim([40, 44, 52]);
    assert_eq!(fill, [40, 44, 52]);
    assert!((alpha - 0.3).abs() < 1e-6);
    // A fifth of the way to the foreground: lighter than a dark background,
    // darker than a light one.
    assert_eq!(s.divider_color([40, 44, 52], [255, 255, 255]), [83, 86, 93]);
    assert_eq!(s.divider_color([255, 255, 255], [0, 0, 0]), [204, 204, 204]);
    let mut set = Splits::default();
    assert!(set.set("split-divider-color", "#010203"));
    assert!(set.set("unfocused-split-fill", "#ffffff"));
    assert_eq!(set.divider_color([40, 44, 52], [0, 0, 0]), [1, 2, 3]);
    assert_eq!(set.dim([0, 0, 0]).0, [255, 255, 255]);
}
