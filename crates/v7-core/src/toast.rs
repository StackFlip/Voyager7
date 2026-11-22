//! Geometry and shading of the in-app toast, after Ghostty's GTK toast
//! (`AdwToast`, three seconds): a translucent black pill near the bottom of
//! the window with white text and a round close button. The host draws the
//! text coverage with the system font and composes it here; the System style
//! (Classic and High Contrast) uses only the rectangle and the hit tests.
//!
//! Coordinates are physical pixels in the toast window, whose `margin` holds
//! the pill's soft shadow. Pixels are premultiplied BGRA, as
//! `UpdateLayeredWindow` takes them.
// Toast pixels are small bounded integers, exact in f32.
#![allow(clippy::cast_precision_loss)]

/// Ghostty's `addToast` timeout.
pub const TIMEOUT_MS: u32 = 3_000;
/// Fade in on show and out on dismiss, unless the system turns animation off.
pub const FADE_MS: u32 = 150;
/// Opacity of the pill's black background (Ghostty's measures about 70%).
const BACKGROUND: f32 = 0.76;
/// White text and glyph intensity, as Adwaita's toast label.
const INK: f32 = 0.92;
/// Peak opacity of the shadow just outside the pill.
const SHADOW: f32 = 0.25;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    /// Window size, margin included.
    pub size: (i32, i32),
    /// Shadow margin around the pill on every side.
    pub margin: i32,
    /// Pill size.
    pub pill: (i32, i32),
    /// Corner radius: half the height for the pill, zero for a rectangle.
    pub radius: f32,
    /// Text rectangle: left, top, right, bottom.
    pub text: [i32; 4],
    /// Close button centre and radius.
    pub close: (f32, f32),
    pub close_radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Outside,
    Body,
    Close,
}

/// Lay out a toast `height` pixels tall around `text_width` pixels of text,
/// at most `max_width` wide; `rounded` selects the shadowed pill.
/// # Panics
/// Never: every span is clamped to be non-negative.
#[must_use]
pub fn layout(height: i32, text_width: i32, max_width: i32, rounded: bool) -> Layout {
    let h = height.max(16);
    let margin = if rounded { (h / 8).max(2) } else { 0 };
    let left = h / 3;
    let close_radius = h as f32 * 0.30;
    let close_inset = h as f32 * 0.42;
    // Text end to the close circle, then the circle and its inset.
    let gap = h / 4;
    // Bounded by the height, a small pixel count.
    #[allow(clippy::cast_possible_truncation)]
    let tail = gap + libm::ceilf(close_inset + close_radius) as i32;
    let chrome = left + tail;
    let available = (max_width - 2 * margin - chrome).max(0);
    let text = text_width.clamp(0, available);
    let width = (chrome + text).max(h);
    assert!(text >= 0);
    assert!(width >= h);
    Layout {
        size: (width + 2 * margin, h + 2 * margin),
        margin,
        pill: (width, h),
        radius: if rounded { h as f32 / 2.0 } else { 0.0 },
        text: [margin + left, margin, margin + left + text, margin + h],
        close: (
            (margin + width) as f32 - close_inset,
            margin as f32 + h as f32 / 2.0,
        ),
        close_radius,
    }
}

impl Layout {
    /// Signed distance from a pixel centre to the pill edge, negative inside.
    fn distance(&self, x: i32, y: i32) -> f32 {
        let margin = self.margin as f32;
        let px = x as f32 + 0.5 - margin;
        let py = y as f32 + 0.5 - margin;
        let (w, h) = (self.pill.0 as f32, self.pill.1 as f32);
        let qx = (px - w / 2.0).abs() - (w / 2.0 - self.radius);
        let qy = (py - h / 2.0).abs() - (h / 2.0 - self.radius);
        let (ox, oy) = (qx.max(0.0), qy.max(0.0));
        libm::sqrtf(ox * ox + oy * oy) + qx.max(qy).min(0.0) - self.radius
    }
    fn close_distance(&self, x: i32, y: i32) -> f32 {
        let dx = x as f32 + 0.5 - self.close.0;
        let dy = y as f32 + 0.5 - self.close.1;
        libm::sqrtf(dx * dx + dy * dy)
    }
    /// What the pointer at a window pixel is over.
    #[must_use]
    pub fn hit(&self, x: i32, y: i32) -> Hit {
        if self.distance(x, y) > 0.0 {
            Hit::Outside
        } else if self.close_distance(x, y) <= self.close_radius {
            Hit::Close
        } else {
            Hit::Body
        }
    }
}

