//! Per-surface font size, kept as Ghostty's `Surface` keeps it: the current
//! size in points and whether a font-size action adjusted it. In Voyager7 a
//! tab is the surface. New tabs and windows copy the focused surface's size
//! when `window-inherit-font-size` is true (Ghostty's default).
use crate::bindings::{Action, FONT_SIZE_MAX, FONT_SIZE_MIN};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontSize {
    pub points: f32,
    /// Set by increase/decrease/set, cleared by reset. A configuration reload
    /// keeps an adjusted size and moves an unadjusted one to the new `font-size`.
    pub adjusted: bool,
    /// Where `reset_font_size` returns: the configured size, or for a surface
    /// that inherited its size, the inherited size. Ghostty's GTK app creates
    /// an inheriting surface with `font-size` overridden to the parent's size,
    /// so its `original_font_size` is the inherited one.
    pub original: f32,
}
impl FontSize {
    #[must_use]
    pub fn configured(points: f32) -> Self {
        let points = clamp(points);
        Self {
            points,
            adjusted: false,
            original: points,
        }
    }
    /// The size a new tab or window starts with: the focused surface's when
    /// inheriting, else the configured size.
    #[must_use]
    pub fn inherit(parent: Option<Self>, inherit: bool, configured: f32) -> Self {
        match parent {
            Some(parent) if inherit => Self::configured(parent.points),
            _ => Self::configured(configured),
        }
    }
    /// Apply a font-size action. Returns whether the size in points changed;
    /// other actions do nothing.
    pub fn apply(&mut self, action: Action) -> bool {
        let before = self.points;
        match action {
            Action::IncreaseFontSize(step) => {
                self.points = clamp(self.points + points(step));
                self.adjusted = true;
            }
            Action::DecreaseFontSize(step) => {
                self.points = clamp(self.points - points(step));
                self.adjusted = true;
            }
            Action::SetFontSize(size) => {
                self.points = clamp(points(size));
                self.adjusted = true;
            }
            // Ghostty resets to the surface's `original_font_size`.
            Action::ResetFontSize => *self = Self::configured(self.original),
            _ => return false,
        }
        (self.points - before).abs() > f32::EPSILON
    }
    /// A configuration reload. Returns whether the size in points changed.
    /// As in Ghostty, a reload also makes the new `font-size` the reset target.
    pub fn reload(&mut self, configured: f32) -> bool {
        self.original = clamp(configured);
        if self.adjusted {
            return false;
        }
        let before = self.points;
        self.points = self.original;
        (self.points - before).abs() > f32::EPSILON
    }
}
#[allow(clippy::cast_precision_loss)] // Hundredths of at most 25,500 points.
fn points(hundredths: u32) -> f32 {
    hundredths as f32 / 100.0
}
fn clamp(points: f32) -> f32 {
    if points.is_finite() {
        points.clamp(FONT_SIZE_MIN, FONT_SIZE_MAX)
    } else {
        FONT_SIZE_MIN
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steps_clamp_and_mark_adjusted() {
        let mut size = FontSize::configured(12.0);
        assert!(size.apply(Action::IncreaseFontSize(100)));
        assert!((size.points - 13.0).abs() < 1e-6);
        assert!(size.adjusted);
        assert!(size.apply(Action::DecreaseFontSize(250)));
        assert!((size.points - 10.5).abs() < 1e-6);
        assert!(size.apply(Action::SetFontSize(1450)));
        assert!((size.points - 14.5).abs() < 1e-6);
        // Bounds: what a configuration accepts (1..=128 points).
        assert!(size.apply(Action::IncreaseFontSize(25_500)));
        assert!((size.points - 128.0).abs() < 1e-6);
        assert!(!size.apply(Action::IncreaseFontSize(100)));
        assert!(size.apply(Action::SetFontSize(0)));
        assert!((size.points - 1.0).abs() < 1e-6);
        assert!(!size.apply(Action::DecreaseFontSize(100)));
        // A zero step (Ghostty clamps negative steps to zero) changes nothing.
        assert!(!size.apply(Action::IncreaseFontSize(0)));
        assert!(!size.apply(Action::Copy));
    }
    #[test]
    fn reset_returns_to_the_configured_size() {
        let mut size = FontSize::configured(11.0);
        size.apply(Action::IncreaseFontSize(300));
        assert!(size.apply(Action::ResetFontSize));
        assert_eq!(size, FontSize::configured(11.0));
        assert!(!size.apply(Action::ResetFontSize));
    }
    #[test]
    fn reload_keeps_an_adjusted_size_only() {
        let mut plain = FontSize::configured(12.0);
        assert!(plain.reload(15.0));
        assert!((plain.points - 15.0).abs() < 1e-6);
        let mut zoomed = FontSize::configured(12.0);
        zoomed.apply(Action::IncreaseFontSize(200));
        assert!(!zoomed.reload(15.0));
        assert!((zoomed.points - 14.0).abs() < 1e-6);
        // After a reset the surface follows the configuration again.
        zoomed.apply(Action::ResetFontSize);
        assert!(zoomed.reload(9.0));
        assert!((zoomed.points - 9.0).abs() < 1e-6);
    }
    #[test]
    fn new_surfaces_inherit_only_when_configured() {
        let mut parent = FontSize::configured(12.0);
        parent.apply(Action::IncreaseFontSize(400));
        let child = FontSize::inherit(Some(parent), true, 12.0);
        assert_eq!(child, FontSize::configured(16.0));
        // Reset in an inherited tab returns to the inherited size (Ghostty's
        // behaviour), not to `font-size`.
        let mut zoomed_child = child;
        zoomed_child.apply(Action::IncreaseFontSize(100));
        assert!(zoomed_child.apply(Action::ResetFontSize));
        assert!((zoomed_child.points - 16.0).abs() < 1e-6);
        assert!(!zoomed_child.adjusted);
        assert_eq!(
            FontSize::inherit(Some(parent), false, 12.0),
            FontSize::configured(12.0)
        );
        assert_eq!(
            FontSize::inherit(None, true, 10.0),
            FontSize::configured(10.0)
        );
    }
}
