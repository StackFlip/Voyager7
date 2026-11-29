//! Ghostty's scrollback limits (`Config.zig`, `limit.zig`): bytes and lines
//! per terminal surface, each a number or `unlimited`. Ghostty 1.4 renamed
//! `scrollback-limit` to `scrollback-limit-bytes`; the old name still works.
extern crate alloc;

/// Every key this module implements.
pub const KEYS: [&str; 3] = [
    "scrollback-limit",
    "scrollback-limit-bytes",
    "scrollback-limit-lines",
];
/// Ghostty's `scrollback-limit-bytes` default: 50 MB.
pub const BYTES_DEFAULT: usize = 50_000_000;

/// The limits a new surface gets. None is `unlimited`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scrollback {
    pub bytes: Option<usize>,
    pub lines: Option<usize>,
}
impl Default for Scrollback {
    fn default() -> Self {
        Self {
            bytes: Some(BYTES_DEFAULT),
            lines: None,
        }
    }
}
impl Scrollback {
    /// Apply one entry; false for an invalid value or another key.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        let defaults = Self::default();
        let (slot, default) = match key {
            "scrollback-limit" | "scrollback-limit-bytes" => (&mut self.bytes, defaults.bytes),
            "scrollback-limit-lines" => (&mut self.lines, defaults.lines),
            _ => return false,
        };
        if value.is_empty() {
            *slot = default;
            return true;
        }
        match limit(value) {
            Ok(parsed) => {
                *slot = parsed;
                true
            }
            Err(()) => false,
        }
    }
    /// The configuration entries for these limits, as Ghostty writes them.
    #[must_use]
    pub fn label(limit: Option<usize>) -> alloc::string::String {
        limit.map_or_else(|| "unlimited".into(), |n| alloc::format!("{n}"))
    }
}

/// Ghostty's `Limit.parseCLI`: `unlimited`, or an integer in Zig's base 0
/// syntax (decimal, `0x`, `0o`, `0b`, `_` separators). Ok(None) is unlimited.
fn limit(value: &str) -> Result<Option<usize>, ()> {
    if value == "unlimited" {
        return Ok(None);
    }
    number(value)
        .map(|n| (n != usize::MAX).then_some(n))
        .ok_or(())
}
fn number(value: &str) -> Option<usize> {
    let (digits, radix) = match value.get(..2) {
        Some("0x" | "0X") => (value.get(2..)?, 16),
        Some("0o" | "0O") => (value.get(2..)?, 8),
        Some("0b" | "0B") => (value.get(2..)?, 2),
        _ => (value, 10),
    };
    // Zig allows `_` only between digits.
    if digits.is_empty()
        || digits.starts_with('_')
        || digits.ends_with('_')
        || digits.contains("__")
    {
        return None;
    }
    let mut parsed: usize = 0;
    for c in digits.chars().filter(|c| *c != '_') {
        let digit = usize::try_from(c.to_digit(radix)?).ok()?;
        parsed = parsed.checked_mul(usize::try_from(radix).ok()?)?;
        parsed = parsed.checked_add(digit)?;
    }
    // Ghostty reads the largest value as `unlimited` (the caller).
    Some(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_ghostty_s() {
        let limits = Scrollback::default();
        assert_eq!(limits.bytes, Some(50_000_000));
        assert_eq!(limits.lines, None);
    }

    #[test]
    fn values_parse_as_ghostty_s_limit() {
        let mut limits = Scrollback::default();
        assert!(limits.set("scrollback-limit-bytes", "1000"));
        assert_eq!(limits.bytes, Some(1000));
        assert!(limits.set("scrollback-limit-bytes", "unlimited"));
        assert_eq!(limits.bytes, None);
        assert!(limits.set("scrollback-limit-bytes", "0x10"));
        assert_eq!(limits.bytes, Some(16));
        assert!(limits.set("scrollback-limit-bytes", "1_000_000"));
        assert_eq!(limits.bytes, Some(1_000_000));
        assert!(limits.set("scrollback-limit-lines", "5000"));
        assert_eq!(limits.lines, Some(5000));
        assert!(limits.set("scrollback-limit-lines", ""));
        assert_eq!(limits.lines, None);
        assert!(limits.set("scrollback-limit-bytes", ""));
        assert_eq!(limits.bytes, Some(BYTES_DEFAULT));
        assert!(limits.set("scrollback-limit-bytes", "0"));
        assert_eq!(limits.bytes, Some(0));
    }

    #[test]
    fn the_old_name_is_the_byte_limit() {
        let mut limits = Scrollback::default();
        assert!(limits.set("scrollback-limit", "2048"));
        assert_eq!(limits.bytes, Some(2048));
        assert_eq!(limits.lines, None);
    }

    #[test]
    fn invalid_values_are_rejected_and_kept() {
        let mut limits = Scrollback::default();
        for bad in [
            "-1",
            "10MB",
            "1.5",
            "_1",
            "1_",
            "1__0",
            "0x",
            "unlimited ",
            "99999999999999999999999",
        ] {
            assert!(!limits.set("scrollback-limit-bytes", bad), "{bad}");
        }
        assert_eq!(limits, Scrollback::default());
        assert!(!limits.set("scrollback", "1"));
    }

    #[test]
    fn labels_write_unlimited() {
        assert_eq!(Scrollback::label(None), "unlimited");
        assert_eq!(Scrollback::label(Some(7)), "7");
    }
}
