//! Microsoft's win32-input-mode wire record (CSI Vk;Sc;Uc;Kd;Cs;Rc _).
//! Own implementation of the public protocol; no Windows Terminal source used.
extern crate alloc;

use crate::input::{Action, Sides, Text, WindowsKey};
use alloc::{borrow::Cow, collections::TryReserveError, string::String};
use core::fmt::Write;

/// Whether the terminal may answer `CSI ? u` and encode keys with the kitty protocol.
///
/// Only a backend that passes the terminal's encoded bytes to the program can
/// deliver CSI u keys. Inbox conhost parses none (dd62918). The Win7 agent
/// (`console_input`) queues console key records, which the program, or a relay
/// such as ssh.exe or Plink, turns into legacy bytes itself. Codex took the reply
/// over ssh.exe as support and offered Shift+Enter for a newline, which then
/// arrived as a plain CR and sent the message. Bundled `OpenConsole` asks for
/// win32-input-mode and encodes keys itself, the legacy way, so there the
/// protocol is withheld while that mode is on (`v7_vt::Terminal::kitty_keyboard`).
#[must_use]
pub const fn offers_kitty_keyboard(console_input: bool, inbox: bool) -> bool {
    !console_input && !inbox
}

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

/// Encode supplementary characters in a sanitized paste for `ConPTY` mode 9001.
///
/// Plain UTF-8 can produce a key-up between the two UTF-16 units in `OpenConsole`.
/// Send adjacent `VK_PACKET` key-downs so record readers can pair the surrogates.
/// Copy the rest of the VT payload verbatim, including bracketed-paste framing.
///
/// # Errors
/// Returns an error if the expanded paste cannot be allocated.
pub fn encode_paste(text: &str) -> Result<Cow<'_, str>, TryReserveError> {
    // Each surrogate has five decimal digits. Two records replace four UTF-8 bytes.
    const EXPANSION: usize = 2 * b"\x1b[231;0;00000;1;0;1_".len() - 4;
    let pairs = text.as_bytes().iter().filter(|&&byte| byte >= 0xf0).count();
    if pairs == 0 {
        return Ok(Cow::Borrowed(text));
    }

    let mut output = String::new();
    output.try_reserve_exact(text.len().saturating_add(pairs.saturating_mul(EXPANSION)))?;
    let mut start = 0;
    for (offset, scalar) in text.match_indices(|ch: char| ch.len_utf8() == 4) {
        output.push_str(text.get(start..offset).unwrap_or_default());
        for unit in scalar.encode_utf16() {
            let _ = write!(output, "\x1b[231;0;{unit};1;0;1_");
        }
        start = offset + scalar.len();
    }
    output.push_str(text.get(start..).unwrap_or_default());
    Ok(Cow::Owned(output))
}
