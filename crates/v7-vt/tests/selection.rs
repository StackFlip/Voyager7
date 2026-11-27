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

use v7_vt::Terminal;
#[test]
fn selection_tracks_output_and_viewport() {
    let mut terminal = Terminal::new(20, 3).unwrap();
    terminal.write(b"first\r\nselected\r\nlast");
    terminal.select(Some((20, 27)), 20).unwrap();
    assert_eq!(terminal.selected_text(true).unwrap(), "selected");
    terminal.write(b"\r\nnew");
    assert_eq!(terminal.selected_visible(20, 3).unwrap(), Some((0, 7)));
    assert_eq!(terminal.selected_text(true).unwrap(), "selected");
    terminal.scroll(Some(-1));
    assert_eq!(terminal.selected_visible(20, 3).unwrap(), Some((20, 27)));
    terminal.select(None, 20).unwrap();
    assert_eq!(terminal.selected_visible(20, 3).unwrap(), None);
}
#[test]
fn selection_survives_reflow_and_reset_clears() {
    let mut terminal = Terminal::new(20, 3).unwrap();
    terminal.write(b"a selected line");
    terminal.select(Some((2, 9)), 20).unwrap();
    terminal.resize(10, 3).unwrap();
    assert_eq!(terminal.selected_text(true).unwrap(), "selected");
    terminal.write(b"\x1bc");
    assert_eq!(terminal.selected_visible(10, 3).unwrap(), None);
}
#[test]
fn pruning_invalidates_and_erase_keeps_row_anchors() {
    let mut terminal = Terminal::new(20, 3).unwrap();
    terminal
        .configure(&v7_vt::Options::parse("scrollback-max-lines 3").unwrap())
        .unwrap();
    terminal.write(b"selected");
    terminal.select(Some((0, 7)), 20).unwrap();
    for _ in 0..10000 {
        terminal.write(b"\r\nreplacement");
    }
    assert_eq!(terminal.selected_visible(20, 3).unwrap(), None);
    assert!(terminal.selected_text(true).is_err());
    terminal.select(Some((40, 47)), 20).unwrap();
    terminal.write(b"\x1b[2J");
    assert_eq!(terminal.selected_text(true).unwrap(), "");
}
#[test]
fn path_words_follow_configured_ghostty_boundaries() {
    let path = r"C:\Users\sal\file.txt";
    let screen = screen::Screen {
        cols: u16::try_from(path.len()).unwrap(),
        rows: 1,
        row_flags: vec![0],
        cells: path
            .chars()
            .map(|c| screen::Cell {
                text: c.to_string(),
                wide: 0,
            })
            .collect(),
    };
    let mut selected = Selection::default();
    selected.start(9);
    selected.expand(&screen, false);
    assert_eq!(selected.anchor, Some(2));
    assert_eq!(selected.end, u32::try_from(path.len() - 1).unwrap());
    selected.start(9);
    selected.expand_with_boundaries(&screen, false, "\t '\"│`|;,()[]{}<>$");
    assert_eq!(selected.anchor, Some(0));
    assert_eq!(selected.end, u32::try_from(path.len() - 1).unwrap());
}
#[test]
fn an_offscreen_selection_still_counts_for_copy_or_paste() {
    let mut terminal = Terminal::new(20, 3).unwrap();
    terminal.write(b"selected\r\nnext\r\nlast");
    terminal.select(Some((0, 7)), 20).unwrap();
    terminal.write(b"\r\noutput");
    assert_eq!(terminal.selected_visible(20, 3).unwrap(), None);
    assert!(terminal.has_selection());
    assert_eq!(terminal.selected_text(true).unwrap(), "selected");
}
#[test]
fn screen_switches_clear_selection_like_the_vt_engine() {
    let mut terminal = Terminal::new(20, 3).unwrap();
    terminal.write(b"primary");
    terminal.select(Some((0, 6)), 20).unwrap();
    terminal.write(b"\x1b[?1049h\x1b[Halternate");
    assert!(!terminal.has_selection());
    terminal.select(Some((0, 8)), 20).unwrap();
    assert_eq!(terminal.selected_text(true).unwrap(), "alternate");
    terminal.write(b"\x1b[?1049l");
    assert!(!terminal.has_selection());
}

#[test]
fn word_drag_retains_units_and_reverses() {
    let screen = screen::Screen {
        cols: 25,
        rows: 1,
        row_flags: vec![0],
        cells: "before Corporation. after"
            .chars()
            .map(|c| screen::Cell {
                text: c.to_string(),
                wide: 0,
            })
            .collect(),
    };
    let mut selection = Selection::default();
    selection.start(11);
    selection.expand(&screen, false);
    let mut text = String::with_capacity(256);
    for index in [11, 12, 7, 18] {
        selection.extend(index, &screen, " ");
        selection.text(&screen, &mut text).unwrap();
        assert_eq!(text, "Corporation.");
    }
    selection.extend(22, &screen, " ");
    selection.text(&screen, &mut text).unwrap();
    assert_eq!(text, "Corporation. after");
    selection.extend(2, &screen, " ");
    selection.text(&screen, &mut text).unwrap();
    assert_eq!(text, "before Corporation.");
}

#[test]
fn line_drag_retains_whole_soft_wrap_chains() {
    let screen = screen();
    let mut selection = Selection::default();
    selection.start(2);
    selection.expand(&screen, true);
    selection.extend(6, &screen, " ");
    assert_eq!((selection.anchor, selection.end), (Some(0), 7));
    selection.extend(9, &screen, " ");
    assert_eq!((selection.anchor, selection.end), (Some(0), 11));
}

#[test]
fn click_release_and_drag_granularity() {
    let s = screen();
    let mut sel = Selection::default();
    sel.start(0);
    sel.release();
    assert_eq!(sel.anchor, None);
    sel.start(0);
    sel.extend(0, &s, "");
    sel.release();
    assert_eq!(sel.anchor, None);
    sel.start(0);
    sel.extend(1, &s, "");
    sel.extend(0, &s, "");
    sel.release();
    assert_eq!(sel.anchor, Some(0));
    sel.start(0);
    sel.expand(&s, false);
    sel.release();
    assert_eq!(sel.anchor, Some(0));
    sel.start(0);
    sel.expand(&s, true);
    sel.release();
    assert_eq!(sel.anchor, Some(0));
    sel.start(11);
    sel.expand(&s, false);
    sel.release();
    assert_eq!(sel.anchor, Some(11));
    sel.start(0);
    sel.shift_extend(0, &s, "");
    sel.release();
    assert_eq!(sel.anchor, Some(0));
}
#[test]
fn a_double_clicked_url_span_drags_by_words() {
    let screen = screen::Screen {
        cols: 30,
        rows: 1,
        row_flags: vec![0],
        cells: "see https://a.example/x more"
            .chars()
            .map(|c| screen::Cell {
                text: c.to_string(),
                wide: 0,
            })
            .collect(),
    };
    let mut selection = Selection::default();
    selection.start(10);
    selection.expand(&screen, false);
    selection.span(4, 22);
    let mut text = String::with_capacity(256);
    selection.text(&screen, &mut text).unwrap();
    assert_eq!(text, "https://a.example/x");
    selection.extend(25, &screen, " ");
    selection.text(&screen, &mut text).unwrap();
    assert_eq!(text, "https://a.example/x more");
}
