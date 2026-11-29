#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]
//! Ghostty's terminal search through the public C API: matching, counts,
//! navigation and viewport highlights, oracle libghostty-vt's own search.
use v7_vt::Terminal;
use v7_vt::search::{MATCH, SELECTED, Search, Status};

/// Feed and tick until caught up, as an idle UI pass would.
fn settle(search: &mut Search, terminal: &mut Terminal) {
    for _ in 0..10_000 {
        if search.step(terminal, 64).unwrap() == Status::Complete {
            return;
        }
    }
    panic!("search did not settle");
}
fn highlights(search: &mut Search, terminal: &Terminal, cols: u16, rows: u16) -> Vec<u8> {
    let mut cells = vec![9; usize::from(cols) * usize::from(rows)];
    search.highlights(terminal, &mut cells).unwrap();
    cells
}
fn marked(cells: &[u8], class: u8) -> Vec<usize> {
    cells
        .iter()
        .enumerate()
        .filter(|(_, c)| **c == class)
        .map(|(i, _)| i)
        .collect()
}

#[test]
fn ascii_letters_ignore_case_and_count_on_screen() {
    let mut terminal = Terminal::new(20, 4).unwrap();
    terminal.write(b"foo bar\r\nFOO\r\nfOo baz");
    let mut search = Search::new(&terminal).unwrap();
    assert_eq!(search.total(), 0);
    search.set_needle(&mut terminal, "foo").unwrap();
    settle(&mut search, &mut terminal);
    assert_eq!(search.total(), 3);
    // Nothing is selected until the first navigation (Ghostty shows 0/3).
    assert_eq!(search.selected(), None);
    let cells = highlights(&mut search, &terminal, 20, 4);
    assert_eq!(marked(&cells, MATCH), [0, 1, 2, 20, 21, 22, 40, 41, 42]);
    assert!(marked(&cells, 9).is_empty());
    // Next moves toward older content, starting from the newest match.
    assert!(search.navigate(&mut terminal, true).unwrap());
    assert_eq!(search.selected(), Some(0));
    let cells = highlights(&mut search, &terminal, 20, 4);
    assert_eq!(marked(&cells, SELECTED), [40, 41, 42]);
    assert!(search.navigate(&mut terminal, true).unwrap());
    assert_eq!(search.selected(), Some(1));
    assert_eq!(
        marked(&highlights(&mut search, &terminal, 20, 4), SELECTED),
        [20, 21, 22]
    );
    // Previous wraps past the newest match to the oldest.
    assert!(search.navigate(&mut terminal, false).unwrap());
    assert!(search.navigate(&mut terminal, false).unwrap());
    assert_eq!(search.selected(), Some(2));
}

#[test]
fn non_ascii_is_byte_exact_and_wide_text_matches() {
    let mut terminal = Terminal::new(20, 3).unwrap();
    terminal.write("Été été\r\n中文测试 مرحبا".as_bytes());
    let mut search = Search::new(&terminal).unwrap();
    search.set_needle(&mut terminal, "été").unwrap();
    settle(&mut search, &mut terminal);
    // Ghostty folds only ASCII letters: "Été" differs from "été" in its É.
    assert_eq!(search.total(), 1);
    assert_eq!(
        marked(&highlights(&mut search, &terminal, 20, 3), MATCH),
        [4, 5, 6]
    );
    search.set_needle(&mut terminal, "文测").unwrap();
    settle(&mut search, &mut terminal);
    assert_eq!(search.total(), 1);
    let cells = highlights(&mut search, &terminal, 20, 3);
    // Wide characters start at columns 2 and 4 of row 1.
    let found = marked(&cells, MATCH);
    assert_eq!(found.first(), Some(&22));
    assert!(found.contains(&24));
    search.set_needle(&mut terminal, "رحب").unwrap();
    settle(&mut search, &mut terminal);
    assert_eq!(search.total(), 1);
    assert_eq!(
        marked(&highlights(&mut search, &terminal, 20, 3), MATCH),
        [30, 31, 32]
    );
}

#[test]
fn matches_span_soft_wraps() {
    let mut terminal = Terminal::new(10, 3).unwrap();
    terminal.write(b"abcdefghijklmno");
    let mut search = Search::new(&terminal).unwrap();
    search.set_needle(&mut terminal, "HIJKL").unwrap();
    settle(&mut search, &mut terminal);
    assert_eq!(search.total(), 1);
    assert_eq!(
        marked(&highlights(&mut search, &terminal, 10, 3), MATCH),
        [7, 8, 9, 10, 11]
    );
    // A hard line break is not a soft wrap: no match across it.
    terminal.write(b"\r\nabcdefgh\r\nijkl");
    search.set_needle(&mut terminal, "ghij").unwrap();
    settle(&mut search, &mut terminal);
    assert_eq!(search.total(), 1);
}

#[test]
fn scrollback_matches_scroll_into_view() {
    let mut terminal = Terminal::new(20, 5).unwrap();
    terminal.write(b"needle at the top\r\n");
    for line in 0..200 {
        terminal.write(format!("line {line}\r\n").as_bytes());
    }
    let mut search = Search::new(&terminal).unwrap();
    search.set_needle(&mut terminal, "needle").unwrap();
    settle(&mut search, &mut terminal);
    assert_eq!(search.total(), 1);
    assert!(marked(&highlights(&mut search, &terminal, 20, 5), MATCH).is_empty());
    assert!(search.navigate(&mut terminal, true).unwrap());
    settle(&mut search, &mut terminal);
    let cells = highlights(&mut search, &terminal, 20, 5);
    let selected = marked(&cells, SELECTED);
    assert_eq!(selected.len(), 6);
    assert_eq!(selected.first().map(|i| i % 20), Some(0));
}

