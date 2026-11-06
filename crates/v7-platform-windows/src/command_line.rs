// Windows quoting: a run of backslashes before a quote is halved; an odd
// remainder escapes that quote. Other backslashes are literal path separators.
pub(crate) fn arguments(command: &[u16]) -> alloc::vec::Vec<alloc::string::String> {
    let mut result = alloc::vec::Vec::new();
    let mut argument = alloc::vec::Vec::new();
    let (mut quoted, mut active, mut slashes) = (false, false, 0);
    for unit in command.iter().copied().chain(core::iter::once(0)) {
        if unit == 92 {
            slashes += 1;
            active = true;
            continue;
        }
        let quote = unit == 34;
        let count = if quote { slashes / 2 } else { slashes };
        argument.extend(core::iter::repeat_n(92, count));
        if quote {
            if slashes % 2 == 1 {
                argument.push(34);
            } else {
                quoted = !quoted;
            }
            active = true;
        } else if unit == 0 || (!quoted && (unit == 32 || unit == 9)) {
            if active {
                result.push(alloc::string::String::from_utf16_lossy(&argument));
                argument.clear();
                active = false;
            }
        } else {
            argument.push(unit);
            active = true;
        }
        slashes = 0;
    }
    result
}

#[cfg(test)]
mod tests {
    fn smoke_requested(command: &[u16]) -> bool {
        super::arguments(command)
            .iter()
            .skip(1)
            .any(|arg| arg == "--smoke")
    }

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

#[cfg(test)]
mod argument_tests {
    #[test]
    fn groups_paths_and_preserves_escaped_quotes() {
        for (command, expected) in [
            (
                r#"v7.exe --replay "C:\some folder\a.vt""#,
                alloc::vec!["v7.exe", "--replay", "C:\\some folder\\a.vt"],
            ),
            (r#"v7.exe "a\"b""#, alloc::vec!["v7.exe", "a\"b"]),
            ("v7.exe \"\" café", alloc::vec!["v7.exe", "", "café"]),
        ] {
            assert_eq!(
                super::arguments(&command.encode_utf16().collect::<alloc::vec::Vec<_>>()),
                expected
            );
        }
    }
}
