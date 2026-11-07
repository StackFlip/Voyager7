use v7_core::inspector_events::{History, decode};
#[test]
fn split_sequences_and_bounds() {
    let mut h = History::default();
    h.receive(b"\x1b[?20", 1);
    h.receive(b"04h\x1b[38;2;255;0;0m\x1b]0;title", 2);
    h.receive(b"\x1b\\", 3);
    let t = h.text();
    assert!(t.contains("R0.002\tRX\tDECSET 2004 · Bracketed paste\tESC[?2004h"));
    assert!(t.contains("\tRX\tSGR 38;2;255;0;0\tESC[38;2;255;0;0m"));
    assert!(t.contains("\tRX\tOSC 0;title · Window title\tESC]0;titleESC\\"));
    h.paused = true;
    h.receive(b"ignored", 4);
    assert_eq!(h.text(), t);
    h.clear();
    assert!(h.text().is_empty());
    h.paused = false;
    for _ in 0..1000 {
        h.receive(&[27, b']'], 5);
    }
    assert!(h.text().len() < 16384);
    assert_eq!(decode(b"\x1b[2J"), "ED 2 · Erase in display");
    assert_eq!(decode(b"\x1b[3;21H"), "CUP 3;21 · Cursor position");
    assert_eq!(decode(b"\x1b[m"), "SGR 0");
    assert_eq!(decode(b"\x1b[4h"), "SM 4 · Insert mode");
    assert_eq!(decode(b"\x1b[?u"), "CSI ?u");
    assert_eq!(decode(b"\x1b7"), "DECSC · Save cursor");
}
#[test]
fn keyboard_format_exact_bytes_and_binding() {
    use v7_core::input::{Action, Modifiers, Text, WindowsKey};
    let k = WindowsKey {
        repeat_count: 1,
        control_character: None,
        virtual_key: 88,
        scan_code: 45,
        extended: false,
        action: Action::Press,
        modifiers: Modifiers::default(),
        text: Text::Committed("x"),
        unshifted: Some('x'),
    };
    let line = v7_core::inspector_events::key_line(k, "ignore", "legacy", b"x\x1b");
    assert_eq!(
        line,
        "Press\tkey_x (VK 58, scan 2D)\t—\tx\tignore\tlegacy\t78 1B"
    );
}

#[test]
fn retains_one_hundred_typical_keys_and_bounds_large_records() {
    let mut h = History::default();
    for _ in 0..100 {
        h.record("k".repeat(400));
    }
    assert_eq!(h.text().lines().count(), 100);
    for _ in 0..1000 {
        h.record("x".repeat(2048));
    }
    assert!(h.text().len() < 66000);
}

#[test]
fn maximum_encoded_key_payload_is_not_truncated() {
    use v7_core::input::{Action, Modifiers, Text, WindowsKey};
    let key = WindowsKey {
        repeat_count: 1,
        control_character: None,
        virtual_key: 88,
        scan_code: 45,
        extended: false,
        action: Action::Press,
        modifiers: Modifiers::default(),
        text: Text::None,
        unshifted: None,
    };
    let bytes = [0x1b; 1024];
    let line = v7_core::inspector_events::key_line(key, "", "kitty", &bytes);
    let mut history = History::default();
    history.record(line.clone());
    assert_eq!(history.text(), line);
}

#[test]
fn printable_runs_and_controls_are_table_rows() {
    let mut h = History::default();
    h.receive(b"hi\r\n\x07", 1250);
    let rows: Vec<_> = h.lines().collect();
    assert_eq!(
        rows,
        [
            "R1.250\tRX\tText (2 bytes)\thi",
            "R1.250\tRX\tCR · Carriage return\t^M",
            "R1.250\tRX\tLF · Line feed\t^J",
            "R1.250\tRX\tBEL · Bell\t^G",
        ]
    );
    assert_eq!(
        v7_core::inspector_events::escaped(&[b'a'; 200])
            .chars()
            .count(),
        97
    );
}