#[test]
fn output_alternate_screen_resize_and_clearing() {
    let mut terminal = Terminal::new(20, 4).unwrap();
    terminal.write(b"one match\r\n");
    let mut search = Search::new(&terminal).unwrap();
    search.set_needle(&mut terminal, "match").unwrap();
    settle(&mut search, &mut terminal);
    assert_eq!(search.total(), 1);
    // Output arriving while searching is found on the next feed.
    terminal.write(b"two match\r\n");
    settle(&mut search, &mut terminal);
    assert_eq!(search.total(), 2);
    // The alternate screen has its own results; the primary's come back.
    terminal.write(b"\x1b[?1049hmatch match match");
    settle(&mut search, &mut terminal);
    assert_eq!(search.total(), 3);
    terminal.write(b"\x1b[?1049l");
    settle(&mut search, &mut terminal);
    assert_eq!(search.total(), 2);
    terminal.resize(7, 4).unwrap();
    settle(&mut search, &mut terminal);
    assert_eq!(search.total(), 2);
    // Reflow wraps both lines and pushes the first into scrollback; the
    // second match spans the soft wrap.
    let cells = highlights(&mut search, &terminal, 7, 4);
    assert_eq!(marked(&cells, MATCH), [4, 5, 6, 7, 8]);
    // An empty needle clears the search.
    search.set_needle(&mut terminal, "").unwrap();
    settle(&mut search, &mut terminal);
    assert_eq!(search.total(), 0);
    assert!(!search.navigate(&mut terminal, true).unwrap());
    assert!(marked(&highlights(&mut search, &terminal, 7, 4), 0).len() == 28);
}

#[test]
fn search_and_terminal_free_in_either_order() {
    let mut terminal = Terminal::new(10, 2).unwrap();
    let mut search = Search::new(&terminal).unwrap();
    search.set_needle(&mut terminal, "x").unwrap();
    drop(terminal);
    drop(search);
    let terminal = Terminal::new(10, 2).unwrap();
    let search = Search::new(&terminal).unwrap();
    drop(search);
    drop(terminal);
}
#[test]
#[ignore = "measurement"]
fn measure_large_scrollback() {
    let mut terminal = Terminal::new(120, 40).unwrap();
    let options =
        v7_vt::Options::parse("scrollback-max-bytes 100000000\nscrollback-max-lines 1000000")
            .unwrap();
    terminal.configure(&options).unwrap();
    let line =
        "the quick brown fox jumps over the lazy dog 0123456789 abcdefghijklmnopqrstuvwxyz\r\n";
    for _ in 0..100_000 {
        terminal.write(line.as_bytes());
    }
    terminal.write(b"needle\r\n");
    let mut search = Search::new(&terminal).unwrap();
    search
        .set_needle(
            &mut terminal,
            &std::env::var("NEEDLE").unwrap_or("lazy".into()),
        )
        .unwrap();
    let start = std::time::Instant::now();
    let mut steps = 0;
    let mut worst = std::time::Duration::ZERO;
    loop {
        let t = std::time::Instant::now();
        let status = search.step(&mut terminal, 1).unwrap();
        worst = worst.max(t.elapsed());
        steps += 1;
        if status == Status::Complete {
            break;
        }
    }
    eprintln!(
        "ticks=1 steps={steps} total={:?} worst={worst:?} matches={}",
        start.elapsed(),
        search.total()
    );
    let t = std::time::Instant::now();
    search.step(&mut terminal, 1).unwrap();
    eprintln!("idle feed {:?}", t.elapsed());
    let mut cells = vec![0; 120 * 40];
    let t = std::time::Instant::now();
    search.highlights(&terminal, &mut cells).unwrap();
    eprintln!("highlights {:?}", t.elapsed());
}

#[test]
fn match_rows_place_every_match_in_screen_rows() {
    let mut terminal = Terminal::new(20, 4).unwrap();
    for i in 0..30 {
        let line = if i % 10 == 3 { "needle here" } else { "hay" };
        terminal.write(format!("{line} {i}\r\n").as_bytes());
    }
    let mut search = Search::new(&terminal).unwrap();
    let mut rows = Vec::with_capacity(v7_vt::search::MARK_ROWS_MAX);
    // No needle: no rows.
    assert_eq!(search.match_rows(&terminal, &mut rows).unwrap(), None);
    assert!(rows.is_empty());
    search.set_needle(&mut terminal, "needle").unwrap();
    settle(&mut search, &mut terminal);
    assert_eq!(search.match_rows(&terminal, &mut rows).unwrap(), None);
    rows.sort_unstable();
    assert_eq!(rows, [3, 13, 23]);
    // The selected match, newest first.
    assert!(search.navigate(&mut terminal, true).unwrap());
    assert_eq!(search.match_rows(&terminal, &mut rows).unwrap(), Some(23));
}

#[test]
fn match_rows_sample_a_flood() {
    let mut terminal = Terminal::new(80, 4).unwrap();
    for _ in 0..200 {
        terminal.write(
            b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\r\n",
        );
    }
    let mut search = Search::new(&terminal).unwrap();
    search.set_needle(&mut terminal, "a").unwrap();
    settle(&mut search, &mut terminal);
    assert!(search.total() > v7_vt::search::MARK_ROWS_MAX);
    let mut rows = Vec::with_capacity(v7_vt::search::MARK_ROWS_MAX);
    search.match_rows(&terminal, &mut rows).unwrap();
    assert!(rows.len() <= v7_vt::search::MARK_ROWS_MAX);
    assert!(rows.len() > v7_vt::search::MARK_ROWS_MAX / 2);
    // Sampling still spans the whole scrollback.
    assert_eq!(rows.iter().min(), Some(&0));
    assert!(*rows.iter().max().unwrap() >= 198);
}
