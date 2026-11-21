#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]
use v7_backend_scraper::{Cell, Diff, Error, Hints, LEADING, Shape, Snapshot, TRAILING};
use v7_vt::{Terminal, render::RenderState};

thread_local! { static THEME: ([u8; 3], [u8; 3], [[u8; 3]; 256]) = { let c = Terminal::new(1, 1).unwrap().colors.clone(); (c.foreground, c.background, c.palette) }; }
fn expected_color(snapshot: &Snapshot, index: u16, foreground: bool) -> [u8; 3] {
    let theme = &THEME.with(|t| *t);
    if index == if foreground { 7 } else { 0 } {
        return if foreground { theme.0 } else { theme.1 };
    }
    thread_local! { static BASELINE: [[u8; 3]; 16] = Snapshot::new(1, 1).unwrap().palette; }
    let baseline = BASELINE.with(|p| *p);
    if snapshot.palette[usize::from(index)] == baseline[usize::from(index)] {
        theme.2[usize::from(v7_backend_scraper::ansi(index))]
    } else {
        snapshot.palette[usize::from(index)]
    }
}
fn check(terminal: &mut Terminal, snapshot: &Snapshot) {
    let mut state = RenderState::new().unwrap();
    state.update(terminal).unwrap();
    assert_eq!(state.columns, snapshot.viewport.columns());
    assert_eq!(state.row_count, snapshot.viewport.rows());
    while let Some(y) = state.next_dirty_row().unwrap() {
        let row = snapshot.row(y);
        for x in 0..state.columns {
            let cell = row[usize::from(x)];
            let mut text = [0; 32];
            let (count, wide, style) = state.cell(x, &mut text).unwrap();
            if cell.attributes & TRAILING != 0 {
                assert_eq!(wide, 2, "tail {x},{y}");
                continue;
            }
            let expected = if (0xD800..=0xDBFF).contains(&cell.character) {
                let low = row[usize::from(x) + 1].character;
                char::from_u32(
                    0x10000 + ((u32::from(cell.character) - 0xD800) << 10) + u32::from(low)
                        - 0xDC00,
                )
                .unwrap()
            } else if cell.character < 32 {
                ' '
            } else {
                char::from_u32(u32::from(cell.character)).unwrap_or('\u{fffd}')
            };
            // A blank showing only its background may arrive erased: it looks the
            // same, and an erased cell has no foreground to compare.
            let erased = count == 0 && expected == ' ';
            if !erased {
                assert_eq!(
                    std::str::from_utf8(&text[..count]).unwrap(),
                    expected.to_string(),
                    "{x},{y}"
                );
                assert_eq!(
                    style.foreground,
                    expected_color(snapshot, cell.attributes & 15, true),
                    "fg {x},{y}"
                );
            }
            assert_eq!(
                style.background,
                expected_color(snapshot, (cell.attributes >> 4) & 15, false),
                "bg {x},{y}"
            );
            assert_eq!(style.inverse(), cell.attributes & 0x4000 != 0);
            assert_eq!(style.underline != 0, cell.attributes & 0x8000 != 0);
        }
    }
    let c = snapshot.cursor;
    let v = snapshot.viewport;
    if c.column >= v.left && c.column <= v.right && c.row >= v.top && c.row <= v.bottom {
        assert_eq!(state.cursor.column, c.column - v.left);
        assert_eq!(state.cursor.row, c.row - v.top);
        assert_eq!(state.cursor.visible, c.visible);
        assert_eq!(state.cursor.blinking, c.blinking);
        assert_eq!(
            state.cursor.shape,
            match c.shape {
                Shape::Bar => 0,
                Shape::Block => 1,
                Shape::Underline => 2,
            }
        );
    } else {
        assert!(!state.cursor.visible);
    }
}
fn start(snapshot: &Snapshot, diff: &mut Diff) -> Terminal {
    let mut terminal =
        Terminal::new(snapshot.viewport.columns(), snapshot.viewport.rows()).unwrap();
    terminal.set_resize_pull_scrollback(false).unwrap();
    terminal.write(diff.emit(None, snapshot, Hints::default()).unwrap());
    check(&mut terminal, snapshot);
    terminal
}
fn transition(old: &Snapshot, new: &Snapshot, hints: Hints<'_>) -> Terminal {
    let mut diff = Diff::new(4 * 1024 * 1024).unwrap();
    let mut terminal = start(old, &mut diff);
    terminal
        .resize(new.viewport.columns(), new.viewport.rows())
        .unwrap();
    terminal.write(diff.emit(Some(old), new, hints).unwrap());
    check(&mut terminal, new);
    terminal
}
fn numbered(columns: u16, rows: u16) -> Snapshot {
    let mut s = Snapshot::new(columns, rows).unwrap();
    for y in 0..rows {
        for x in 0..columns {
            s.cells[usize::from(y) * usize::from(columns) + usize::from(x)].character = 65 + y % 26;
        }
    }
    s
}
#[test]
fn cls_and_escape_clear_input_line_and_tui_redraw() {
    let old = numbered(80, 25);
    transition(
        &old,
        &Snapshot::new(80, 25).unwrap(),
        Hints {
            dy: Some(0),
            ..Hints::default()
        },
    );
    let mut new = old.clone();
    new.cells[80..160].fill(Cell::default());
    new.cursor.column = 12;
    new.cursor.row = 1;
    transition(&old, &new, Hints::default());
    for (i, c) in new.cells.iter_mut().enumerate() {
        c.character = 33 + (i % 80) as u16;
        c.attributes = (i % 256) as u16 | 0xC000;
    }
    new.palette[7] = [17, 33, 55];
    new.cursor.shape = Shape::Bar;
    new.cursor.blinking = true;
    transition(&old, &new, Hints::default());
}
fn row_records(dump: &str, count: u16) -> Vec<String> {
    dump.lines()
        .filter_map(|line| {
            if !line.starts_with("row ") && !line.starts_with("style ") {
                return None;
            }
            let mut parts = line.splitn(3, ' ');
            let kind = parts.next()?;
            let row: u16 = parts.next()?.parse().ok()?;
            if row >= count {
                return None;
            }
            Some(format!("{kind} {}", parts.next()?))
        })
        .collect()
}
#[test]
fn dir_scroll_known_and_inferred_history_is_exact() {
    let mut old = numbered(80, 25);
    for (i, cell) in old.cells.iter_mut().enumerate() {
        cell.attributes = (i % 256) as u16;
    }
    let mut initial_diff = Diff::new(1024 * 1024).unwrap();
    let initial = start(&old, &mut initial_diff).dump().unwrap();
    let screen = initial.split("scrollback rows=").next().unwrap();
    for count in [1_u16, 8, 25] {
        let mut new = old.clone();
        new.cells.copy_within(usize::from(count) * 80.., 0);
        new.cells[usize::from(25 - count) * 80..].fill(Cell {
            character: 90,
            attributes: 7,
        });
        for dy in [Some(-i32::from(count)), None] {
            if count == 25 && dy.is_none() {
                continue;
            }
            let terminal = transition(
                &old,
                &new,
                Hints {
                    dy,
                    ..Hints::default()
                },
            );
            let dump = terminal.dump().unwrap();
            let history = dump.split_once("scrollback rows=").unwrap().1;
            assert!(history.starts_with(&format!("{count}\n")), "{history}");
            assert_eq!(row_records(history, count), row_records(screen, count));
            let rows: Vec<_> = history.lines().filter(|s| s.starts_with("row ")).collect();
            for y in 0..count {
                assert!(rows[usize::from(y)].contains(&format!(
                    "[{}]:0",
                    char::from_u32(u32::from(65 + y)).unwrap()
                )));
            }
        }
    }
}
#[test]
fn long_scroll_requires_and_preserves_intermediate_rows() {
    let old = numbered(10, 3);
    let new = Snapshot::new(10, 3).unwrap();
    let history = numbered(10, 7);
    let mut diff = Diff::new(10000).unwrap();
    assert_eq!(
        diff.emit(
            Some(&old),
            &new,
            Hints {
                dy: Some(-7),
                ..Hints::default()
            }
        ),
        Err(Error::MissingHistory)
    );
    let terminal = transition(
        &old,
        &new,
        Hints {
            dy: Some(-7),
            scrolled_out: Some(&history.cells),
            ..Hints::default()
        },
    );
    let dump = terminal.dump().unwrap();
    let history = dump.split_once("scrollback rows=7\n").unwrap().1;
    for (i, row) in history
        .lines()
        .filter(|s| s.starts_with("row "))
        .enumerate()
    {
        assert!(row.contains(&format!("[{}]:0", char::from_u32(65 + i as u32).unwrap())));
    }
}
#[test]
fn cjk_surrogates_and_replacing_wide_cells() {
    let old = Snapshot::new(10, 3).unwrap();
    let mut new = old.clone();
    new.cells[0] = Cell {
        character: 0x4E2D,
        attributes: 7 | LEADING,
    };
    new.cells[1] = Cell {
        character: 0x4E2D,
        attributes: 7 | TRAILING,
    };
    new.cells[8] = Cell {
        character: 0xD83D,
        attributes: 7 | LEADING,
    };
    new.cells[9] = Cell {
        character: 0xDE00,
        attributes: 7 | TRAILING,
    };
    transition(&old, &new, Hints::default());
    transition(&new, &old, Hints::default());
    let mut changed = new.clone();
    changed.cells[0].character = 0x6587;
    changed.cells[1].character = 0x6587;
    transition(&new, &changed, Hints::default());
}
fn random(seed: &mut u64) -> u16 {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    *seed as u16
}
#[test]
fn fixed_seed_random_frames_and_resize_storm() {
    let mut seed = 0x710A_BCDE_1234_5678;
    let mut old = Snapshot::new(40, 12).unwrap();
    let mut diff = Diff::new(1024 * 1024).unwrap();
    let mut terminal = start(&old, &mut diff);
    for frame in 0..300 {
        let mut new = if frame % 7 == 0 {
            Snapshot::new(8 + random(&mut seed) % 73, 3 + random(&mut seed) % 23).unwrap()
        } else {
            old.clone()
        };
        for _ in 0..100 {
            let index = usize::from(random(&mut seed)) % new.cells.len();
            new.cells[index] = Cell {
                character: 32 + random(&mut seed) % 95,
                attributes: random(&mut seed) & 0xC0FF,
            };
        }
        new.cursor.column = random(&mut seed) % new.columns;
        new.cursor.row = random(&mut seed) % new.rows;
        new.cursor.visible = frame % 2 == 0;
        terminal.resize(new.columns, new.rows).unwrap();
        terminal.write(
            diff.emit(
                Some(&old),
                &new,
                Hints {
                    dy: Some(0),
                    dirty_rows: &[(0, 0)],
                    ..Hints::default()
                },
            )
            .unwrap(),
        );
        check(&mut terminal, &new);
        old = new;
    }
}
#[test]
fn viewport_downscroll_and_limits() {
    let mut old = numbered(20, 10);
    let mut new = old.clone();
    new.viewport = v7_backend_scraper::Rect {
        left: 2,
        top: 2,
        right: 15,
        bottom: 7,
    };
    transition(&old, &new, Hints::default());
    old = Snapshot::new(20, 10).unwrap();
    new = numbered(20, 10);
    transition(
        &old,
        &new,
        Hints {
            dy: Some(2),
            ..Hints::default()
        },
    );
    let mut diff = Diff::new(1).unwrap();
    assert_eq!(
        diff.emit(None, &old, Hints::default()),
        Err(Error::OutputLimit)
    );
    assert!(Snapshot::new(513, 25).is_err());
    new.viewport.right = 50;
    assert_eq!(
        diff.emit(None, &new, Hints::default()),
        Err(Error::Dimensions)
    );
}

