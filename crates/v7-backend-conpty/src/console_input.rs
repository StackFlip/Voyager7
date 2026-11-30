use windows_sys::Win32::System::Console::{
    COORD, INPUT_RECORD, INPUT_RECORD_0, KEY_EVENT, KEY_EVENT_RECORD, KEY_EVENT_RECORD_0,
    WINDOW_BUFFER_SIZE_EVENT, WINDOW_BUFFER_SIZE_RECORD,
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
const ENABLE_WINDOW_INPUT: u32 = 8;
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

/// A console's buffer and window sizes, in cells (columns, rows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ConsoleSize {
    pub(crate) buffer: (i16, i16),
    pub(crate) window: (i16, i16),
}

/// The buffer size for the `WINDOW_BUFFER_SIZE_EVENT` the agent queues after it
/// resized a console from `before` to `after`, if any. Conhost raises the event only
/// when the buffer size changes, and the agent's buffers keep their rows, so a resize
/// that changes only the window would never reach the program. `ConPTY`, whose buffer is
/// its viewport, raises one for every resize. As conhost does, the event goes only to an
/// input mode with `ENABLE_WINDOW_INPUT`; `mode` is called only when it is needed.
pub(crate) fn resize_notice(
    before: ConsoleSize,
    after: ConsoleSize,
    mode: impl FnOnce() -> Option<u32>,
) -> Option<(i16, i16)> {
    if before.buffer != after.buffer || before.window == after.window {
        return None;
    }
    mode()
        .filter(|mode| mode & ENABLE_WINDOW_INPUT != 0)
        .map(|_| after.buffer)
}

