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
