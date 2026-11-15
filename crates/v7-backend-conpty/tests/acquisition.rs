extern crate alloc;
#[path = "../src/scraper_acquire.rs"]
mod acquisition;
use acquisition::Frames;
use v7_backend_scraper::{Cell, Diff, Snapshot};
use v7_hook::legacy::Layout;
use v7_vt::Terminal;
#[test]
fn three_thousand_lines_are_ordered_across_retained_and_overwritten_history() {
    for batch in [1, 3, 7] {
        let mut native = Snapshot::new(8, 8).unwrap();
        native.viewport.bottom = 3;
        let mut old = native.clone();
        let mut frames = Frames::new(8, 4).unwrap();
        let mut diff = Diff::new(8 * 1024 * 1024).unwrap();
        let mut model_diff = diff.fork().unwrap();
        let mut actual = Terminal::new(8, 4).unwrap();
        let mut model = Terminal::new(8, 4).unwrap();
        let mut oracle = Terminal::new(8, 4).unwrap();
        actual.write(frames.emit(&mut diff, &old, &native, None, true).unwrap());
        model.write(frames.emit_model(&mut model_diff, true).unwrap());
        for start in (0..3000).step_by(batch) {
            let mut layout = Layout::new(8, 8, native.cursor.column, native.cursor.row).unwrap();
            for line in start..(start + batch).min(3000) {
                let text = format!("N{line:05}\r\n");
                oracle.write(text.as_bytes());
                layout = layout.advanced(text.as_bytes(), 3).unwrap();
                let offset = usize::from(native.cursor.row) * 8;
                for (cell, byte) in native.cells[offset..offset + 8]
                    .iter_mut()
                    .zip(text.bytes().take(6))
                {
                    cell.character = u16::from(byte);
                }
                native.cursor.column = 0;
                if native.cursor.row == 7 {
                    native.cells.rotate_left(8);
                    native.cells[56..].fill(Cell::default());
                } else {
                    native.cursor.row += 1;
                }
                native.viewport.top = native.viewport.top.max(native.cursor.row.saturating_sub(3));
                native.viewport.bottom = native.viewport.top + 3;
            }
            actual.write(
                frames
                    .emit(&mut diff, &old, &native, Some(layout), false)
                    .unwrap(),
            );
            model.write(frames.emit_model(&mut model_diff, false).unwrap());
            old.clone_from(&native);
        }
        let actual = actual.dump().unwrap();
        assert_eq!(
            actual.split("scrollback rows=").next(),
            model.dump().unwrap().split("scrollback rows=").next(),
            "viewport mismatch batch={batch}"
        );
        let oracle = oracle.dump().unwrap();
        let rows = |dump: &str| -> Vec<String> {
            dump.lines()
                .filter(|line| line.starts_with("row ") || line.starts_with("scrollback rows="))
                .map(|line| line.replace("[]:", "[ ]:"))
                .collect()
        };
        assert_eq!(rows(&actual), rows(&oracle), "batch={batch}");
        assert!(actual.contains("scrollback rows=2997\n"));
        assert!(model.dump().unwrap().contains("scrollback rows=0\n"));
    }
}
#[test]
fn inconsistent_predicted_cursor_or_resize_never_becomes_a_scroll_hint() {
    let mut old = Snapshot::new(8, 8).unwrap();
    old.viewport.bottom = 3;
    let new = old.clone();
    let layout = Layout::new(8, 8, 0, 0).unwrap().advanced(b"\n", 3).unwrap();
    let mut frames = Frames::new(8, 4).unwrap();
    frames.resize(8, 4).unwrap();
    frames.seed(&old).unwrap();
    let mut diff = Diff::new(1024 * 1024).unwrap();
    assert!(
        frames
            .emit(&mut diff, &old, &new, Some(layout), false)
            .is_err()
    );
}

#[test]
fn shrinking_viewport_keeps_a_previously_visible_cursor_inside() {
    assert_eq!(acquisition::resized_top(25, 54, 54, 24, 2048), 31);
    assert_eq!(acquisition::resized_top(25, 54, 32, 24, 2048), 25);
    assert_eq!(acquisition::resized_top(25, 54, 54, 30, 2048), 25);
    assert_eq!(acquisition::resized_top(25, 54, 100, 24, 2048), 25);
}

#[test]
fn streamed_text_replays_in_order_and_stops_when_the_stream_closes() {
    let mut native = Snapshot::new(8, 8).unwrap();
    native.viewport.bottom = 3;
    let mut frames = Frames::new(8, 4).unwrap();
    let mut diff = Diff::new(1024 * 1024).unwrap();
    let mut actual = Terminal::new(8, 4).unwrap();
    let mut oracle = Terminal::new(8, 4).unwrap();
    actual.write(
        frames
            .emit(&mut diff, &native, &native, None, true)
            .unwrap(),
    );
    assert!(frames.replay(b"lost\r\n").is_none());
    frames.begin_stream(7, 7);
    for line in 0..3000 {
        let text = format!("N{line:05}\r\n");
        oracle.write(text.as_bytes());
        let replayed = frames.replay(text.as_bytes()).unwrap().to_owned();
        actual.write(replayed.as_bytes());
    }
    assert_eq!(frames.take_streamed_rows(), 3000);
    assert_eq!(frames.take_streamed_rows(), 0);
    let rows = |terminal: &mut Terminal| -> Vec<String> {
        terminal
            .dump()
            .unwrap()
            .lines()
            .filter(|line| line.starts_with("row ") || line.starts_with("scrollback rows="))
            .map(|line| line.replace("[]:", "[ ]:"))
            .collect()
    };
    assert_eq!(rows(&mut actual), rows(&mut oracle));
    frames.end_stream();
    assert!(frames.replay(b"late\r\n").is_none());
}
