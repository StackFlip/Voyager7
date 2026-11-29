use v7_core::window_theme::{CHOICES, WindowTheme, light_background};

#[test]
fn parses_ghostty_values_and_resets_on_empty() {
    for theme in WindowTheme::ALL {
        assert_eq!(WindowTheme::parse(theme.name()), Some(theme));
    }
    assert_eq!(WindowTheme::parse(""), Some(WindowTheme::Auto));
    assert_eq!(WindowTheme::default(), WindowTheme::Auto);
    for bad in ["Dark", "light ", "windows", "true", "1"] {
        assert_eq!(WindowTheme::parse(bad), None, "{bad}");
    }
}

#[test]
fn auto_follows_the_terminal_background_like_ghostty() {
    // Ghostty's default background, #282c34, is dark: the default is dark.
    assert!(WindowTheme::Auto.dark([0x28, 0x2c, 0x34], false));
    assert!(WindowTheme::Auto.dark([0x28, 0x2c, 0x34], true));
    assert!(!WindowTheme::Auto.dark([255, 255, 255], true));
    // ghostty acts as auto on Windows.
    assert!(WindowTheme::Ghostty.dark([0, 0, 0], false));
    assert!(!WindowTheme::Ghostty.dark([0xfd, 0xf6, 0xe3], true));
    // Perceived luminance above one half (127.5 of 255) is light.
    assert!(light_background([128, 128, 128]));
    assert!(!light_background([127, 127, 127]));
    // Green weighs most, blue least.
    assert!(light_background([0, 255, 0]));
    assert!(!light_background([0, 0, 255]));
}

#[test]
fn system_light_and_dark() {
    assert!(WindowTheme::System.dark([255; 3], true));
    assert!(!WindowTheme::System.dark([0; 3], false));
    assert!(WindowTheme::Dark.dark([255; 3], false));
    assert!(!WindowTheme::Light.dark([0; 3], true));
    assert!(WindowTheme::System.follows_system());
    assert!(!WindowTheme::Auto.follows_system());
}

#[test]
fn settings_offers_four_choices_that_all_parse() {
    let values: Vec<_> = CHOICES.iter().map(|(value, _)| *value).collect();
    assert_eq!(values, ["auto", "system", "dark", "light"]);
    for (value, label) in CHOICES {
        assert!(WindowTheme::parse(value).is_some());
        assert!(!label.is_empty());
    }
}
