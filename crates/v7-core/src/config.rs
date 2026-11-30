//! Bounded, platform-independent Ghostty config syntax and include loading.
extern crate alloc;
use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};
#[path = "ghostty_keys.rs"]
mod inventory;
pub use inventory::GHOSTTY_KEYS;
/// Voyager7-only settings reserve a separate namespace (ADR 0009).
pub const EXTENSION_KEYS: &[&str] = &[
    "v7-tab-animations",
    "v7-bidi",
    "v7-bidi-base",
    "v7-conpty",
    "v7-legacy-default-colors",
    "v7-win7-vt",
    "v7-nostalgia",
    "v7-nostalgia-font",
    "v7-taskbar-progress",
    "v7-title-progress",
    "v7-taskbar-tabs",
    "v7-clipboard-paste-trim",
    "v7-profiles",
    "v7-profile-detect",
    "v7-profile-fragments",
    "v7-default-profile",
    "v7-profile-order",
    "v7-profile-name",
    "v7-profile-icon",
    "v7-profile-tab-color",
    "v7-profile-elevate",
    "v7-profile-hidden",
    "v7-profile-path-style",
    "v7-default-terminal-exclude",
    crate::window_config::SAVE_SCROLLBACK,
];
/// Every configuration key Voyager7 accepts without a "not supported yet"
/// diagnostic: Ghostty keys with an applied code path, the three quick-terminal
/// platform keys validated for compatibility (ADR 0021), and Voyager7's `v7-`
/// extensions. Both the GUI loader and `+validate-config` classify against
/// this single list so they cannot drift apart.
#[must_use]
pub fn implemented_keys() -> Vec<&'static str> {
    let mut keys = Vec::new();
    let mut extend = |slice: &[&'static str]| {
        for &key in slice {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    };
    extend(EXTENSION_KEYS);
    extend(crate::interaction::KEYS);
    extend(&crate::notifications::KEYS);
    extend(&crate::command_finish::KEYS);
    extend(&crate::splits::KEYS);
    extend(crate::colors::KEYS);
    extend(crate::font_config::KEYS);
    extend(&crate::profiles::KEYS);
    extend(&crate::scrollback::KEYS);
    extend(&crate::cursor_config::KEYS);
    extend(&crate::terminal_options::KEYS);
    extend(&crate::window_config::KEYS);
    extend(&crate::quick_terminal::KEYS);
    extend(&[
        "config-file",
        "tab-inherit-working-directory",
        "window-inherit-working-directory",
        "window-inherit-font-size",
        "shell-integration",
        "shell-integration-features",
        "keybind",
        "window-show-tab-bar",
        crate::window_theme::KEY,
        "class",
        "title",
        "quit-after-last-window-closed",
        crate::themes::KEY,
        crate::env::KEY,
        "image-storage-limit",
        crate::scrollbar::KEY,
    ]);
    keys
}
/// Startup bounds: at most 128 files, 1 MiB each, 4096 entries/diagnostics.
pub const FILE_BYTES_MAX: usize = 1024 * 1024;
const ENTRIES_MAX: usize = 4096;
const FILES_MAX: usize = 128;
#[derive(Debug, Default)]
pub struct Config {
    pub entries: Vec<(String, String)>,
    pub diagnostics: Vec<String>,
    /// Source path aligned with entries; empty denotes a CLI override.
    pub sources: Vec<String>,
    /// One-based source line aligned with entries; zero for a CLI override.
    pub lines: Vec<u32>,
    includes: Vec<(String, bool)>,
    home: String,
}
impl Config {
    /// Configure the platform home used by tilde-prefixed includes.
    pub fn home(&mut self, path: &str) {
        self.home = path.to_string();
    }
    pub fn diagnostic(&mut self, message: String) {
        if self.diagnostics.len() < ENTRIES_MAX && !self.diagnostics.contains(&message) {
            self.diagnostics.push(message);
        }
    }
    pub fn entry(&mut self, entry: &str, directory: &str) {
        if self.entries.len() >= ENTRIES_MAX {
            return;
        }
        let (key, value) = entry.split_once('=').unwrap_or((entry, "true"));
        let key = key.trim();
        if key == "config-file" {
            if value.is_empty() {
                self.includes.clear();
                return;
            }
            let (path, optional) = value
                .strip_prefix('?')
                .map_or((value, false), |p| (p, true));
            if self.includes.len() < FILES_MAX {
                let path = path
                    .strip_prefix('"')
                    .and_then(|p| p.strip_suffix('"'))
                    .unwrap_or(path);
                if path.is_empty() {
                    return;
                }
                self.includes
                    .push((resolve(directory, path, &self.home), optional));
            }
        } else {
            self.entries.push((key.to_string(), value.to_string()));
            self.sources.push(String::new());
            self.lines.push(0);
        }
    }
    pub fn file(&mut self, path: &str, bytes: &[u8]) {
        if bytes.len() > FILE_BYTES_MAX {
            self.diagnostic(format!("{path}: config exceeds 1 MiB"));
            return;
        }
        let Ok(text) = core::str::from_utf8(bytes) else {
            self.diagnostic(format!("{path}: invalid UTF-8"));
            return;
        };
        let directory = path
            .rfind(['/', '\\'])
            .and_then(|i| path.get(..=i))
            .unwrap_or("");
        let start = self.entries.len();
        for (index, line) in text
            .trim_start_matches('\u{feff}')
            .lines()
            .take(ENTRIES_MAX)
            .enumerate()
        {
            let before = self.entries.len();
            let line = line.trim();
            if !line.is_empty() && !line.starts_with('#') {
                if let Some((key, value)) = line.split_once('=') {
                    let value = value.trim();
                    let value = value
                        .strip_prefix('"')
                        .and_then(|v| v.strip_suffix('"'))
                        .unwrap_or(value);
                    self.entry(&format!("{key}={value}"), directory);
                } else {
                    self.entry(line, directory);
                }
            }
            if self.entries.len() > before
                && let Some(number) = self.lines.last_mut()
            {
                *number = u32::try_from(index + 1).unwrap_or(u32::MAX);
            }
        }
        for source in self.sources.iter_mut().skip(start) {
            *source = path.to_string();
        }
    }
    /// A path value of entry `index` as Ghostty's `Path` reads it: a leading
    /// `?` (optional, kept) and quotes stripped, `~/` from the home
    /// directory, and a relative path from the directory of the file it is
    /// in (unchanged for a CLI override: the working directory's).
    #[must_use]
    pub fn path_value(&self, index: usize, value: &str) -> String {
        let (path, optional) = value
            .strip_prefix('?')
            .map_or((value, false), |p| (p, true));
        let path = path
            .strip_prefix('"')
            .and_then(|p| p.strip_suffix('"'))
            .unwrap_or(path);
        if path.is_empty() {
            return String::new();
        }
        let source = self.sources.get(index).map_or("", String::as_str);
        let directory = source
            .rfind(['/', '\\'])
            .and_then(|i| source.get(..=i))
            .unwrap_or("");
        let resolved = resolve(directory, path, &self.home);
        if optional {
            format!("?{resolved}")
        } else {
            resolved
        }
    }
    /// Human location of one entry: `path, line N`, or None for a CLI override.
    #[must_use]
    pub fn location(&self, index: usize) -> Option<String> {
        let path = self.sources.get(index).filter(|path| !path.is_empty())?;
        match self.lines.get(index) {
            Some(&line) if line > 0 => Some(format!("{path}, line {line}")),
            _ => Some(path.clone()),
        }
    }
    /// Load deferred includes in insertion order, including newly discovered ones.
    pub fn includes(&mut self, mut read: impl FnMut(&str) -> Result<Vec<u8>, u32>) {
        let mut loaded = Vec::new();
        for index in 0..FILES_MAX {
            let Some((path, optional)) = self.includes.get(index).cloned() else {
                break;
            };
            if loaded.contains(&path) {
                self.diagnostic(format!("{path}: config-file cycle"));
                continue;
            }
            loaded.push(path.clone());
            match read(&path) {
                Ok(bytes) => self.file(&path, &bytes),
                Err(2 | 3) if optional => {}
                Err(_) => self.diagnostic(format!("{path}: cannot read config-file")),
            }
        }
    }
    pub fn classify(&mut self, implemented: &[&str]) {
        for index in 0..self.entries.len() {
            let Some((key, _)) = self.entries.get(index) else {
                break;
            };
            if implemented.contains(&key.as_str()) {
                continue;
            }
            let known = GHOSTTY_KEYS.binary_search(&key.as_str()).is_ok();
            self.diagnostic(format!(
                "{key}: {}",
                if known {
                    "not supported yet"
                } else {
                    "unknown key"
                }
            ));
        }
    }
}
fn resolve(directory: &str, path: &str, home: &str) -> String {
    if !home.is_empty() {
        if path == "~" {
            return home.to_string();
        }
        if path.starts_with("~/") || path.starts_with("~\\") {
            return format!("{home}{}", path.get(1..).unwrap_or(""));
        }
    }
    if path.starts_with(['/', '\\']) || path.as_bytes().get(1) == Some(&b':') {
        path.to_string()
    } else {
        format!("{directory}{path}")
    }
}