#[test]
fn supplied_history_overrides_departing_rows_and_resize_scroll_is_rejected() {
    let old = numbered(10, 3);
    let new = Snapshot::new(10, 3).unwrap();
    let history = [Cell {
        character: 88,
        attributes: 0x1E,
    }; 10];
    let terminal = transition(
        &old,
        &new,
        Hints {
            dy: Some(-1),
            scrolled_out: Some(&history),
            ..Hints::default()
        },
    );
    let dump = terminal.dump().unwrap();
    assert!(
        dump.split_once("scrollback rows=1\n")
            .unwrap()
            .1
            .contains("[X]:0")
    );
    let resized = Snapshot::new(12, 3).unwrap();
    let mut diff = Diff::new(10000).unwrap();
    assert_eq!(
        diff.emit(
            Some(&old),
            &resized,
            Hints {
                dy: Some(-1),
                ..Hints::default()
            }
        ),
        Err(Error::ResizeScroll)
    );
    assert_eq!(
        diff.emit(
            Some(&old),
            &new,
            Hints {
                dy: Some(i32::MIN),
                ..Hints::default()
            }
        ),
        Err(Error::ScrollLimit)
    );
}

#[test]
fn conhost_separate_combining_unit_and_ambiguous_wide_columns() {
    let mut snapshot = Snapshot::new(8, 2).unwrap();
    let mut terminal = Terminal::new(8, 2).unwrap();
    snapshot.cells[0].character = u16::from(b'e');
    snapshot.cells[1].character = 0x0301;
    snapshot.cells[2].character = u16::from(b'Z');
    snapshot.cells[3] = Cell {
        character: 0x2192,
        attributes: 7 | LEADING,
    };
    snapshot.cells[4] = Cell {
        character: 0x2192,
        attributes: 7 | TRAILING,
    };
    snapshot.cells[5].character = u16::from(b'Q');
    snapshot.cells[7].character = 0x0301;
    let mut diff = Diff::new(65536).unwrap();
    terminal.write(diff.emit(None, &snapshot, Hints::default()).unwrap());
    let mut state = RenderState::new().unwrap();
    state.update(&mut terminal).unwrap();
    assert_eq!(state.next_dirty_row().unwrap(), Some(0));
    for (x, expected) in ["e", " \u{301}", "Z", "→", " ", "Q", " ", " \u{301}"]
        .iter()
        .enumerate()
    {
        let mut bytes = [0; 16];
        let (count, _, _) = state.cell(u16::try_from(x).unwrap(), &mut bytes).unwrap();
        assert_eq!(
            core::str::from_utf8(&bytes[..count]).unwrap(),
            *expected,
            "column {x}"
        );
    }
}

