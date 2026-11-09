#[test]
fn every_osc_title_notifies_even_repeats_and_empty_reset() -> Result<(), v7_vt::Error> {
    let mut terminal = v7_vt::Terminal::new(80, 24)?;
    let initial = terminal.title_serial();
    terminal.write(b"plain text\x1b]7;file://PC/work\x07");
    assert_eq!(terminal.title_serial(), initial);
    for index in 1..=3 {
        terminal.write(b"\x1b]2;foo\x07");
        assert_eq!(terminal.title_serial(), initial + index);
    }
    terminal.write(b"\x1b]0;\x07");
    assert_eq!(terminal.title_serial(), initial + 4);
    Ok(())
}
