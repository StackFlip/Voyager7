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
