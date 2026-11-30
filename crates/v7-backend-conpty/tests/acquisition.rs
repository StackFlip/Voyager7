extern crate alloc;
#[path = "../src/scraper_acquire.rs"]
mod acquisition;
use acquisition::{Departed, Frames};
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
        actual.write(
            frames
                .emit(&mut diff, &old, &native, Departed::Retained, true)
                .unwrap(),
        );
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
                    .emit(&mut diff, &old, &native, Departed::Predicted(layout), false)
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
            .emit(&mut diff, &old, &new, Departed::Predicted(layout), false)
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

/// Row `y` of the UI terminal's viewport, without trailing blanks.
fn row_text(terminal: &Terminal, y: u16) -> String {
    let columns = terminal.size().map_or(0, |size| size.0);
    let text: String = (0..columns)
        .map(|x| {
            terminal
                .inspector_cell(x, y)
                .map_or_else(|_| String::from("?"), |cell| cell.text)
        })
        .collect();
    String::from(text.trim_end())
}

/// Fable's Win7 resize storm (cmd output, 40 window resizes): after a shrink left
/// the cursor on the last row, each grow pulled history rows down in the UI while
/// the native window grew into blank rows below, and the repaint from native cells
/// overwrote the pulled rows. The last output lines vanished from the screen.
#[test]
fn a_resize_storm_keeps_the_native_window_on_the_rows_the_terminal_shows() {
    const BUFFER: u16 = 2101;
    for (last, start) in [(300_u16, 30_u16), (2063, 39)] {
        // cmd's output: buffer row y reads R{y}; the cursor ends on row `last`.
        let mut terminal = Terminal::new(20, start).unwrap();
        terminal.set_resize_reflow(false);
        let lines: Vec<String> = (0..=last).map(|y| format!("R{y}")).collect();
        terminal.write(lines.join("\r\n").as_bytes());
        let (mut top, mut height) = (last + 1 - start, start);
        for rows in [17, 32, 6, 11, 36, 39, 2, 25, 17, 32, 6, 11, 2, 40, 25] {
            top = acquisition::resized_top(top, top + height - 1, last, rows, BUFFER);
            height = rows;
            // The host resizes the UI after a native pause barrier: no reflow.
            terminal.resize(20, rows).unwrap();
            for y in 0..rows {
                let row = top + y;
                let native = if row <= last {
                    format!("R{row}")
                } else {
                    String::new()
                };
                assert_eq!(row_text(&terminal, y), native, "{rows} rows, row {y}");
            }
            assert_eq!(terminal.cursor_position().unwrap().1, last - top);
        }
    }
}

#[test]
fn a_window_grows_into_blank_rows_below_a_cursor_above_its_last_row() {
    // After cls the prompt sits at the top: neither the UI nor conhost pulls history.
    let mut terminal = Terminal::new(20, 10).unwrap();
    terminal.set_resize_reflow(false);
    terminal.write(b"R0\r\nR1\r\nR2");
    let top = acquisition::resized_top(0, 9, 2, 25, 2048);
    assert_eq!(top, 0);
    terminal.resize(20, 25).unwrap();
    assert_eq!(row_text(&terminal, 0), "R0");
    assert_eq!(terminal.cursor_position().unwrap().1, 2);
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
            .emit(&mut diff, &native, &native, Departed::Replayed, true)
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

/// Rows `rows` of an 8-column native buffer read `L{row}`.
fn label_rows(native: &mut Snapshot, rows: core::ops::Range<u16>) {
    for (row, cells) in native.cells.chunks_mut(8).enumerate() {
        if !rows.contains(&u16::try_from(row).unwrap_or(u16::MAX)) {
            continue;
        }
        for (cell, byte) in cells.iter_mut().zip(format!("L{row}").bytes()) {
            cell.character = u16::from(byte);
        }
    }
}
#[test]
fn rows_a_cooked_echo_scrolls_out_without_a_ledger_reach_history() {
    // Bug 6: 200 numbered lines, then `echo DONE0` typed at the prompt. The Enter
    // echo moves the window down one row with no hook write, so the capture has
    // no layout. The row that left the top must still reach the UI's history.
    let mut old = Snapshot::new(8, 64).unwrap();
    label_rows(&mut old, 0..24);
    old.viewport.top = 20;
    old.viewport.bottom = 23;
    old.cursor.row = 23;
    let mut frames = Frames::new(8, 4).unwrap();
    let mut diff = Diff::new(1024 * 1024).unwrap();
    let mut actual = Terminal::new(8, 4).unwrap();
    actual.write(
        frames
            .emit(&mut diff, &old, &old, Departed::Retained, true)
            .unwrap(),
    );
    let mut new = old.clone();
    label_rows(&mut new, 24..25);
    new.viewport.top = 21;
    new.viewport.bottom = 24;
    new.cursor.row = 24;
    actual.write(
        frames
            .emit(&mut diff, &old, &new, Departed::Retained, false)
            .unwrap(),
    );
    let dump = actual.dump().unwrap();
    let history = dump.split("scrollback rows=").nth(1).unwrap();
    assert!(history.starts_with("1\n"), "{dump}");
    assert!(history.contains("[L]:0 [2]:0 [0]:0 []:0"), "{dump}");
    // Streamed text already moved the frame: nothing departs again.
    let mut replayed = new.clone();
    label_rows(&mut replayed, 25..26);
    replayed.viewport.top = 22;
    replayed.viewport.bottom = 25;
    replayed.cursor.row = 25;
    actual.write(
        frames
            .emit(&mut diff, &new, &replayed, Departed::Replayed, false)
            .unwrap(),
    );
    assert!(actual.dump().unwrap().contains("scrollback rows=1\n"));
}
