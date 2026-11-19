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

#[test]
fn deccolm_requests_both_widths_with_the_existing_rows() {
    let mut terminal = Terminal::new(100, 30).unwrap();
    terminal.enable_column_resize_requests(false).unwrap();
    terminal.write(b"\x1b[?3h");
    assert_eq!(terminal.take_column_resize_request(), None);
    terminal.write(b"\x1b[?40h\x1b[?3");
    assert_eq!(terminal.take_column_resize_request(), None);
    terminal.write(b"h\x1b[7;132HX");
    let request = terminal.take_column_resize_request().unwrap();
    assert_eq!(
        (request.columns, request.rows, request.reset),
        (132, 30, false)
    );
    assert_eq!(terminal.cursor_position().unwrap(), (131, 6));
    terminal.write(b"\x1b[?3l");
    let request = terminal.take_column_resize_request().unwrap();
    assert_eq!(
        (request.columns, request.rows, request.reset),
        (80, 30, false)
    );
}

#[test]
fn ris_restores_80_columns_before_processing_the_following_text() {
    let mut terminal = Terminal::new(90, 30).unwrap();
    terminal.enable_column_resize_requests(false).unwrap();
    terminal.write(b"\x1bc");
    assert_eq!(terminal.take_column_resize_request(), None);
    terminal.write(b"\x1b[?40;3h");
    terminal.take_column_resize_request().unwrap();
    terminal.write(b"\x1bc\x1b[7;132HX");
    let request = terminal.take_column_resize_request().unwrap();
    assert_eq!(
        (request.columns, request.rows, request.reset),
        (80, 30, true)
    );
    assert_eq!(terminal.size().unwrap(), (80, 30));
    assert_eq!(terminal.cursor_position().unwrap(), (79, 6));
}

#[test]
fn inbox_conpty_resizes_before_its_repaint_in_the_same_write() {
    let mut terminal = Terminal::new(80, 25).unwrap();
    terminal.enable_column_resize_requests(true).unwrap();
    terminal.write(b"\x1b[8;24;132t");
    assert_eq!(terminal.take_column_resize_request(), None);
    terminal.write(b"\x1b[8;25;132t\x1b[7;132HX");
    let request = terminal.take_column_resize_request().unwrap();
    assert_eq!((request.columns, request.rows), (132, 25));
    assert_eq!(terminal.cursor_position().unwrap(), (131, 6));
    terminal.write(b"\x1b[8;25;80t\x1b[7;132HX");
    assert_eq!(terminal.take_column_resize_request().unwrap().columns, 80);
    assert_eq!(terminal.cursor_position().unwrap(), (79, 6));
}
