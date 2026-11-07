use v7_vt::Terminal;

fn active(terminal: &Terminal) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let dump = terminal.dump()?;
    let screen = dump
        .split("scrollback rows=")
        .next()
        .ok_or("missing screen")?;
    Ok(text_rows(screen))
}

#[test]
fn backend_without_history_does_not_reveal_history_on_growth() {
    let mut terminal = Terminal::new(20, 3).unwrap();
    terminal.set_resize_pull_scrollback(false).unwrap();
    terminal.write(b"old\r\nfirst\r\nsecond\r\nthird");
    terminal.resize(20, 5).unwrap();
    let rows = active(&terminal).unwrap();
    assert!(rows[0].starts_with("first"), "{rows:?}");
    assert!(rows[1].starts_with("second"), "{rows:?}");
    assert!(rows[2].starts_with("third"), "{rows:?}");
}

fn text_rows(dump: &str) -> Vec<String> {
    dump.lines()
        .filter(|line| line.starts_with("row "))
        .map(|line| {
            line.split('[')
                .skip(1)
                .filter_map(|cell| cell.split(']').next())
                .collect::<String>()
                .replace("\\u{0000}", "")
                .trim()
                .to_owned()
        })
        .collect()
}
#[test]
fn numbered_output_survives_resize_storm_and_scrolled_output() {
    let mut terminal = Terminal::new(80, 24).unwrap();
    terminal.set_resize_pull_scrollback(false).unwrap();
    for number in 0..240 {
        let cols = [80, 77, 73, 70, 100, 48, 120, 60][number % 8];
        let rows = [24, 20, 30, 12, 40][number % 5];
        terminal.resize(cols, rows).unwrap();
        terminal.write(format!("N{number:04}\r\n").as_bytes());
        if number % 3 == 0 {
            terminal.scroll(Some(-3));
        }
    }
    terminal.scroll(None);
    let dump = terminal.dump().unwrap();
    let (screen, history) = dump.split_once("scrollback rows=").unwrap();
    let numbers: Vec<_> = text_rows(history)
        .into_iter()
        .chain(text_rows(screen))
        .filter(|line| line.starts_with('N'))
        .collect();
    let expected: Vec<_> = (0..240).map(|n| format!("N{n:04}")).collect();
    assert_eq!(numbers, expected);
}

#[test]
fn alternate_screen_resize_preserves_primary_history() {
    let mut terminal = Terminal::new(80, 24).unwrap();
    terminal.write(b"primary-marker\x1b[?1049h");
    for (cols, rows) in [(80, 24), (40, 12), (120, 40), (60, 20), (80, 24)] {
        terminal.resize(cols, rows).unwrap();
        terminal.write(b"\x1b[2J\x1b[HTUI-marker");
        assert!(active(&terminal).unwrap()[0].starts_with("TUI-marker"));
    }
    terminal.write(b"\x1b[?1049l");
    assert!(
        active(&terminal)
            .unwrap()
            .iter()
            .any(|row| row.starts_with("primary-marker"))
    );
}

#[test]
fn full_screen_animation_restores_all_primary_cells_and_cursor_after_resize() {
    let mut terminal = Terminal::new(120, 49).unwrap();
    terminal.write(b"\x1b[3;7H\x1b[32mPRIMARY\x1b[0m\x1b[7;11H");
    let before = terminal.dump().unwrap();
    terminal.write(b"\x1b[?1049h\x1b[?25l");
    for (cols, rows) in [(120, 49), (110, 45), (90, 30), (120, 49)] {
        terminal.resize(cols, rows).unwrap();
        terminal.write(b"\x1b[?2026h\x1b[2J\x1b[5;11H\x1b[34mGHOST\x1b[0m\x1b[?2026l");
    }
    terminal.write(b"\x1b[?1049l\x1b[?25h");
    assert_eq!(terminal.dump().unwrap(), before);
}
