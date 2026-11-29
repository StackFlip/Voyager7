//! Byte oracles transcribed from primary protocol tables, not encoder output:
//! <https://invisible-island.net/xterm/ctlseqs/ctlseqs.html>
//! <https://sw.kovidgoyal.net/kitty/keyboard-protocol/>
use v7_vt::{
    Terminal,
    key::{Action, Encoder, Event, Key, Mode, Options},
};

fn event(key: Key, text: &str, mods: u16) -> Event<'_> {
    Event {
        key,
        text,
        mods,
        consumed_mods: 0,
        composing: false,
        unshifted: None,
        action: Action::Press,
    }
}
fn encoded(options: Options, event: Event<'_>, expected: &[u8]) {
    let mut encoder = Encoder::new().unwrap_or_else(|_| unreachable!());
    encoder.configure(options);
    let mut buffer = [0_u8; 256];
    let len = encoder
        .encode(event, &mut buffer)
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(
        buffer.get(..len).unwrap_or_else(|| unreachable!()),
        expected,
        "{event:?}"
    );
}
#[test]
fn legacy_function_keys() {
    // xterm ctlseqs, “PC-Style Function Keys”: normal and modified function keys.
    for (key, plain, shifted, ctrl) in [
        (Key::F1, "\x1bOP", "\x1b[1;2P", "\x1b[1;5P"),
        (Key::F2, "\x1bOQ", "\x1b[1;2Q", "\x1b[1;5Q"),
        (Key::F3, "\x1bOR", "\x1b[1;2R", "\x1b[1;5R"),
        (Key::F4, "\x1bOS", "\x1b[1;2S", "\x1b[1;5S"),
        (Key::F5, "\x1b[15~", "\x1b[15;2~", "\x1b[15;5~"),
        (Key::F6, "\x1b[17~", "\x1b[17;2~", "\x1b[17;5~"),
        (Key::F7, "\x1b[18~", "\x1b[18;2~", "\x1b[18;5~"),
        (Key::F8, "\x1b[19~", "\x1b[19;2~", "\x1b[19;5~"),
        (Key::F9, "\x1b[20~", "\x1b[20;2~", "\x1b[20;5~"),
        (Key::F10, "\x1b[21~", "\x1b[21;2~", "\x1b[21;5~"),
        (Key::F11, "\x1b[23~", "\x1b[23;2~", "\x1b[23;5~"),
        (Key::F12, "\x1b[24~", "\x1b[24;2~", "\x1b[24;5~"),
    ] {
        for (mods, expected) in [(0, plain), (1, shifted), (2, ctrl)] {
            if key == Key::F3 && mods != 0 {
                continue;
            }
            encoded(
                Options::default(),
                event(key, "", mods),
                expected.as_bytes(),
            );
        }
    }
}
#[test]
fn legacy_cursor_edit_and_keypad() {
    // xterm ctlseqs “PC-Style Function Keys” (DECCKM) and “VT220-Style Function Keys” keypad table.
    for (key, normal, application) in [
        (Key::ARROW_UP, "\x1b[A", "\x1bOA"),
        (Key::ARROW_DOWN, "\x1b[B", "\x1bOB"),
        (Key::ARROW_RIGHT, "\x1b[C", "\x1bOC"),
        (Key::ARROW_LEFT, "\x1b[D", "\x1bOD"),
        (Key::HOME, "\x1b[H", "\x1bOH"),
        (Key::END, "\x1b[F", "\x1bOF"),
    ] {
        encoded(Options::default(), event(key, "", 0), normal.as_bytes());
        encoded(
            Options {
                cursor_application: Mode::On,
                ..Options::default()
            },
            event(key, "", 0),
            application.as_bytes(),
        );
    }
    for (key, text, expected) in [
        (Key::NUMPAD_0, "0", "\x1bOp"),
        (Key::NUMPAD_1, "1", "\x1bOq"),
        (Key::NUMPAD_9, "9", "\x1bOy"),
        (Key::NUMPAD_ENTER, "", "\x1bOM"),
        (Key::NUMPAD_ADD, "+", "\x1bOk"),
        (Key::NUMPAD_DECIMAL, ".", "\x1bOn"),
    ] {
        encoded(
            Options {
                keypad_application: Mode::On,
                ..Options::default()
            },
            event(key, text, 0),
            expected.as_bytes(),
        );
    }
    // xterm “Special Keyboard Keys”, editing-key table, and DECBKM.
    encoded(Options::default(), event(Key::BACKSPACE, "", 0), b"\x7f");
    encoded(
        Options {
            backarrow: Mode::On,
            ..Options::default()
        },
        event(Key::BACKSPACE, "", 0),
        b"\x08",
    );
    encoded(Options::default(), event(Key::DELETE, "", 0), b"\x1b[3~");
    encoded(
        Options::default(),
        event(Key::ARROW_UP, "", 3),
        b"\x1b[1;6A",
    );
}
#[test]
fn legacy_text_and_events() {
    // kitty “Legacy ctrl mapping of ASCII keys”; xterm “Alt and Meta Keys” (DECSET 1036).
    for (key, text, mods, expected) in [
        (Key::A, "a", 2, &b"\x01"[..]),
        (Key::Z, "z", 2, b"\x1a"),
        (Key::SPACE, " ", 2, b"\x00"),
        (Key::DIGIT_2, "@", 2, b"\x00"),
        (Key::A, "a", 4, b"\x1ba"),
    ] {
        encoded(Options::default(), event(key, text, mods), expected);
    }
    let mut input = event(Key::A, "a", 0);
    input.action = Action::Release;
    encoded(Options::default(), input, b"");
    input.action = Action::Repeat;
    encoded(Options::default(), input, b"a");
}
#[test]
fn kitty_enhancements() {
    // kitty keyboard-protocol/#disambiguate-escape-codes; #report-event-types;
    // #report-alternate-keys; #report-all-keys-as-escape-codes; #text-as-code-points.
    for (flags, key, text, mods, action, unshifted, expected) in [
        (1, Key::A, "a", 2, Action::Press, Some('a'), "\x1b[97;5u"),
        (1, Key::ESCAPE, "", 0, Action::Press, None, "\x1b[27u"),
        (1, Key::A, "a", 0, Action::Press, Some('a'), "a"),
        (3, Key::A, "a", 2, Action::Repeat, Some('a'), "\x1b[97;5:2u"),
        (
            3,
            Key::A,
            "a",
            2,
            Action::Release,
            Some('a'),
            "\x1b[97;5:3u",
        ),
        (1, Key::A, "a", 2, Action::Release, Some('a'), ""),
        (
            13,
            Key::A,
            "A",
            1,
            Action::Press,
            Some('a'),
            "\x1b[97:65;2u",
        ),
        (9, Key::A, "a", 0, Action::Press, Some('a'), "\x1b[97u"),
        (9, Key::ENTER, "", 0, Action::Press, None, "\x1b[13u"),
        (25, Key::A, "a", 0, Action::Press, Some('a'), "\x1b[97;;97u"),
        (
            25,
            Key::E,
            "ê",
            0,
            Action::Press,
            Some('e'),
            "\x1b[101;;234u",
        ),
    ] {
        let mut input = event(key, text, mods);
        input.action = action;
        input.unshifted = unshifted;
        encoded(
            Options {
                kitty_flags: flags,
                ..Options::default()
            },
            input,
            expected.as_bytes(),
        );
    }
}
#[test]
fn terminal_modes_and_short_buffer() {
    let mut terminal = Terminal::new(80, 24).unwrap();
    terminal.write(b"\x1b[?1h");
    let mut encoder = Encoder::new().unwrap_or_else(|_| unreachable!());
    encoder.sync_terminal(&terminal);
    let mut bytes = [0; 8];
    let input = event(Key::ARROW_UP, "", 0);
    assert!(encoder.encode(input, &mut []).is_err());
    let len = encoder.encode(input, &mut bytes).unwrap();
    assert_eq!(bytes.get(..len).unwrap(), b"\x1bOA");
    terminal.write(b"\x1b[?1l");
    encoder.sync_terminal(&terminal);
    let len = encoder.encode(event(Key::A, "a", 0), &mut bytes).unwrap();
    assert_eq!(bytes.get(..len).unwrap(), b"a");
}

