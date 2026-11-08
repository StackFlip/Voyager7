//! Rounded card behind a rectangular popup (the Command Palette on Windows 7
//! to 10), in physical pixels. The popup keeps its native, focusable child
//! controls and stays rectangular; a layered window behind it draws the
//! anti-aliased corners, the 1 px border and an optional soft shadow. The card
//! extends `inset` pixels beyond the popup on every side, so the popup's own
//! corner pixels always fall inside the card's flat interior.
// Bounded pixel geometry and colour channels.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss
)]

/// Corner radius in logical pixels: the radius Windows 11's DWM uses.
pub const RADIUS: f32 = 8.0;
/// Soft shadow, in logical pixels: extent beyond the card and downward offset.
pub const SHADOW_BLUR: f32 = 8.0;
pub const SHADOW_OFFSET: f32 = 2.0;
/// Peak shadow opacity, at the card's edge.
pub const SHADOW_ALPHA: f32 = 0.16;
/// Largest frame bitmap edge; a larger popup keeps its square native frame.
pub const MAX_EDGE: i32 = 4096;

/// Screen or bitmap rectangle; right and bottom are exclusive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl Rect {
    #[must_use]
    pub fn width(self) -> i32 {
        self.right - self.left
    }
    #[must_use]
    pub fn height(self) -> i32 {
        self.bottom - self.top
    }
    #[must_use]
    fn grow(self, by: i32) -> Self {
        Self {
            left: self.left - by,
            top: self.top - by,
            right: self.right + by,
            bottom: self.bottom + by,
        }
    }
}

/// Card shape at one display scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    /// Corner radius in physical pixels.
    pub radius: f32,
    /// Card edge to popup edge, in whole pixels.
    pub inset: i32,
    /// Shadow room around the card; 0 without a shadow.
    pub margin: i32,
    blur: f32,
    offset: f32,
}
impl Card {
    /// `scale` is physical pixels per logical pixel (DPI / 96).
    /// # Panics
    /// When `scale` is outside 0.5..=8.0 (a display-scale programmer error).
    #[must_use]
    pub fn new(scale: f32, shadow: bool) -> Self {
        assert!(scale >= 0.5);
        assert!(scale <= 8.0);
        let radius = RADIUS * scale;
        // The popup's corner pixel centre (inset + 0.5, inset + 0.5) must lie at
        // least 1.5 px inside the rounded outline: past the 1 px border and its
        // half-pixel anti-aliasing, so it is flat surface.
        let inset = libm::ceilf(radius - 0.5 - (radius - 1.5) / core::f32::consts::SQRT_2) as i32;
        let (blur, offset) = (SHADOW_BLUR * scale, SHADOW_OFFSET * scale);
        let margin = if shadow {
            libm::ceilf(blur + offset) as i32
        } else {
            0
        };
        assert!(inset >= 1);
        assert!((inset as f32) < radius);
        Self {
            radius,
            inset,
            margin,
            blur,
            offset,
        }
    }
    /// The layered window's rectangle for a popup at `popup`; `None` when the
    /// bitmap would exceed `MAX_EDGE`.
    #[must_use]
    pub fn frame(self, popup: Rect) -> Option<Rect> {
        let frame = popup.grow(self.inset + self.margin);
        (popup.width() > 0
            && popup.height() > 0
            && frame.width() <= MAX_EDGE
            && frame.height() <= MAX_EDGE)
            .then_some(frame)
    }
    /// One premultiplied BGRA pixel of a `width` x `height` frame bitmap: the
    /// opaque card in `surface` with a `border` outline over a black shadow.
    #[must_use]
    pub fn pixel(
        self,
        (column, row): (i32, i32),
        (width, height): (i32, i32),
        surface: [u8; 3],
        border: [u8; 3],
    ) -> [u8; 4] {
        let edge = self.margin as f32;
        let size = (width as f32 - 2.0 * edge, height as f32 - 2.0 * edge);
        // Pixel centre relative to the card's top-left corner.
        let (across, down) = (column as f32 + 0.5 - edge, row as f32 + 0.5 - edge);
        let distance = rounded_distance(across, down, size, self.radius);
        let card = (0.5 - distance).clamp(0.0, 1.0);
        let inner = (0.5 - distance - 1.0).clamp(0.0, 1.0);
        let shadow = if self.margin > 0 {
            let away = rounded_distance(across, down - self.offset, size, self.radius).max(0.0);
            let t = (1.0 - away / self.blur).clamp(0.0, 1.0);
            SHADOW_ALPHA * t * t
        } else {
            0.0
        };
        // Within the card, the border share falls from 1 at the outline to 0 one
        // pixel inside it.
        let mix = if card > 0.0 { inner / card } else { 1.0 };
        let alpha = card + shadow * (1.0 - card);
        let mut out = [0_u8; 4];
        for (slot, channel) in [2_usize, 1, 0].into_iter().enumerate() {
            let from = f32::from(border.get(channel).copied().unwrap_or(0));
            let to = f32::from(surface.get(channel).copied().unwrap_or(0));
            let color = from + (to - from) * mix;
            if let Some(out) = out.get_mut(slot) {
                *out = (color * card + 0.5) as u8;
            }
        }
        if let Some(out) = out.get_mut(3) {
            *out = (alpha * 255.0 + 0.5) as u8;
        }
        out
    }
}

