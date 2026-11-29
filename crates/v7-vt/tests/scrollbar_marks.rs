#![allow(clippy::unwrap_used)] // The helpers below run only inside tests.
use v7_core::scrollbar::State;
use v7_vt::{
    Terminal,
    marks::{Outcome, PromptRow},
    viewport::Scroll,
};

/// The text of screen row `row`, leaving the viewport at the bottom.
fn row_text(terminal: &mut Terminal, row: u64) -> String {
    let (cols, _) = terminal.size().unwrap();
    terminal.scroll_to(Scroll::Row(row));
    terminal
        .select(Some((0, u32::from(cols) - 1)), cols)
        .unwrap();
    let text = terminal.selected_text(true).unwrap();
    terminal.select(None, cols).unwrap();
    terminal.scroll_to(Scroll::Bottom);
    text
}
fn prompts(terminal: &mut Terminal) -> Vec<PromptRow> {
    let mut out = Vec::with_capacity(v7_vt::marks::PROMPT_MARKS_MAX);
    terminal.prompt_rows(&mut out);
    out
}
fn lines(terminal: &mut Terminal, count: u32) {
    for i in 0..count {
        terminal.write(format!("out {i}\r\n").as_bytes());
    }
}

#[test]
fn scrollbar_state_follows_output_and_scrolling() {
    let mut t = Terminal::new(20, 4).unwrap();
    let fresh = t.scrollbar().unwrap();
    assert_eq!(fresh.len, 4);
    assert!(!fresh.scrollable());
    lines(&mut t, 10);
    let s = t.scrollbar().unwrap();
    assert_eq!(
        s,
        State {
            total: 11,
            offset: 7,
            len: 4
        }
    );
    assert_eq!(s.from_bottom(), 0);
    t.scroll_to(Scroll::Top);
    assert_eq!(t.scrollbar().unwrap().offset, 0);
    assert_eq!(t.scrollbar().unwrap().from_bottom(), 7);
    // A scrollbar row round-trips through Scroll::Row.
    t.scroll_to(Scroll::Row(3));
    assert_eq!(t.scrollbar().unwrap().offset, 3);
    // The alternate screen has no scrollback: nothing to scroll.
    t.write(b"\x1b[?1049h");
    assert!(!t.scrollbar().unwrap().scrollable());
    t.write(b"\x1b[?1049l");
    assert!(t.scrollbar().unwrap().scrollable());
}

#[test]
fn prompts_are_marked_with_their_outcomes() {
    let mut t = Terminal::new(20, 4).unwrap();
    for (index, code) in ["0", "2", ""].iter().enumerate() {
        t.write(format!("\x1b]133;A\x07$ cmd{index}\x1b]133;B\x07\r\n\x1b]133;C\x07").as_bytes());
        lines(&mut t, 3);
        let end = if code.is_empty() {
            "\x1b]133;D\x07".to_owned()
        } else {
            format!("\x1b]133;D;{code}\x07")
        };
        t.write(end.as_bytes());
    }
    let marks = prompts(&mut t);
    let outcomes: Vec<_> = marks.iter().map(|m| m.outcome).collect();
    // The last D left a provisional mark where the next prompt starts.
    assert_eq!(
        outcomes,
        [
            Outcome::Succeeded,
            Outcome::Failed,
            Outcome::Unknown,
            Outcome::Unknown
        ]
    );
    for (index, mark) in marks.iter().take(3).enumerate() {
        assert_eq!(row_text(&mut t, mark.row), format!("$ cmd{index}"));
    }
    // The next prompt takes the provisional mark over instead of adding one.
    let serial = t.prompt_serial();
    t.write(b"\x1b]133;A\x07$ ");
    assert_eq!(prompts(&mut t).len(), 4);
    assert!(t.prompt_serial() >= serial);
    // A redrawn prompt on the same row is one mark.
    t.write(b"\r\x1b]133;A\x07$ ");
    assert_eq!(prompts(&mut t).len(), 4);
}

