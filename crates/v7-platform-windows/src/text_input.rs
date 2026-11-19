use core::cell::Cell;

/// The UTF-16 stream belongs to a window and can span several queue messages.
#[derive(Debug, Default)]
pub(crate) struct TextInput {
    leading: Cell<Option<u16>>,
    #[cfg(windows)]
    composing: Cell<bool>,
}

impl TextInput {
    pub(crate) fn clear(&self) {
        self.leading.set(None);
    }

    #[cfg(windows)]
    pub(crate) fn composition(&self, active: bool) {
        self.clear();
        self.composing.set(active);
    }

    #[cfg(windows)]
    pub(crate) fn composing(&self) -> bool {
        self.composing.get()
    }

    pub(crate) fn push(&self, unit: u16) -> Option<char> {
        if (0xd800..=0xdbff).contains(&unit) {
            self.leading.set(Some(unit));
            return None;
        }
        let leading = self.leading.take();
        if (0xdc00..=0xdfff).contains(&unit) {
            char::decode_utf16([leading?, unit]).next()?.ok()
        } else {
            char::from_u32(u32::from(unit))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TextInput;
    use v7_core::input::{Action, Modifiers, Text, WindowsKey};

    #[test]
    fn joins_separate_char_messages_in_order() {
        let input = TextInput::default();
        assert_eq!(input.push(0xd83d), None);
        assert_eq!(input.push(0xde00), Some('😀'));
        assert_eq!(input.push(0xd840), None);
        assert_eq!(input.push(0xdc00), Some('𠀀'));
    }

    #[test]
    fn drops_unpaired_units_and_clears_on_focus_or_composition_change() {
        let input = TextInput::default();
        assert_eq!(input.push(0xde00), None);
        assert_eq!(input.push(0xd83d), None);
        input.clear();
        assert_eq!(input.push(0xde00), None);
        assert_eq!(input.push(0xd83d), None);
        assert_eq!(input.push(u16::from(b'z')), Some('z'));
        assert_eq!(input.push(0xde00), None);
        assert_eq!(input.push(0xd840), None);
        assert_eq!(input.push(0xd83d), None);
        assert_eq!(input.push(0xde00), Some('😀'));
    }

    #[test]
    fn sends_committed_pair_as_adjacent_win32_input_records() {
        let input = TextInput::default();
        assert_eq!(input.push(0xd83d), None);
        let character = input.push(0xde00).unwrap_or(char::REPLACEMENT_CHARACTER);
        let mut utf8 = [0; 4];
        let text = character.encode_utf8(&mut utf8);
        let key = WindowsKey {
            control_character: None,
            repeat_count: 1,
            virtual_key: 0,
            scan_code: 0,
            extended: false,
            action: Action::Press,
            modifiers: Modifiers::default(),
            text: Text::Committed(text),
            unshifted: None,
        };
        let mut wire = [0; 128];
        let count = v7_core::win32_input::encode(key, &mut wire);
        assert_eq!(
            count.and_then(|len| wire.get(..len)),
            Some(b"\x1b[0;0;55357;1;0;1_\x1b[0;0;56832;1;0;1_".as_slice())
        );
        assert_eq!(text.as_bytes(), b"\xf0\x9f\x98\x80");
    }
}
