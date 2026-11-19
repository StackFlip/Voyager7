use v7_vt::Terminal;
#[test]
fn native_grid_width_changes_do_not_push_repainted_rows_into_history() {
    let mut terminal = Terminal::new(100, 30).unwrap();
    terminal.set_resize_reflow(false);
    terminal.set_resize_pull_scrollback(false).unwrap();
    for width in [100, 80, 100, 80, 100, 80] {
        terminal.resize(width, 30).unwrap();
        for row in 1..=30 {
            terminal.write(
                format!(
                    "\x1b[{row};1HN{row:05}{}",
                    " ".repeat(usize::from(width) - 6)
                )
                .as_bytes(),
            );
        }
        terminal.write(b"\x1b[30;1H");
        assert!(terminal.dump().unwrap().contains("scrollback rows=0\n"));
        assert!(terminal.mode(7));
    }
}

#[test]
fn native_height_shrink_does_not_turn_styled_trailing_blanks_into_history() {
    let mut terminal = Terminal::new(100, 30).unwrap();
    terminal.set_resize_reflow(false);
    terminal.set_resize_pull_scrollback(false).unwrap();
    for row in 1..=30 {
        terminal.write(
            format!(
                "\x1b[{row};1H\x1b[38;2;192;192;192m\x1b[48;2;0;0;0m{}",
                " ".repeat(100)
            )
            .as_bytes(),
        );
    }
    terminal.write(b"\x1b[1;1HB8STORM_1\x1b[24;1H");
    terminal.resize(80, 24).unwrap();
    let dump = terminal.dump().unwrap();
    assert!(dump.contains("scrollback rows=0\n"), "{dump}");
    assert_eq!(dump.matches("[B]:").count(), 1, "{dump}");
}

#[test]
fn deccolm_changes_the_reported_size_only_with_mode_40() {
    let mut terminal = Terminal::new(100, 30).unwrap();
    terminal.write(b"\x1b[?3h");
    assert_eq!(terminal.size().unwrap(), (100, 30));
    terminal.write(b"\x1b[?40h\x1b[?3h");
    assert_eq!(terminal.size().unwrap(), (132, 30));
    terminal.write(b"\x1b[?3l");
    assert_eq!(terminal.size().unwrap(), (80, 30));
    terminal.resize(100, 30).unwrap();
    assert_eq!(terminal.size().unwrap(), (100, 30));
}
