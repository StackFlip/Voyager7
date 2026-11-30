//! Runtime-resolved Windows 10 Backend. No `ConPTY` functions are static imports.
#![no_std]
extern crate alloc;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{ConPty, Preference, Report};

pub mod inbox_output;
pub mod inbox_prompt_marks;
pub mod inbox_widths;
pub mod legacy_colors;

#[cfg(any(windows, test))]
mod console_input;

#[cfg(windows)]
mod scraper;
#[cfg(windows)]
pub use scraper::{agent, probe};

#[cfg(windows)]
mod scraper_fit;
#[cfg(any(windows, test))]
mod scraper_font;
#[cfg(windows)]
mod scraper_job;
#[cfg(any(windows, test))]
mod scraper_settle;
#[cfg(windows)]
mod scraper_wake;

#[cfg(windows)]
mod scraper_metadata;

#[cfg(windows)]
mod scraper_hook;

#[cfg(windows)]
mod hook_cache;

#[cfg(windows)]
mod defterm_watch;
#[cfg(windows)]
mod scraper_defterm;
#[cfg(windows)]
pub use defterm_watch::{Watch, run as defterm_watch};

#[cfg(any(windows, test))]
mod hook_overlay;

#[cfg(windows)]
mod scraper_mirror;

#[cfg(any(windows, test))]
mod scraper_grid;

#[cfg(windows)]
mod scraper_trace;

#[cfg(windows)]
mod scraper_acquire;

#[cfg(windows)]
mod scraper_screen;

#[cfg(any(windows, test))]
mod scraper_window;

#[cfg(any(windows, test))]
mod scraper_hidden;

#[cfg(any(windows, test))]
mod scraper_close;

/// How long a closed tab's program gets to end after its console asked it
/// to (`CTRL_CLOSE_EVENT`) before Voyager7 terminates it. Windows itself
/// gives a close handler 5 s; a Win7 agent gives up after
/// `scraper_close::GRACE_MS`.
pub const CLOSE_GRACE_MS: u32 = 8000;

/// `PSEUDOCONSOLE_GLYPH_WIDTH_WCSWIDTH` (winconpty.h): a codepoint's width
/// plus the zero-width codepoints after it, with no grapheme clustering.
/// libghostty-vt measures text the same way while mode 2027 is off, and
/// `OpenConsole` swallows `DECSET 2027` (it never reaches libghostty-vt), so
/// the mode stays off behind `ConPTY`. The flag-less default is graphemes,
/// which widens VS16 emoji and joins ZWJ sequences: the cursor would drift.
pub const GLYPH_WIDTH_WCSWIDTH: u32 = 0x10;
/// `PSEUDOCONSOLE_GLYPH_WIDTH__MASK`.
pub const GLYPH_WIDTH_MASK: u32 = 0x18;

/// The flags for the bundled `OpenConsole`: libghostty-vt's width method,
/// unless a caller (a diagnostic) chose one itself. The system provider gets
/// the caller's flags unchanged.
#[must_use]
pub const fn bundled_flags(flags: u32) -> u32 {
    if flags & GLYPH_WIDTH_MASK == 0 {
        flags | GLYPH_WIDTH_WCSWIDTH
    } else {
        flags
    }
}

pub mod wsl;