#[test]
fn isolated_surrogate_does_not_erase_unchanged_neighbor() {
    let mut old = Snapshot::new(8, 2).unwrap();
    old.cells[0].character = 65;
    old.cells[1].character = 90;
    let mut new = old.clone();
    new.cells[0].character = 0xD800;
    let mut diff = Diff::new(65536).unwrap();
    let mut terminal = Terminal::new(8, 2).unwrap();
    terminal.write(diff.emit(None, &old, Hints::default()).unwrap());
    terminal.write(diff.emit(Some(&old), &new, Hints::default()).unwrap());
    let mut state = RenderState::new().unwrap();
    state.update(&mut terminal).unwrap();
    assert_eq!(state.next_dirty_row().unwrap(), Some(0));
    for (column, expected) in [(0, "�"), (1, "Z")] {
        let mut text = [0; 16];
        let (count, _, _) = state.cell(column, &mut text).unwrap();
        assert_eq!(core::str::from_utf8(&text[..count]).unwrap(), expected);
    }
}

#[test]
fn startup_defaults_cmd_color_and_palette_restore() {
    let old = Snapshot::new(8, 2).unwrap();
    let mut diff = Diff::new(65536).unwrap();
    let bytes = diff.emit(None, &old, Hints::default()).unwrap();
    assert!(!bytes.windows(3).any(|s| s == b"]4;"));
    assert!(bytes.windows(6).any(|s| s == b"39;49m"));
    let mut terminal = start(&old, &mut diff);
    let mut blue = old.clone();
    for c in &mut blue.cells {
        c.attributes = 0x1f;
    }
    terminal.write(diff.emit(Some(&old), &blue, Hints::default()).unwrap());
    check(&mut terminal, &blue);
    terminal.write(diff.emit(Some(&blue), &old, Hints::default()).unwrap());
    check(&mut terminal, &old);
    let mut changed = blue.clone();
    changed.palette[1] = [12, 34, 56];
    terminal.write(diff.emit(Some(&old), &changed, Hints::default()).unwrap());
    check(&mut terminal, &changed);
    let bytes = diff.emit(None, &blue, Hints::default()).unwrap();
    assert!(bytes.windows(7).any(|s| s == b"]104;4\x1b"));
    terminal.write(bytes);
    check(&mut terminal, &blue);
}

