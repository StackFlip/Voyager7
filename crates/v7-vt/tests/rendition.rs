#![allow(clippy::unwrap_used)]
use v7_vt::Terminal;
#[test]
fn current_pen_round_trips_without_using_a_saved_cursor_slot() {
    let mut terminal = Terminal::new(16, 4).unwrap();
    terminal.write(b"\x1b[1;2;3;4:3;5;7;8;9;53;38;2;12;34;56;48;5;17;58;2;99;88;77m");
    let expected = terminal.rendition().unwrap();
    terminal.write(b"\x1b[0m");
    terminal.write(format!("{expected}").as_bytes());
    assert_eq!(terminal.rendition().unwrap(), expected);
}
#[test]
fn wrap_mode_query_tracks_decawm() {
    let mut terminal = Terminal::new(4, 3).unwrap();
    assert!(terminal.mode(7));
    terminal.write(b"\x1b[?7l");
    assert!(!terminal.mode(7));
    terminal.write(b"\x1b[?7h");
    assert!(terminal.mode(7));
}
