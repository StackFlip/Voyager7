#![allow(clippy::unwrap_used)]
use v7_vt::Terminal;

fn cursor(terminal: &mut Terminal) -> (u32, bool) {
    let mut state = v7_vt::render::RenderState::new().unwrap();
    state.update(terminal).unwrap();
    (state.cursor.shape, state.cursor.blinking)
}

#[test]
fn the_configured_cursor_shows_until_a_program_picks_one() {
    let mut terminal = Terminal::new(10, 2).unwrap();
    assert_eq!(cursor(&mut terminal), (1, false));
    // cursor-style = bar, cursor-style-blink unset (blinks).
    terminal.set_default_cursor(0, true).unwrap();
    assert_eq!(cursor(&mut terminal), (0, true));
    // DECSCUSR 4: steady underline wins over the default.
    terminal.write(b"\x1b[4 q");
    assert_eq!(cursor(&mut terminal), (2, false));
    // A new default while the program's choice holds is kept for later.
    terminal.set_default_cursor(3, false).unwrap();
    assert_eq!(cursor(&mut terminal), (2, false));
    // DECSCUSR 0 returns to the configured default.
    terminal.write(b"\x1b[0 q");
    assert_eq!(cursor(&mut terminal), (3, false));
    // So do DECSTR and RIS.
    terminal.write(b"\x1b[1 q\x1b[!p");
    assert_eq!(cursor(&mut terminal), (3, false));
    terminal.write(b"\x1b[5 q\x1bc");
    assert_eq!(cursor(&mut terminal), (3, false));
}

#[test]
fn invalid_cursor_styles_are_refused() {
    let mut terminal = Terminal::new(10, 2).unwrap();
    assert!(terminal.set_default_cursor(4, true).is_err());
    assert!(terminal.set_default_cursor(-1, true).is_err());
    assert_eq!(cursor(&mut terminal), (1, false));
}

#[test]
fn scrollback_limits_bound_history_and_can_be_lifted() {
    let mut terminal = Terminal::new(10, 2).unwrap();
    terminal.set_scrollback_limits(Some(0), None).unwrap();
    for _ in 0..200 {
        terminal.write(b"line\r\n");
    }
    assert_eq!(terminal.inspector_screen().scrollback_rows, 0);
    terminal.set_scrollback_limits(None, None).unwrap();
    for _ in 0..200 {
        terminal.write(b"line\r\n");
    }
    assert!(terminal.inspector_screen().scrollback_rows >= 190);
}
