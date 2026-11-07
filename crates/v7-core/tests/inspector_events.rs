use v7_core::inspector_events::{History, decode};
#[test]
fn split_sequences_and_bounds() {
    let mut h = History::default();
    h.receive(b"\x1b[?20", 1);
    h.receive(b"04h\x1b[38;2;255;0;0m\x1b]0;title", 2);
    h.receive(b"\x1b\\", 3);
    let t = h.text();
    assert!(t.contains("DECSET 2004"));
    assert!(t.contains("SGR 38;2;255;0;0"));
    assert!(t.contains("OSC 0;title"));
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
    assert_eq!(decode(b"\x1b[2J"), "CSI 2 J");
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
    assert!(line.contains("scan=2D VK=58"));
    assert!(line.contains("binding=ignore"));
    assert!(line.contains("78 1B"));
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
