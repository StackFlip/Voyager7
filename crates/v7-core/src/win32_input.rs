//! Microsoft's win32-input-mode wire record (CSI Vk;Sc;Uc;Kd;Cs;Rc _).
//! Own implementation of the public protocol; no Windows Terminal source used.
use crate::input::{Action, Sides, Text, WindowsKey};
use core::fmt::Write;

/// Encode a resolved keyboard event without consuming `AltGr`'s synthetic modifiers.
/// Returns None if output capacity is insufficient. UTF-16 pairs are separate records.
pub fn encode(input: WindowsKey<'_>, output: &mut [u8]) -> Option<usize> {
    let mut writer = Buffer {
        bytes: output,
        count: 0,
    };
    let m = input.modifiers;
    let mut state = u32::from(input.extended) * 256;
    for (sides, left, right) in [(m.alt, 2, 1), (m.ctrl, 8, 4), (m.shift, 16, 16)] {
        if matches!(sides, Sides::Left | Sides::Both) {
            state |= left;
        }
        if matches!(sides, Sides::Right | Sides::Both) {
            state |= right;
        }
    }
    state |= (u32::from(m.caps_lock) * 128)
        | (u32::from(m.num_lock) * 32)
        | (u32::from(m.scroll_lock) * 64);
    let text = match input.text {
        Text::Committed(text) => text,
        _ => "",
    };
    let mut units = text.encode_utf16().peekable();
    if units.peek().is_none() {
        let character = character(input);
        record(&mut writer, input, character, state)?;
    } else {
        for unit in units {
            record(&mut writer, input, unit, state)?;
        }
    }
    Some(writer.count)
}
fn character(input: WindowsKey<'_>) -> u16 {
    // Dead keys carry no committed character. Ctrl+C remains VK_C + ETX;
    // Ctrl+Break remains VK_CANCEL, allowing conhost to apply processed-input policy.
    if let Some(character) = input.control_character {
        return character;
    }
    if input.action == Action::Release || input.text == Text::Preedit {
        return 0;
    }
    if input.modifiers.ctrl != Sides::None
        && !input.modifiers.altgr
        && (65..=90).contains(&input.virtual_key)
    {
        return input.virtual_key - 64;
    }
    match input.virtual_key {
        8 => 8,
        9 => 9,
        13 => 13,
        27 => 27,
        _ => 0,
    }
}
fn record(writer: &mut Buffer<'_>, input: WindowsKey<'_>, unit: u16, state: u32) -> Option<()> {
    write!(
        writer,
        "\x1b[{};{};{};{};{};{}_",
        input.virtual_key,
        input.scan_code,
        unit,
        u8::from(input.action != Action::Release),
        state,
        input.repeat_count.max(1)
    )
    .ok()
}
struct Buffer<'a> {
    bytes: &'a mut [u8],
    count: usize,
}
impl Write for Buffer<'_> {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let end = self.count.checked_add(text.len()).ok_or(core::fmt::Error)?;
        self.bytes
            .get_mut(self.count..end)
            .ok_or(core::fmt::Error)?
            .copy_from_slice(text.as_bytes());
        self.count = end;
        Ok(())
    }
}
