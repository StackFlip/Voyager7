//! Display-only OSC 7 fallback. Never use this value to access the filesystem.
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
#[cfg(test)]
mod tests {
    use super::resolve;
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
