//! Local OSC 7 display fallback and separately validated Windows spawn directories.
extern crate alloc;
use alloc::{string::String, vec::Vec};

/// Ghostty uses a local reported directory until a nonempty OSC title arrives.
#[must_use]
pub fn resolve(title: &str, directory: &str, hostname: &str) -> String {
    if !title.is_empty() {
        return title.into();
    }
    directory_title(directory, hostname).unwrap_or_else(|| "Voyager7".into())
}
/// cmd's console title while a command runs is "<path>\\cmd.exe - <command>"
/// (optionally "Administrator: " first); the tab shows only the command.
#[must_use]
pub fn cmd_running_command(title: &str) -> Option<&str> {
    let (shell, command) = title.split_once(" - ")?;
    let command = command.trim();
    let name = shell.trim_end().rsplit(['\\', '/', ' ']).next()?;
    (name.eq_ignore_ascii_case("cmd.exe") && !command.is_empty()).then_some(command)
}
/// The window text (title bar, taskbar, Alt+Tab, the window's accessible
/// name) for the active tab's title. An elevated window starts with
/// "Administrator: ", as Windows' own console windows do; a title that already
/// says so (Windows `PowerShell` sets "Administrator: Windows `PowerShell`") is
/// kept as it is. Tab titles never get the prefix: the shield in the tab row
/// says it there, and `cmd_running_command` already drops cmd's own.
#[must_use]
pub fn window_title(title: &str, elevated: bool) -> alloc::borrow::Cow<'_, str> {
    const PREFIX: &str = "Administrator:";
    let has = title
        .get(..PREFIX.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(PREFIX));
    if !elevated || has {
        return title.into();
    }
    alloc::format!("{PREFIX} {title}").into()
}
fn directory_title(directory: &str, hostname: &str) -> Option<String> {
    let rest = directory
        .strip_prefix("file://")
        .or_else(|| directory.strip_prefix("kitty-shell-cwd://"))?;
    let (host, path) = rest.split_once('/')?;
    if host.is_empty() || hostname.is_empty() || !host.eq_ignore_ascii_case(hostname) {
        return None;
    }
    let mut bytes = Vec::with_capacity(path.len() + 1);
    bytes.push(b'/');
    let mut input = path.bytes();
    while let Some(byte) = input.next() {
        bytes.push(if byte == b'%' {
            let high = char::from(input.next()?).to_digit(16)?;
            let low = char::from(input.next()?).to_digit(16)?;
            u8::try_from(high * 16 + low).ok()?
        } else {
            byte
        });
    }
    let path = String::from_utf8(bytes).ok()?;
    if path.chars().any(char::is_control) || path.len() > 4096 {
        return None;
    }
    Some(path)
}
/// Convert a validated local URI to an absolute Windows directory for spawn.
#[must_use]
pub fn working_directory(directory: &str, hostname: &str) -> Option<String> {
    let decoded = directory_title(directory, hostname)?;
    let path = decoded
        .strip_prefix('/')
        .unwrap_or(&decoded)
        .replace('/', "\\");
    crate::shell_integration::valid_windows_path(&path).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::resolve;
    #[test]
    fn cmd_running_title_is_trimmed() {
        let trim = super::cmd_running_command;
        assert_eq!(
            trim("C:\\Windows\\system32\\cmd.exe - ping  -n 5 127.0.0.1"),
            Some("ping  -n 5 127.0.0.1")
        );
        assert_eq!(
            trim("Administrator:  C:\\Windows\\system32\\CMD.EXE - dir"),
            Some("dir")
        );
        assert_eq!(trim("foo - ping"), None);
        assert_eq!(trim("C:\\Windows\\system32\\cmd.exe"), None);
        assert_eq!(trim("C:\\Windows\\system32\\cmd.exe - "), None);
    }
    #[test]
    fn elevated_window_text_says_administrator_once() {
        use super::window_title;
        assert_eq!(window_title("Voyager7", false), "Voyager7");
        assert_eq!(window_title("Voyager7", true), "Administrator: Voyager7");
        assert_eq!(
            window_title("ping -n 5 ::1", true),
            "Administrator: ping -n 5 ::1"
        );
        assert_eq!(
            window_title("Administrator: Windows PowerShell", true),
            "Administrator: Windows PowerShell"
        );
        assert_eq!(window_title("administrator:  x", true), "administrator:  x");
        assert_eq!(window_title("", true), "Administrator: ");
        assert_eq!(window_title("Admin", true), "Administrator: Admin");
        // A multi-byte title shorter than the prefix in bytes is not split.
        assert_eq!(window_title("Ä", true), "Administrator: Ä");
    }
    #[test]
    fn local_directory_is_only_a_fallback() {
        assert_eq!(resolve("", "file://PC/home/a%20b", "pc"), "/home/a b");
        assert_eq!(resolve("", "kitty-shell-cwd://PC/work", "pc"), "/work");
        assert_eq!(resolve("editor", "file://PC/work", "PC"), "editor");
        for directory in [
            "file://remote/work",
            "file:///work",
            "C:\\work",
            "file://PC/a%1",
            "file://PC/a%00",
            "file://PC/a%ff",
        ] {
            assert_eq!(resolve("", directory, "PC"), "Voyager7");
        }
    }
}
