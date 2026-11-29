//! Ghostty's default cursor (`Config.zig` `cursor-style`,
//! `cursor-style-blink`). A program still picks its own with DECSCUSR
//! (`CSI Ps SP q`); `CSI 0 SP q`, RIS and DECSTR return to these.

/// Every key this module implements.
pub const KEYS: [&str; 2] = ["cursor-style", "cursor-style-blink"];
/// Ghostty's blink interval (`renderer/Thread.zig` `CURSOR_BLINK_INTERVAL`).
pub const BLINK_MS: u32 = 600;

/// Ghostty's `terminal.CursorStyle` config values.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    #[default]
    Block,
    Bar,
    Underline,
    BlockHollow,
}
impl Style {
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "" | "block" => Self::Block,
            "bar" => Self::Bar,
            "underline" => Self::Underline,
            "block_hollow" => Self::BlockHollow,
            _ => return None,
        })
    }
    /// libghostty-vt's `GhosttyTerminalCursorStyle`.
    #[must_use]
    pub const fn ffi(self) -> i32 {
        match self {
            Self::Bar => 0,
            Self::Block => 1,
            Self::Underline => 2,
            Self::BlockHollow => 3,
        }
    }
}

/// The cursor a new surface starts with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CursorConfig {
    /// `cursor-style`.
    pub style: Style,
    /// `cursor-style-blink`; None (blank) blinks and lets DEC mode 12 decide.
    pub blink: Option<bool>,
}
impl CursorConfig {
    /// Apply one entry; false for an invalid value or another key.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        match key {
            "cursor-style" => match Style::parse(value) {
                Some(style) => self.style = style,
                None => return false,
            },
            "cursor-style-blink" => {
                self.blink = match value {
                    "" => None,
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => return false,
                };
            }
            _ => return false,
        }
        true
    }
    /// Whether the default cursor blinks: blank means yes (Ghostty).
    #[must_use]
    pub fn default_blink(self) -> bool {
        self.blink.unwrap_or(true)
    }
}

/// Whether a blinking cursor shows at `elapsed_ms` since it last moved or
/// the user typed: on for the first interval, then alternating (Ghostty
/// resets the blink to visible on input).
#[must_use]
pub fn blink_visible(elapsed_ms: u64) -> bool {
    (elapsed_ms / u64::from(BLINK_MS)).is_multiple_of(2)
}
/// Milliseconds from `elapsed_ms` to the next blink edge.
#[must_use]
pub fn blink_due(elapsed_ms: u64) -> u32 {
    let into = elapsed_ms % u64::from(BLINK_MS);
    BLINK_MS - u32::try_from(into).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_ghostty_s() {
        let cursor = CursorConfig::default();
        assert_eq!(cursor.style, Style::Block);
        assert_eq!(cursor.blink, None);
        assert!(cursor.default_blink());
    }

    #[test]
    fn every_ghostty_style_parses() {
        let mut cursor = CursorConfig::default();
        for (value, style, ffi) in [
            ("bar", Style::Bar, 0),
            ("block", Style::Block, 1),
            ("underline", Style::Underline, 2),
            ("block_hollow", Style::BlockHollow, 3),
        ] {
            assert!(cursor.set("cursor-style", value));
            assert_eq!(cursor.style, style);
            assert_eq!(style.ffi(), ffi);
        }
        assert!(cursor.set("cursor-style", ""));
        assert_eq!(cursor.style, Style::Block);
        assert!(!cursor.set("cursor-style", "beam"));
        assert!(!cursor.set("cursor-style", "Block"));
        assert_eq!(cursor.style, Style::Block);
    }

    #[test]
    fn blink_is_optional() {
        let mut cursor = CursorConfig::default();
        assert!(cursor.set("cursor-style-blink", "false"));
        assert_eq!(cursor.blink, Some(false));
        assert!(!cursor.default_blink());
        assert!(cursor.set("cursor-style-blink", "true"));
        assert_eq!(cursor.blink, Some(true));
        assert!(cursor.set("cursor-style-blink", ""));
        assert_eq!(cursor.blink, None);
        assert!(!cursor.set("cursor-style-blink", "yes"));
        assert!(!cursor.set("cursor-color", "red"));
    }

    #[test]
    fn the_blink_starts_visible_and_alternates() {
        assert!(blink_visible(0));
        assert!(blink_visible(599));
        assert!(!blink_visible(600));
        assert!(!blink_visible(1199));
        assert!(blink_visible(1200));
        assert_eq!(blink_due(0), 600);
        assert_eq!(blink_due(599), 1);
        assert_eq!(blink_due(600), 600);
        assert_eq!(blink_due(1000), 200);
    }
}
