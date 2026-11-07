//! Bounded local Ghostty keybind actions. Unsupported syntax is diagnosed.
extern crate alloc;
use crate::input::{Event, Key};
use alloc::vec::Vec;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Settings,
    Reload,
    Open,
    Inspector,
    Copy,
    Paste,
    Ignore,
}
pub const DEFAULTS: &[(&str, &str)] = &[
    ("ctrl+comma", "v7_open_settings"),
    ("ctrl+shift+comma", "reload_config"),
    ("ctrl+shift+i", "inspector:toggle"),
    ("ctrl+shift+c", "copy_to_clipboard"),
    ("ctrl+insert", "copy_to_clipboard"),
    ("ctrl+shift+v", "paste_from_clipboard"),
    ("shift+insert", "paste_from_clipboard"),
];
#[derive(Debug, Clone)]
pub struct Bindings(Vec<(Key, u16, Action)>);
impl Default for Bindings {
    fn default() -> Self {
        let mut b = Self(Vec::new());
        for (key, action) in DEFAULTS {
            b.set(&alloc::format!("{key}={action}"));
        }
        b
    }
}
impl Bindings {
    /// Apply a single binding; an empty value resets defaults.
    pub fn set(&mut self, value: &str) -> bool {
        if value.is_empty() {
            *self = Self::default();
            return true;
        }
        let Some((trigger, name)) = value.split_once('=') else {
            return false;
        };
        let action = match name {
            "v7_open_settings" => Action::Settings,
            "reload_config" => Action::Reload,
            "open_config" => Action::Open,
            "inspector:toggle" => Action::Inspector,
            "copy_to_clipboard" => Action::Copy,
            "paste_from_clipboard" => Action::Paste,
            "ignore" | "unbind" => Action::Ignore,
            _ => return false,
        };
        let Some((key, mods)) = trigger_key(trigger) else {
            return false;
        };
        self.0.retain(|(k, m, _)| *k != key || *m != mods);
        if name != "unbind" {
            if self.0.len() >= 256 {
                return false;
            }
            self.0.push((key, mods, action));
        }
        true
    }
    #[must_use]
    pub fn action(&self, event: Event<'_>) -> Option<Action> {
        if event.composing {
            return None;
        }
        self.0
            .iter()
            .find(|(k, m, _)| *k == event.key && *m == event.mods & 15)
            .map(|(_, _, a)| *a)
    }
}
fn trigger_key(value: &str) -> Option<(Key, u16)> {
    let mut parts = value.rsplit('+');
    let name = parts.next()?;
    let key = match name {
        "comma" => Key::COMMA,
        "insert" => Key::INSERT,
        "enter" => Key::ENTER,
        "space" => Key::SPACE,
        "escape" => Key::ESCAPE,
        _ if name.len() == 1 => {
            let n = *name.as_bytes().first()?;
            if !n.is_ascii_lowercase() {
                return None;
            }
            Key::from_code(Key::A.code() + u32::from(n - b'a'))?
        }
        _ => return None,
    };
    let mut mods = 0;
    for part in parts {
        mods |= match part {
            "ctrl" | "control" => 2,
            "shift" => 1,
            "alt" => 4,
            "super" => 8,
            _ => return None,
        };
    }
    Some((key, mods))
}
