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

/// The primary screen that `mc` leaves behind under `ConPTY`: history, a prompt
/// longer than 49 columns, a command that already wraps at 80, and the cursor
/// on the final `$ ` row.
fn conpty_terminal() -> Result<Terminal, v7_vt::Error> {
    let mut terminal = Terminal::new(80, 25)?;
    terminal.set_resize_pull_scrollback(false)?;
    terminal.set_resize_defer_primary(true)?;
    for n in 1..=34 {
        terminal.write(format!("MC-PRE-{n:02}\r\n").as_bytes());
    }
    let prompt = b"Sal@DESKTOP-2OELN6F MSYS /c/v7/apps/fixture-mc/run2-msys2-voyager7/left\r\n";
    terminal.write(prompt);
    terminal.write(b"$ TERM=xterm-256color MC_PROFILE_ROOT=/c/v7/apps/fixture-mc/run2-msys2-voyager7/profile mc . ../right; echo MC-QUIT-$?\r\n\r\n");
    terminal.write(b"$ echo SUBSHELL-OK\r\nSUBSHELL-OK\r\n\r\n");
    terminal.write(prompt);
    terminal.write(b"$ ");
    Ok(terminal)
}

/// Conhost keeps its main buffer untouched while the alternate buffer is
/// active. MSYS2's runtime then puts the cursor back with an absolute CUP
/// after `mc` exits, so Voyager7's hidden primary must not move either.
#[test]
fn conpty_alternate_screen_resizes_leave_primary_rows_in_place() {
    let mut terminal = conpty_terminal().unwrap();
    let before = active(&terminal).unwrap();
    assert_eq!(terminal.cursor_position().unwrap(), (2, 24));
    // MSYS2 brackets mc's smcup/rmcup with mode 47.
    terminal.write(b"\x1b[?47h\x1b[?1049h\x1b[H\x1b[2Jpanels");
    for cols in [49, 105, 80] {
        terminal.resize(cols, 25).unwrap();
        terminal.write(b"\x1b[H\x1b[2Jpanels");
    }
    terminal.write(b"\x1b[?1049l\x1b[?47l\x1b[25;3H\r\nMC-QUIT-0");
    let after = active(&terminal).unwrap();
    assert_eq!(after[..24], before[1..], "{after:#?}");
    assert_eq!(after[24], "MC-QUIT-0");
}

/// A deferred resize is one resize from the size the primary had when the
/// alternate screen started, exactly like resizing without it.
#[test]
fn conpty_deferred_primary_resize_equals_a_direct_resize() {
    let mut direct = conpty_terminal().unwrap();
    direct.resize(49, 25).unwrap();
    let mut deferred = conpty_terminal().unwrap();
    deferred.write(b"\x1b[?1049h");
    for cols in [105, 63, 49] {
        deferred.resize(cols, 25).unwrap();
    }
    deferred.write(b"\x1b[?1049l");
    assert_eq!(active(&deferred).unwrap(), active(&direct).unwrap());
    assert_eq!(
        deferred.cursor_position().unwrap(),
        direct.cursor_position().unwrap()
    );
    let (direct_dump, deferred_dump) = (direct.dump().unwrap(), deferred.dump().unwrap());
    let history = |dump: &str| text_rows(dump.split_once("scrollback rows=").unwrap().1);
    assert_eq!(history(&deferred_dump), history(&direct_dump));
}

/// RIS from the alternate screen lands on a primary of the current size.
#[test]
fn conpty_reset_during_alternate_screen_uses_current_size() {
    let mut terminal = conpty_terminal().unwrap();
    terminal.write(b"\x1b[?1049h");
    terminal.resize(49, 25).unwrap();
    terminal.write(b"\x1bc");
    terminal.write(&[b'x'; 60]);
    let rows = active(&terminal).unwrap();
    assert_eq!(rows[0], "x".repeat(49));
    assert_eq!(rows[1], "x".repeat(11));
    assert_eq!(terminal.cursor_position().unwrap(), (11, 1));
}

/// Turning deferral off applies a pending primary resize immediately.
#[test]
fn conpty_disabling_deferral_catches_up_the_primary() {
    let mut direct = conpty_terminal().unwrap();
    direct.resize(49, 25).unwrap();
    let mut terminal = conpty_terminal().unwrap();
    terminal.write(b"\x1b[?1049h");
    terminal.resize(49, 25).unwrap();
    terminal.set_resize_defer_primary(false).unwrap();
    terminal.write(b"\x1b[?1049l");
    assert_eq!(active(&terminal).unwrap(), active(&direct).unwrap());
}
