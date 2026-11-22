use core::fmt::Write;
use v7_core::trace_log::{FILE, LIMIT_BYTES, Line};

#[test]
fn line_has_time_process_and_message() {
    let mut line = Line::new([2026, 11, 22, 16, 27, 5], 4242);
    let (file, number) = ("crates/voyager7/src/backend.rs", 117);
    write!(line, "panic at {file}:{number}").unwrap();
    assert_eq!(
        line.finish(),
        b"2026-11-22 16:27:05 [4242] panic at crates/voyager7/src/backend.rs:117\r\n"
    );
    assert_eq!(FILE, "voyager7.log");
    assert_eq!(LIMIT_BYTES, 1 << 20);
}

#[test]
fn a_long_message_is_cut_at_a_character_and_still_ends_the_line() {
    let mut line = Line::new([2026, 1, 2, 3, 4, 5], 1);
    // Writing never fails: a trace must not turn into a second panic.
    for _ in 0..200 {
        line.write_str("é…").unwrap();
    }
    let bytes = line.finish();
    assert!(bytes.len() <= 512);
    assert!(bytes.ends_with(b"\r\n"));
    let text = core::str::from_utf8(bytes).unwrap();
    assert!(text.trim_end().ends_with(['é', '…']));
}