#[test]
fn captured_default_pair_is_fixed_and_channels_are_independent() {
    let mut snapshot = Snapshot::new(8, 2).unwrap();
    let mut diff = Diff::new(65536).unwrap();
    diff.set_startup_colors(0x1e, snapshot.palette);
    snapshot.cells.fill(Cell {
        character: 88,
        attributes: 0x1e,
    });
    let bytes = diff.emit(None, &snapshot, Hints::default()).unwrap();
    assert!(bytes.windows(6).any(|s| s == b"39;49m"));
    snapshot.cells[0].attributes = 0x1f;
    let bytes = diff.emit(None, &snapshot, Hints::default()).unwrap();
    assert!(bytes.windows(6).any(|s| s == b"97;49m"));
    snapshot.cells[0].attributes = 0x0e;
    let bytes = diff.emit(None, &snapshot, Hints::default()).unwrap();
    assert!(bytes.windows(6).any(|s| s == b"39;40m"));
}

#[test]
fn window_moves_clear_to_top_and_buffer_resize() {
    let mut old = numbered(80, 100);
    old.viewport = v7_backend_scraper::Rect {
        left: 0,
        top: 10,
        right: 79,
        bottom: 33,
    };
    old.cursor.row = 12;
    let mut diff = Diff::new(4 * 1024 * 1024).unwrap();
    let mut terminal = start(&old, &mut diff);
    for (rows, top, clear) in [
        (100, 30, false),
        (100, 5, false),
        (100, 0, true),
        (150, 40, false),
        (80, 2, false),
    ] {
        let mut new = numbered(80, rows);
        new.viewport = v7_backend_scraper::Rect {
            left: 0,
            top,
            right: 79,
            bottom: top + 23,
        };
        if clear {
            new.cells.fill(Cell::default());
        }
        new.cursor.row = top + 2;
        let bytes = diff.emit(Some(&old), &new, Hints::default()).unwrap();
        assert!(
            !bytes.contains(&b'\n'),
            "a viewport move is not a line feed"
        );
        terminal.write(bytes);
        check(&mut terminal, &new);
        old = new;
    }
}