fn over(under: (f32, f32), ink: f32, coverage: f32) -> (f32, f32) {
    (
        ink * coverage + under.0 * (1.0 - coverage),
        coverage + under.1 * (1.0 - coverage),
    )
}

fn segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (px, py, sx, sy) = (p.0 - a.0, p.1 - a.1, b.0 - a.0, b.1 - a.1);
    let along = ((px * sx + py * sy) / (sx * sx + sy * sy).max(1e-6)).clamp(0.0, 1.0);
    let (dx, dy) = (px - sx * along, py - sy * along);
    libm::sqrtf(dx * dx + dy * dy)
}

/// One premultiplied BGRA pixel of the pill: `text` is the text coverage
/// the host drew there (white on black), `hover` lights the close circle.
/// # Panics
/// Never: grey never exceeds alpha in premultiplied composition.
#[must_use]
pub fn shade(layout: &Layout, x: i32, y: i32, text: u8, hover: bool) -> [u8; 4] {
    let edge = layout.distance(x, y);
    let inside = (0.5 - edge).clamp(0.0, 1.0);
    // Premultiplied grey level and alpha over the black background.
    let mut pixel = (0.0, BACKGROUND);
    // A faint inner rim keeps the edge visible over black terminals.
    let rim = (1.0 - (edge + 1.0).abs()).clamp(0.0, 1.0) * 0.10;
    pixel = over(pixel, 1.0, rim);
    let circle = (layout.close_radius + 0.5 - layout.close_distance(x, y)).clamp(0.0, 1.0);
    if hover {
        pixel = over(pixel, 1.0, circle * 0.18);
    }
    let height = layout.pill.1 as f32;
    let (half, stroke) = (height * 0.11, (height / 24.0).max(1.3));
    let (cx, cy) = layout.close;
    let centre = (x as f32 + 0.5, y as f32 + 0.5);
    let cross = segment(centre, (cx - half, cy - half), (cx + half, cy + half)).min(segment(
        centre,
        (cx - half, cy + half),
        (cx + half, cy - half),
    ));
    let glyph = (stroke / 2.0 + 0.5 - cross).clamp(0.0, 1.0) * if hover { 1.0 } else { 0.8 };
    pixel = over(pixel, INK, glyph);
    pixel = over(pixel, INK, f32::from(text) / 255.0);
    let (mut ink, mut alpha) = (pixel.0 * inside, pixel.1 * inside);
    if layout.margin > 0 && edge > 0.0 {
        let falloff = (1.0 - edge / layout.margin as f32).clamp(0.0, 1.0);
        let shadow = SHADOW * falloff * falloff;
        alpha += shadow * (1.0 - alpha);
        ink = ink.min(alpha);
    }
    assert!(ink <= alpha + f32::EPSILON);
    // Rounded unit intervals.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let byte = |v: f32| libm::roundf(v.clamp(0.0, 1.0) * 255.0) as u8;
    let (ink, alpha) = (byte(ink), byte(alpha));
    [ink.min(alpha), ink.min(alpha), ink.min(alpha), alpha]
}

/// Window opacity `elapsed` milliseconds into a fade in (`showing`) or out.
#[must_use]
pub fn fade(elapsed: u32, showing: bool) -> u8 {
    let t = elapsed.min(FADE_MS) * 255 / FADE_MS;
    let rising = u8::try_from(t).unwrap_or(u8::MAX);
    if showing { rising } else { u8::MAX - rising }
}
