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
        unshifted: None,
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
