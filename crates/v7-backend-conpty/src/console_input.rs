use windows_sys::Win32::System::Console::{
    INPUT_RECORD, INPUT_RECORD_0, KEY_EVENT, KEY_EVENT_RECORD, KEY_EVENT_RECORD_0,
};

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
    use super::{KEY_EVENT, key_record};
    use v7_backend_scraper::input::fields;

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
