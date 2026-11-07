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
