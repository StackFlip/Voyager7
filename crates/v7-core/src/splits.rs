//! Split settings, with pinned Ghostty's names, values and defaults
//! (`Config.zig`): unfocused-split dimming, the divider colour, focus
//! following the mouse, working-directory inheritance and zoom preservation,
//! and the resize overlay a surface shows when its size changes
//! ([`crate::resize_overlay`]).
extern crate alloc;
use crate::colors::{Rgb, rgb};
use crate::resize_overlay::ResizeOverlay;
use alloc::{format, string::String, vec::Vec};

/// Every key this module implements.
pub const KEYS: [&str; 9] = [
    "unfocused-split-opacity",
    "unfocused-split-fill",
    "split-divider-color",
    "focus-follows-mouse",
    "split-inherit-working-directory",
    "split-preserve-zoom",
    "resize-overlay",
    "resize-overlay-position",
    "resize-overlay-duration",
];
/// Ghostty's default and its finalize clamp for `unfocused-split-opacity`.
const OPACITY_DEFAULT: f32 = 0.7;
const OPACITY_MIN: f32 = 0.15;

#[allow(clippy::struct_excessive_bools)] // Independent user switches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Splits {
    /// `unfocused-split-opacity`, already clamped to 0.15..=1.
    pub opacity: f32,
    /// `unfocused-split-fill`; None draws the background colour.
    pub fill: Option<Rgb>,
    /// `split-divider-color`; None derives it from the background.
    pub divider: Option<Rgb>,
    /// `focus-follows-mouse`.
    pub follow_mouse: bool,
    /// `split-inherit-working-directory`.
    pub inherit_directory: bool,
    /// `split-preserve-zoom = navigation`.
    pub preserve_zoom_navigation: bool,
    /// `resize-overlay`, `resize-overlay-position`, `resize-overlay-duration`.
    pub overlay: ResizeOverlay,
}
impl Default for Splits {
    fn default() -> Self {
        Self {
            opacity: OPACITY_DEFAULT,
            fill: None,
            divider: None,
            follow_mouse: false,
            inherit_directory: true,
            preserve_zoom_navigation: false,
            overlay: ResizeOverlay::default(),
        }
    }
}
fn boolean(value: &str, empty: bool) -> Option<bool> {
    match value {
        "" => Some(empty),
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}
impl Splits {
    /// Apply one key; false for an unknown key or an invalid value, which
    /// keeps the previous value. An empty value restores the default.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        let defaults = Self::default();
        match key {
            "unfocused-split-opacity" => {
                let parsed = if value.is_empty() {
                    OPACITY_DEFAULT
                } else {
                    match crate::number::float32(value) {
                        Some(v) if v.is_finite() => v,
                        _ => return false,
                    }
                };
                self.opacity = parsed.clamp(OPACITY_MIN, 1.0);
            }
            "unfocused-split-fill" | "split-divider-color" => {
                let color = if value.is_empty() {
                    None
                } else {
                    let Some(color) = rgb(value) else {
                        return false;
                    };
                    Some(color)
                };
                if key == "split-divider-color" {
                    self.divider = color;
                } else {
                    self.fill = color;
                }
            }
            "focus-follows-mouse" => match boolean(value, defaults.follow_mouse) {
                Some(enabled) => self.follow_mouse = enabled,
                None => return false,
            },
            "split-inherit-working-directory" => match boolean(value, defaults.inherit_directory) {
                Some(enabled) => self.inherit_directory = enabled,
                None => return false,
            },
            "split-preserve-zoom" => return self.preserve_zoom(value),
            _ => return self.overlay.set(key, value),
        }
        true
    }
    /// Ghostty's packed-struct syntax: `true`/`false` for all fields, else a
    /// comma list of names, each optionally prefixed with `no-`.
    fn preserve_zoom(&mut self, value: &str) -> bool {
        if let Some(all) = boolean(value, false) {
            self.preserve_zoom_navigation = all;
            return true;
        }
        let mut navigation = false;
        for part in value.split(',') {
            let part = part.trim_matches([' ', '\t']);
            let (name, enabled) = part
                .strip_prefix("no-")
                .map_or((part, true), |name| (name, false));
            if name != "navigation" {
                return false;
            }
            navigation = enabled;
        }
        self.preserve_zoom_navigation = navigation;
        true
    }
    /// The effective values, as `+show-config` prints them.
    #[must_use]
    pub fn entries(&self) -> Vec<(String, String)> {
        let color = |c: Option<Rgb>| {
            c.map_or_else(String::new, |[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"))
        };
        let preserve = if self.preserve_zoom_navigation {
            "navigation"
        } else {
            "no-navigation"
        };
        [
            ("unfocused-split-opacity", format!("{}", self.opacity)),
            ("unfocused-split-fill", color(self.fill)),
            ("split-divider-color", color(self.divider)),
            ("focus-follows-mouse", format!("{}", self.follow_mouse)),
            (
                "split-inherit-working-directory",
                format!("{}", self.inherit_directory),
            ),
            ("split-preserve-zoom", preserve.into()),
        ]
        .into_iter()
        .chain(self.overlay.entries())
        .map(|(k, v)| (k.into(), v))
        .collect()
    }
    /// The rectangle over an unfocused split: its colour and its alpha
    /// (`1 - unfocused-split-opacity`, as Ghostty's GTK style sheet).
    #[must_use]
    pub fn dim(&self, background: Rgb) -> (Rgb, f32) {
        (self.fill.unwrap_or(background), 1.0 - self.opacity)
    }
    /// `split-divider-color`, else a fifth of the way from the background
    /// to the foreground: a clear hairline, lighter than a dark background
    /// and darker than a light one. Ghostty's GTK divider is the window
    /// chrome's colour (libadwaita's, never the terminal's), which Windows
    /// lacks; its macOS rule (the background darkened) all but vanishes on
    /// a dark background.
    #[must_use]
    pub fn divider_color(&self, background: Rgb, foreground: Rgb) -> Rgb {
        if let Some(color) = self.divider {
            return color;
        }
        let mut mixed = background;
        for (channel, toward) in mixed.iter_mut().zip(foreground) {
            let (from, to) = (i32::from(*channel), i32::from(toward));
            // Rounded to nearest; stays within 0..=255.
            *channel =
                u8::try_from(from + ((to - from) * 2 + 5).div_euclid(10)).unwrap_or(*channel);
        }
        mixed
    }
}
