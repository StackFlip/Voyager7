extern crate alloc;
#[path = "../../voyager7/src/screen.rs"]
mod screen;
#[test]
fn typed_snapshot_styles_graphemes_and_dirty_rows() -> Result<(), Box<dyn std::error::Error>> {
    let mut terminal = v7_vt::Terminal::new(40, 12)?;
    terminal.write(b"\x1b[38;2;1;128;255;48;2;240;20;3;4:3;9mA");
    terminal.write("日e\u{301}".as_bytes());
    let mut state = v7_vt::render::RenderState::new()?;
    state.update(&mut terminal)?;
    let screen = screen::Screen::capture(&mut state).map_err(|()| "capture")?;
    let mut key = Vec::with_capacity(73728);
    screen.row_key(0, &mut key).map_err(|()| "key")?;
    assert!(!key.is_empty());
    assert_eq!(screen.rows, 12);
    let cell = screen.cells.first().ok_or("cell")?;
    assert_eq!(cell.foreground, [1, 128, 255]);
    assert_eq!(cell.background, [240, 20, 3]);
    assert_eq!(cell.style.underline, 3);
    assert!(cell.style.strike());
    assert!(screen.cells.iter().any(|cell| cell.wide == 2));
    assert!(screen.cells.iter().any(|cell| cell.text == "e\u{301}"));
    state.clean()?;
    state.update(&mut terminal)?;
    assert_eq!(state.next_dirty_row()?, None);
    terminal.write(b"\x1b[3;1HX");
    state.update(&mut terminal)?;
    assert_eq!(state.next_dirty_row()?, Some(0));
    assert_eq!(state.next_dirty_row()?, Some(2));
    assert_eq!(state.next_dirty_row()?, None);
    Ok(())
}

#[test]
fn typed_cursor_shapes_visibility_and_inverse() -> Result<(), Box<dyn std::error::Error>> {
    let mut terminal = v7_vt::Terminal::new(4, 2)?;
    let mut state = v7_vt::render::RenderState::new()?;
    for (sequence, shape) in [("\x1b[2 q", 1), ("\x1b[4 q", 2), ("\x1b[6 q", 0)] {
        terminal.write(sequence.as_bytes());
        state.update(&mut terminal)?;
        assert_eq!(state.cursor.shape, shape);
        assert!(state.cursor.visible);
        state.clean()?;
    }
    terminal.write(b"\x1b[?25l\x1b[31;44;7;8mX");
    state.update(&mut terminal)?;
    assert!(!state.cursor.visible);
    let screen = screen::Screen::capture(&mut state).map_err(|()| "capture")?;
    let first = screen.cells.first().ok_or("cell")?;
    assert!(first.style.inverse());
    assert!(first.style.invisible());
    assert_eq!(first.foreground, first.background);
    Ok(())
}

#[test]
fn row_cache_key_changes_with_text_style_and_width() -> Result<(), Box<dyn std::error::Error>> {
    let mut terminal = v7_vt::Terminal::new(4, 2)?;
    terminal.write(b"A");
    let mut state = v7_vt::render::RenderState::new()?;
    state.update(&mut terminal)?;
    let mut screen = screen::Screen::capture(&mut state).map_err(|()| "capture")?;
    let mut original = Vec::with_capacity(73728);
    let mut changed = Vec::with_capacity(73728);
    screen.row_key(0, &mut original).map_err(|()| "key")?;
    let cell = screen.cells.first_mut().ok_or("cell")?;
    cell.text = "ب".into();
    screen.row_key(0, &mut changed).map_err(|()| "key")?;
    assert_ne!(original, changed);
    original.clone_from(&changed);
    screen.cells.first_mut().ok_or("cell")?.style.underline = 3;
    screen.row_key(0, &mut changed).map_err(|()| "key")?;
    assert_ne!(original, changed);
    original.clone_from(&changed);
    screen.cells.first_mut().ok_or("cell")?.wide = 1;
    screen.row_key(0, &mut changed).map_err(|()| "key")?;
    assert_ne!(original, changed);
    Ok(())
}

