//! Following the console's active screen buffer onto the terminal's screens.
//!
//! A program that calls `CreateConsoleScreenBuffer` and then
//! `SetConsoleActiveScreenBuffer` (Vim, a classic full-screen tool) draws into a
//! buffer the agent's own `CONOUT$` handle does not name. Conhost shows whichever
//! buffer is active; the terminal shows it on its alternate screen, so the
//! primary screen and its history come back intact when the program switches
//! back or closes its buffer.

/// Enter the terminal's alternate screen, saving the cursor, as conhost hides
/// the primary buffer behind the activated one.
pub const ENTER: &[u8] = b"\x1b[?1049h";
/// Back to the primary screen and its saved cursor.
pub const LEAVE: &[u8] = b"\x1b[?1049l";

/// Metadata the console keeps per screen buffer. Win7 offers no buffer identity,
/// so a freshly opened `CONOUT$` (always the active buffer) is compared with the
/// agent's primary handle by what each reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fingerprint {
    pub size: (i16, i16),
    /// Left, top, right, bottom.
    pub window: (i16, i16, i16, i16),
    pub cursor: (i16, i16),
    pub attributes: u16,
    /// Cursor size and visibility.
    pub cursor_style: (u32, bool),
}
/// What the active buffer turned out to be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Observed {
    Primary,
    Alternate,
    /// The primary changed between its two reads: try again next time.
    Unknown,
}
/// `before` and `after` are the primary read around the active buffer's read.
/// A buffer that reports exactly what the unchanged primary reports is shown as
/// the primary: even if it is another buffer, both look the same right now, and
/// the first difference tells them apart.
#[must_use]
pub fn identify(before: &Fingerprint, active: &Fingerprint, after: &Fingerprint) -> Observed {
    if before != after {
        Observed::Unknown
    } else if active == before {
        Observed::Primary
    } else {
        Observed::Alternate
    }
}
/// What the agent does with the active buffer this time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Scrape the primary as usual.
    Primary,
    /// Send `ENTER`, then repaint the alternate buffer from scratch.
    Enter,
    /// Scrape the alternate buffer.
    Alternate,
    /// Send `LEAVE`, then repaint the primary from scratch.
    Leave,
}
#[derive(Debug, Default)]
pub struct Screens {
    alternate: bool,
}
impl Screens {
    pub fn observe(&mut self, observed: Observed) -> Step {
        match (self.alternate, observed) {
            (false, Observed::Alternate) => {
                self.alternate = true;
                Step::Enter
            }
            (true, Observed::Primary) => {
                self.alternate = false;
                Step::Leave
            }
            (true, _) => Step::Alternate,
            (false, _) => Step::Primary,
        }
    }
    #[must_use]
    pub fn alternate(&self) -> bool {
        self.alternate
    }
}

#[cfg(test)]
mod tests {
    use super::{ENTER, Fingerprint, LEAVE, Observed, Screens, Step, identify};
    fn primary() -> Fingerprint {
        Fingerprint {
            size: (80, 2048),
            window: (0, 30, 79, 54),
            cursor: (12, 54),
            attributes: 7,
            cursor_style: (25, true),
        }
    }
    #[test]
    fn a_buffer_the_program_activated_is_told_apart_from_the_primary() {
        // CreateConsoleScreenBuffer gives a buffer the size of the window.
        let alternate = Fingerprint {
            size: (80, 25),
            window: (0, 0, 79, 24),
            cursor: (0, 0),
            ..primary()
        };
        assert_eq!(
            identify(&primary(), &primary(), &primary()),
            Observed::Primary
        );
        assert_eq!(
            identify(&primary(), &alternate, &primary()),
            Observed::Alternate
        );
        // The primary changed between its two reads: no conclusion this time.
        let moved = Fingerprint {
            cursor: (13, 54),
            ..primary()
        };
        assert_eq!(identify(&primary(), &alternate, &moved), Observed::Unknown);
        assert_eq!(identify(&primary(), &primary(), &moved), Observed::Unknown);
    }
    #[test]
    fn the_terminal_enters_and_leaves_its_alternate_screen_with_the_console() {
        let mut screens = Screens::default();
        assert_eq!(screens.observe(Observed::Primary), Step::Primary);
        assert_eq!(screens.observe(Observed::Unknown), Step::Primary);
        assert!(!screens.alternate());
        assert_eq!(screens.observe(Observed::Alternate), Step::Enter);
        assert!(screens.alternate());
        assert_eq!(screens.observe(Observed::Alternate), Step::Alternate);
        // A primary write racing the check keeps the alternate on screen.
        assert_eq!(screens.observe(Observed::Unknown), Step::Alternate);
        assert_eq!(screens.observe(Observed::Primary), Step::Leave);
        assert!(!screens.alternate());
        assert_eq!(ENTER, b"\x1b[?1049h");
        assert_eq!(LEAVE, b"\x1b[?1049l");
    }
}