/// The record `resize_notice` asks for, as conhost writes it: the buffer size.
pub(crate) fn buffer_size_record(size: (i16, i16)) -> Option<INPUT_RECORD> {
    Some(INPUT_RECORD {
        EventType: u16::try_from(WINDOW_BUFFER_SIZE_EVENT).ok()?,
        Event: INPUT_RECORD_0 {
            WindowBufferSizeEvent: WINDOW_BUFFER_SIZE_RECORD {
                dwSize: COORD {
                    X: size.0,
                    Y: size.1,
                },
            },
        },
    })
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

/// The key-up the agent queues after a text-only key-down, if any.
///
/// A `WM_CHAR` with no key of its own (posted characters, `VK_PACKET` input, IME
/// commits) arrives as a key-down with no virtual key, and no key-up ever follows it.
/// Win7 conhost folds a key-down written on its own into an identical key-down still
/// unread in the buffer by raising its repeat count. Cooked `ReadConsole` expands the
/// count, but MSYS bash and vim read one character per record, so `aa` typed 8 ms
/// apart showed `a`. A key-up between them keeps the records apart, as a typed key's
/// does. A high surrogate keeps its low half adjacent; the low half is never the same.
pub(crate) fn text_release(values: [u32; 6]) -> Option<[u32; 6]> {
    let [vk, scan, character, down, state, repeat] = values;
    (vk == 0 && down != 0 && !(0xd800..0xdc00).contains(&character))
        .then_some([vk, scan, character, 0, state, repeat])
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
    use super::{
        ConsoleSize, Delivery, KEY_EVENT, WINDOW_BUFFER_SIZE_EVENT, buffer_size_record, delivery,
        key_record, resize_notice, text_key, text_release,
    };
    use alloc::{string::String, vec::Vec};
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

    /// The records the agent queues for these win32-input-mode wire records, one at a time.
    fn queued(wire: &[&str]) -> Vec<[u32; 6]> {
        let mut queue = Vec::new();
        for values in wire.iter().filter_map(|wire| fields(wire)) {
            queue.push(values);
            queue.extend(text_release(values));
        }
        queue
    }

    /// Win7 conhost's write of a single record: a key-down identical to the last queued,
    /// unread key-down raises that record's repeat count instead of adding one.
    fn fold(queue: &[[u32; 6]]) -> Vec<[u32; 6]> {
        let mut buffer: Vec<[u32; 6]> = Vec::new();
        for &record in queue {
            if let Some(last) = buffer.last_mut()
                && record[3] == 1
                && last[..5] == record[..5]
            {
                last[5] += record[5];
                continue;
            }
            buffer.push(record);
        }
        buffer
    }

    #[test]
    fn doubled_posted_characters_stay_two_records() {
        // F-typing: `aabb...nn` posted as WM_CHAR 8 ms apart lost one `4` and one `n` in
        // Git Bash and vim. Each WM_CHAR is a key-down without a key; MSYS reads one
        // character per record and ignores the repeat count conhost folded into it.
        let wire: Vec<&str> = "aa44nn(("
            .bytes()
            .map(|b| match b {
                b'a' => "0;0;97;1;0;1",
                b'4' => "0;0;52;1;0;1",
                b'n' => "0;0;110;1;0;1",
                _ => "0;0;40;1;0;1",
            })
            .collect();
        let buffer = fold(&queued(&wire));
        let typed: String = buffer
            .iter()
            .filter(|record| record[3] == 1)
            .filter_map(|record| char::from_u32(record[2]))
            .collect();
        assert_eq!(typed, "aa44nn((");
        // Each lone key-down is followed by its key-up, as a typed key's is.
        assert_eq!(
            text_release(fields("0;0;97;1;0;1").unwrap()),
            fields("0;0;97;0;0;1")
        );
    }

    #[test]
    fn only_keyless_key_downs_get_a_key_up() {
        for wire in [
            // A typed key sends its own key-up.
            "65;30;97;1;0;1",
            // Key-ups.
            "0;0;97;0;0;1",
            "65;30;97;0;0;1",
            // A high surrogate stays next to its low half for readers that pair them.
            "0;0;55357;1;0;1",
        ] {
            assert_eq!(text_release(fields(wire).unwrap()), None, "{wire}");
        }
        // The low half ends the pair, so a doubled emoji stays two characters too.
        assert_eq!(
            text_release(fields("0;0;56832;1;0;1").unwrap()),
            fields("0;0;56832;0;0;1")
        );
        let emoji = ["0;0;55357;1;0;1", "0;0;56832;1;0;1"];
        let buffer = fold(&queued(&[emoji[0], emoji[1], emoji[0], emoji[1]]));
        assert_eq!(buffer.iter().filter(|record| record[3] == 1).count(), 4);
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

    /// cmd's input mode, and Win32-OpenSSH's raw mode: both ask for window input.
    const WINDOW_INPUT_MODES: [u32; 2] = [0x1ff, 0x1f8 | 8];

    fn size(buffer: (i16, i16), window: (i16, i16)) -> ConsoleSize {
        ConsoleSize { buffer, window }
    }

    #[test]
    fn a_height_only_resize_is_announced() {
        // The agent's primary keeps a 2048-row buffer, so a resize that changes only the
        // rows leaves the buffer as it was and conhost raises no WINDOW_BUFFER_SIZE_EVENT.
        // ConPTY's buffer is its viewport: there, every resize reaches the program.
        let before = size((108, 2048), (108, 31));
        for rows in [35, 24] {
            let after = size((108, 2048), (108, rows));
            for mode in WINDOW_INPUT_MODES {
                assert_eq!(
                    resize_notice(before, after, || Some(mode)),
                    Some((108, 2048))
                );
            }
        }
        // An activated buffer taller than its window keeps its rows too.
        let before = size((80, 300), (80, 25));
        let after = size((80, 300), (80, 30));
        assert_eq!(
            resize_notice(before, after, || Some(0x1ff)),
            Some((80, 300))
        );
    }

    #[test]
    fn conhost_announces_a_buffer_change_itself() {
        let before = size((108, 2048), (108, 31));
        for after in [size((122, 2048), (122, 40)), size((97, 2048), (97, 31))] {
            assert_eq!(resize_notice(before, after, || Some(0x1ff)), None);
        }
        // A screen-sized activated buffer changes with its window.
        assert_eq!(
            resize_notice(size((80, 25), (80, 25)), size((80, 30), (80, 30)), || Some(
                0x1ff
            )),
            None
        );
    }

    #[test]
    fn nothing_is_announced_without_a_change_or_window_input() {
        let before = size((108, 2048), (108, 31));
        assert_eq!(resize_notice(before, before, || Some(0x1ff)), None);
        let after = size((108, 2048), (108, 35));
        // Conhost queues the event only for ENABLE_WINDOW_INPUT; cooked cmd without it
        // and an unreadable mode get nothing.
        for mode in [Some(0x1f7), Some(0), None] {
            assert_eq!(resize_notice(before, after, || mode), None);
        }
    }

    #[test]
    fn the_notice_is_a_buffer_size_record() {
        let record = buffer_size_record((108, 2048));
        assert_eq!(
            record.map(|record| u32::from(record.EventType)),
            Some(WINDOW_BUFFER_SIZE_EVENT)
        );
        // SAFETY: The constructor sets the WINDOW_BUFFER_SIZE_EVENT tag and its union member.
        let size = record.map(|record| unsafe { record.Event.WindowBufferSizeEvent.dwSize });
        assert_eq!(size.map(|size| (size.X, size.Y)), Some((108, 2048)));
    }
}
