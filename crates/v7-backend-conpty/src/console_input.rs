use windows_sys::Win32::System::Console::{
    INPUT_RECORD, INPUT_RECORD_0, KEY_EVENT, KEY_EVENT_RECORD, KEY_EVENT_RECORD_0,
};

/// How the agent hands one decoded key to the hidden console.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Delivery {
    /// Queue the key record with `WriteConsoleInputW`.
    Record,
    /// Raise this console control event for the console's process group instead.
    Signal(u32),
}

const VK_CANCEL: u32 = 3;
const ENABLE_PROCESSED_INPUT: u32 = 1;
const CTRL_C_EVENT: u32 = 0;
const CTRL_BREAK_EVENT: u32 = 1;

/// Choose between a key record and a control event, as Win7 conhost does for typed keys.
/// Conhost never raises an event for a record written with `WriteConsoleInputW`, so the
/// agent raises it here. `mode` reads the input mode (None when it can't be read); it is
/// called only for a ^C key-down, the one case it decides.
pub(crate) fn delivery(values: [u32; 6], mode: impl FnOnce() -> Option<u32>) -> Delivery {
    let [key, _, character, down, _, _] = values;
    if down == 0 {
        // Conhost swallows only the key-down; the key-up is queued in every mode.
        return Delivery::Record;
    }
    if key == VK_CANCEL {
        // Ctrl+Break is a signal whatever the mode.
        return Delivery::Signal(CTRL_BREAK_EVENT);
    }
    // Without ENABLE_PROCESSED_INPUT, ^C is an ordinary key (Cygwin, MSYS, raw mode).
    if character == 3 && mode().is_none_or(|mode| mode & ENABLE_PROCESSED_INPUT != 0) {
        return Delivery::Signal(CTRL_C_EVENT);
    }
    Delivery::Record
}

/// Virtual key and scan code for one UTF-16 unit of injected text (paste, terminal replies).
pub(crate) fn text_key(unit: u16) -> (u32, u32) {
    // Native line editors also inspect the virtual key, including PSReadLine. ESC stays a
    // plain character: conhost drops VK_ESCAPE key-downs from ReadFile and ReadConsole, and
    // the typed Esc key keeps its virtual key through win32-input-mode.
    match unit {
        13 => (13, 0x1c),
        8 => (8, 0x0e),
        9 => (9, 0x0f),
        _ => (0, 0),
    }
}

/// Build the native record after decoding a win32-input-mode sequence.
pub(crate) fn key_record(values: [u32; 6]) -> Option<INPUT_RECORD> {
    let [vk, scan, character, down, state, repeat] = values;
    Some(INPUT_RECORD {
        EventType: u16::try_from(KEY_EVENT).ok()?,
        Event: INPUT_RECORD_0 {
            KeyEvent: KEY_EVENT_RECORD {
                bKeyDown: i32::from(down != 0),
                wRepeatCount: u16::try_from(repeat).ok()?.max(1),
                wVirtualKeyCode: u16::try_from(vk).ok()?,
                wVirtualScanCode: u16::try_from(scan).ok()?,
                uChar: KEY_EVENT_RECORD_0 {
                    UnicodeChar: u16::try_from(character).ok()?,
                },
                dwControlKeyState: state,
            },
        },
    })
}

#[cfg(test)]
mod tests {
    use super::{Delivery, KEY_EVENT, delivery, key_record, text_key};
    use v7_backend_scraper::input::fields;

    const CTRL_C_DOWN: &str = "67;46;3;1;8;1";
    const CTRL_C_UP: &str = "67;46;3;0;8;1";

    fn deliver(wire: &str, mode: Option<u32>) -> Option<Delivery> {
        fields(wire).map(|values| delivery(values, || mode))
    }

    #[test]
    fn ctrl_c_is_a_signal_only_with_processed_input() {
        // Win7 conhost with ENABLE_PROCESSED_INPUT swallows the key-down and raises CTRL_C_EVENT.
        for mode in [Some(0x1f7), Some(1), None] {
            assert_eq!(deliver(CTRL_C_DOWN, mode), Some(Delivery::Signal(0)));
            // The key-up is still queued, as conhost does for a typed Ctrl+C.
            assert_eq!(deliver(CTRL_C_UP, mode), Some(Delivery::Record));
        }
        // Raw readers (Cygwin, MSYS, crossterm raw mode) get the ^C key itself.
        for mode in [Some(0), Some(0x1f6), Some(0x80)] {
            assert_eq!(deliver(CTRL_C_DOWN, mode), Some(Delivery::Record));
            assert_eq!(deliver(CTRL_C_UP, mode), Some(Delivery::Record));
        }
    }

    #[test]
    fn ctrl_break_is_always_a_signal() {
        // VK_CANCEL: conhost raises CTRL_BREAK_EVENT whatever the input mode and queues the key-up.
        for mode in [Some(0x1f7), Some(1), Some(0), None] {
            assert_eq!(deliver("3;70;0;1;264;1", mode), Some(Delivery::Signal(1)));
            assert_eq!(deliver("3;70;3;0;264;1", mode), Some(Delivery::Record));
        }
    }

    #[test]
    fn injected_escape_has_no_virtual_key() {
        // Win7 conhost drops every VK_ESCAPE key-down from ReadFile and ReadConsole, so
        // replies such as DA1 lost their ESC. As a plain character it reaches those readers.
        assert_eq!(text_key(27), (0, 0));
        // Keys a line editor acts on keep their virtual key.
        assert_eq!(text_key(13), (13, 0x1c));
        assert_eq!(text_key(8), (8, 0x0e));
        assert_eq!(text_key(9), (9, 0x0f));
        assert_eq!(text_key(u16::from(b'[')), (0, 0));
    }

    #[test]
    fn other_keys_are_records() {
        for wire in [
            "65;30;97;1;0;1",
            "27;1;27;1;0;1",
            "0;0;3;0;0;1",
            "0;0;55357;1;0;1",
        ] {
            assert_eq!(deliver(wire, Some(0x1f7)), Some(Delivery::Record));
            assert_eq!(deliver(wire, Some(0)), Some(Delivery::Record));
        }
    }

    #[test]
    fn non_bmp_input_becomes_two_console_key_downs() {
        for (wire, expected) in [("0;0;55357;1;0;1", 0xd83d), ("0;0;56832;1;0;1", 0xde00)] {
            let record = fields(wire).and_then(key_record);
            assert_eq!(
                record.map(|record| u32::from(record.EventType)),
                Some(KEY_EVENT)
            );
            // SAFETY: The constructor sets the KEY_EVENT tag and initializes this union member.
            let event = record.map(|record| unsafe { record.Event.KeyEvent });
            assert_eq!(event.map(|event| event.bKeyDown), Some(1));
            assert_eq!(event.map(|event| event.wRepeatCount), Some(1));
            assert_eq!(event.map(|event| event.wVirtualKeyCode), Some(0));
            assert_eq!(event.map(|event| event.wVirtualScanCode), Some(0));
            assert_eq!(event.map(|event| event.dwControlKeyState), Some(0));
            // SAFETY: The constructor initializes UnicodeChar.
            assert_eq!(
                event.map(|event| unsafe { event.uChar.UnicodeChar }),
                Some(expected)
            );
        }
    }
}