#[test]
fn console_startup_cursor_preserves_config_and_size_changes_override() {
    let mut s = Snapshot::new(20, 4).unwrap();
    s.cursor.size = Some(25);
    s.cursor.shape = Shape::Underline;
    let mut diff = Diff::new(16384).unwrap();
    diff.set_startup_cursor_size(25);
    let mut terminal = Terminal::new(20, 4).unwrap();
    terminal.write(b"\x1b[6 q");
    let bytes = diff.emit(None, &s, Hints::default()).unwrap();
    assert!(!bytes.windows(2).any(|p| p == b" q"));
    terminal.write(bytes);
    let mut state = RenderState::new().unwrap();
    state.update(&mut terminal).unwrap();
    assert_eq!(state.cursor.shape, 0);
    s.cursor.size = Some(100);
    s.cursor.shape = Shape::Block;
    terminal.write(diff.emit(None, &s, Hints::default()).unwrap());
    state.update(&mut terminal).unwrap();
    assert_eq!(state.cursor.shape, 1);
    s.cursor.size = Some(25);
    terminal.write(diff.emit(None, &s, Hints::default()).unwrap());
    state.update(&mut terminal).unwrap();
    assert_eq!(state.cursor.shape, 1);
}

#[test]
fn native_echo_overlay_preserves_vt_prompt_and_truecolor() {
    let mut terminal = Terminal::new(16, 4).unwrap();
    terminal.write(b"\x1b[3;1H\x1b[38;2;12;34;56mPROMPT>\x1b[0m");
    let mut old = Snapshot::new(16, 8).unwrap();
    old.viewport.top = 2;
    old.viewport.bottom = 5;
    old.cursor.column = 7;
    old.cursor.row = 4;
    let mut new = old.clone();
    new.cells[4 * 16 + 7].character = u16::from(b'x');
    new.cursor.column = 8;
    let mut diff = Diff::new(65536).unwrap();
    terminal.write(diff.emit_overlay(&old, &new, 0).unwrap());
    let mut state = RenderState::new().unwrap();
    state.update(&mut terminal).unwrap();
    while let Some(y) = state.next_dirty_row().unwrap() {
        if y == 2 {
            let mut text = [0; 32];
            let (length, _, style) = state.cell(0, &mut text).unwrap();
            assert_eq!(&text[..length], b"P");
            assert_eq!(style.foreground, [12, 34, 56]);
            let (length, _, _) = state.cell(7, &mut text).unwrap();
            assert_eq!(&text[..length], b"x");
        }
    }
    assert_eq!(state.cursor.column, 8);
    assert_eq!(state.cursor.row, 2);
}

/// Windows PowerShell 5.1 on Win7 (no `PSReadLine`) writes its prompt as VT, so conhost's
/// row holds only the cooked echo. Ctrl+L echoes `^L`; Backspace erases it and leaves the
/// whole native row blank. The overlay must clear just those two cells: erasing from the
/// row's (now zero) content end wiped the VT prompt, which plain conhost keeps.
#[test]
fn native_echo_erasing_the_whole_input_keeps_the_vt_prompt() {
    let mut terminal = Terminal::new(16, 4).unwrap();
    terminal.write(b"\x1b[3;1HPS C:/> ^L");
    let mut old = Snapshot::new(16, 8).unwrap();
    old.viewport.top = 2;
    old.viewport.bottom = 5;
    old.cursor.column = 10;
    old.cursor.row = 4;
    let mut new = old.clone();
    for (x, byte) in [(8, b'^'), (9, b'L')] {
        old.cells[4 * 16 + x].character = u16::from(byte);
    }
    new.cursor.column = 8;
    let mut diff = Diff::new(65536).unwrap();
    terminal.write(diff.emit_overlay(&old, &new, 0).unwrap());
    assert_eq!(dump_rows(&terminal)[2].0, "PS C:/>");
    let mut state = RenderState::new().unwrap();
    state.update(&mut terminal).unwrap();
    assert_eq!((state.cursor.column, state.cursor.row), (8, 2));
}

