use v7_core::{
    bindings::{Action, Bindings},
    input::{Action as KeyAction, Event, Key},
};
fn event(key: Key, mods: u16) -> Event<'static> {
    Event {
        key,
        mods,
        action: KeyAction::Press,
        consumed_mods: 0,
        text: "",
        composing: false,
        ctrl_alt_text: false,
        unshifted: char::from_u32(u32::from(b'a') + key.code().saturating_sub(Key::A.code())),
    }
}
#[test]
fn defaults_rebind_unbind_reset() {
    let mut b = Bindings::default();
    assert_eq!(b.action(event(Key::COMMA, 2)), Some(Action::Settings));
    assert_eq!(b.action(event(Key::COMMA, 3)), Some(Action::Reload));
    assert_eq!(b.action(event(Key::I, 3)), Some(Action::Inspector));
    assert!(b.set("ctrl+comma=unbind"));
    assert_eq!(b.action(event(Key::COMMA, 2)), None);
    assert!(b.set("ctrl+o=open_config"));
    assert_eq!(b.action(event(Key::O, 2)), Some(Action::Open));
    assert!(!b.set("ctrl+o=made_up"));
    assert!(b.set(""));
    assert_eq!(b.action(event(Key::COMMA, 2)), Some(Action::Settings));
}

#[test]
fn grammar_unicode_physical_clear_and_menu() {
    let mut b = Bindings::default();
    assert!(b.set("clear"));
    assert_eq!(b.entries().count(), 0);
    assert!(b.set("ctrl+é=open_config"));
    let mut key = event(Key::E, 2);
    key.unshifted = Some('é');
    assert_eq!(b.action(key), Some(Action::Open));
    assert!(b.set("super+key_e=reload_config"));
    assert_eq!(b.action(event(Key::E, 8)), Some(Action::Reload));
    assert!(b.set("ctrl+shift+f12=inspector:toggle"));
    assert!(!b.set("ctrl+control+a=ignore"));
    assert!(!b.set("ctrl+madeup=ignore"));
    assert_eq!(
        b.menu_label("Reload configuration", Action::Reload),
        "Reload configuration\tSuper+Key_e"
    );
    assert_eq!(b.menu_label("Settings…", Action::Settings), "Settings…");
    assert!(b.set("ctrl+comma=reload_config"));
    assert_eq!(
        b.menu_label("Reload configuration", Action::Reload),
        "Reload configuration\tCtrl+,"
    );
}

#[test]
fn consumed_releases_survive_rebinding_and_modifier_changes() {
    let mut bindings = Bindings::default();
    let mut presses = v7_core::bindings::Presses::default();
    assert_eq!(
        presses.dispatch(&bindings, event(Key::COMMA, 2)),
        (true, Some(Action::Settings))
    );
    bindings.set("clear");
    let mut release = event(Key::COMMA, 0);
    release.action = KeyAction::Release;
    assert_eq!(presses.dispatch(&bindings, release), (true, None));
    assert_eq!(presses.dispatch(&bindings, event(Key::C, 2)), (false, None));
}

#[test]
fn physical_then_translated_then_unshifted_priority() {
    let mut b = Bindings::default();
    b.set("clear");
    b.set("shift+a=open_config");
    b.set("shift+A=reload_config");
    let mut key = event(Key::A, 1);
    key.text = "A";
    assert_eq!(b.action(key), Some(Action::Reload));
    b.set("shift+KeyA=ignore");
    assert_eq!(b.action(key), Some(Action::Ignore));
    b.set("clear");
    assert!(b.set("ctrl++=reload_config"));
    let mut plus = event(Key::EQUAL, 2);
    plus.text = "+";
    assert_eq!(b.action(plus), Some(Action::Reload));
    assert!(!b.set("ctrl+=ignore"));
    assert!(b.set("ctrl+==open_config"));
    plus.text = "=";
    assert_eq!(b.action(plus), Some(Action::Open));
    b.set("catch_all=ignore");
    assert_eq!(b.action(key), Some(Action::Ignore));
}

#[test]
fn tab_defaults_and_parameter_validation() {
    let mut bindings = Bindings::default();
    assert_eq!(bindings.action(event(Key::T, 3)), Some(Action::NewTab));
    assert_eq!(bindings.action(event(Key::W, 3)), Some(Action::CloseTab));
    assert_eq!(bindings.action(event(Key::TAB, 2)), Some(Action::NextTab));
    assert_eq!(
        bindings.action(event(Key::TAB, 3)),
        Some(Action::PreviousTab)
    );
    assert_eq!(
        bindings.action(event(Key::DIGIT_8, 4)),
        Some(Action::GotoTab(8))
    );
    assert!(bindings.set("alt+digit_9=last_tab"));
    assert_eq!(
        bindings.action(event(Key::DIGIT_9, 4)),
        Some(Action::LastTab)
    );
    assert!(bindings.set("ctrl+m=move_tab:-12"));
    assert_eq!(Action::parse("move_tab:-12"), Some(Action::MoveTab(-12)));
    assert_eq!(Action::MoveTab(-12).label(), "move_tab:-12");
    for invalid in [
        "goto_tab:0",
        "goto_tab:-1",
        "goto_tab:65536",
        "move_tab:32768",
        "move_tab:x",
    ] {
        assert_eq!(Action::parse(invalid), None);
    }
}