#[test]
fn command_ends_alone_still_mark_prompts() {
    // The bundled ConPTY forwards C and D only.
    let mut t = Terminal::new(20, 4).unwrap();
    t.write(b"\x1b]133;D\x07PS> one\r\n\x1b]133;C\x07");
    lines(&mut t, 2);
    t.write(b"\x1b]133;D;1\x07PS> two\r\n\x1b]133;C\x07");
    lines(&mut t, 2);
    t.write(b"\x1b]133;D;0\x07PS> ");
    let marks = prompts(&mut t);
    assert_eq!(marks.len(), 3);
    assert_eq!(row_text(&mut t, marks[0].row), "PS> one");
    assert_eq!(marks[0].outcome, Outcome::Failed);
    assert_eq!(row_text(&mut t, marks[1].row), "PS> two");
    assert_eq!(marks[1].outcome, Outcome::Succeeded);
    assert_eq!(marks[2].outcome, Outcome::Unknown);
}

#[test]
fn marks_follow_reflow_and_vanish_with_their_rows() {
    let mut t = Terminal::new(20, 4).unwrap();
    // A long output line before the prompt rewraps on a narrower grid.
    t.write(b"aaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbb\r\n");
    t.write(b"\x1b]133;A\x07$ here\r\n");
    lines(&mut t, 5);
    let before = prompts(&mut t)[0].row;
    assert_eq!(row_text(&mut t, before), "$ here");
    t.resize(10, 4).unwrap();
    let after = prompts(&mut t)[0].row;
    assert!(after > before, "{before} -> {after}");
    assert_eq!(row_text(&mut t, after), "$ here");
    // A full reset erases every row and every mark with them.
    t.write(b"\x1bc");
    assert!(prompts(&mut t).is_empty());
}

#[test]
fn the_alternate_screen_marks_nothing() {
    let mut t = Terminal::new(20, 4).unwrap();
    t.write(b"\x1b[?1049h\x1b]133;A\x07$ \x1b]133;D;1\x07\x1b[?1049l");
    assert!(prompts(&mut t).is_empty());
    assert_eq!(t.prompt_serial(), 0);
}

#[test]
fn marks_are_capped_oldest_first() {
    let mut t = Terminal::new(20, 4).unwrap();
    for _ in 0..v7_vt::marks::PROMPT_MARKS_MAX + 5 {
        t.write(b"\x1b]133;A\x07$\r\n");
    }
    let marks = prompts(&mut t);
    assert_eq!(marks.len(), v7_vt::marks::PROMPT_MARKS_MAX);
    assert_eq!(marks[0].row, 5);
}

#[test]
fn selection_rows_span_the_selection_in_screen_rows() {
    let mut t = Terminal::new(20, 4).unwrap();
    assert_eq!(t.selection_rows().unwrap(), None);
    lines(&mut t, 10);
    // Viewport rows 1..2 are screen rows 8..9 at the bottom.
    t.select(Some((25, 45)), 20).unwrap();
    assert_eq!(t.selection_rows().unwrap(), Some((8, 9)));
}

#[test]
fn jumps_between_marks_without_prompt_rows() {
    // Only C and D: libghostty-vt has no prompt rows, the marks do.
    let mut t = Terminal::new(20, 4).unwrap();
    for name in ["one", "two", "three"] {
        t.write(format!("\x1b]133;D\x07PS> {name}\r\n\x1b]133;C\x07").as_bytes());
        lines(&mut t, 6);
    }
    t.write(b"\x1b]133;D\x07PS> ");
    let top = |t: &mut Terminal| {
        let offset = t.scrollbar().unwrap().offset;
        let (cols, _) = t.size().unwrap();
        t.select(Some((0, u32::from(cols) - 1)), cols).unwrap();
        let text = t.selected_text(true).unwrap();
        t.select(None, cols).unwrap();
        (offset, text)
    };
    let before = t.scrollbar().unwrap().offset;
    t.scroll_to(Scroll::Prompts(-1));
    assert_eq!(t.scrollbar().unwrap().offset, before);
    assert!(t.jump_to_mark(-1));
    assert_eq!(top(&mut t).1, "PS> three");
    assert!(t.jump_to_mark(-2));
    assert_eq!(top(&mut t).1, "PS> one");
    assert!(!t.jump_to_mark(-1));
    assert!(t.jump_to_mark(1));
    assert_eq!(top(&mut t).1, "PS> two");
    assert!(!t.jump_to_mark(0));
}
