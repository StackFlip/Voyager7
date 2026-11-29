//! Shell profiles in the tab strip (ADR 0013): the ▾ new-tab dropdown beside
//! "+", each tab's profile icon and its tab colour. Icons are painted pixel
//! by pixel from straight-alpha RGBA, like the shield, so they never touch
//! the glyph atlas.
use crate::{Hit, Widget, intersect};
use alloc::{rc::Rc, vec::Vec};
use v7_core::tab_strip::{Rect, pixels};
use v7_gpu_d3d11::Instance;

/// A profile icon at its drawn size: `size` x `size` straight-alpha RGBA.
#[derive(Debug, PartialEq, Eq)]
pub struct IconPixels {
    pub size: u32,
    pub rgba: Vec<u8>,
}
/// What a tab shows of its profile.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TabProfile {
    pub icon: Option<Rc<IconPixels>>,
    pub color: Option<[u8; 3]>,
}

impl Widget {
    /// Show the ▾ dropdown, and each tab's profile (by tab index, as the
    /// model). Returns whether anything changed; the next `update` lays the
    /// titles out again when the icons did.
    pub fn set_profiles(&mut self, dropdown: bool, profiles: &[TabProfile]) -> bool {
        if self.dropdown == dropdown && self.profiles.as_slice() == profiles {
            return false;
        }
        let icons = |list: &[TabProfile]| list.iter().map(|p| p.icon.is_some()).collect::<Vec<_>>();
        self.retext |= icons(&self.profiles) != icons(profiles) || self.dropdown != dropdown;
        self.dropdown = dropdown;
        self.profiles.clear();
        self.profiles.extend_from_slice(profiles);
        self.dirty = true;
        true
    }
    /// The ▾ slot's width: none without profiles.
    #[must_use]
    pub fn dropdown_width(&self) -> f32 {
        dropdown_width(self.dropdown, self.layout.unit)
    }
    /// The ▾ slot, right of "+".
    #[must_use]
    pub fn dropdown_bounds(&self) -> Rect {
        let plus = self.new_tab_bounds();
        Rect::new(plus.right(), plus.y, self.dropdown_width(), plus.height)
    }
    /// Where the dropdown opens: below ▾, at its left edge (row pixels).
    #[must_use]
    pub fn dropdown_anchor(&self) -> Option<(f32, f32)> {
        let slot = self.dropdown_bounds();
        (slot.width > 0.0).then_some((slot.x, slot.y + slot.height))
    }
    /// The space a tab's icon takes before its title.
    pub(crate) fn icon_space(&self, i: usize) -> f32 {
        self.profiles
            .get(i)
            .and_then(|p| p.icon.as_ref())
            .map_or(0.0, |icon| {
                icon.size as f32 + pixels(self.layout.unit / 3.0)
            })
    }
    /// Tab `i`'s icon, left in `rect` and centred on `middle`, then its
    /// colour as a stripe along the top of `rect`.
    pub(crate) fn draw_profile(&mut self, i: usize, rect: Rect, middle: f32, clip: Rect) {
        let Some(profile) = self.profiles.get(i).cloned() else {
            return;
        };
        let unit = self.layout.unit;
        if let Some(color) = profile.color {
            let inset = pixels(unit * 0.75);
            let stripe = Rect::new(
                rect.x + inset,
                rect.y,
                (rect.width - 2.0 * inset).max(0.0),
                pixels(unit / 6.0).max(2.0),
            );
            solid(&mut self.instances, clip, stripe, color);
        }
        if let Some(icon) = &profile.icon {
            let size = icon.size as f32;
            let x = libm::floorf(rect.x + unit * 0.5);
            let y = libm::floorf(middle - size * 0.5);
            paint_icon(&mut self.instances, clip, (x, y), icon);
        }
    }
    /// The ▾ beside "+", with the "+" plate's hover and pressed states.
    pub(crate) fn draw_dropdown(&mut self, foreground: [u8; 3], hover: [u8; 3], pressed: [u8; 3]) {
        let slot = self.dropdown_bounds();
        if slot.width <= 0.0 {
            return;
        }
        let clip = self.layout.row;
        let unit = self.layout.unit;
        let tab = self.layout.tab(0, 0.0);
        let middle = libm::floorf(tab.y + tab.height * 0.5);
        if self.hover == Hit::Profiles {
            let height = pixels(unit * 2.0);
            let plate = Rect::new(slot.x, middle - height * 0.5, slot.width, height);
            let color = if self.down { pressed } else { hover };
            crate::rounded_close(&mut self.instances, clip, plate, unit * 7.0 / 12.0, color);
        }
        chevron(
            &mut self.instances,
            clip,
            (slot.x + slot.width * 0.5, middle),
            unit,
            foreground,
        );
    }
}

