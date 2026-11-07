#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use v7_vt::Terminal;
#[test]
fn hold_lifecycle_and_timeout_reset() -> Result<(), v7_vt::Error> {
    let mut terminal = Terminal::new(80, 24)?;
    for byte in b"\x1b[?2026h" {
        terminal.write(&[*byte]);
    }
    assert!(terminal.mode(2026));
    assert_eq!(terminal.hold_serial(), 1);
    terminal.write(b"partial\x1b[?2026h");
    assert_eq!(
        terminal.hold_serial(),
        1,
        "repeated set must not extend deadline"
    );
    terminal.expire_render_hold()?;
    assert!(!terminal.mode(2026));
    terminal.write(b"\x1b[?2026hnext\x1b[?2026l");
    assert_eq!(terminal.hold_serial(), 2);
    assert!(!terminal.mode(2026));
    terminal.write(b"\x1b[?2026h\x1bc");
    assert!(!terminal.mode(2026));
    terminal.write(b"\x1b[?2026h");
    terminal.resize(90, 25)?;
    assert!(!terminal.mode(2026));
    Ok(())
}
#[test]
fn captured_psreadline_erase_is_explicit_black() -> Result<(), v7_vt::Error> {
    let mut terminal = Terminal::new(80, 24)?;
    terminal.write(b"\x1b[93mab\x1b[37m\x1b[40m \x1b[0m");
    let dump = terminal.dump()?;
    assert!(dump.contains("bg=p0"), "{dump}");
    Ok(())
}
#[test]
fn raw_provider_traces_preserve_the_color_distinction() -> Result<(), v7_vt::Error> {
    let mut bundled = Terminal::new(100, 45)?;
    let trace = include_bytes!("traces/psreadline-bundled.bin");
    // Inspect after deletion, before completion overwrites the erased cells.
    let end = trace
        .windows(6)
        .position(|bytes| bytes == b"\x1b[93mG")
        .ok_or(v7_vt::Error(-1))?;
    bundled.write(trace.get(..end).ok_or(v7_vt::Error(-1))?);
    assert!(bundled.dump()?.contains("bg=p0"));
    let mut inbox = Terminal::new(100, 45)?;
    inbox.write(include_bytes!("traces/psreadline-system.bin"));
    assert!(!inbox.dump()?.contains("bg=p0"));
    Ok(())
}

#[test]
fn legacy_pair_fix_removes_palette_zero_at_deletion_and_completion() -> Result<(), v7_vt::Error> {
    for trace in [
        include_bytes!("traces/psreadline-bundled.bin").as_slice(),
        include_bytes!("traces/psreadline-system.bin"),
    ] {
        let end = trace
            .windows(6)
            .position(|b| b == b"\x1b[93mG")
            .unwrap_or(trace.len());
        let mut terminal = Terminal::new(100, 45)?;
        let mut filter = v7_backend_conpty::legacy_colors::LegacyColors::default();
        let mut output = [0; 10];
        for (index, &byte) in trace.iter().enumerate() {
            if index == end {
                assert!(!terminal.dump()?.contains("bg=p0"));
            }
            let count = filter.push(byte, &mut output);
            terminal.write(&output[..count]);
        }
        let count = filter.finish(&mut output);
        terminal.write(&output[..count]);
        assert!(!terminal.dump()?.contains("bg=p0"));
    }
    Ok(())
}
