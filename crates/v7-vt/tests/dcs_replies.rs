use v7_vt::Terminal;

fn replies(terminal: &mut Terminal, query: &[u8]) -> Option<Vec<u8>> {
    let mut bytes = [0; 256];
    terminal.write(query);
    let len = terminal.replies(&mut bytes).ok()?;
    bytes.get(..len).map(<[u8]>::to_vec)
}

#[test]
fn suppressed_dcs_replies_leave_other_replies_in_order() {
    let mut terminal = Terminal::new(80, 24).unwrap();
    terminal.set_dcs_replies(false);

    // Part of Yazi's probe as inbox conhost forwards it (DECRQM, XTVERSION,
    // DECRQM), plus DA3 and DA1. Only the DCS-framed replies are dropped.
    let got = replies(
        &mut terminal,
        b"\x1b[?12$p\x1b[>q\x1b[?5522$p\x1b[=c\x1b[0c",
    );
    assert_eq!(
        got.as_deref(),
        Some(&b"\x1b[?12;2$y\x1b[?5522;0$y\x1b[?62;22c"[..])
    );
}

#[test]
fn dcs_replies_are_sent_by_default_and_after_reenabling() {
    let mut terminal = Terminal::new(80, 24).unwrap();
    let version = concat!("\x1bP>|Voyager7 ", env!("CARGO_PKG_VERSION"), "\x1b\\");
    assert_eq!(
        replies(&mut terminal, b"\x1b[>q").as_deref(),
        Some(version.as_bytes())
    );

    terminal.set_dcs_replies(false);
    assert_eq!(
        replies(&mut terminal, b"\x1b[>q\x1b[=c").as_deref(),
        Some(&b""[..])
    );
    terminal.set_dcs_replies(true);
    let got = replies(&mut terminal, b"\x1b[>q\x1b[=c");
    let expected = [version.as_bytes(), b"\x1bP!|00000000\x1b\\"].concat();
    assert_eq!(got.as_deref(), Some(expected.as_slice()));
}