#[test]
fn joining_context_follows_only_soft_wraps() -> Result<(), Box<dyn std::error::Error>> {
    let mut terminal = v7_vt::Terminal::new(2, 4)?;
    terminal.write("خلال\r\nس".as_bytes());
    let mut state = v7_vt::render::RenderState::new()?;
    state.update(&mut terminal)?;
    let screen = screen::Screen::capture(&mut state).map_err(|()| "capture")?;
    assert_eq!(screen.context(0).after, Some("ا"));
    assert_eq!(screen.context(1).before, Some("ل"));
    assert_eq!(screen.context(1).after, None);
    assert_eq!(screen.context(2).before, None);
    Ok(())
}

#[test]
fn tall_surface_captures_and_updates_last_row() -> Result<(), Box<dyn std::error::Error>> {
    for rows in [67, 128] {
        let mut terminal = v7_vt::Terminal::new(240, rows)?;
        terminal.write(format!("\x1b[{rows};1HLAST").as_bytes());
        let mut state = v7_vt::render::RenderState::new()?;
        state.update(&mut terminal)?;
        let screen = screen::Screen::capture(&mut state).map_err(|()| "capture")?;
        assert_eq!(screen.rows, rows);
        assert_eq!(screen.dirty.len(), usize::from(rows));
        assert_eq!(screen.cells.len(), usize::from(rows) * 240);
        assert_eq!(
            screen
                .cells
                .get((usize::from(rows) - 1) * 240)
                .map(|c| c.text.as_str()),
            Some("L")
        );
    }
    Ok(())
}

#[test]
fn emoji_font_resolution_reassembles_vt_cells() -> Result<(), Box<dyn std::error::Error>> {
    let mut terminal = v7_vt::Terminal::new(80, 12)?;
    terminal.write("👨‍👩‍👧‍👦 🇱🇧 👍🏽 🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}".as_bytes());
    let mut state = v7_vt::render::RenderState::new()?;
    state.update(&mut terminal)?;
    let screen = screen::Screen::capture(&mut state).map_err(|()| "capture")?;
    assert!(screen.cells.iter().any(|c| c.text == "🇱"));
    let mut clusters = Vec::new();
    screen
        .visit_font_clusters(false, |cluster| {
            clusters.push(cluster.to_owned());
            Ok(())
        })
        .map_err(|()| "scan")?;
    for expected in [
        "👨‍👩‍👧‍👦",
        "🇱🇧",
        "👍🏽",
        "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
    ] {
        assert!(clusters.iter().any(|c| c == expected), "{expected}");
    }
    assert!(!clusters.iter().any(|c| c == "🇱" || c == "🏽"));
    Ok(())
}

#[test]
fn live_font_scan_visits_new_rtl_clusters() -> Result<(), Box<dyn std::error::Error>> {
    let mut terminal = v7_vt::Terminal::new(20, 4)?;
    terminal.write("旧".as_bytes());
    let mut state = v7_vt::render::RenderState::new()?;
    state.update(&mut terminal)?;
    let mut screen = screen::Screen::capture(&mut state).map_err(|()| "capture")?;
    state.clean()?;

    terminal.write("\x1b[2;1Hascii\x1b[3;1Hשָׁ ٹ".as_bytes());
    state.update(&mut terminal)?;
    screen.update(&mut state).map_err(|()| "update")?;
    let mut clusters = Vec::new();
    screen
        .visit_font_clusters(true, |cluster| {
            clusters.push(cluster.to_owned());
            Ok(())
        })
        .map_err(|()| "scan")?;
    assert!(clusters.iter().any(|cluster| cluster == "שָׁ"));
    assert!(clusters.iter().any(|cluster| cluster == "ٹ"));
    assert!(
        !clusters
            .iter()
            .any(|cluster| matches!(cluster.as_str(), "旧" | "a"))
    );
    Ok(())
}