/// The ▾ slot's width for `unit`: two thirds of "+"'s.
pub(crate) fn dropdown_width(dropdown: bool, unit: f32) -> f32 {
    if dropdown { pixels(unit * 1.6) } else { 0.0 }
}
/// A small downward chevron centred on `centre`, one pixel per row.
pub(crate) fn chevron(
    out: &mut Vec<Instance>,
    clip: Rect,
    centre: (f32, f32),
    unit: f32,
    color: [u8; 3],
) {
    let half = libm::floorf(unit / 3.0).max(2.0);
    let rows = libm::floorf(half * 0.5).max(1.0) as u32 + 1;
    let x = libm::floorf(centre.0);
    let top = libm::floorf(centre.1 - rows as f32 * 0.5);
    for n in 0..rows {
        let n = n as f32;
        let width = (half - n) * 2.0 + 1.0;
        let row = Rect::new(x - (half - n), top + n, width.max(1.0), 1.0);
        solid(out, clip, row, color);
    }
}
fn solid(out: &mut Vec<Instance>, clip: Rect, rect: Rect, color: [u8; 3]) {
    let r = intersect(clip, rect);
    if r.width <= 0.0 || r.height <= 0.0 {
        return;
    }
    out.push(Instance {
        rect: [r.x, r.y, r.right(), r.y + r.height],
        uv: [0.5 / 2048.0; 4],
        color: [
            f32::from(color[0]) / 255.0,
            f32::from(color[1]) / 255.0,
            f32::from(color[2]) / 255.0,
            1.0,
        ],
    });
}
/// An icon at `at`, one premultiplied quad per run of equal pixels.
fn paint_icon(out: &mut Vec<Instance>, clip: Rect, at: (f32, f32), icon: &IconPixels) {
    let size = icon.size as usize;
    for y in 0..size {
        let row = icon
            .rgba
            .get(y * size * 4..(y + 1) * size * 4)
            .unwrap_or(&[]);
        let mut x = 0;
        while x < size {
            let pixel = |x: usize| -> [u8; 4] {
                row.get(x * 4..x * 4 + 4)
                    .and_then(|p| p.try_into().ok())
                    .unwrap_or([0; 4])
            };
            let value = pixel(x);
            let mut end = x + 1;
            while end < size && pixel(end) == value {
                end += 1;
            }
            if value[3] > 0 {
                let alpha = f32::from(value[3]) / 255.0;
                let span = Rect::new(at.0 + x as f32, at.1 + y as f32, (end - x) as f32, 1.0);
                let r = intersect(clip, span);
                if r.width > 0.0 && r.height > 0.0 {
                    out.push(Instance {
                        rect: [r.x, r.y, r.right(), r.y + r.height],
                        uv: [0.5 / 2048.0; 4],
                        color: [
                            f32::from(value[0]) / 255.0 * alpha,
                            f32::from(value[1]) / 255.0 * alpha,
                            f32::from(value[2]) / 255.0 * alpha,
                            alpha,
                        ],
                    });
                }
            }
            x = end;
        }
    }
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // Pixel-snapped geometry compares exactly.
mod tests {
    use super::*;
    use crate::Theme;

    fn widget() -> Widget {
        Widget::new(Theme {
            background: [0; 3],
            foreground: [255; 3],
            active_foreground: [255; 3],
            hover_foreground: [255; 3],
            active: [20; 3],
            hover: [40; 3],
        })
    }

    #[test]
    fn the_dropdown_sits_right_of_plus_and_is_hit() {
        let mut w = widget();
        assert_eq!(w.dropdown_width(), 0.0);
        assert!(w.set_profiles(true, &[]));
        assert!(!w.set_profiles(true, &[]));
        let slot = w.dropdown_bounds();
        assert_eq!(slot.x, w.new_tab_bounds().right());
        assert!(slot.width > 0.0);
        assert!(w.dropdown_anchor().is_some());
    }

    #[test]
    fn icons_paint_only_covered_pixels_in_runs() {
        let mut out = Vec::new();
        let mut rgba = alloc::vec![0_u8; 4 * 4 * 4];
        // Row 1: two equal opaque red pixels make one quad.
        for x in 1..3 {
            rgba[(4 + x) * 4..(4 + x) * 4 + 4].copy_from_slice(&[255, 0, 0, 255]);
        }
        let icon = IconPixels { size: 4, rgba };
        let clip = Rect::new(0.0, 0.0, 100.0, 100.0);
        paint_icon(&mut out, clip, (10.0, 20.0), &icon);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].rect, [11.0, 21.0, 13.0, 22.0]);
        assert_eq!(out[0].color, [1.0, 0.0, 0.0, 1.0]);
    }
}
