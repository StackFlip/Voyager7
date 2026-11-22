//! Decoder for Microsoft's win32-input-mode fields.
#[must_use]
pub fn fields(text: &str) -> Option<[u32; 6]> {
    let mut values = [0; 6];
    let mut fields = text.split(';');
    for value in &mut values {
        *value = fields.next()?.parse().ok()?;
    }
    let [vk, scan, unit, down, _, repeat] = values;
    if fields.next().is_some()
        || vk > 65535
        || scan > 65535
        || unit > 65535
        || down > 1
        || repeat > 65535
    {
        return None;
    }
    Some(values)
}
#[cfg(test)]
mod decode_tests {
    use super::{Input, decode};
    use alloc::{string::String, vec::Vec};

    #[derive(Debug, PartialEq, Eq)]
    enum Item {
        Record([u32; 6]),
        Text(String),
    }
    /// Decoded items, with adjacent text (and U+FFFD for invalid bytes) merged.
    fn items(bytes: &[u8]) -> Vec<Item> {
        let mut out = Vec::new();
        let push_text = |out: &mut Vec<Item>, text: &str| {
            if let Some(Item::Text(last)) = out.last_mut() {
                last.push_str(text);
            } else {
                out.push(Item::Text(String::from(text)));
            }
        };
        decode(bytes, |input| {
            match input {
                Input::Record(values) => out.push(Item::Record(values)),
                Input::Text(text) => push_text(&mut out, text),
                Input::Invalid => push_text(&mut out, "\u{fffd}"),
            }
            Ok::<(), ()>(())
        })
        .unwrap();
        out
    }

    #[test]
    fn bracketed_paste_with_an_underscore_stays_text() {
        // The owner's paste over ssh.exe: the shell enabled bracketed paste and
        // the text has `_`. It was read as one malformed key record, and the
        // agent ended the session.
        let paste = "\x1b[200~export XDG_RUNTIME_DIR=/run/user/1000 \
                     DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus\nagy\x1b[201~";
        assert_eq!(items(paste.as_bytes()), [Item::Text(String::from(paste))]);
    }

    #[test]
    fn records_and_text_interleave() {
        let wire = b"\x1b[65;30;97;1;0;1_a_b\x1b[A\x1b[65;30;97;0;0;1_";
        assert_eq!(
            items(wire),
            [
                Item::Record([65, 30, 97, 1, 0, 1]),
                Item::Text(String::from("a_b\x1b[A")),
                Item::Record([65, 30, 97, 0, 0, 1]),
            ]
        );
    }

    #[test]
    fn malformed_records_are_text() {
        for wire in [
            "\x1b[1;2_",
            "\x1b[1;2;3;4;5;6;7_",
            "\x1b[1;2;3;9;0;1_",
            "\x1b[",
            "\x1b[_",
        ] {
            assert_eq!(
                items(wire.as_bytes()),
                [Item::Text(String::from(wire))],
                "{wire:?}"
            );
        }
    }

    #[test]
    fn invalid_utf8_becomes_a_replacement_character() {
        assert_eq!(
            items(b"a\xffb\xe2\x82"),
            [Item::Text(String::from("a\u{fffd}b\u{fffd}"))]
        );
        assert_eq!(items("é😀".as_bytes()), [Item::Text(String::from("é😀"))]);
    }
}

#[cfg(test)]
mod tests {
    use super::fields;
    #[test]
    fn keyboard_fields_keep_escape_control_and_surrogates() {
        assert_eq!(fields("27;1;27;1;0;1"), Some([27, 1, 27, 1, 0, 1]));
        assert_eq!(fields("67;46;3;1;8;1"), Some([67, 46, 3, 1, 8, 1]));
        assert_eq!(fields("0;0;55357;1;0;1"), Some([0, 0, 55357, 1, 0, 1]));
        for invalid in [
            "",
            "1;2;3;4;5;6",
            "1;2;3;1;0;65536",
            "1;2;3;1;0;1;7",
            "1;2;65536;1;0;1",
        ] {
            assert!(fields(invalid).is_none());
        }
    }
}

/// One item of the agent's input stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input<'a> {
    /// A complete win32-input-mode key record.
    Record([u32; 6]),
    /// Literal text: pastes, terminal replies and anything that is not a record.
    Text(&'a str),
    /// Bytes that are not UTF-8; delivered as U+FFFD.
    Invalid,
}
/// Split the agent's input into key records and literal text.
/// # Errors
/// Returns the first error `emit` returns.
pub fn decode<'a, E>(
    bytes: &'a [u8],
    mut emit: impl FnMut(Input<'a>) -> Result<(), E>,
) -> Result<(), E> {
    let mut rest = bytes;
    while !rest.is_empty() {
        if let Some((values, length)) = record(rest) {
            emit(Input::Record(values))?;
            rest = rest.get(length..).unwrap_or_default();
            continue;
        }
        // Text runs to the next ESC that is not this one; ESC is ASCII, so the
        // split never lands inside a UTF-8 sequence.
        let end = rest
            .iter()
            .skip(1)
            .position(|&b| b == 0x1b)
            .map_or(rest.len(), |p| p + 1);
        let (text, tail) = rest.split_at(end);
        for chunk in text.utf8_chunks() {
            if !chunk.valid().is_empty() {
                emit(Input::Text(chunk.valid()))?;
            }
            if !chunk.invalid().is_empty() {
                emit(Input::Invalid)?;
            }
        }
        rest = tail;
    }
    Ok(())
}
/// A record is exactly `ESC [` six decimal fields `_`; anything else is text.
fn record(bytes: &[u8]) -> Option<([u32; 6], usize)> {
    let body = bytes.strip_prefix(b"\x1b[")?;
    let end = body
        .iter()
        .position(|&b| !(b.is_ascii_digit() || b == b';'))?;
    if body.get(end) != Some(&b'_') {
        return None;
    }
    let values = fields(core::str::from_utf8(body.get(..end)?).ok()?)?;
    Some((values, end + 3))
}
/// Quote one Windows command-line argument, preserving quotes and trailing slashes.
#[must_use]
pub fn quote(text: &str) -> alloc::string::String {
    let mut result = alloc::string::String::with_capacity(text.len() * 2 + 2);
    result.push('"');
    let mut slashes = 0;
    for character in text.chars() {
        if character == '\\' {
            slashes += 1;
            continue;
        }
        let count = if character == '"' {
            slashes * 2 + 1
        } else {
            slashes
        };
        for _ in 0..count {
            result.push('\\');
        }
        result.push(character);
        slashes = 0;
    }
    for _ in 0..slashes * 2 {
        result.push('\\');
    }
    result.push('"');
    result
}

#[cfg(test)]
mod quoting_tests {
    #[test]
    fn preserves_a_command_as_one_argument() {
        assert_eq!(super::quote("cmd.exe /c echo ok"), "\"cmd.exe /c echo ok\"");
        assert_eq!(super::quote("a\"b"), "\"a\\\"b\"");
        assert_eq!(super::quote("x\\"), "\"x\\\\\"");
    }
}
