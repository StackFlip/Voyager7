use v7_core::{
    input::{Action, Modifiers, Sides, Text, WindowsKey},
    win32_input::encode,
};
fn event() -> WindowsKey<'static> {
    WindowsKey {
        control_character: None,
        repeat_count: 1,
        virtual_key: 65,
        scan_code: 30,
        extended: false,
        action: Action::Press,
        modifiers: Modifiers::default(),
        text: Text::Committed("a"),
        unshifted: Some('a'),
    }
}
fn wire(key: WindowsKey<'_>) -> String {
    let mut bytes = [0; 256];
    let count = encode(key, &mut bytes).unwrap_or(0);
    String::from_utf8_lossy(bytes.get(..count).unwrap_or_default()).into_owned()
}
#[test]
fn records_and_modifiers() {
    let mut key = event();
    assert_eq!(wire(key), "\x1b[65;30;97;1;0;1_");
    key.action = Action::Release;
    key.text = Text::None;
    assert_eq!(wire(key), "\x1b[65;30;0;0;0;1_");
    key.action = Action::Repeat;
    key.repeat_count = 7;
    key.extended = true;
    key.modifiers = Modifiers {
        shift: Sides::Both,
        ctrl: Sides::Both,
        alt: Sides::Both,
        caps_lock: true,
        num_lock: true,
        ..Modifiers::default()
    };
    assert_eq!(wire(key), "\x1b[65;30;1;1;447;7_");
    assert!(encode(key, &mut [0; 2]).is_none());
}
#[test]
fn altgr_dead_keys_and_unicode() {
    let mut key = event();
    key.modifiers.ctrl = Sides::Left;
    key.modifiers.alt = Sides::Right;
    key.modifiers.altgr = true;
    key.text = Text::Committed("€");
    assert_eq!(wire(key), "\x1b[65;30;8364;1;9;1_");
    key.text = Text::Preedit;
    assert_eq!(wire(key), "\x1b[65;30;0;1;9;1_");
    key.text = Text::Committed("😀");
    assert_eq!(wire(key), "\x1b[65;30;55357;1;9;1_\x1b[65;30;56832;1;9;1_");
}
#[test]
fn ctrl_c_and_break_remain_distinct_records() {
    let mut key = event();
    key.virtual_key = 67;
    key.scan_code = 46;
    key.modifiers.ctrl = Sides::Left;
    key.text = Text::None;
    assert_eq!(wire(key), "\x1b[67;46;3;1;8;1_");
    key.action = Action::Release;
    assert_eq!(wire(key), "\x1b[67;46;0;0;8;1_");
    key.action = Action::Press;
    key.virtual_key = 3;
    key.scan_code = 70;
    key.extended = true;
    assert_eq!(wire(key), "\x1b[3;70;0;1;264;1_");
}

#[test]
fn original_control_character_and_scroll_lock_survive_normalization() {
    let mut key = event();
    key.virtual_key = 219;
    key.scan_code = 26;
    key.text = Text::None;
    key.control_character = Some(27);
    key.modifiers.ctrl = Sides::Right;
    key.modifiers.scroll_lock = true;
    assert_eq!(wire(key), "\x1b[219;26;27;1;68;1_");
}

#[test]
fn paste_sends_adjacent_surrogate_key_downs() {
    use v7_core::win32_input::encode_paste;

    const PASTED: &str = "[\"😀é中😀\"]";
    const RECORDS: &str = concat!(
        "[\"\x1b[231;0;55357;1;0;1_\x1b[231;0;56832;1;0;1_é中",
        "\x1b[231;0;55357;1;0;1_\x1b[231;0;56832;1;0;1_\"]",
    );
    assert_eq!(encode_paste(PASTED).as_deref().ok(), Some(RECORDS));
    let framed = format!("\x1b[200~{PASTED}\x1b[201~");
    let expected = format!("\x1b[200~{RECORDS}\x1b[201~");
    assert_eq!(
        encode_paste(&framed).as_deref().ok(),
        Some(expected.as_str())
    );
    for text in ["", "ASCII", "é中"] {
        assert!(
            matches!(encode_paste(text), Ok(std::borrow::Cow::Borrowed(unchanged)) if unchanged == text)
        );
    }
}

#[test]
fn kitty_keyboard_is_offered_only_where_encoded_keys_reach_the_program() {
    use v7_core::win32_input::offers_kitty_keyboard;
    // Bundled ConPTY (win32-input-mode in, CSI u out) and Linux: as Ghostty.
    assert!(offers_kitty_keyboard(false, false));
    // Inbox conhost drops CSI u input.
    assert!(!offers_kitty_keyboard(false, true));
    // Win7 agent: console key records, re-encoded as legacy bytes by the program.
    assert!(!offers_kitty_keyboard(true, false));
}
