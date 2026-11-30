use v7_vt::{ColorSource, Terminal, render::RenderState};
#[test]
fn inspector_queries_modes_cell_sources_and_graphemes() -> Result<(), v7_vt::Error> {
    let mut terminal = Terminal::new(20, 4)?;
    terminal.write(b"\x1b[?2004h\x1b[4h\x1b[38;2;255;0;0mR\x1b[31mP\x1b[0mD\x1b]8;;https://example.org\x1b\\H\x1b]8;;\x1b\\");
    assert!(terminal.inspector_mode(2004, true));
    assert!(terminal.inspector_mode(4, false));
    assert!(!terminal.inspector_mode(4, true));
    assert!(!terminal.inspector_mode(1049, true));
    assert_eq!(terminal.inspector_screen().kitty_flags, 0);
    let red = terminal.inspector_cell(0, 0)?;
    assert_eq!(red.foreground, ColorSource::Rgb([255, 0, 0]));
    assert_eq!(red.background, ColorSource::Default);
    assert_eq!(
        (red.text.as_str(), red.codepoints.as_str()),
        ("R", "U+0052")
    );
    assert_eq!(red.width, 0);
    assert_eq!(
        terminal.inspector_cell(1, 0)?.foreground,
        ColorSource::Palette(1)
    );
    assert_eq!(
        terminal.inspector_cell(2, 0)?.foreground,
        ColorSource::Default
    );
    let h = terminal.inspector_cell(3, 0)?;
    assert_eq!(h.codepoints, "U+0048");
    assert_eq!(h.hyperlink, "https://example.org");
    let mut state = RenderState::new()?;
    state.update(&mut terminal)?;
    assert_eq!(state.next_dirty_row()?, Some(0));
    let mut text = [0; 256];
    let (_, _, style) = state.cell(0, &mut text)?;
    assert_eq!(style.foreground, [255, 0, 0]);
    assert!(terminal.inspector_cell(30, 0).is_err());
    Ok(())
}

#[test]
fn screen_report_exposes_real_memory() -> Result<(), v7_vt::Error> {
    let terminal = v7_vt::Terminal::new(80, 24)?;
    let report = terminal.inspector_screen();
    assert!(report.memory_available);
    assert!(report.memory.primary[0] > 0);
    assert!(report.memory.primary[1] >= report.memory.primary[2]);
    assert!(report.memory.primary[2] > 0);
    Ok(())
}

#[test]
fn screen_page_and_keyboard_getters_follow_terminal_state() -> Result<(), v7_vt::Error> {
    let mut terminal = Terminal::new(40, 8)?;
    let fresh = terminal.inspector_screen();
    assert!(fresh.page_available);
    assert!(!fresh.modify_other_keys_2);
    assert_eq!(fresh.viewport_location, "active");
    assert_eq!(fresh.page.columns, 40);
    assert!(fresh.page.rows >= 8);
    assert!(fresh.page.capacity_columns >= fresh.page.columns);
    assert!(fresh.page.capacity_rows >= fresh.page.rows);
    assert_eq!(fresh.page.memory_bytes, fresh.page.vm_pages * 4096);
    assert!(fresh.screen_max_bytes >= fresh.page.memory_bytes);
    terminal.write("\x1b[>4;2m\x1b[31mR\x1b[32mG\x1b[0me\u{301}\r\nrow 2\r\nrow 3".as_bytes());
    let report = terminal.inspector_screen();
    assert!(report.modify_other_keys_2);
    assert!(report.page.unique_styles >= 2);
    assert_eq!(report.page.grapheme_entries, 1);
    assert!(report.page.capacity_styles >= report.page.unique_styles);
    assert!(report.page.capacity_grapheme_bytes > 0);
    assert_eq!(terminal.inspector_cell(2, 0)?.text, "e\u{301}");
    terminal.write(b"\x1b[>4;0m\x1b[?1049h");
    let alternate = terminal.inspector_screen();
    assert!(!alternate.modify_other_keys_2);
    assert_eq!(alternate.page.grapheme_entries, 0);
    assert_eq!(alternate.page.columns, 40);
    terminal.write(b"\x1b[?1049l");
    assert_eq!(terminal.inspector_screen().page.grapheme_entries, 1);
    for _ in 0..100 {
        terminal.write(b"\r\nrow");
    }
    assert_eq!(terminal.inspector_screen().scrollback_rows, 95);
    terminal.scroll(Some(-1));
    assert_eq!(terminal.inspector_screen().viewport_location, "pin");
    terminal.scroll(Some(-1000));
    assert_eq!(terminal.inspector_screen().viewport_location, "top");
    terminal.scroll(None);
    assert_eq!(terminal.inspector_screen().viewport_location, "active");
    Ok(())
}

#[test]
fn title_and_directory_getters_match_the_screen_report() -> Result<(), v7_vt::Error> {
    let mut terminal = Terminal::new(20, 4)?;
    let same = |terminal: &Terminal| {
        let report = terminal.inspector_screen();
        assert_eq!(terminal.osc_title(), report.title.as_str());
        assert_eq!(terminal.osc_directory(), report.directory.as_str());
    };
    assert_eq!(terminal.osc_title(), "");
    assert_eq!(terminal.osc_directory(), "");
    same(&terminal);
    terminal.write(b"\x1b]0;first\x07\x1b]7;file://host/C:/v7\x1b\\");
    assert_eq!(terminal.osc_title(), "first");
    assert!(!terminal.osc_directory().is_empty());
    same(&terminal);
    terminal.write(b"\x1b]2;second \xff\x07");
    same(&terminal);
    terminal.write(b"\x1b]2;\x07");
    same(&terminal);
    Ok(())
}
