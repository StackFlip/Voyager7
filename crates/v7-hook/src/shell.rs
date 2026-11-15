//! In-process PowerShell prompt setup, limited to interactive shell launches.
const PROMPT: &[u8] = include_bytes!("shell_prompt.ps1");
const BASE64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Append an encoded prompt hook without changing command/script invocations.
/// Returns the NUL-inclusive length, or None when this is not an eligible shell.
/// # Panics
/// Panics if the embedded prompt source is changed to non-ASCII text.
#[must_use]
pub fn prepare<T: Copy + Into<u16> + TryFrom<u16>>(
    source: &[T],
    output: &mut [T],
) -> Option<usize> {
    let start = source.iter().position(|&unit| !space(unit))?;
    let quoted = source.get(start).copied()?.into() == 34;
    let token_start = start + usize::from(quoted);
    let token_end = token_start
        + source
            .get(token_start..)?
            .iter()
            .position(|&unit| {
                if quoted {
                    unit.into() == 34
                } else {
                    space(unit)
                }
            })
            .unwrap_or(source.len() - token_start);
    if quoted && token_end == source.len() {
        return None;
    }
    let executable = source.get(token_start..token_end)?;
    let basename = executable
        .iter()
        .rposition(|&unit| matches!(unit.into(), 47 | 92))
        .map_or(0, |p| p + 1);
    let executable = executable.get(basename..)?;
    if ![
        b"powershell".as_slice(),
        b"powershell.exe",
        b"pwsh",
        b"pwsh.exe",
    ]
    .iter()
    .any(|name| ascii_eq(executable, name))
    {
        return None;
    }
    let mut no_exit = false;
    let args = source.get(token_end + usize::from(quoted)..)?;
    for arg in args
        .split(|&unit| space(unit))
        .filter(|arg| !arg.is_empty())
    {
        if ascii_eq(arg, b"-noexit") {
            no_exit = true;
        } else if !ascii_eq(arg, b"-nologo") && !ascii_eq(arg, b"-noprofile") {
            return None;
        }
    }
    output.get_mut(..source.len())?.copy_from_slice(source);
    let mut used = source.len();
    append(
        output,
        &mut used,
        if no_exit {
            b" -EncodedCommand "
        } else {
            b" -NoExit -EncodedCommand "
        },
    )?;
    append_prompt(output, &mut used)?;
    append(output, &mut used, &[0])?;
    Some(used)
}
/// True when an image path names a shell that sits at a prompt and tracks a
/// working directory for the user: its directory, not its command line, names the tab.
#[must_use]
pub fn interactive_image<T: Copy + Into<u16>>(path: &[T]) -> bool {
    let basename = path
        .iter()
        .rposition(|&unit| matches!(unit.into(), 47 | 92))
        .map_or(0, |p| p + 1);
    let name = path.get(basename..).unwrap_or_default();
    [b"cmd.exe".as_slice(), b"powershell.exe", b"pwsh.exe"]
        .iter()
        .any(|shell| ascii_eq(name, shell))
}
fn append_prompt<T: TryFrom<u16>>(output: &mut [T], used: &mut usize) -> Option<()> {
    assert!(PROMPT.is_ascii());
    // PowerShell EncodedCommand is base64 of UTF-16LE. The source hook is ASCII,
    // so each source byte is followed by a zero byte, without allocating UTF-16.
    for begin in (0..PROMPT.len().checked_mul(2)?).step_by(3) {
        let byte = |offset| -> u8 {
            let index = begin + offset;
            if index % 2 == 0 {
                PROMPT.get(index / 2).copied().unwrap_or(0)
            } else {
                0
            }
        };
        let (a, b, c) = (byte(0), byte(1), byte(2));
        let remaining = PROMPT.len() * 2 - begin;
        let encoded = [
            *BASE64.get(usize::from(a >> 2))?,
            *BASE64.get(usize::from((a & 3) << 4 | b >> 4))?,
            if remaining > 1 {
                *BASE64.get(usize::from((b & 15) << 2 | c >> 6))?
            } else {
                b'='
            },
            if remaining > 2 {
                *BASE64.get(usize::from(c & 63))?
            } else {
                b'='
            },
        ];
        append(output, used, &encoded)?;
    }
    Some(())
}

fn space<T: Into<u16>>(unit: T) -> bool {
    matches!(unit.into(), 9 | 32)
}
fn ascii_eq<T: Copy + Into<u16>>(source: &[T], expected: &[u8]) -> bool {
    source.len() == expected.len()
        && source.iter().zip(expected).all(|(&unit, byte)| {
            u8::try_from(unit.into()).is_ok_and(|unit| unit.eq_ignore_ascii_case(byte))
        })
}
fn append<T: TryFrom<u16>>(output: &mut [T], used: &mut usize, bytes: &[u8]) -> Option<()> {
    for &byte in bytes {
        *output.get_mut(*used)? = T::try_from(u16::from(byte)).ok()?;
        *used += 1;
    }
    Some(())
}
#[cfg(test)]
mod tests {
    use super::prepare;
    #[test]
    fn interactive_shells_keep_original_arguments_and_use_encoded_setup() {
        for source in [
            "powershell",
            "PoWeRsHeLl.exe -NoLogo -NoProfile",
            r#""C:\Program Files\PowerShell\pwsh.exe" -NoExit"#,
        ] {
            let mut output = [0_u16; 4096];
            let wide: std::vec::Vec<_> = source.encode_utf16().collect();
            let count = prepare(&wide, &mut output).unwrap();
            let text = std::string::String::from_utf16(&output[..count - 1]).unwrap();
            assert!(text.starts_with(source));
            assert_eq!(text.to_ascii_lowercase().matches("-noexit").count(), 1);
            let encoded = text.split("-EncodedCommand ").nth(1).unwrap();
            assert!(encoded.len().is_multiple_of(4));
            assert!(
                encoded
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
            );
        }
    }
    #[test]
    fn only_shell_images_name_the_tab_by_directory() {
        use super::interactive_image;
        for path in [
            r"C:\Windows\System32\cmd.exe",
            "CMD.EXE",
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
            "C:/Program Files/PowerShell/7/pwsh.exe",
        ] {
            assert!(interactive_image(path.as_bytes()), "{path}");
        }
        for path in ["python.exe", r"C:\cmd.exe\vim.exe", "cmd", "xcmd.exe", ""] {
            assert!(!interactive_image(path.as_bytes()), "{path}");
        }
    }
    #[test]
    fn scripts_commands_and_other_programs_are_unchanged() {
        for source in [
            "cmd.exe",
            "powershell -Command echo ok",
            "powershell -File script.ps1",
            "powershell -NonInteractive",
            "powershell -NoProfile | more",
            "pwsh-other",
            "\"powershell.exe",
        ] {
            let mut output = [0_u8; 4096];
            assert!(
                prepare(source.as_bytes(), &mut output).is_none(),
                "{source}"
            );
        }
        assert!(prepare(b"powershell", &mut [0_u8; 16]).is_none());
    }
}
