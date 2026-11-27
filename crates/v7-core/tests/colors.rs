#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use v7_core::colors::{Color, Colors, rgb};
#[test]
fn upstream_defaults_and_entire_palette() {
    let colors = Colors::default();
    assert_eq!(colors.background, [40, 44, 52]);
    assert_eq!(colors.foreground, [255; 3]);
    assert_eq!(colors.cursor, None);
    assert_eq!(colors.selection_foreground, None);
    let base = [
        "1d1f21", "cc6666", "b5bd68", "f0c674", "81a2be", "b294bb", "8abeb7", "c5c8c6", "666666",
        "d54e53", "b9ca4a", "e7c547", "7aa6da", "c397d8", "70c0b1", "eaeaea",
    ];
    for (index, value) in base.iter().enumerate() {
        assert_eq!(colors.palette[index], rgb(value).unwrap());
    }
    let levels = [0, 95, 135, 175, 215, 255];
    for (index, actual) in colors.palette.iter().enumerate().skip(16) {
        let expected = if index < 232 {
            let n = index - 16;
            [levels[n / 36], levels[n / 6 % 6], levels[n % 6]]
        } else {
            [u8::try_from(8 + (index - 232) * 10).unwrap(); 3]
        };
        assert_eq!(*actual, expected);
    }
}
#[test]
fn syntax_and_transactional_invalid_values() {
    for value in [
        "#aabbcc",
        "aabbcc",
        "#abc",
        "abc",
        " #aaabbbccc ",
        "#aaaabbbbcccc",
        "rgb:aa/bb/cc",
    ] {
        assert_eq!(rgb(value), Some([170, 187, 204]), "{value}");
    }
    assert_eq!(rgb("AliceBlue"), Some([240, 248, 255]));
    assert_eq!(rgb("rgbi:1/0/0.5"), Some([255, 0, 127]));
    for value in [
        "#xyz",
        "aabbccdd",
        "#12",
        "rgb:1/2/3/4",
        "rgbi:NaN/0/0",
        "not-a-color",
    ] {
        assert_eq!(rgb(value), None);
    }
    let mut c = Colors::default();
    assert!(c.set("background", "red"));
    assert!(!c.set("background", "broken"));
    assert_eq!(c.background, [255, 0, 0]);
    assert!(c.set("background", ""));
    assert_eq!(c, Colors::default());
    for index in ["1", "0b1", "0o1", "0x1"] {
        assert!(c.set("palette", &format!("{index}=#123456")));
        assert_eq!(c.palette[1], [18, 52, 86]);
    }
    assert!(!c.set("palette", "256=red"));
    assert!(c.set("palette", "2=blue"));
    assert_eq!(c.palette[1], [18, 52, 86]);
    assert!(c.set("palette", ""));
    assert_eq!(c.palette, Colors::default().palette);
    for key in [
        "cursor-color",
        "cursor-text",
        "selection-foreground",
        "selection-background",
    ] {
        assert!(c.set(key, "cell-foreground"));
        assert!(c.set(key, "cell-background"));
        assert!(c.set(key, ""));
    }
    assert_eq!(Color::CellForeground.resolve([1; 3], [2; 3]), [1; 3]);
    assert_eq!(Color::CellBackground.resolve([1; 3], [2; 3]), [2; 3]);
}
#[test]
fn config_includes_and_repeatable_palette_keep_order() {
    let mut config = v7_core::config::Config::default();
    config.file(
        "config",
        b"background=#123456\npalette=0=red\npalette=1=blue\nconfig-file=child\n",
    );
    config.entry("palette=0=green", "");
    config.includes(|_| Ok(b"palette=1=white\nbackground=\n".to_vec()));
    config.classify(v7_core::colors::KEYS);
    assert!(config.diagnostics.is_empty());
    let mut colors = Colors::default();
    for (key, value) in config.entries {
        assert!(colors.set(&key, &value));
    }
    assert_eq!(colors.background, Colors::default().background);
    assert_eq!(colors.palette[0], rgb("green").unwrap());
    assert_eq!(colors.palette[1], [255; 3]);
    assert_eq!(
        colors
            .entries()
            .iter()
            .filter(|(k, _)| k == "palette")
            .count(),
        256
    );
}
#[test]
fn search_colors_take_ghostty_defaults_and_cell_references() {
    let mut c = Colors::default();
    // Black on golden yellow; the selected match black on soft peach.
    assert_eq!(c.search_foreground, Color::Rgb([0, 0, 0]));
    assert_eq!(c.search_background, Color::Rgb([0xff, 0xe0, 0x82]));
    assert_eq!(c.search_selected_foreground, Color::Rgb([0, 0, 0]));
    assert_eq!(c.search_selected_background, Color::Rgb([0xf2, 0xa5, 0x7e]));
    for key in [
        "search-foreground",
        "search-background",
        "search-selected-foreground",
        "search-selected-background",
    ] {
        assert!(v7_core::colors::KEYS.contains(&key));
        assert!(c.set(key, "cell-background"));
        assert!(c.set(key, "#123456"));
        assert!(!c.set(key, "broken"));
        assert!(c.entries().contains(&(key.into(), "#123456".into())));
        assert!(c.set(key, ""));
    }
    assert_eq!(c, Colors::default());
    assert!(c.set("search-selected-background", "cell-foreground"));
    assert_eq!(c.search_selected_background, Color::CellForeground);
}
