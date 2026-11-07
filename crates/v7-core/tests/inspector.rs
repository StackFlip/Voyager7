use v7_core::inspector::Capture;
#[test]
fn bounded_pause_clear_and_escaped_controls() {
    let mut c = Capture::default();
    c.push(b"\x1b[31m\r\n");
    assert_eq!(c.text(), "\\x1b[31m\\x0d\\x0a");
    c.paused = true;
    c.push(b"ignored");
    assert_eq!(c.text(), "\\x1b[31m\\x0d\\x0a");
    c.clear();
    assert_eq!(c.text(), "");
    c.paused = false;
    c.push(&vec![b'x'; 20000]);
    assert_eq!(c.text().len(), 4096);
}
