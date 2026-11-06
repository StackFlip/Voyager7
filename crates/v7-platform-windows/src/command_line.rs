// Windows command lines are capped at 32,767 UTF-16 units. Only quote grouping is
// needed for the exact ASCII flag; backslash escapes cannot create that token.
pub(crate) fn smoke_requested(command: &[u16]) -> bool {
    let mut quoted = false;
    let mut argument_index = 0;
    let mut argument = [0_u16; 7];
    let mut length = 0_usize;
    for unit in command.iter().copied().chain(core::iter::once(0)) {
        if unit == u16::from(b'"') {
            quoted = !quoted;
            continue;
        }
        if unit == 0 || (!quoted && (unit == 32 || unit == 9)) {
            if length > 0 {
                if argument_index > 0
                    && length == 7
                    && argument == [45, 45, 115, 109, 111, 107, 101]
                {
                    return true;
                }
                argument_index += 1;
                length = 0;
            }
        } else {
            if let Some(slot) = argument.get_mut(length) {
                *slot = unit;
            }
            length += 1;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::smoke_requested;

    #[test]
    fn recognizes_only_a_complete_argument() {
        for command in [
            r"C:\v7\voyager7.exe --smoke",
            r#""C:\Program Files\v7.exe" "--smoke""#,
        ] {
            assert!(smoke_requested(
                &command.encode_utf16().collect::<std::vec::Vec<_>>()
            ));
        }
        for command in [
            "voyager7.exe",
            "voyager7.exe --smokey",
            "--smoke",
            r#""C:\--smoke\v7.exe""#,
            r#"v7.exe "other --smoke""#,
        ] {
            assert!(!smoke_requested(
                &command.encode_utf16().collect::<std::vec::Vec<_>>()
            ));
        }
    }
}
