//! The inbox chain drops prompt marks before matching conhost's cell widths.
use v7_backend_conpty::inbox_output::InboxOutput;
use v7_backend_conpty::inbox_widths::InboxWidths;

fn run(mut filter: InboxOutput, input: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0; InboxOutput::MAX_OUTPUT];
    for &byte in input {
        let n = filter.push(byte, &mut buf);
        out.extend_from_slice(buf.get(..n).unwrap_or_default());
    }
    loop {
        let n = filter.finish(&mut buf);
        if n == 0 {
            break;
        }
        out.extend_from_slice(buf.get(..n).unwrap_or_default());
    }
    out
}

fn width(c: char) -> u8 {
    v7_vt::codepoint_width(c)
}

#[test]
fn marks_are_dropped_without_widths() {
    let out = run(InboxOutput::new(None), b"a\x1b]133;A\x07b\x1b]133;B\x1b\\c");
    assert_eq!(out, b"abc");
}

#[test]
fn marks_are_dropped_before_width_padding() {
    let chained = run(
        InboxOutput::new(Some(InboxWidths::new(width))),
        "\x1b]133;A\x07e\u{301}x".as_bytes(),
    );
    let widths_only = {
        let mut filter = InboxWidths::new(width);
        let mut out = Vec::new();
        let mut buf = [0; InboxWidths::MAX_OUTPUT];
        for &byte in "e\u{301}x".as_bytes() {
            let n = filter.push(byte, &mut buf);
            out.extend_from_slice(buf.get(..n).unwrap_or_default());
        }
        out
    };
    assert_eq!(chained, widths_only);
    assert_ne!(
        widths_only,
        "e\u{301}x".as_bytes(),
        "the mark padding case must widen"
    );
}

#[test]
fn incomplete_prefix_and_utf8_flush_at_end() {
    let out = run(InboxOutput::new(Some(InboxWidths::new(width))), b"\x1b]13");
    assert_eq!(out, b"\x1b]13");
}
