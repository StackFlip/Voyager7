//! Geometry of the in-app toast (Ghostty's `app-notifications`), drawn the
//! way Windows draws a tooltip: a box sized from the system tooltip font with
//! the text and then a square close button. The host paints the box with the
//! system's own visual style (uxtheme `TOOLTIP`) or the system tooltip
//! colours; this module lays it out, hit-tests it, rounds its corners on
//! Windows 11 and recovers per-pixel alpha from two paint passes.
//!
//! Coordinates are physical pixels in the toast window. Pixels are
//! premultiplied BGRA, as `UpdateLayeredWindow` takes them.
// Toast pixels are small bounded integers, exact in f32.
#![allow(clippy::cast_precision_loss)]

/// Ghostty's `addToast` timeout.
pub const TIMEOUT_MS: u32 = 3_000;
/// Fade in on show and out on dismiss, unless the system turns animation off.
pub const FADE_MS: u32 = 150;

/// How a message meets the window's one toast slot. There is never a
/// queue: unlike Ghostty GTK (`AdwToastOverlay` queues every toast, with no
/// de-duplication), a burst of copies shows one toast that is gone three
/// seconds after the last copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// No toast is visible: create one.
    New,
    /// A different message is visible: swap the text in place at once.
    Replace,
    /// The same message is visible: only its timer restarts.
    Repeat,
}
impl Arrival {
    /// Measure, place and redraw for the new text.
    #[must_use]
    pub fn relayout(self) -> bool {
        self != Self::Repeat
    }
    /// Tell assistive technology about the text.
    #[must_use]
    pub fn announce(self) -> bool {
        self != Self::Repeat
    }
}

/// Meet `text` with the toast showing `visible`, if any.
#[must_use]
pub fn arrive(visible: Option<&str>, text: &str) -> Arrival {
    match visible {
        None => Arrival::New,
        Some(shown) if shown == text => Arrival::Repeat,
        Some(_) => Arrival::Replace,
    }
}

/// The dismiss timer after a message arrives or the pointer leaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Timer {
    /// A full `TIMEOUT_MS` from now.
    Start,
    /// Stopped while the pointer is over the toast; leaving starts it again
    /// with the full time.
    Pause,
}

/// Every arrival restarts the full timeout, unless the pointer is over the
/// toast, which keeps it paused until the pointer leaves.
#[must_use]
pub fn timer(hovered: bool) -> Timer {
    if hovered { Timer::Pause } else { Timer::Start }
}

/// System measurements in physical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    /// Line height of the tooltip font (`tmHeight`).
    pub line: i32,
    /// Its average character width (`tmAveCharWidth`).
    pub char_width: i32,
    /// The close glyph: the theme's `TTP_CLOSE` part size, else the Marlett
    /// glyph cell.
    pub glyph: (i32, i32),
    /// Corner radius: Windows 11 rounds tooltips (`DWMWCP_ROUNDSMALL`),
    /// earlier versions draw them square (zero).
    pub radius: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// Window size; the box fills it.
    pub size: (i32, i32),
    /// Text rectangle: left, top, right, bottom.
    pub text: [i32; 4],
    /// Close button rectangle, square, right and bottom exclusive.
    pub close: [i32; 4],
    pub radius: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Outside,
    Body,
    Close,
}

/// Lay out `text_width` pixels of text, at most `max_width` wide overall.
#[must_use]
pub fn layout(metrics: &Metrics, text_width: i32, max_width: i32) -> Layout {
    let line = metrics.line.max(8);
    // A tooltip's padding, a little roomier so the close button has a margin.
    let pad_y = (line * 2 + 2) / 5;
    let pad_x = (metrics.char_width.max(4) * 3) / 2;
    let glyph = metrics.glyph.0.max(metrics.glyph.1).max(4);
    let mut button = glyph + 2 * (line / 5).max(2);
    let height = (line + 2 * pad_y).max(button + 4);
    // An even remainder centres the button exactly.
    button += (height - button) % 2;
    let inset = (height - button) / 2;
    let gap = pad_x / 2;
    let chrome = pad_x + gap + button + inset;
    let text = text_width.clamp(0, (max_width - chrome).max(0));
    let close_left = pad_x + text + gap;
    Layout {
        size: (chrome + text, height),
        text: [pad_x, 0, pad_x + text, height],
        close: [close_left, inset, close_left + button, inset + button],
        radius: metrics.radius.clamp(0, height / 2),
    }
}

impl Layout {
    /// What the pointer at a window pixel is over.
    #[must_use]
    pub fn hit(&self, x: i32, y: i32) -> Hit {
        if x < 0 || y < 0 || x >= self.size.0 || y >= self.size.1 || corner(self, x, y) < 128 {
            Hit::Outside
        } else if (self.close[0]..self.close[2]).contains(&x)
            && (self.close[1]..self.close[3]).contains(&y)
        {
            Hit::Close
        } else {
            Hit::Body
        }
    }
}

/// Signed distance from a pixel centre to a rounded corner's arc, negative
/// inside; `None` away from the corners.
fn arc(layout: &Layout, x: i32, y: i32) -> Option<f32> {
    if layout.radius == 0 {
        return None;
    }
    let radius = layout.radius as f32;
    let half = (layout.size.0 as f32 / 2.0, layout.size.1 as f32 / 2.0);
    let dx = (x as f32 + 0.5 - half.0).abs() - (half.0 - radius);
    let dy = (y as f32 + 0.5 - half.1).abs() - (half.1 - radius);
    (dx > 0.0 && dy > 0.0).then(|| libm::sqrtf(dx * dx + dy * dy) - radius)
}

/// A unit interval as a byte.
fn byte(unit: f32) -> u8 {
    // Clamped to 0..=255 before the cast.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let value = libm::roundf(unit.clamp(0.0, 1.0) * 255.0) as u8;
    value
}

/// Coverage of a pixel by the rounded box, 255 inside.
#[must_use]
pub fn corner(layout: &Layout, x: i32, y: i32) -> u8 {
    arc(layout, x, y).map_or(u8::MAX, |distance| byte(0.5 - distance))
}

/// Coverage of the one-pixel border along a rounded corner's arc, 255 on
/// it; zero away from the corners, where the painted border is already
/// square and right.
#[must_use]
pub fn ring(layout: &Layout, x: i32, y: i32) -> u8 {
    arc(layout, x, y).map_or(0, |distance| byte((0.5 - distance).min(distance + 1.5)))
}

/// One premultiplied BGRA pixel from the same drawing over black and over
/// white: what stays the same is opaque, what follows the background is not.
#[must_use]
pub fn matte(on_black: u32, on_white: u32) -> u32 {
    let channel = |word: u32, shift: u32| (word >> shift) & 0xff;
    let alpha = [0, 8, 16]
        .iter()
        .map(|&shift| 255 - channel(on_white, shift).saturating_sub(channel(on_black, shift)))
        .max()
        .unwrap_or(255);
    let colour = [0, 8, 16].iter().fold(0, |word, &shift| {
        word | (channel(on_black, shift).min(alpha) << shift)
    });
    colour | (alpha << 24)
}

/// Window opacity `elapsed` milliseconds into a fade in (`showing`) or out.
#[must_use]
pub fn fade(elapsed: u32, showing: bool) -> u8 {
    let t = elapsed.min(FADE_MS) * 255 / FADE_MS;
    let rising = u8::try_from(t).unwrap_or(u8::MAX);
    if showing { rising } else { u8::MAX - rising }
}