#[test]
fn ctrl_alt_comma_opens_config_and_typed_text_wins() {
    use v7_core::input::{Modifiers, Sides, Text, WindowsKey, translate};
    let mut b = Bindings::default();
    // Settings and Reload keep their chords; Ctrl+Alt+, opens the file.
    assert_eq!(b.action(event(Key::COMMA, 2)), Some(Action::Settings));
    assert_eq!(b.action(event(Key::COMMA, 3)), Some(Action::Reload));
    assert_eq!(b.action(event(Key::COMMA, 6)), Some(Action::Open));
    assert_eq!(
        b.menu_label("&Open Configuration", Action::Open),
        "&Open Configuration\tCtrl+Alt+,"
    );
    // A key as the platform reports it after TranslateMessage. AltGr arrives
    // as left Ctrl plus right Alt; `altgr` is set when the layout confirms the
    // text needs Ctrl+Alt.
    let key = |vk: u16, scan: u8, alt: Sides, altgr: bool, text: Text<'static>| WindowsKey {
        control_character: None,
        repeat_count: 1,
        virtual_key: vk,
        scan_code: scan,
        extended: false,
        action: KeyAction::Press,
        modifiers: Modifiers {
            ctrl: Sides::Left,
            alt,
            altgr,
            ..Modifiers::default()
        },
        text,
        unshifted: None,
    };
    let comma = |alt, text| key(0xbc, 0x33, alt, false, text);
    // German AltGr+, types nothing: the chord opens the configuration. So do
    // Ctrl+left Alt+, and left Ctrl+right Alt on US (no AltGr layer).
    assert_eq!(
        b.action(translate(comma(Sides::Right, Text::None))),
        Some(Action::Open)
    );
    assert_eq!(
        b.action(translate(comma(Sides::Left, Text::None))),
        Some(Action::Open)
    );
    // Czech AltGr+, types '<': text, no binding.
    let czech = translate(key(0xbc, 0x33, Sides::Right, true, Text::Committed("<")));
    assert_eq!((czech.text, czech.mods & 6), ("<", 0));
    assert_eq!(b.action(czech), None);
    // German AltGr+Q and its Ctrl+left Alt alias type '@'. No binding fires,
    // not even one on Ctrl+Alt+Q, the bare key or the character itself.
    b.set("ctrl+alt+q=new_tab");
    b.set("q=new_window");
    b.set("@=quit");
    let q = |alt, altgr| translate(key(0x51, 0x10, alt, altgr, Text::Committed("@")));
    for event in [q(Sides::Right, true), q(Sides::Left, false)] {
        assert_eq!(event.text, "@");
        assert!(event.ctrl_alt_text);
        assert_eq!(b.action(event), None);
    }
    // Without Ctrl+Alt the same text is an ordinary key: bindings apply.
    let mut plain = key(0x51, 0x10, Sides::None, false, Text::Committed("q"));
    plain.modifiers.ctrl = Sides::None;
    assert!(!translate(plain).ctrl_alt_text);
    assert_eq!(b.action(translate(plain)), Some(Action::NewWindow));
    // French AltGr dead key: composition, no binding.
    let dead = translate(key(0x37, 0x08, Sides::Right, false, Text::Preedit));
    assert_eq!(b.action(dead), None);
    // bépo AltGr+Space types '_' and some layouts a space or a no-break space:
    // all text.
    for text in ["_", " ", "\u{a0}"] {
        let space = translate(key(0x20, 0x39, Sides::Right, true, Text::Committed(text)));
        assert_eq!(b.action(space), None, "{text:?}");
    }
    // A C0 control result is not text: genuine Ctrl+Alt control chords stay.
    b.set("ctrl+alt+c=copy_to_clipboard");
    let mut control = key(0x43, 0x2e, Sides::Left, false, Text::Committed("\u{3}"));
    control.unshifted = Some('c');
    let control = translate(control);
    assert!(!control.ctrl_alt_text);
    assert_eq!(b.action(control), Some(Action::Copy));
}

#[test]
fn fresh_altgr_press_recovers_after_shortcut_loses_focus_before_keyup() {
    let bindings = Bindings::default();
    let mut presses = v7_core::bindings::Presses::default();
    // German Ctrl+Alt+, opens an editor; its key-up goes to that editor.
    assert_eq!(
        presses.dispatch(&bindings, event(Key::COMMA, 6)),
        (true, Some(Action::Open))
    );
    let mut text = event(Key::COMMA, 6);
    text.text = "<";
    text.ctrl_alt_text = true;
    // A repeat still belongs to the consumed press, even if the layout changes.
    text.action = KeyAction::Repeat;
    assert_eq!(presses.dispatch(&bindings, text), (true, None));
    // After returning to the terminal a new physical press starts a new sequence.
    text.action = KeyAction::Press;
    assert_eq!(presses.dispatch(&bindings, text), (false, None));
    text.action = KeyAction::Release;
    assert_eq!(presses.dispatch(&bindings, text), (false, None));
}
