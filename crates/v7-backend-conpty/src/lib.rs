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
