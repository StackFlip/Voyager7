use v7_core::inspector_view::{Sheet, cell_width, kitty_flags, mode_code, mode_name, underline};
#[test]
fn sheet_lines_are_tagged_bounded_and_single_line() {
    let mut sheet = Sheet::default();
    sheet.heading("Cursor");
    sheet.field("Title", "");
    sheet.code("Codepoints", "U+0052");
    sheet.color("Foreground", [255, 0, 0], "RGB #FF0000");
    sheet.flag("Bracketed paste", &mode_code(2004, true), true);
    sheet.note("tab\tand\nbreak");
    sheet.columns(&["Time (s):7", "Bytes:30"]);
    assert_eq!(
        sheet.into_string(),
        "HCursor\nFTitle\tNone\nCCodepoints\tU+0052\nKForeground\t#FF0000\tRGB #FF0000\nMBracketed paste\t?2004\tOn\nNtab and break\nTTime (s):7\tBytes:30\n"
    );
    let long = v7_core::inspector_view::line('F', &["x", &"y".repeat(4000)]);
    assert!(long.len() < 600);
}
#[test]
fn human_names_replace_raw_numbers() {
    assert_eq!(mode_name(2004, true), Some("Bracketed paste"));
    assert_eq!(mode_name(4, false), Some("Insert mode"));
    assert_eq!(mode_name(4, true), Some("Slow scroll"));
    assert_eq!(mode_code(4, false), "4");
    assert_eq!(kitty_flags(0), "Off");
    assert_eq!(kitty_flags(5), "disambiguate, alternate keys (5)");
    assert_eq!(underline(3), "Curly");
    assert_eq!(cell_width(1), "Wide, 2 columns");
}
