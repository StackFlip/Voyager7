//! Per-user application state: choices the app remembers, never configuration.
//!
//! The file is `%LOCALAPPDATA%\Voyager7\state`, beside the font cache: local
//! to this machine, owned by the app, and safe to delete. It is not the
//! Ghostty-style config (ADR 0009), which Voyager7 never rewrites. The text is
//! `key = value` lines; `#` comments and lines with unknown keys survive a
//! rewrite. Anything unreadable (missing, oversized, not UTF-8) reads as the
//! default state, so a damaged file only brings back notices.
extern crate alloc;
use alloc::{string::String, vec::Vec};

/// File name under `%LOCALAPPDATA%\Voyager7`.
pub const FILE: &str = "state";
/// A state file holds a few short lines; anything larger is not ours.
pub const BYTES_MAX: usize = 4096;
/// Set to `hidden` by the "Don't show again" action on the notice that a
/// machine without Direct3D 11 hardware renders in software.
pub const SOFTWARE_NOTICE: &str = "software-rendering-notice";
/// Set to `hidden` by "Don't show again" on the notice that Windows 10's
/// built-in console host crashed (ADR 0012).
pub const CONSOLE_HOST_NOTICE: &str = "console-host-crash-notice";
const HIDDEN: &str = "hidden";
const HEADER: &str = "# Voyager7 per-user state. Not configuration; safe to delete.\n";

/// Which graphics notice the renderer raised.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuNotice {
    /// No Direct3D 11 hardware: software rendering from the start. The same
    /// on every launch, so the user may hide it for good.
    NoHardware,
    /// The device was lost while running. A real event; always shown.
    DriverReset,
}
impl GpuNotice {
    /// Only the no-hardware notice offers "Don't show again".
    #[must_use]
    pub const fn hideable(self) -> bool {
        matches!(self, Self::NoHardware)
    }
}

/// Whether to show `notice`, given the state file's bytes (`None` when it
/// is missing or could not be read).
#[must_use]
pub fn shows(notice: GpuNotice, state: Option<&[u8]>) -> bool {
    if !notice.hideable() {
        return true;
    }
    !hidden(SOFTWARE_NOTICE, state)
}

/// Whether "Don't show again" hid the notice stored under `key`.
#[must_use]
pub fn hidden(key: &str, state: Option<&[u8]>) -> bool {
    state
        .and_then(text)
        .is_some_and(|text| key_hidden(text, key))
}

/// The state file's bytes after "Don't show again" on the no-hardware notice.
#[must_use]
pub fn hide_software_notice(previous: Option<&[u8]>) -> Vec<u8> {
    hide(SOFTWARE_NOTICE, previous)
}

/// The state file's bytes after "Don't show again" on the notice stored
/// under `key`, keeping every other line of `previous` (`None` when it is
/// missing or unreadable, which starts a fresh file). A file that would
/// outgrow [`BYTES_MAX`] starts fresh too, so the choice always reads back.
///
/// # Panics
/// Never for a key of a few words: the result is asserted to read back as hidden.
#[must_use]
pub fn hide(key: &str, previous: Option<&[u8]>) -> Vec<u8> {
    let mut out = String::new();
    match previous.and_then(text) {
        Some(previous) => {
            for kept in previous.lines() {
                if self::key(kept) != Some(key) {
                    out.push_str(kept);
                    out.push('\n');
                }
            }
        }
        None => out.push_str(HEADER),
    }
    let line_len = key.len() + " = hidden\n".len();
    if out.len() + line_len > BYTES_MAX {
        out.clear();
        out.push_str(HEADER);
    }
    out.push_str(key);
    out.push_str(" = hidden\n");
    assert!(out.len() <= BYTES_MAX);
    assert!(key_hidden(&out, key));
    out.into_bytes()
}

fn text(bytes: &[u8]) -> Option<&str> {
    if bytes.len() > BYTES_MAX {
        return None;
    }
    core::str::from_utf8(bytes).ok()
}

fn key(line: &str) -> Option<&str> {
    let line = line.trim();
    if line.starts_with('#') {
        return None;
    }
    line.split_once('=').map(|(key, _)| key.trim())
}

/// The last line for `notice` wins, as in the config.
fn key_hidden(text: &str, notice: &str) -> bool {
    let mut hidden = false;
    for line in text.lines() {
        if key(line) == Some(notice)
            && let Some((_, value)) = line.split_once('=')
        {
            hidden = value.trim() == HIDDEN;
        }
    }
    hidden
}
