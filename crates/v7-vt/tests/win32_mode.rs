use v7_vt::Terminal;
#[test]
fn fragmented_combined_and_reset() -> Result<(), v7_vt::Error> {
    let mut t = Terminal::new(80, 24)?;
    assert!(!t.mode(9001));
    for byte in b"\x1b[?1004;9001h" {
        t.write(&[*byte]);
    }
    assert!(t.mode(9001));
    t.write(b"\x1b[?9001l");
    assert!(!t.mode(9001));
    t.write(b"\x1b]0;\x1b[?9001h\x07");
    assert!(!t.mode(9001));
    t.write(b"\x1bP\x1b[?9001h\x1b\\");
    assert!(!t.mode(9001));
    t.write(b"\x1b[?9001\x18h");
    assert!(!t.mode(9001));
    t.write(b"\x1b[?9001h\x1b[!p");
    assert!(!t.mode(9001));
    t.write(b"\x1b[?9001h\x1bc");
    assert!(!t.mode(9001));
    Ok(())
}