/// Signed distance from a point to the rounded rectangle `[0, width] x [0, height]`.
fn rounded_distance(across: f32, down: f32, (width, height): (f32, f32), radius: f32) -> f32 {
    let horizontal = (across - width / 2.0).abs() - (width / 2.0 - radius);
    let vertical = (down - height / 2.0).abs() - (height / 2.0 - radius);
    let (outside_x, outside_y) = (horizontal.max(0.0), vertical.max(0.0));
    libm::sqrtf(outside_x * outside_x + outside_y * outside_y) + horizontal.max(vertical).min(0.0)
        - radius
}

#[cfg(test)]
mod tests {
    use super::*;
    const SURFACE: [u8; 3] = [250, 250, 250];
    const BORDER: [u8; 3] = [151, 151, 151];
    const OPAQUE_SURFACE: [u8; 4] = [250, 250, 250, 255];

    fn popup() -> Rect {
        Rect {
            left: 100,
            top: 50,
            right: 660,
            bottom: 170,
        }
    }

    #[test]
    fn inset_grows_with_scale() {
        let insets: [i32; 5] =
            [1.0_f32, 1.25, 1.5, 2.0, 3.0].map(|scale| Card::new(scale, false).inset);
        assert_eq!(insets, [3, 4, 5, 6, 8]);
        assert_eq!(Card::new(1.0, false).margin, 0);
        assert_eq!(Card::new(1.0, true).margin, 10);
    }

    #[test]
    fn popup_corners_sit_on_flat_surface() {
        for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0] {
            for shadow in [false, true] {
                let card = Card::new(scale, shadow);
                let frame = card.frame(popup()).unwrap();
                let size = (frame.width(), frame.height());
                let first = card.inset + card.margin;
                let (right, bottom) = (size.0 - first - 1, size.1 - first - 1);
                for corner in [
                    (first, first),
                    (right, first),
                    (first, bottom),
                    (right, bottom),
                ] {
                    assert_eq!(card.pixel(corner, size, SURFACE, BORDER), OPAQUE_SURFACE);
                }
            }
        }
    }

    #[test]
    fn edges_corners_and_shadow() {
        let flat = Card::new(1.0, false);
        let frame = flat.frame(popup()).unwrap();
        let size = (frame.width(), frame.height());
        assert_eq!(size, (566, 126));
        // Outside the rounded corner: fully transparent without a shadow.
        assert_eq!(flat.pixel((0, 0), size, SURFACE, BORDER), [0; 4]);
        // The middle of the top edge is the opaque border.
        assert_eq!(
            flat.pixel((283, 0), size, SURFACE, BORDER),
            [151, 151, 151, 255]
        );
        // One pixel in is the surface.
        assert_eq!(flat.pixel((283, 1), size, SURFACE, BORDER), OPAQUE_SURFACE);
        // The corner is anti-aliased: partly covered pixels on the diagonal.
        let diagonal = flat.pixel((2, 2), size, SURFACE, BORDER)[3];
        assert!(diagonal > 0 && diagonal < 255);

        let soft = Card::new(1.0, true);
        let frame = soft.frame(popup()).unwrap();
        let size = (frame.width(), frame.height());
        let below: [u8; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9]
            .map(|step| soft.pixel((size.0 / 2, size.1 - 10 + step), size, SURFACE, BORDER)[3]);
        assert!(below[0] > 30);
        assert!(below.windows(2).all(|pair| pair[0] >= pair[1]));
        assert_eq!(below[9], 0);
        // Shadow pixels are black: premultiplied colour stays zero.
        assert_eq!(
            &soft.pixel((size.0 / 2, size.1 - 9), size, SURFACE, BORDER)[..3],
            &[0; 3]
        );
    }

    #[test]
    fn oversized_or_empty_popups_have_no_frame() {
        let card = Card::new(1.0, true);
        let wide = Rect {
            right: 100 + MAX_EDGE,
            ..popup()
        };
        assert_eq!(card.frame(wide), None);
        let empty = Rect {
            bottom: 50,
            ..popup()
        };
        assert_eq!(card.frame(empty), None);
    }
}
