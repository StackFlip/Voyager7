extern crate alloc;
mod screen {
    pub struct Cell {
        pub text: String,
        pub wide: u8,
    }
    pub struct Screen {
        pub cols: u16,
        pub rows: u16,
        pub row_flags: Vec<u8>,
        pub cells: Vec<Cell>,
    }
}
#[path = "../../voyager7/src/selection.rs"]
mod selection;
use selection::Selection;
fn screen() -> screen::Screen {
    screen::Screen {
        cols: 4,
        rows: 3,
        row_flags: vec![1, 2, 0],
        cells: "abcdمرحبا   "
            .chars()
            .map(|c| screen::Cell {
                text: c.to_string(),
                wide: 0,
            })
            .collect(),
    }
}
#[test]
fn copy_joins_wraps_preserves_hard_breaks_and_logical_arabic() {
    let s = screen();
    let mut selection = Selection::default();
    selection.start(0);
    selection.end = 11;
    let mut text = String::with_capacity(1024);
    selection.text(&s, &mut text).unwrap();
    assert_eq!(text, "abcdمرحب\r\nا");
    assert!(selection.contains(4));
    selection.clear();
    assert!(!selection.contains(4));
}
#[test]
fn word_and_line_expand_through_wraps() {
    let s = screen();
    let mut selection = Selection::default();
    selection.start(2);
    selection.expand(&s, true);
    assert_eq!(selection.anchor, Some(0));
    assert_eq!(selection.end, 7);
    selection.start(6);
    selection.expand(&s, false);
    assert_eq!(selection.anchor, Some(0));
    assert_eq!(selection.end, 7);
}
