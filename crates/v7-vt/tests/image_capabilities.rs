use v7_vt::Terminal;

#[test]
fn advertises_kitty_graphics_and_no_sixel() {
    let mut terminal = Terminal::new(80, 24).unwrap();
    let mut replies = [0; 256];

    // Yazi's graphics detection uses XTVERSION, Kitty APC and DA1. Kitty
    // graphics answer (ADR 0017); DA1 still lists no sixel (feature 4).
    terminal.write(b"\x1b[>q\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[c");
    let len = terminal.replies(&mut replies).unwrap();
    assert_eq!(
        &replies[..len],
        concat!(
            "\x1bP>|Voyager7 ",
            env!("CARGO_PKG_VERSION"),
            "\x1b\\\x1b_Gi=31;OK\x1b\\\x1b[?62;22c"
        )
        .as_bytes(),
    );

    // DA2 identifies a VT220, with no vendor-specific version. XTGETTCAP TN
    // and XTSMGRAPHICS must not report Ghostty's terminfo or sixel capabilities.
    terminal.write(b"\x1b[>c\x1bP+q544E\x1b\\\x1b[?1;1;0S\x1b[?2;1;0S");
    let len = terminal.replies(&mut replies).unwrap();
    assert_eq!(&replies[..len], b"\x1b[>1;0;0c");
}