#[test]
fn identical_scrolled_rows_do_not_request_another_paint() {
    let mut terminal = v7_vt::Terminal::new(8, 3).unwrap();
    terminal.write(b"same\r\nsame\r\nsame\r\n");
    let mut state = v7_vt::render::RenderState::new().unwrap();
    state.update(&mut terminal).unwrap();
    let mut screen = screen::Screen::capture(&mut state).unwrap();
    state.clean().unwrap();
    terminal.write(b"same\r\n");
    state.update(&mut terminal).unwrap();
    screen.update(&mut state).unwrap();
    assert!(screen.dirty.iter().all(|dirty| !dirty));
    state.clean().unwrap();
    terminal.write(b"\x1b[1;1H\x1b[31mX");
    state.update(&mut terminal).unwrap();
    screen.update(&mut state).unwrap();
    assert!(screen.dirty[0]);
    assert_eq!(screen.cells[0].text, "X");
}

// DECCOLM with mode 40 resizes the VT to 132 columns without a window or PTY
// resize (Ghostty behaviour). The typed screen must follow the VT so every
// cell and the cursor it hands the renderer lie inside its own grid.
fn assert_follows_vt(screen: &screen::Screen, state: &v7_vt::render::RenderState) {
    assert_eq!((screen.cols, screen.rows), (state.columns, state.row_count));
    assert_eq!(
        screen.cells.len(),
        usize::from(screen.cols) * usize::from(screen.rows)
    );
    assert!(screen.cursor.column < screen.cols && screen.cursor.row < screen.rows);
}

#[test]
fn deccolm_resizes_the_screen_with_the_vt() -> Result<(), Box<dyn std::error::Error>> {
    let mut terminal = v7_vt::Terminal::new(80, 25)?;
    let mut state = v7_vt::render::RenderState::new()?;
    state.update(&mut terminal)?;
    let mut screen = screen::Screen::capture(&mut state).map_err(|()| "capture")?;
    state.clean()?;
    terminal.write(b"\x1b[?40h\x1b[?3h\x1b#8\x1b[9;97H");
    state.update(&mut terminal)?;
    assert!(screen.update(&mut state).map_err(|()| "update")?);
    assert_follows_vt(&screen, &state);
    assert_eq!((screen.cols, screen.cursor.column), (132, 96));
    assert_eq!(screen.cells[usize::from(screen.cols) - 1].text, "E");
    assert!(screen.dirty.iter().all(|dirty| *dirty));
    state.clean()?;
    terminal.write(b"\x1b[?3l");
    state.update(&mut terminal)?;
    assert!(screen.update(&mut state).map_err(|()| "update")?);
    assert_follows_vt(&screen, &state);
    assert_eq!(screen.cols, 80);
    state.clean()?;
    terminal.write(b"x");
    state.update(&mut terminal)?;
    assert!(!screen.update(&mut state).map_err(|()| "update")?);
    Ok(())
}

// Replays the bundled-ConPTY output captured on Win10 up to Voyager7's exit 101
// (Cygwin login bash, vttest 2.7 menu 1, Return at the first diagram).
#[test]
fn vttest_cursor_menu_trace_keeps_the_screen_in_bounds() -> Result<(), Box<dyn std::error::Error>> {
    let trace = include_bytes!("fixtures/vttest-deccolm.vt");
    let mut terminal = v7_vt::Terminal::new(80, 25)?;
    let mut state = v7_vt::render::RenderState::new()?;
    state.update(&mut terminal)?;
    let mut screen = screen::Screen::capture(&mut state).map_err(|()| "capture")?;
    state.clean()?;
    for chunk in trace.chunks(256) {
        terminal.write(chunk);
        state.update(&mut terminal)?;
        screen.update(&mut state).map_err(|()| "update")?;
        assert_follows_vt(&screen, &state);
        state.clean()?;
    }
    assert_eq!(screen.cols, 132);
    Ok(())
}
