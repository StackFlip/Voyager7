use v7_vt::{
    Terminal,
    mouse::{Encoder, Event},
};
#[test]
fn public_mouse_encoder_modes_and_formats() {
    for (mode, action, pressed, expected) in [
        (9, 1, false, false),
        (1000, 1, false, true),
        (1000, 2, true, false),
        (1002, 2, false, false),
        (1002, 2, true, true),
        (1003, 2, false, true),
    ] {
        let mut terminal = Terminal::new(80, 24).unwrap();
        terminal.write(format!("\x1b[?{mode}h\x1b[?1006h").as_bytes());
        let mut encoder = Encoder::new().unwrap();
        let mut bytes = [0; 128];
        let n = encoder
            .encode(
                &terminal,
                Event {
                    action,
                    button: u32::from(pressed || action != 2),
                    mods: 0,
                    column: 7,
                    row: 2,
                    pressed,
                },
                (80, 24),
                &mut bytes,
            )
            .unwrap();
        assert_eq!(n > 0, expected, "mode {mode}");
    }
    for (format, expected) in [
        (0, b"\x1b[M !(".as_slice()),
        (1005, b"\x1b[M !(".as_slice()),
        (1006, b"\x1b[<0;8;3M".as_slice()),
        (1015, b"\x1b[32;8;3M".as_slice()),
    ] {
        let mut terminal = Terminal::new(80, 24).unwrap();
        terminal.write(format!("\x1b[?1000h\x1b[?{format}h").as_bytes());
        let mut encoder = Encoder::new().unwrap();
        let mut bytes = [0; 128];
        let n = encoder
            .encode(
                &terminal,
                Event {
                    action: 0,
                    button: 1,
                    mods: 0,
                    column: 7,
                    row: 2,
                    pressed: true,
                },
                (80, 24),
                &mut bytes,
            )
            .unwrap();
        if format == 0 || format == 1005 {
            assert_eq!(&bytes[..n], b"\x1b[M (#");
        } else {
            assert_eq!(&bytes[..n], expected);
        }
    }
}

#[test]
fn viewport_scrolls_history_and_returns_to_bottom() {
    let mut terminal = Terminal::new(8, 2).unwrap();
    terminal.write(b"one\r\ntwo\r\nthree");
    let mut state = v7_vt::render::RenderState::new().unwrap();
    terminal.scroll(Some(-1));
    state.update(&mut terminal).unwrap();
    assert_eq!(state.next_dirty_row().unwrap(), Some(0));
    let mut text = [0; 256];
    let (n, _, _) = state.cell(0, &mut text).unwrap();
    assert_eq!(&text[..n], b"o");
    state.clean().unwrap();
    terminal.scroll(None);
    state.update(&mut terminal).unwrap();
    assert_eq!(state.next_dirty_row().unwrap(), Some(0));
    let (n, _, _) = state.cell(0, &mut text).unwrap();
    assert_eq!(&text[..n], b"t");
}

#[test]
fn wheel_and_focus_public_encoders() {
    let mut terminal = Terminal::new(80, 24).unwrap();
    terminal.write(b"\x1b[?1000h\x1b[?1006h");
    let mut encoder = Encoder::new().unwrap();
    let mut bytes = [0; 128];
    for (button, expected) in [(4, b"\x1b[<64;1;1M"), (5, b"\x1b[<65;1;1M")] {
        let n = encoder
            .encode(
                &terminal,
                Event {
                    action: 0,
                    button,
                    column: 0,
                    row: 0,
                    mods: 0,
                    pressed: false,
                },
                (80, 24),
                &mut bytes,
            )
            .unwrap();
        assert_eq!(&bytes[..n], expected);
    }
    for (focused, expected) in [(true, b"\x1b[I"), (false, b"\x1b[O")] {
        let n = v7_vt::mouse::focus(focused, &mut bytes).unwrap();
        assert_eq!(&bytes[..n], expected);
    }
}

#[test]
fn utf8_mouse_coordinates_above_single_byte_range() {
    let mut terminal = Terminal::new(256, 24).unwrap();
    terminal.write(b"\x1b[?1000h\x1b[?1005h");
    let mut encoder = Encoder::new().unwrap();
    let mut bytes = [0; 128];
    let n = encoder
        .encode(
            &terminal,
            Event {
                action: 0,
                button: 1,
                mods: 0,
                column: 223,
                row: 2,
                pressed: true,
            },
            (256, 24),
            &mut bytes,
        )
        .unwrap();
    assert_eq!(&bytes[..n], b"\x1b[M \xc4\x80#");
}