#[test]
fn xterm_modified_f3_conformance() {
    // Ghostty/kitty use CSI 13;N~ to avoid the CSI R cursor-report collision.
    encoded(Options::default(), event(Key::F3, "", 1), b"\x1b[13;2~");
}
#[test]
fn legacy_ctrl_bracket_conformance() {
    // kitty “Legacy ctrl mapping of ASCII keys”, '[' -> 27.
    encoded(
        Options::default(),
        event(Key::BRACKET_LEFT, "[", 2),
        b"\x1b",
    );
}

// Include the pure module to exercise seam 4 end to end without a runtime dependency
// or edits to either agent's Cargo manifest.
#[path = "../../v7-core/src/input.rs"]
pub mod windows_input;
fn windows_event(input: windows_input::WindowsKey<'_>) -> Event<'_> {
    let input = windows_input::translate(input);
    Event {
        key: Key::from_code(input.key.code()).unwrap_or_default(),
        action: match input.action {
            windows_input::Action::Press => Action::Press,
            windows_input::Action::Repeat => Action::Repeat,
            windows_input::Action::Release => Action::Release,
        },
        mods: input.mods,
        consumed_mods: input.consumed_mods,
        text: input.text,
        composing: input.composing,
        unshifted: input.unshifted,
    }
}
#[test]
fn windows_layouts_to_bytes() {
    use windows_input::{Action as WinAction, Modifiers, Sides, Text, WindowsKey};
    let mut input = WindowsKey {
        control_character: None,
        repeat_count: 1,
        virtual_key: 0x51,
        scan_code: 0x10,
        extended: false,
        action: WinAction::Press,
        modifiers: Modifiers::default(),
        text: Text::Committed("@"),
        unshifted: Some('q'),
    };
    input.modifiers.ctrl = Sides::Left;
    input.modifiers.alt = Sides::Right;
    input.modifiers.altgr = true;
    // kitty “Legacy text keys”: layout-produced Unicode is UTF-8, no AltGr escape prefix.
    encoded(Options::default(), windows_event(input), b"@");
    encoded(
        Options {
            kitty_flags: 1,
            ..Options::default()
        },
        windows_event(input),
        b"@",
    );
    input.modifiers = Modifiers::default();
    input.text = Text::Preedit;
    // kitty “An overview”: composition preedit is not committed text.
    encoded(Options::default(), windows_event(input), b"");
    input.virtual_key = 0x45;
    input.scan_code = 0x12;
    input.unshifted = Some('e');
    input.text = Text::Committed("ê");
    encoded(Options::default(), windows_event(input), "ê".as_bytes());
    input.action = WinAction::Release;
    encoded(Options::default(), windows_event(input), b"");
    input.action = WinAction::Press;
    input.virtual_key = 0x61;
    input.scan_code = 0x4f;
    input.unshifted = Some('1');
    input.text = Text::Committed("1");
    input.modifiers.num_lock = true;
    // xterm “VT220-Style Function Keys”: numeric keypad vs navigation with NumLock off.
    encoded(Options::default(), windows_event(input), b"1");
    input.modifiers.num_lock = false;
    input.virtual_key = 0x23;
    input.text = Text::None;
    encoded(Options::default(), windows_event(input), b"\x1b[F");
}
#[test]
fn key_abi_bounds_and_reused_text() {
    assert_eq!(Key::UNIDENTIFIED.code(), 0);
    assert_eq!(Key::A.code(), 20);
    assert_eq!(Key::F1.code(), 121);
    assert!(Key::from_code(176).is_none());
    assert!(Key::from_code(u32::MAX).is_none());
    let mut encoder = Encoder::new().unwrap_or_else(|_| unreachable!());
    let mut bytes = [0; 32];
    // Reusing an event must not retain UTF-8, modifiers, action, composing or unshifted text.
    assert_eq!(encoder.encode(event(Key::A, "a", 4), &mut bytes), Ok(2));
    assert_eq!(
        encoder.encode(event(Key::ARROW_UP, "", 0), &mut bytes),
        Ok(3)
    );
    assert_eq!(bytes.get(..3), Some(&b"\x1b[A"[..]));
    assert!(
        encoder
            .encode(event(Key::A, "\x01", 2), &mut bytes)
            .is_err()
    );
}

#[test]
fn kitty_modes_from_terminal() {
    // kitty “Progressive enhancement”: push flags 9, then pop to restore legacy.
    let mut terminal = Terminal::new(80, 24).unwrap_or_else(|_| unreachable!());
    let mut encoder = Encoder::new().unwrap_or_else(|_| unreachable!());
    let mut bytes = [0; 32];
    let mut input = event(Key::A, "a", 0);
    input.unshifted = Some('a');
    terminal.write(b"\x1b[>9u");
    encoder.sync_terminal(&terminal);
    let len = encoder
        .encode(input, &mut bytes)
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(bytes.get(..len), Some(&b"\x1b[97u"[..]));
    terminal.write(b"\x1b[<u");
    encoder.sync_terminal(&terminal);
    assert_eq!(encoder.encode(input, &mut bytes), Ok(1));
}

#[test]
fn legacy_ctrl_alphabet() {
    // kitty keyboard-protocol/#legacy-ctrl-mapping-of-ascii-keys, a–z -> 1–26.
    for (key, text, expected) in [
        (Key::A, "a", b"\x01"),
        (Key::B, "b", b"\x02"),
        (Key::C, "c", b"\x03"),
        (Key::D, "d", b"\x04"),
        (Key::E, "e", b"\x05"),
        (Key::F, "f", b"\x06"),
        (Key::G, "g", b"\x07"),
        (Key::H, "h", b"\x08"),
        (Key::I, "i", b"\x09"),
        (Key::J, "j", b"\x0a"),
        (Key::K, "k", b"\x0b"),
        (Key::L, "l", b"\x0c"),
        (Key::M, "m", b"\x0d"),
        (Key::N, "n", b"\x0e"),
        (Key::O, "o", b"\x0f"),
        (Key::P, "p", b"\x10"),
        (Key::Q, "q", b"\x11"),
        (Key::R, "r", b"\x12"),
        (Key::S, "s", b"\x13"),
        (Key::T, "t", b"\x14"),
        (Key::U, "u", b"\x15"),
        (Key::V, "v", b"\x16"),
        (Key::W, "w", b"\x17"),
        (Key::X, "x", b"\x18"),
        (Key::Y, "y", b"\x19"),
        (Key::Z, "z", b"\x1a"),
    ] {
        encoded(Options::default(), event(key, text, 2), expected);
    }
}
#[test]
fn kitty_release_repeat_associated_and_buffer_limits() {
    // kitty “Report event types” and “Text as code points”: release has no associated text.
    let mut input = event(Key::A, "a", 0);
    input.unshifted = Some('a');
    input.action = Action::Repeat;
    encoded(
        Options {
            kitty_flags: 27,
            ..Options::default()
        },
        input,
        b"\x1b[97;1:2;97u",
    );
    input.action = Action::Release;
    encoded(
        Options {
            kitty_flags: 27,
            ..Options::default()
        },
        input,
        b"\x1b[97;1:3u",
    );
    input.action = Action::Press;
    input.text = "ab";
    encoded(
        Options {
            kitty_flags: 25,
            ..Options::default()
        },
        input,
        b"\x1b[97;;97:98u",
    );
    let mut encoder = Encoder::new().unwrap_or_else(|_| unreachable!());
    let mut bytes = [0; 512];
    let text = "a".repeat(257);
    input.text = &text;
    assert!(encoder.encode(input, &mut bytes).is_err());
}

#[test]
fn legacy_ctrl_i_conformance() {
    // kitty “Legacy ctrl mapping of ASCII keys”: i -> 9.
    encoded(Options::default(), event(Key::I, "i", 2), b"\x09");
}
#[test]
fn legacy_ctrl_m_conformance() {
    // kitty “Legacy ctrl mapping of ASCII keys”: m -> 13.
    encoded(Options::default(), event(Key::M, "m", 2), b"\x0d");
}

#[test]
fn xterm_ctrl_f3_conformance() {
    // Ghostty/kitty avoid the CSI R cursor-report collision for modified F3.
    encoded(Options::default(), event(Key::F3, "", 2), b"\x1b[13;5~");
}

#[test]
fn legacy_control_adaptation_preserves_negotiated_protocols() {
    for (key, text, kitty, modified) in [
        (
            Key::I,
            "i",
            b"\x1b[105;5u".as_slice(),
            b"\x1b[27;5;105~".as_slice(),
        ),
        (
            Key::M,
            "m",
            b"\x1b[109;5u".as_slice(),
            b"\x1b[27;5;109~".as_slice(),
        ),
        (
            Key::BRACKET_LEFT,
            "[",
            b"\x1b[91;5u".as_slice(),
            b"\x1b[27;5;91~".as_slice(),
        ),
    ] {
        encoded(
            Options {
                kitty_flags: 1,
                ..Options::default()
            },
            Event {
                unshifted: text.chars().next(),
                ..event(key, text, 2)
            },
            kitty,
        );
        encoded(
            Options {
                modify_other_keys_2: true,
                ..Options::default()
            },
            Event {
                unshifted: text.chars().next(),
                ..event(key, text, 2)
            },
            modified,
        );
    }
}
#[test]
fn surface_paste_focus_and_query_replies() {
    let mut terminal = Terminal::new(80, 24).unwrap();
    let mut bytes = [0; 128];
    terminal.write(b"\x1b[?1004h\x1b[?2004h\x1b[6n");
    assert!(terminal.mode(1004));
    let len = terminal.replies(&mut bytes).unwrap();
    assert_eq!(bytes.get(..len).unwrap(), b"\x1b[1;1R");
    assert_eq!(terminal.replies(&mut bytes).unwrap(), 0);
    let mut text = *b"hello\nworld";
    let len = v7_vt::paste::encode(&terminal, &mut text, &mut bytes).unwrap();
    assert_eq!(bytes.get(..len).unwrap(), b"\x1b[200~hello\nworld\x1b[201~");
}

#[test]
fn kitty_keyboard_disabled_for_inbox_conpty() {
    // Inbox conhost parses no CSI u input. Without the protocol, a terminal
    // leaves `CSI ? u` unanswered (kitty “Detection of support”: the DA1 reply
    // arrives alone) and keeps legacy keys whatever flags the app pushes.
    let mut terminal = Terminal::new(80, 24).unwrap_or_else(|_| unreachable!());
    let mut encoder = Encoder::new().unwrap_or_else(|_| unreachable!());
    terminal.set_kitty_keyboard(false);
    let mut bytes = [0; 64];
    terminal.write(b"\x1b[?u\x1b[c");
    let len = terminal
        .replies(&mut bytes)
        .unwrap_or_else(|_| unreachable!());
    let reply = bytes.get(..len).unwrap_or_else(|| unreachable!());
    assert!(
        reply.starts_with(b"\x1b[?") && reply.ends_with(b"c"),
        "{reply:?}"
    );
    assert!(!reply.contains(&b'u'), "{reply:?}");
    terminal.write(b"\x1b[>31u");
    encoder.sync_terminal(&terminal);
    for (key, text, expected) in [
        (Key::J, "j", &b"j"[..]),
        (Key::Q, "q", b"q"),
        (Key::ESCAPE, "", b"\x1b"),
        (Key::ENTER, "", b"\r"),
    ] {
        let mut input = event(key, text, 0);
        input.unshifted = text.chars().next();
        let len = encoder
            .encode(input, &mut bytes)
            .unwrap_or_else(|_| unreachable!());
        assert_eq!(bytes.get(..len), Some(expected), "{key:?}");
    }
    // The Ghostty default stays: the same terminal answers and encodes CSI u.
    terminal.set_kitty_keyboard(true);
    terminal.write(b"\x1b[?u");
    let len = terminal
        .replies(&mut bytes)
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(bytes.get(..len), Some(&b"\x1b[?31u"[..]));
    encoder.sync_terminal(&terminal);
    let mut input = event(Key::J, "j", 0);
    input.unshifted = Some('j');
    let len = encoder
        .encode(input, &mut bytes)
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(bytes.get(..len), Some(&b"\x1b[106;;106u"[..]));
}

#[test]
fn kitty_keyboard_withheld_while_win32_input_mode() {
    // Bundled OpenConsole requests win32-input-mode (DECSET 9001), so every
    // key reaches it as a console record and it encodes keys for the program
    // itself, the legacy way. A `CSI ? u` reply there would promise CSI u keys
    // the program never receives (Win10 check, build/fixes/kitty-graphics).
    let mut terminal = Terminal::new(80, 24).unwrap_or_else(|_| unreachable!());
    let mut bytes = [0; 64];
    terminal.write(b"\x1b[?9001h");
    assert!(!terminal.kitty_keyboard());
    terminal.write(b"\x1b[>31u\x1b[?u\x1b[c");
    let len = terminal
        .replies(&mut bytes)
        .unwrap_or_else(|_| unreachable!());
    let reply = bytes.get(..len).unwrap_or_else(|| unreachable!());
    assert!(
        reply.starts_with(b"\x1b[?") && reply.ends_with(b"c"),
        "{reply:?}"
    );
    assert!(!reply.contains(&b'u'), "{reply:?}");
    let mut encoder = Encoder::new().unwrap_or_else(|_| unreachable!());
    encoder.sync_terminal(&terminal);
    let mut input = event(Key::J, "j", 0);
    input.unshifted = Some('j');
    let len = encoder
        .encode(input, &mut bytes)
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(bytes.get(..len), Some(&b"j"[..]));
    // Once the host leaves win32-input-mode, the pushed flags apply again.
    terminal.write(b"\x1b[?9001l\x1b[?u");
    let len = terminal
        .replies(&mut bytes)
        .unwrap_or_else(|_| unreachable!());
    assert_eq!(bytes.get(..len), Some(&b"\x1b[?31u"[..]));
    assert!(terminal.kitty_keyboard());
}