#[test]
fn native_echo_scroll_preserves_vt_history_instead_of_native_blank_rows() {
    let mut terminal = Terminal::new(4, 3).unwrap();
    terminal.write(b"VT1\r\nVT2\r\nVT3");
    let mut old = Snapshot::new(4, 8).unwrap();
    old.viewport.top = 2;
    old.viewport.bottom = 4;
    old.cursor.column = 3;
    old.cursor.row = 4;
    let mut new = old.clone();
    new.viewport.top = 3;
    new.viewport.bottom = 5;
    new.cursor.column = 0;
    new.cursor.row = 5;
    let mut diff = Diff::new(65536).unwrap();
    terminal.write(diff.emit_overlay(&old, &new, -1).unwrap());
    assert!(terminal.dump().unwrap().contains("scrollback rows=1"));
    terminal.scroll(Some(-1));
    let mut state = RenderState::new().unwrap();
    state.update(&mut terminal).unwrap();
    while let Some(y) = state.next_dirty_row().unwrap() {
        if y == 0 {
            let mut text = [0; 32];
            let (length, _, _) = state.cell(0, &mut text).unwrap();
            assert_eq!(&text[..length], b"V");
        }
    }
}

#[test]
fn repeated_ascii_cells_compress_without_changing_glyphs_or_attributes() {
    let mut snapshot = Snapshot::new(80, 4).unwrap();
    snapshot.cells.fill(Cell {
        character: u16::from(b'x'),
        attributes: 0x1e,
    });
    for cell in &mut snapshot.cells[80..160] {
        cell.character = u16::from(b' ');
    }
    let mut diff = Diff::new(8192).unwrap();
    let bytes = diff.emit(None, &snapshot, Hints::default()).unwrap();
    assert!(
        bytes.len() < 160,
        "repeated rows should use fewer bytes: {}",
        bytes.len()
    );
    let mut terminal = Terminal::new(80, 4).unwrap();
    terminal.write(bytes);
    check(&mut terminal, &snapshot);
}

/// Independent model of processed, wrapped classic console output. It follows the
/// native observations in `v7-hook/tests/fixtures`: LF and wrap reset the column,
/// the window follows the cursor, and a row created at the buffer end is blank in the pen.
struct Console {
    snapshot: Snapshot,
    height: u16,
}
impl Console {
    fn new(columns: u16, rows: u16, height: u16, attributes: u16) -> Self {
        let mut snapshot = Snapshot::new(columns, rows).unwrap();
        snapshot.viewport.bottom = height - 1;
        snapshot.attributes = attributes;
        // The listener streams only into rows it verified blank in the current pen.
        snapshot.cells.fill(Cell {
            character: 32,
            attributes,
        });
        Self { snapshot, height }
    }
    fn line(&mut self) {
        let s = &mut self.snapshot;
        let width = usize::from(s.columns);
        if s.cursor.row + 1 == s.rows {
            s.cells.rotate_left(width);
            let start = s.cells.len() - width;
            s.cells[start..].fill(Cell {
                character: 32,
                attributes: s.attributes,
            });
        } else {
            s.cursor.row += 1;
        }
        if s.cursor.row > s.viewport.bottom {
            s.viewport.bottom = s.cursor.row;
            s.viewport.top = s.cursor.row + 1 - self.height;
        }
    }
    fn write(&mut self, text: &[u8]) {
        for &byte in text {
            match byte {
                7 => {}
                8 => self.snapshot.cursor.column = self.snapshot.cursor.column.saturating_sub(1),
                10 => {
                    self.snapshot.cursor.column = 0;
                    self.line();
                }
                13 => self.snapshot.cursor.column = 0,
                _ => {
                    let s = &mut self.snapshot;
                    let index = usize::from(s.cursor.row) * usize::from(s.columns)
                        + usize::from(s.cursor.column);
                    s.cells[index] = Cell {
                        character: u16::from(byte),
                        attributes: s.attributes,
                    };
                    if s.cursor.column + 1 == s.columns {
                        s.cursor.column = 0;
                        self.line();
                    } else {
                        s.cursor.column += 1;
                    }
                }
            }
        }
    }
    fn frame(&self) -> Snapshot {
        let mut frame = Snapshot::new(self.snapshot.columns, self.height).unwrap();
        self.snapshot.project(&mut frame).unwrap();
        frame
    }
}
fn replay(attributes: u16, chunks: &[&[u8]]) -> (Terminal, Console) {
    use v7_backend_scraper::stream::Stream;
    let mut console = Console::new(12, 40, 5, attributes);
    console.write(b"ready\r\n> ");
    let mut frame = console.frame();
    let mut diff = Diff::new(1024 * 1024).unwrap();
    let mut terminal = start(&frame, &mut diff);
    let mut stream = Stream::new(&frame, attributes, 7).unwrap();
    let mut vt = String::new();
    for chunk in chunks {
        console.write(chunk);
        vt.clear();
        stream.write(&mut frame, chunk, &mut vt).unwrap();
        terminal.write(vt.as_bytes());
        let native = console.frame();
        assert_eq!(frame.cells, native.cells, "frame after {chunk:?}");
        assert_eq!(
            (frame.cursor.column, frame.cursor.row),
            (native.cursor.column, native.cursor.row)
        );
        check(&mut terminal, &native);
    }
    (terminal, console)
}
#[test]
fn replayed_console_text_matches_native_cells_and_keeps_every_scrolled_row() {
    let lines: Vec<String> = (0..300).map(|n| format!("L{n:04}\r\n")).collect();
    let chunks: Vec<&[u8]> = lines.iter().map(String::as_bytes).collect();
    let (terminal, console) = replay(7, &chunks);
    let dump = terminal.dump().unwrap();
    // Two rows preceded the stream; the last four lines and the cursor row are visible.
    assert!(dump.contains("scrollback rows=297\n"), "{dump}");
    let scrolled: Vec<String> = dump
        .lines()
        .skip_while(|line| !line.starts_with("scrollback rows="))
        .filter(|line| line.starts_with("row "))
        .map(|line| {
            // An erased cell between text reads as the blank it shows.
            line.split('[')
                .skip(1)
                .filter_map(|cell| cell.split(']').next())
                .map(|cell| if cell.is_empty() { " " } else { cell })
                .collect()
        })
        .collect();
    assert_eq!(scrolled.len(), 297);
    assert_eq!(scrolled[0].trim_end(), "ready");
    assert_eq!(scrolled[1].trim_end(), "> L0000");
    for (index, line) in scrolled.iter().enumerate().skip(2) {
        assert_eq!(line.trim_end(), format!("L{:04}", index - 1));
    }
    assert_eq!(console.snapshot.cursor.row, 39);
}
#[test]
fn replay_follows_wrap_carriage_return_backspace_and_a_coloured_pen() {
    for attributes in [7, 0x1f, 0x70] {
        replay(
            attributes,
            &[
                b"0123456789",
                b"ab",
                b"wrapped at the right edge exactly twice.",
                b"\rover\x08\x08XY\n",
                b"\x07bell\r\n\r\n",
                b"tail",
                b"\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n\n",
                b"after the buffer end",
            ],
        );
    }
}

