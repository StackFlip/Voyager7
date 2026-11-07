use v7_core::config_edit::edit;
#[test]
fn preserves_unrelated_bytes_and_line_endings() {
    let source = "\u{feff}# keep\r\n foreground = red\r\n\r\nunknown = x\r\nforeground=blue\r\n";
    assert_eq!(
        edit(source, "foreground", Some("#123456")).unwrap(),
        "\u{feff}# keep\r\n\r\nunknown = x\r\nforeground = #123456\r\n"
    );
    assert_eq!(
        edit("# keep\n", "foreground", Some("red")).unwrap(),
        "# keep\nforeground = red\n"
    );
    assert_eq!(
        edit("# keep\nforeground=red", "foreground", None).unwrap(),
        "# keep\n"
    );
}
#[test]
fn rejects_line_injection_and_oversize() {
    assert!(edit("", "foreground", Some("red\nbackground=blue")).is_none());
    assert!(edit("", "bad=key", Some("x")).is_none());
}
#[test]
fn repeatable_entries_preserve_other_indices() {
    use v7_core::config_edit::edit_matching;
    let source = "# palette\npalette=0=#000\npalette=1=#fff\n";
    assert_eq!(
        edit_matching(source, "palette", Some("1"), Some("1=#123")).unwrap(),
        "# palette\npalette=0=#000\npalette = 1=#123\n"
    );
    assert_eq!(
        edit_matching(source, "palette", Some("1"), None).unwrap(),
        "# palette\npalette=0=#000\n"
    );
}
#[test]
fn shorthand_booleans_and_quoted_repeatable_values() {
    use v7_core::config_edit::edit_matching;
    assert_eq!(
        edit("# comment\nmouse-reporting\n", "mouse-reporting", None).unwrap(),
        "# comment\n"
    );
    assert_eq!(
        edit_matching(
            "palette = \"1=#fff\"\n",
            "palette",
            Some("1"),
            Some("1=#123")
        )
        .unwrap(),
        "palette = 1=#123\n"
    );
}
