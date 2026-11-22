#![allow(clippy::unwrap_used)] // The helpers below run only inside tests.
use v7_vt::{
    Terminal,
    viewport::{Content, Emit, Scroll},
};
/// The first viewport row's text.
fn top(terminal: &mut Terminal) -> String {
    let (cols, _) = terminal.size().unwrap();
    terminal
        .select(Some((0, u32::from(cols) - 1)), cols)
        .unwrap();
    let text = terminal.selected_text(true).unwrap();
    terminal.select(None, cols).unwrap();
    text
}
fn lines(terminal: &mut Terminal, count: u32) {
    for i in 0..count {
        terminal.write(format!("line {i}\r\n").as_bytes());
    }
}
#[test]
fn scroll_targets_move_the_viewport() {
    let mut terminal = Terminal::new(20, 5).unwrap();
    lines(&mut terminal, 30);
    assert_eq!(terminal.scrollback_rows().unwrap(), 26);
    assert_eq!(top(&mut terminal), "line 26");
    terminal.scroll_to(Scroll::Top);
    assert_eq!(top(&mut terminal), "line 0");
    terminal.scroll_to(Scroll::Delta(3));
    assert_eq!(top(&mut terminal), "line 3");
    terminal.scroll_to(Scroll::Row(10));
    assert_eq!(top(&mut terminal), "line 10");
    // A page is the row count; clamps at the active area.
    terminal.scroll_to(Scroll::Delta(5));
    assert_eq!(top(&mut terminal), "line 15");
    terminal.scroll_to(Scroll::Delta(1000));
    assert_eq!(top(&mut terminal), "line 26");
    terminal.scroll_to(Scroll::Top);
    terminal.scroll_to(Scroll::Bottom);
    assert_eq!(top(&mut terminal), "line 26");
}
#[test]
fn prompt_jumps_follow_osc_133_marks() {
    let mut terminal = Terminal::new(20, 4).unwrap();
    for prompt in 0..3 {
        terminal.write(format!("\x1b]133;A\x07$ cmd{prompt}\r\n").as_bytes());
        lines(&mut terminal, 6);
    }
    terminal.scroll_to(Scroll::Prompts(-1));
    assert_eq!(top(&mut terminal), "$ cmd2");
    terminal.scroll_to(Scroll::Prompts(-1));
    assert_eq!(top(&mut terminal), "$ cmd1");
    terminal.scroll_to(Scroll::Prompts(1));
    assert_eq!(top(&mut terminal), "$ cmd2");
    // Without prompts a jump does nothing.
    let mut plain = Terminal::new(20, 4).unwrap();
    lines(&mut plain, 10);
    let before = top(&mut plain);
    plain.scroll_to(Scroll::Prompts(-1));
    assert_eq!(top(&mut plain), before);
}
#[test]
fn select_all_includes_scrollback_and_scroll_to_selection() {
    let mut terminal = Terminal::new(20, 4).unwrap();
    assert!(!terminal.select_all().unwrap());
    lines(&mut terminal, 8);
    terminal.write(b"tail");
    assert!(terminal.select_all().unwrap());
    let text = terminal.selected_text(true).unwrap();
    assert!(text.starts_with("line 0"), "{text:?}");
    assert!(text.ends_with("tail"), "{text:?}");
    // The selection survives output, and scrolling to it shows its first row.
    terminal.write(b"\r\nmore");
    terminal.scroll_to_selection().unwrap();
    let (cols, rows) = terminal.size().unwrap();
    assert_eq!(
        terminal.selected_visible(cols, rows).unwrap().map(|r| r.0),
        Some(0)
    );
    terminal.select(None, cols).unwrap();
    assert!(!terminal.scroll_to_selection().unwrap());
}
#[test]
fn format_screen_history_and_selection() {
    let mut terminal = Terminal::new(20, 3).unwrap();
    assert_eq!(
        terminal.format(Content::History, Emit::Plain).unwrap(),
        None
    );
    assert_eq!(
        terminal.format(Content::Selection, Emit::Plain).unwrap(),
        None
    );
    lines(&mut terminal, 5);
    terminal.write(b"\x1b[31mred\x1b[0m");
    let screen = String::from_utf8(
        terminal
            .format(Content::Screen, Emit::Plain)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert!(screen.starts_with("line 0"), "{screen:?}");
    assert!(screen.contains("line 4"), "{screen:?}");
    assert!(screen.contains("red"), "{screen:?}");
    let history = String::from_utf8(
        terminal
            .format(Content::History, Emit::Plain)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert!(history.contains("line 2"), "{history:?}");
    assert!(!history.contains("red"), "{history:?}");
    let vt = terminal.format(Content::Screen, Emit::Vt).unwrap().unwrap();
    assert!(vt.windows(2).any(|w| w == b"\x1b["), "{vt:?}");
    let html = String::from_utf8(
        terminal
            .format(Content::Screen, Emit::Html)
            .unwrap()
            .unwrap(),
    )
    .unwrap();
    assert!(html.contains('<') && html.contains("red"), "{html:?}");
    terminal.select(Some((40, 42)), 20).unwrap();
    assert_eq!(
        terminal
            .format(Content::Selection, Emit::Plain)
            .unwrap()
            .unwrap(),
        b"red"
    );
    // The alternate screen has no scrollback to write.
    terminal.write(b"\x1b[?1049h");
    assert_eq!(
        terminal.format(Content::History, Emit::Plain).unwrap(),
        None
    );
}
