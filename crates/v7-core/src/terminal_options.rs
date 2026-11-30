//! Smaller Ghostty terminal keys (`Config.zig`), with Ghostty's values and
//! defaults: what a program may ask of the terminal (`title-report`,
//! `vt-xt-checksum-report`, `vt-xt-checksum-extension`), the cursor's
//! opacity, the `TERM` given to shells, click timing, when the view returns
//! to the bottom, and hiding the pointer while typing.
extern crate alloc;
use alloc::string::String;

/// Every key this module implements.
pub const KEYS: [&str; 8] = [
    "title-report",
    "vt-xt-checksum-report",
    "vt-xt-checksum-extension",
    "cursor-opacity",
    "term",
    "click-repeat-interval",
    "scroll-to-bottom",
    "mouse-hide-while-typing",
];

#[allow(clippy::struct_excessive_bools)] // Independent Ghostty switches.
#[derive(Clone, Debug, PartialEq)]
pub struct TerminalOptions {
    /// `title-report`: answer CSI 21 t with the title.
    pub title_report: bool,
    /// `vt-xt-checksum-report`: answer DECRQCRA.
    pub checksum_report: bool,
    /// `vt-xt-checksum-extension` as XTCHECKSUM's bits.
    pub checksum_extension: u8,
    /// `cursor-opacity`, clamped to 0..=1.
    pub cursor_opacity: f32,
    /// `term`: Ghostty's `xterm-ghostty` has no terminfo on Windows, so
    /// Voyager7 sets `TERM` only when the configuration names one.
    pub term: Option<String>,
    /// `click-repeat-interval` in ms; 0 is Windows' double-click time.
    pub click_repeat_ms: u32,
    /// `scroll-to-bottom`: on a key that types, and on output.
    pub scroll_on_key: bool,
    pub scroll_on_output: bool,
    /// `mouse-hide-while-typing`.
    pub hide_mouse_typing: bool,
}
impl Default for TerminalOptions {
    fn default() -> Self {
        Self {
            title_report: false,
            checksum_report: false,
            checksum_extension: 0,
            cursor_opacity: 1.0,
            term: None,
            click_repeat_ms: 0,
            scroll_on_key: true,
            scroll_on_output: false,
            hide_mouse_typing: false,
        }
    }
}
fn boolean(value: &str) -> Option<bool> {
    match value {
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}
impl TerminalOptions {
    /// Apply one entry; false for an invalid value or another key. An empty
    /// value is the default.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        let defaults = Self::default();
        let empty = value.is_empty();
        match key {
            "title-report" | "vt-xt-checksum-report" | "mouse-hide-while-typing" => {
                let Some(on) = boolean(value).or_else(|| empty.then_some(false)) else {
                    return false;
                };
                match key {
                    "title-report" => self.title_report = on,
                    "vt-xt-checksum-report" => self.checksum_report = on,
                    _ => self.hide_mouse_typing = on,
                }
            }
            "vt-xt-checksum-extension" => {
                let states = crate::settings_editor::flag_states(key, value);
                let [negate, attributes, trim, undrawn, full] = states.as_slice() else {
                    return false;
                };
                // libghostty-vt's bits: 1 don't negate, 2 no attributes,
                // 4 don't omit blanks, 8 undrawn as spaces, 16 full codepoints.
                self.checksum_extension = u8::from(!negate)
                    | u8::from(!attributes) << 1
                    | u8::from(!trim) << 2
                    | u8::from(*undrawn) << 3
                    | u8::from(*full) << 4;
            }
            "scroll-to-bottom" => {
                let states = crate::settings_editor::flag_states(key, value);
                let [keystroke, output] = states.as_slice() else {
                    return false;
                };
                self.scroll_on_key = *keystroke;
                self.scroll_on_output = *output;
            }
            "cursor-opacity" => {
                if empty {
                    self.cursor_opacity = defaults.cursor_opacity;
                    return true;
                }
                // Ghostty clamps out-of-range values.
                let Some(opacity) = crate::number::float32(value) else {
                    return false;
                };
                if !opacity.is_finite() {
                    return false;
                }
                self.cursor_opacity = opacity.clamp(0.0, 1.0);
            }
            "term" => {
                if value.len() > 128 || value.contains(['\0', '=']) {
                    return false;
                }
                self.term = (!empty).then(|| value.into());
            }
            "click-repeat-interval" => {
                if empty {
                    self.click_repeat_ms = 0;
                    return true;
                }
                let Ok(ms) = value.parse::<u32>() else {
                    return false;
                };
                self.click_repeat_ms = ms;
            }
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_ghostty_s() {
        let options = TerminalOptions::default();
        assert!(!options.title_report);
        assert!(!options.checksum_report);
        assert_eq!(options.checksum_extension, 0);
        assert!((options.cursor_opacity - 1.0).abs() < f32::EPSILON);
        assert!(options.scroll_on_key);
        assert!(!options.scroll_on_output);
        assert!(!options.hide_mouse_typing);
        assert_eq!(options.click_repeat_ms, 0);
    }

    #[test]
    fn checksum_extension_maps_to_xtchecksum_bits() {
        let mut options = TerminalOptions::default();
        assert!(options.set("vt-xt-checksum-extension", "no-negate"));
        assert_eq!(options.checksum_extension, 1);
        assert!(options.set(
            "vt-xt-checksum-extension",
            "no-attributes,no-trim,undrawn,full"
        ));
        assert_eq!(options.checksum_extension, 2 | 4 | 8 | 16);
        assert!(options.set("vt-xt-checksum-extension", ""));
        assert_eq!(options.checksum_extension, 0);
        assert!(options.set("vt-xt-checksum-extension", "false"));
        assert_eq!(options.checksum_extension, 1 | 2 | 4);
    }

    #[test]
    fn other_values() {
        let mut options = TerminalOptions::default();
        assert!(options.set("scroll-to-bottom", "no-keystroke,output"));
        assert!(!options.scroll_on_key);
        assert!(options.scroll_on_output);
        assert!(options.set("cursor-opacity", "2"));
        assert!((options.cursor_opacity - 1.0).abs() < f32::EPSILON);
        assert!(options.set("cursor-opacity", "0.5"));
        assert!((options.cursor_opacity - 0.5).abs() < f32::EPSILON);
        assert!(!options.set("cursor-opacity", "half"));
        assert!(options.set("term", "xterm-256color"));
        assert_eq!(options.term.as_deref(), Some("xterm-256color"));
        assert!(options.set("term", ""));
        assert_eq!(options.term, None);
        assert!(!options.set("term", "a=b"));
        assert!(options.set("click-repeat-interval", "300"));
        assert_eq!(options.click_repeat_ms, 300);
        assert!(!options.set("click-repeat-interval", "-1"));
        assert!(options.set("title-report", "true"));
        assert!(options.title_report);
        assert!(!options.set("title-report", "yes"));
        assert!(options.set("mouse-hide-while-typing", "true"));
        assert!(options.hide_mouse_typing);
    }
}
