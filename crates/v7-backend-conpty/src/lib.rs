//! Runtime-resolved Windows 10 Backend. No `ConPTY` functions are static imports.
#![no_std]
extern crate alloc;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{ConPty, Preference, Report};

pub mod legacy_colors;

#[cfg(windows)]
mod scraper;
#[cfg(windows)]
pub use scraper::{agent, probe};

#[cfg(windows)]
mod scraper_wake;

#[cfg(windows)]
mod scraper_metadata;