/// Text and width flag of each cell in row 0, as `RenderState` reports them.
fn row0(terminal: &mut Terminal, columns: u16) -> Vec<(String, u32)> {
    let mut state = RenderState::new().unwrap();
    state.update(terminal).unwrap();
    state.select_row(0).unwrap();
    (0..columns)
        .map(|x| {
            let mut text = [0; 16];
            let (count, wide, _) = state.cell(x, &mut text).unwrap();
            (
                core::str::from_utf8(&text[..count]).unwrap().to_owned(),
                wide,
            )
        })
        .collect()
}

/// Win7 conhost with a TrueType face and a non-DBCS code page keeps a CJK
/// character in one cell, without LEADING/TRAILING. Its glyph may cover a
/// following blank; next to other text it is replaced so no neighbour is lost.
#[test]
fn single_cell_wide_character_keeps_every_neighbor() {
    let row = |text: &[u16]| {
        let mut s = Snapshot::new(8, 2).unwrap();
        for (cell, &unit) in s.cells.iter_mut().zip(text) {
            cell.character = unit;
        }
        s
    };
    let a = u16::from(b'a');
    let b = u16::from(b'b');
    let blank = Snapshot::new(8, 2).unwrap();
    // Before a blank: the glyph takes the blank's column, later columns stay put.
    let spaced = row(&[a, 0x4E2D, 32, b]);
    // Before text: one replacement column, the neighbour survives.
    let crowded = row(&[a, 0x4E2D, b, b]);
    for (old, new, expected) in [
        (
            &blank,
            &spaced,
            [("a", 0), ("\u{4E2D}", 1), ("", 2), ("b", 0)],
        ),
        (
            &blank,
            &crowded,
            [("a", 0), ("\u{FFFD}", 0), ("b", 0), ("b", 0)],
        ),
        // Only the neighbour changes: the wide cell must be redrawn to match.
        (
            &spaced,
            &crowded,
            [("a", 0), ("\u{FFFD}", 0), ("b", 0), ("b", 0)],
        ),
        (
            &crowded,
            &spaced,
            [("a", 0), ("\u{4E2D}", 1), ("", 2), ("b", 0)],
        ),
    ] {
        let mut diff = Diff::new(65536).unwrap();
        let mut terminal = Terminal::new(8, 2).unwrap();
        terminal.write(diff.emit(None, old, Hints::default()).unwrap());
        terminal.write(diff.emit(Some(old), new, Hints::default()).unwrap());
        let cells = row0(&mut terminal, 8);
        for (x, (text, wide)) in expected.iter().enumerate() {
            assert_eq!(
                (cells[x].0.as_str(), cells[x].1),
                (*text, *wide),
                "column {x}: {cells:?}"
            );
        }
    }
    // The last column has no room for a second cell.
    let mut edge = Snapshot::new(4, 1).unwrap();
    edge.cells[3].character = 0x4E2D;
    let mut diff = Diff::new(65536).unwrap();
    let mut terminal = Terminal::new(4, 1).unwrap();
    terminal.write(diff.emit(None, &edge, Hints::default()).unwrap());
    assert_eq!(row0(&mut terminal, 4)[3], ("\u{FFFD}".to_owned(), 0));
}

