use v7_vt::{Terminal, render::RenderState};
#[test]
fn inspector_queries_modes_cell_sources_and_graphemes() -> Result<(), v7_vt::Error> {
    let mut terminal = Terminal::new(20, 4)?;
    terminal.write(b"\x1b[?2004h\x1b[4h\x1b[38;2;255;0;0mR\x1b[31mP\x1b[0mD\x1b]8;;https://example.org\x1b\\H\x1b]8;;\x1b\\");
    let modes = terminal.inspector_screen();
    assert!(modes.contains("Bracketed paste (2004): on"));
    assert!(modes.contains("Insert (4): on"));
    assert!(terminal.inspector_cell(0, 0)?.contains("RGB #FF0000"));
    assert!(terminal.inspector_cell(1, 0)?.contains("palette index 1"));
    assert!(terminal.inspector_cell(2, 0)?.contains("source: default"));
    let h = terminal.inspector_cell(3, 0)?;
    assert!(h.contains("U+0048"));
    assert!(h.contains("https://example.org"));
    let mut state = RenderState::new()?;
    state.update(&mut terminal)?;
    assert_eq!(state.next_dirty_row()?, Some(0));
    let mut text = [0; 256];
    let (_, _, style) = state.cell(0, &mut text)?;
    assert_eq!(style.foreground, [255, 0, 0]);
    assert!(terminal.inspector_cell(30, 0).is_err());
    Ok(())
}
