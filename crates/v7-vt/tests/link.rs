#![allow(clippy::unwrap_used)] // The helpers below run only inside tests.
//! `adjust_selection` against the expectations of pinned Ghostty's
//! `Selection: adjust *` tests, and the line and hyperlink reads behind
//! `copy_url_to_clipboard`.
use v7_core::bindings::Adjust;
use v7_vt::Terminal;

/// A 10x10 terminal holding `text` (LF as CR LF), selecting screen cells
/// `start` to `end`, each (column, row), and adjusted once.
fn adjusted(text: &str, start: (u32, u32), end: (u32, u32), adjust: Adjust) -> [(u16, u32); 2] {
    let mut terminal = Terminal::new(10, 10).unwrap();
    terminal.write(text.replace('\n', "\r\n").as_bytes());
    terminal
        .select(Some((start.1 * 10 + start.0, end.1 * 10 + end.0)), 10)
        .unwrap();
    assert!(terminal.adjust_selection(adjust).unwrap());
    terminal.selection_ends().unwrap().unwrap()
}
#[test]
fn adjust_matches_ghostty_selection_tests() {
    let text = "A1234\nB5678\nC1234\nD5678";
    // "adjust right": simple, at the end of a line, at the end of the screen.
    assert_eq!(
        adjusted(text, (5, 1), (3, 3), Adjust::Right),
        [(5, 1), (4, 3)]
    );
    assert_eq!(
        adjusted(text, (4, 1), (4, 2), Adjust::Right),
        [(4, 1), (0, 3)]
    );
    assert_eq!(
        adjusted(text, (5, 1), (4, 3), Adjust::Right),
        [(5, 1), (4, 3)]
    );
    // "adjust left": simple, and to the end of the previous line.
    assert_eq!(
        adjusted(text, (5, 1), (3, 3), Adjust::Left),
        [(5, 1), (2, 3)]
    );
    assert_eq!(
        adjusted(text, (5, 1), (0, 3), Adjust::Left),
        [(5, 1), (4, 2)]
    );
    let lines = "A\nB\nC\nD\nE";
    // "adjust up" and "adjust down".
    assert_eq!(
        adjusted(lines, (5, 1), (3, 3), Adjust::Up),
        [(5, 1), (3, 2)]
    );
    assert_eq!(
        adjusted(lines, (5, 1), (3, 3), Adjust::Down),
        [(5, 1), (3, 4)]
    );
    assert_eq!(
        adjusted(lines, (4, 1), (3, 4), Adjust::Down),
        [(4, 1), (9, 4)]
    );
    let short = "A\nB\nC";
    // "adjust down with not full screen", "adjust home", "adjust end ...".
    assert_eq!(
        adjusted(short, (4, 1), (3, 2), Adjust::Down),
        [(4, 1), (9, 2)]
    );
    assert_eq!(
        adjusted(short, (4, 1), (1, 2), Adjust::Home),
        [(4, 1), (0, 0)]
    );
    assert_eq!(
        adjusted(short, (4, 0), (1, 1), Adjust::End),
        [(4, 0), (9, 2)]
    );
    assert_eq!(
        adjusted(text, (4, 0), (3, 1), Adjust::BeginningOfLine),
        [(4, 0), (0, 1)]
    );
    assert_eq!(
        adjusted(text, (4, 0), (3, 1), Adjust::EndOfLine),
        [(4, 0), (9, 1)]
    );
}
#[test]
fn adjust_needs_a_selection_and_scrolls_the_end_into_view() {
    let mut terminal = Terminal::new(10, 4).unwrap();
    assert!(!terminal.adjust_selection(Adjust::Left).unwrap());
    for i in 0..20 {
        terminal.write(format!("line {i}\r\n").as_bytes());
    }
    // Select the last row's text and page the end up out of view.
    terminal.select(Some((0, 5)), 10).unwrap();
    let [start, _] = terminal.selection_ends().unwrap().unwrap();
    assert!(terminal.adjust_selection(Adjust::PageUp).unwrap());
    let [anchor, end] = terminal.selection_ends().unwrap().unwrap();
    assert_eq!(anchor, start);
    assert_eq!(end.1 + 4, start.1);
    // The viewport now starts at the end's row: the selection shows from
    // its first visible cell.
    assert_eq!(
        terminal.selected_visible(10, 4).unwrap().map(|r| r.0),
        Some(end.0.into())
    );
    // Home goes to the top-left of the scrollback and scrolls there.
    assert!(terminal.adjust_selection(Adjust::Home).unwrap());
    assert_eq!(terminal.selection_ends().unwrap().unwrap()[1], (0, 0));
    assert_eq!(
        terminal.selected_visible(10, 4).unwrap().map(|r| r.0),
        Some(0)
    );
}
#[test]
fn line_under_a_cell_joins_soft_wraps() {
    let mut terminal = Terminal::new(10, 5).unwrap();
    terminal.write(b"$ x https://exa\r\nnext");
    // The URL wraps: row 0 "$ x https:", row 1 "//exa".
    let line = terminal.line_at(2, 1).unwrap().unwrap();
    let text: String = line.text.iter().collect();
    assert!(text.starts_with("$ x https://exa"), "{text:?}");
    assert_eq!(line.text.get(line.pointer), Some(&'e'));
    let (url, path) = v7_core::url::link_at(&line.text, line.pointer).unwrap();
    assert!(!path);
    assert_eq!(
        line.text.get(url).unwrap().iter().collect::<String>(),
        "https://exa"
    );
    // The next line is its own.
    let next = terminal.line_at(0, 2).unwrap().unwrap();
    assert!(next.text.iter().collect::<String>().starts_with("next"));
    // Wide characters count once.
    terminal.write("\r\n日本 https://a.jp".as_bytes());
    let wide = terminal.line_at(7, 3).unwrap().unwrap();
    assert!(
        wide.text
            .iter()
            .collect::<String>()
            .starts_with("日本 https://a.jp")
    );
    assert_eq!(wide.text.get(wide.pointer), Some(&'t'));
}
#[test]
fn osc_8_hyperlinks_are_read_from_the_cell() {
    let mut terminal = Terminal::new(20, 3).unwrap();
    terminal.write(b"\x1b]8;;https://example.com/doc\x1b\\docs\x1b]8;;\x1b\\ plain");
    assert_eq!(
        terminal.hyperlink_at(1, 0).unwrap().as_deref(),
        Some("https://example.com/doc")
    );
    assert_eq!(terminal.hyperlink_at(6, 0).unwrap(), None);
}
#[test]
fn link_at_underlines_the_url_cells_across_a_wrap() {
    let mut terminal = Terminal::new(10, 5).unwrap();
    terminal.write(b"$ x https://exa\r\nnext");
    let link = terminal.link_at(2, 1, true, true).unwrap().unwrap();
    assert_eq!(link.url, "https://exa");
    // Row 0 columns 4..=9, row 1 columns 0..=4.
    let expected: Vec<u32> = (4..10).chain(10..15).collect();
    assert_eq!(link.cells, expected);
    assert_eq!(terminal.link_at(0, 2, true, true).unwrap(), None);
    // `link-url = false`: no URL links.
    assert_eq!(terminal.link_at(2, 1, true, false).unwrap(), None);
    // A wide character's cell is listed once.
    terminal.write("\r\n日 https://a.jp".as_bytes());
    let wide = terminal.link_at(5, 3, true, true).unwrap().unwrap();
    assert_eq!(wide.url, "https://a.jp");
    assert_eq!(wide.cells.first(), Some(&33));
}
#[test]
fn link_at_underlines_every_cell_of_an_osc_8_target() {
    let mut terminal = Terminal::new(30, 3).unwrap();
    terminal.write(
        b"\x1b]8;;https://example.com/doc\x1b\\docs\x1b]8;;\x1b\\ https://b.example\r\n\x1b]8;;https://example.com/doc\x1b\\again\x1b]8;;\x1b\\",
    );
    let link = terminal.link_at(1, 0, true, true).unwrap().unwrap();
    assert_eq!(link.url, "https://example.com/doc");
    assert_eq!(link.cells, [0, 1, 2, 3, 30, 31, 32, 33, 34]);
    // `link-osc8 = false`: the text itself has no URL.
    assert_eq!(terminal.link_at(1, 0, false, true).unwrap(), None);
    // The plain URL beside it.
    let plain = terminal.link_at(6, 0, true, true).unwrap().unwrap();
    assert_eq!(plain.url, "https://b.example");
    assert_eq!(plain.cells, (5..22).collect::<Vec<u32>>());
}
#[test]
fn link_at_cells_follow_a_scrolled_viewport() {
    let mut terminal = Terminal::new(20, 3).unwrap();
    terminal.write(b"a\r\nb\r\nx https://s.example\r\nc\r\nd\r\ne");
    // Scrolled up two rows (viewport b, x…, c): the URL is on row 1.
    terminal.scroll(Some(-2));
    let link = terminal.link_at(4, 1, true, true).unwrap().unwrap();
    assert_eq!(link.url, "https://s.example");
    assert_eq!(link.cells, (22..39).collect::<Vec<u32>>());
}
#[test]
fn file_paths_are_links_too() {
    let mut terminal = Terminal::new(40, 3).unwrap();
    terminal.write(b"error: C:\\src\\main.rs:12:5 failed\r\nsee https://a.example/x.rs");
    let link = terminal.link_at(10, 0, true, true).unwrap().unwrap();
    assert_eq!(link.url, "C:\\src\\main.rs:12:5");
    assert!(link.path);
    assert!(!link.osc8);
    assert_eq!(link.cells.first(), Some(&7));
    // A URL is still a URL, though its text looks like a path.
    let url = terminal.link_at(10, 1, true, true).unwrap().unwrap();
    assert_eq!(url.url, "https://a.example/x.rs");
    assert!(!url.path);
    // link-url = false turns paths off with URLs (Ghostty's one pattern).
    assert_eq!(terminal.link_at(10, 0, true, false).unwrap(), None);
}
