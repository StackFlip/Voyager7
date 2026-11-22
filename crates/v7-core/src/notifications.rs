//! In-app notifications (Ghostty `app-notifications`, shown as toasts) and
//! the progress switches: Ghostty's `progress-style` plus two Voyager7 keys,
//! `v7-taskbar-progress` (mirror progress on the taskbar button) and
//! `v7-title-progress` (`ConEmu`'s `[N%]` title percentage).

/// Progress keys, all booleans that default to true.
pub const PROGRESS_KEYS: [&str; 3] = ["progress-style", "v7-taskbar-progress", "v7-title-progress"];

/// Every key this module implements.
pub const KEYS: [&str; 4] = [
    "app-notifications",
    "progress-style",
    "v7-taskbar-progress",
    "v7-title-progress",
];

/// The toasts Ghostty's GTK window shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toast {
    Copied,
    Cleared,
    Reloaded,
}

// Independent user switches, not a state machine.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notifications {
    pub clipboard_copy: bool,
    pub config_reload: bool,
    pub progress: bool,
    pub taskbar: bool,
    pub title_progress: bool,
}
impl Default for Notifications {
    fn default() -> Self {
        Self {
            clipboard_copy: true,
            config_reload: true,
            progress: true,
            taskbar: true,
            title_progress: true,
        }
    }
}
impl Notifications {
    /// Apply one key; false for an unknown key or an invalid value, which
    /// keeps the previous value.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        if key == "app-notifications" {
            return self.app(value);
        }
        let parsed = if value.is_empty() {
            Some(true)
        } else {
            boolean(value)
        };
        let Some(enabled) = parsed else {
            return false;
        };
        match key {
            "progress-style" => self.progress = enabled,
            "v7-taskbar-progress" => self.taskbar = enabled,
            "v7-title-progress" => self.title_progress = enabled,
            _ => return false,
        }
        true
    }
    /// Ghostty's packed-struct syntax: `true`/`false` for all, else a comma
    /// list of names, each optionally prefixed with `no-`, over the defaults.
    fn app(&mut self, value: &str) -> bool {
        let mut next = Self {
            clipboard_copy: true,
            config_reload: true,
            ..*self
        };
        if let Some(all) = boolean(value) {
            next.clipboard_copy = all;
            next.config_reload = all;
            *self = next;
            return true;
        }
        if !value.is_empty() {
            for part in value.split(',') {
                let part = part.trim_matches([' ', '\t']);
                let (name, enabled) = part
                    .strip_prefix("no-")
                    .map_or((part, true), |name| (name, false));
                match name {
                    "clipboard-copy" => next.clipboard_copy = enabled,
                    "config-reload" => next.config_reload = enabled,
                    _ => return false,
                }
            }
        }
        *self = next;
        true
    }
    /// The toast text, or `None` when its notification is off.
    #[must_use]
    pub fn toast(&self, toast: Toast) -> Option<&'static str> {
        match toast {
            Toast::Copied => self.clipboard_copy.then_some("Copied to clipboard"),
            Toast::Cleared => self.clipboard_copy.then_some("Cleared clipboard"),
            Toast::Reloaded => self.config_reload.then_some("Reloaded the configuration"),
        }
    }
    /// The bar along the top of the terminal and the tab marks.
    #[must_use]
    pub fn bar(&self) -> bool {
        self.progress
    }
    #[must_use]
    pub fn taskbar_mirror(&self) -> bool {
        self.progress && self.taskbar
    }
    #[must_use]
    pub fn titles(&self) -> bool {
        self.progress && self.title_progress
    }
}

/// Ghostty's `parseBool`.
fn boolean(value: &str) -> Option<bool> {
    match value {
        "1" | "t" | "T" | "true" => Some(true),
        "0" | "f" | "F" | "false" => Some(false),
        _ => None,
    }
}
