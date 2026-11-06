use std::{fs, path::Path};
use v7_vt::{Options, Terminal};

#[test]
fn corpus() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/corpus");
    let mut count = 0;
    for entry in fs::read_dir(&root)? {
        let path = entry?.path();
        if path.extension().is_none_or(|extension| extension != "vt") {
            continue;
        }
        let bytes = fs::read(&path)?;
        let options_path = path.with_extension("vt.options");
        let options = if options_path.exists() {
            Options::parse(&fs::read_to_string(options_path)?)?
        } else {
            Options::default()
        };
        let expected = fs::read_to_string(
            root.join("expected")
                .join(path.with_extension("txt").file_name().ok_or("filename")?),
        )?;
        let mut whole = Terminal::new(40, 12)?;
        let mut chunks = Terminal::new(40, 12)?;
        whole.configure(&options)?;
        chunks.configure(&options)?;
        whole.write(&bytes);
        let mut seed = 0x7654_3210_u32;
        let mut position = 0;
        while position < bytes.len() {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            let end = (position + 1 + seed as usize % 31).min(bytes.len());
            chunks.write(bytes.get(position..end).ok_or("chunk")?);
            position = end;
        }
        for terminal in [&mut whole, &mut chunks] {
            terminal.finish(&options)?;
            assert_eq!(terminal.dump()?, expected, "{}", path.display());
        }
        count += 1;
    }
    assert_eq!(count, 46);
    Ok(())
}

#[test]
fn rejects_invalid_configuration() -> Result<(), v7_vt::Error> {
    assert!(Terminal::new(0, 12).is_err());
    assert!(Terminal::new(40, 0).is_err());
    let mut terminal = Terminal::new(40, 12)?;
    assert!(terminal.resize(0, 12).is_err());
    for text in [
        "resize-cols 0",
        "resize-cols 65536",
        "resize-cols 20",
        "resize-rows 10",
        "unknown 1",
        "scrollback-max-lines -1",
        "scrollback-max-lines 1 extra",
    ] {
        assert!(Options::parse(text).is_err(), "{text}");
    }
    Ok(())
}

#[test]
fn long_grapheme_and_moving_owner() -> Result<(), v7_vt::Error> {
    let mut terminal = Terminal::new(40, 12)?;
    let text = format!("a{}", "\u{301}".repeat(20));
    terminal.write(text.as_bytes());
    let moved = Box::new(terminal);
    let expected = format!("[a{}]:0", "\\u{0301}".repeat(20));
    assert!(moved.dump()?.contains(&expected));
    Ok(())
}

#[test]
fn render_wrap_and_screen_flags() -> Result<(), v7_vt::Error> {
    let mut terminal = Terminal::new(4, 4)?;
    let mut state = v7_vt::render::RenderState::new()?;
    terminal.write(b"abcde");
    state.update(&mut terminal)?;
    let mut flags = [0; 4];
    while let Some(row) = state.next_dirty_row()? {
        *flags.get_mut(usize::from(row)).ok_or(v7_vt::Error(-1))? = state.row_flags()?;
    }
    assert_eq!(flags.first().copied().unwrap_or(0) & 1, 1);
    assert_eq!(flags.get(1).copied().unwrap_or(0) & 2, 2);
    assert!(!state.alternate);
    terminal.write(b"\x1b[?1049h");
    state.update(&mut terminal)?;
    assert!(state.alternate);
    terminal.write(b"\x1b[?1049l\x1b[3;1H\x1b]133;A\x07$");
    state.update(&mut terminal)?;
    assert!(!state.alternate);
    let mut prompt = false;
    while let Some(row) = state.next_dirty_row()? {
        if row == 2 {
            prompt = state.row_flags()? & 4 != 0;
        }
    }
    assert!(prompt);
    Ok(())
}
