use v7_core::bindings::{Action, Adjust, Bindings, Presses};
use v7_core::input::{self, Event, Key};
use v7_core::mark_mode::{Mark, Step, key};

fn event(key: Key, mods: u16, action: input::Action) -> Event<'static> {
    Event {
        key,
        action,
        mods,
        consumed_mods: 0,
        text: "",
        composing: false,
        unshifted: None,
        ctrl_alt_text: false,
    }
}
fn press(k: Key, mods: u16) -> Option<Action> {
    key(event(k, mods, input::Action::Press))
}

#[test]
fn arrows_move_shift_extends_alt_makes_a_block() {
    let left = Step::Adjust(Adjust::Left);
    assert_eq!(
        press(Key::ARROW_LEFT, 0),
        Some(Action::Mark(Mark::Move(left)))
    );
    assert_eq!(
        press(Key::ARROW_LEFT, 1),
        Some(Action::Mark(Mark::Extend(left, false)))
    );
    assert_eq!(
        press(Key::ARROW_LEFT, 1 | 4),
        Some(Action::Mark(Mark::Extend(left, true)))
    );
    assert_eq!(
        press(Key::ARROW_RIGHT, 2 | 1),
        Some(Action::Mark(Mark::Extend(Step::WordRight, false)))
    );
    assert_eq!(
        press(Key::ARROW_LEFT, 2),
        Some(Action::Mark(Mark::Move(Step::WordLeft)))
    );
    for (k, mods, adjust) in [
        (Key::ARROW_UP, 0, Adjust::Up),
        (Key::ARROW_DOWN, 1, Adjust::Down),
        (Key::HOME, 1, Adjust::BeginningOfLine),
        (Key::END, 1, Adjust::EndOfLine),
        (Key::HOME, 3, Adjust::Home),
        (Key::END, 3, Adjust::End),
        (Key::PAGE_UP, 1, Adjust::PageUp),
        (Key::PAGE_DOWN, 0, Adjust::PageDown),
    ] {
        let found = press(k, mods);
        let step = Step::Adjust(adjust);
        let expected = if mods & 1 != 0 {
            Mark::Extend(step, false)
        } else {
            Mark::Move(step)
        };
        assert_eq!(found, Some(Action::Mark(expected)), "{k:?} {mods}");
    }
}
#[test]
fn enter_copies_escape_cancels_other_keys_pass() {
    assert_eq!(press(Key::ENTER, 0), Some(Action::Mark(Mark::Copy)));
    assert_eq!(press(Key::NUMPAD_ENTER, 1), Some(Action::Mark(Mark::Copy)));
    assert_eq!(press(Key::ESCAPE, 0), Some(Action::Mark(Mark::Cancel)));
    // Ctrl+Enter keeps toggle_fullscreen; Ctrl+Shift+C its copy binding.
    assert_eq!(press(Key::ENTER, 2), None);
    assert_eq!(press(Key::C, 3), None);
    assert_eq!(press(Key::ARROW_UP, 2 | 1), None);
    assert_eq!(press(Key::ARROW_LEFT, 8), None);
    assert_eq!(key(event(Key::ARROW_LEFT, 0, input::Action::Release)), None);
    assert_eq!(
        key(event(Key::ARROW_LEFT, 0, input::Action::Repeat)),
        Some(Action::Mark(Mark::Move(Step::Adjust(Adjust::Left))))
    );
}
#[test]
fn a_mark_key_beats_the_binding_and_consumes_its_release() {
    let bindings = Bindings::default();
    let mut presses = Presses::default();
    // Shift+Left is bound to adjust_selection:left; in mark mode it extends.
    let down = event(Key::ARROW_LEFT, 1, input::Action::Press);
    let mark = key(down);
    assert_eq!(
        presses.dispatch_overlay(&bindings, down, mark, |_| true),
        (true, mark)
    );
    let up = event(Key::ARROW_LEFT, 1, input::Action::Release);
    assert_eq!(
        presses.dispatch_overlay(&bindings, up, key(up), |_| true),
        (true, None)
    );
    let mut toggle = event(Key::M, 3, input::Action::Press);
    toggle.unshifted = Some('m');
    assert_eq!(bindings.action(toggle), Some(Action::MarkMode));
}
