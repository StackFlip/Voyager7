use v7_core::input::{Action, Key, Modifiers, Sides, Text, WindowsKey, translate};

fn key(vk: u16, scan: u8) -> WindowsKey<'static> {
    WindowsKey {
        control_character: None,
        repeat_count: 1,
        virtual_key: vk,
        scan_code: scan,
        extended: false,
        action: Action::Press,
        modifiers: Modifiers::default(),
        text: Text::None,
        unshifted: None,
    }
}

#[test]
fn physical_identity_and_sides() {
    for (vk, scan, extended, expected) in [
        (0x41, 0x10, false, Key::Q), // French AZERTY: VK_A at physical Q.
        (0x0d, 0x1c, false, Key::ENTER),
        (0x0d, 0x1c, true, Key::NUMPAD_ENTER),
        (0x10, 0x36, false, Key::SHIFT_RIGHT),
        (0x11, 0x1d, true, Key::CONTROL_RIGHT),
        (0x12, 0x38, true, Key::ALT_RIGHT),
        (0x24, 0x47, false, Key::NUMPAD_HOME),
        (0x24, 0x47, true, Key::HOME),
        (0xffff, 0, false, Key::UNIDENTIFIED),
    ] {
        let mut input = key(vk, scan);
        input.extended = extended;
        assert_eq!(translate(input).key, expected);
    }
}

#[test]
fn altgr_and_real_ctrl_alt_are_distinct() {
    let mut input = key(0x51, 0x10);
    input.text = Text::Committed("@");
    input.unshifted = Some('q');
    input.modifiers.ctrl = Sides::Left;
    input.modifiers.alt = Sides::Right;
    input.modifiers.altgr = true;
    let event = translate(input);
    assert_eq!(event.mods & 6, 0);
    assert_eq!(event.text, "@");
    input.modifiers.altgr = false;
    assert_eq!(translate(input).mods & 6, 6);
}

#[test]
fn dead_key_composition_and_control_text() {
    let mut input = key(0xdd, 0x1a);
    input.text = Text::Preedit;
    assert!(translate(input).composing);
    assert_eq!(translate(input).text, "");
    input.virtual_key = 0x45;
    input.scan_code = 0x12;
    input.text = Text::Committed("ê");
    assert_eq!(translate(input).text, "ê");
    assert!(!translate(input).composing);
    input.text = Text::Committed("\u{1}");
    input.modifiers.ctrl = Sides::Left;
    assert_eq!(translate(input).text, "");
}

#[test]
fn locks_sides_repeat_and_release() {
    let mut input = key(0x61, 0x4f);
    input.modifiers.num_lock = true;
    input.modifiers.shift = Sides::Right;
    input.modifiers.win = Sides::Right;
    input.action = Action::Repeat;
    let event = translate(input);
    assert_eq!(event.key, Key::NUMPAD_1);
    assert_eq!(event.mods, 1 | 8 | 32 | 64 | 512);
    assert_eq!(event.action, Action::Repeat);
    input.action = Action::Release;
    assert_eq!(translate(input).action, Action::Release);
}

#[test]
fn numlock_shift_navigation_and_independent_altgr_modifiers() {
    let mut input = key(0x23, 0x4f); // Shift+NumLock maps keypad 1 to VK_END.
    input.modifiers.num_lock = true;
    input.modifiers.shift = Sides::Left;
    assert_eq!(translate(input).key, Key::NUMPAD_END);
    input.modifiers.ctrl = Sides::Both;
    input.modifiers.alt = Sides::Both;
    input.modifiers.altgr = true;
    assert_eq!(translate(input).mods & (2 | 4 | 128 | 256), 2 | 4 | 128);
}
#[test]
#[should_panic(expected = "text.len() <= TEXT_BYTES_MAX")]
fn text_buffer_contract_is_bounded() {
    let mut input = key(0x41, 0x1e);
    input.text = Text::Committed("a".repeat(257).leak());
    let _ = translate(input);
}

#[test]
fn pause_distinguishes_e1_scan_code_from_numlock() {
    assert_eq!(translate(key(0x13, 0x45)).key, Key::PAUSE);
    assert_eq!(translate(key(0x90, 0x45)).key, Key::NUM_LOCK);
}

#[test]
fn win32_keys_name_the_same_physical_key() {
    use v7_core::input::{Win32Key, physical, win32_key};
    for key in [
        Key::A,
        Key::F12,
        Key::F13,
        Key::BACKQUOTE,
        Key::DIGIT_1,
        Key::SPACE,
        Key::HOME,
        Key::ARROW_LEFT,
        Key::NUMPAD_HOME,
        Key::NUMPAD_0,
        Key::NUMPAD_9,
        Key::NUMPAD_DECIMAL,
        Key::NUMPAD_ENTER,
        Key::CONTROL_RIGHT,
        Key::PAUSE,
        Key::INTL_BACKSLASH,
    ] {
        let found = match win32_key(key) {
            Some(Win32Key::Scan(scan, extended)) => physical(0, scan, extended),
            Some(Win32Key::Virtual(vk)) => physical(vk, 0, false),
            None => Key::UNIDENTIFIED,
        };
        assert_eq!(found, key, "{key:?}");
    }
    assert_eq!(win32_key(Key::A), Some(Win32Key::Scan(0x1e, false)));
    assert_eq!(win32_key(Key::NUMPAD_0), Some(Win32Key::Virtual(0x60)));
    assert_eq!(win32_key(Key::DELETE), Some(Win32Key::Scan(0x53, true)));
    assert_eq!(win32_key(Key::UNIDENTIFIED), None);
}
