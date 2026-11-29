//! Version-one local action framing, independent of Windows transport.
extern crate alloc;
use alloc::{string::String, vec::Vec};
pub const LIMIT: usize = 16_384;
/// Decode one complete UTF-8 message, rejecting future versions and excess fields.
#[must_use]
pub fn decode(bytes: &[u8]) -> Option<Vec<String>> {
    if bytes.len() > LIMIT {
        return None;
    }
    let text = core::str::from_utf8(bytes).ok()?.strip_prefix("V7IPC1\0")?;
    if !text.ends_with('\0') {
        return None;
    }
    let mut args = Vec::new();
    for arg in text.strip_suffix('\0')?.split('\0') {
        if args.len() >= 64 || arg.is_empty() {
            return None;
        }
        args.push(String::from(arg));
    }
    if !matches!(
        args.first().map(String::as_str),
        Some("+new-window" | "+new-tab" | "+toggle-quick-terminal")
    ) {
        return None;
    }
    Some(args)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_untrusted_framing() {
        for bytes in [
            b"V7IPC2\0+new-window\0".as_slice(),
            b"V7IPC1\0+quit\0",
            b"V7IPC1\0+toggle-quick-terminal",
            b"V7IPC1\0+new-tab",
            b"V7IPC1\0+new-tab\0\0",
            b"V7IPC1\0+new-tab\0\xff\0",
        ] {
            assert!(decode(bytes).is_none());
        }
        assert!(decode(&alloc::vec![b'x'; LIMIT + 1]).is_none());
        let many = alloc::format!("V7IPC1\0+new-tab\0{}", "--title=x\0".repeat(64));
        assert!(decode(many.as_bytes()).is_none());
    }
    #[test]
    fn accepts_the_quick_terminal_toggle() {
        assert_eq!(
            decode(b"V7IPC1\0+toggle-quick-terminal\0").unwrap(),
            ["+toggle-quick-terminal"]
        );
    }
    #[test]
    fn preserves_unicode_and_windows_paths() {
        let args = decode(
            "V7IPC1\0+new-tab\0--working-directory=C:\\work space\0--title=日本語\0".as_bytes(),
        )
        .unwrap();
        assert_eq!(
            args,
            [
                "+new-tab",
                "--working-directory=C:\\work space",
                "--title=日本語"
            ]
        );
    }
}
