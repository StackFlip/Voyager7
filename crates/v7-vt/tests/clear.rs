use v7_vt::Terminal;
#[test]
fn coordinated_clear_retains_prompt_column_and_removes_other_rows() {
    let mut terminal = Terminal::new(40, 6).unwrap();
    terminal.write(b"old\r\nolder\r\nprompt> ");
    terminal.clear_keep_cursor_row().unwrap();
    let dump = terminal.dump().unwrap();
    assert!(dump.contains("cursor 8 0"), "{dump}");
    assert!(!dump.contains("[l]:0 [d]:0"), "{dump}");
    assert!(
        dump.contains("[p]:0 [r]:0 [o]:0 [m]:0 [p]:0 [t]:0 [>]:0 [ ]:0"),
        "{dump}"
    );
    terminal.write(b"typed");
    let dump = terminal.dump().unwrap();
    assert!(dump.contains("cursor 13 0"), "{dump}");
}