/// The UI terminal after a VT-owned resize barrier: its resize reflows.
fn reflowing(columns: u16, rows: u16) -> Terminal {
    let mut terminal = Terminal::new(columns, rows).unwrap();
    terminal.set_resize_pull_scrollback(false).unwrap();
    terminal.set_resize_reflow(true);
    terminal
}
fn lines(rows: &[&str], columns: u16) -> Vec<Cell> {
    let mut cells = vec![Cell::default(); rows.len() * usize::from(columns)];
    for (y, row) in rows.iter().enumerate() {
        for (x, unit) in row.encode_utf16().enumerate() {
            cells[y * usize::from(columns) + x].character = unit;
        }
    }
    cells
}
fn screen(rows: &[&str], columns: u16) -> Snapshot {
    let mut s = Snapshot::new(columns, u16::try_from(rows.len()).unwrap()).unwrap();
    s.cells = lines(rows, columns);
    s
}
/// Every row of the dump, screen and history, as (text, soft-wrapped).
fn dump_rows(terminal: &Terminal) -> Vec<(String, bool)> {
    terminal
        .dump()
        .unwrap()
        .lines()
        .filter(|line| line.starts_with("row "))
        .map(|line| {
            let text: String = line
                .split('[')
                .skip(1)
                .filter_map(|cell| cell.split(']').next())
                .collect();
            (text.trim_end().to_owned(), line.contains(" wrap=1 "))
        })
        .collect()
}
/// Conhost has no unwritten cells: a short line arrives padded with blanks to the
/// console width. Painted as text, that padding reflows like text when a VT-owned
/// console narrows, and every history row gains a blank continuation row. A
/// default blank must reach the terminal as an erased cell, as a shell's short
/// line does in Ghostty, so only lines longer than the new width wrap.
#[test]
fn native_rows_reach_history_without_padding() {
    for odd in ["kl", "k\u{e9}"] {
        let first = screen(&["ab", "c\u{e9}", "ef"], 20);
        let second = screen(&["ef", "gh", "ij"], 20);
        let third = screen(&["st", "uv", "a long line of 18c"], 20);
        let departing = lines(&["ef", "gh", "ij", odd, "mn", "op", "qr"], 20);
        let mut diff = Diff::new(1 << 20).unwrap();
        let mut terminal = reflowing(20, 3);
        terminal.write(diff.emit(None, &first, Hints::default()).unwrap());
        let scroll = Hints {
            dy: Some(-2),
            ..Hints::default()
        };
        terminal.write(diff.emit(Some(&first), &second, scroll).unwrap());
        let long = Hints {
            dy: Some(-7),
            scrolled_out: Some(&departing),
            ..Hints::default()
        };
        terminal.write(diff.emit(Some(&second), &third, long).unwrap());
        let before = dump_rows(&terminal);
        assert_eq!(before.len(), 12, "{before:?}");
        terminal.resize(10, 3).unwrap();
        let after = dump_rows(&terminal);
        let wrapped: Vec<_> = after.iter().filter(|row| row.1).collect();
        // Only the 18-character line wraps.
        assert_eq!(wrapped, [&("a long lin".to_owned(), true)], "{after:?}");
        assert_eq!(after.len(), 13, "{after:?}");
    }
}
#[test]
fn streamed_rows_reach_history_without_padding() {
    use v7_backend_scraper::stream::Stream;
    let mut frame = Snapshot::new(20, 3).unwrap();
    let mut diff = Diff::new(1 << 20).unwrap();
    let mut terminal = reflowing(20, 3);
    terminal.write(diff.emit(None, &frame, Hints::default()).unwrap());
    let mut stream = Stream::new(&frame, 7, 7).unwrap();
    let mut vt = String::new();
    stream
        .write(
            &mut frame,
            b"l1\r\nl2\r\nl3\r\nl4\r\nl5\r\nl6\r\nl7",
            &mut vt,
        )
        .unwrap();
    terminal.write(vt.as_bytes());
    terminal.resize(10, 3).unwrap();
    let rows = dump_rows(&terminal);
    assert!(rows.iter().all(|row| !row.1), "{rows:?}");
    assert_eq!(rows.len(), 7, "{rows:?}");
}
