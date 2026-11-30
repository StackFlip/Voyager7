//! Ghostty's quick terminal keys, its size and place on a screen, and its
//! slide (ADR 0021). Platform-free; Windows' monitors and timers live in
//! `v7_platform_windows::quick`.

/// Every quick terminal key, Ghostty's names. The last four have no effect
/// on Windows but are validated with Ghostty's values.
pub const KEYS: [&str; 9] = [
    "quick-terminal-position",
    "quick-terminal-size",
    "quick-terminal-screen",
    "quick-terminal-animation-duration",
    "quick-terminal-autohide",
    "quick-terminal-keyboard-interactivity",
    "quick-terminal-space-behavior",
    "gtk-quick-terminal-layer",
    "gtk-quick-terminal-namespace",
];
/// The longest slide: a mistyped `20` (seconds) must not hold the window
/// off screen for long.
pub const DURATION_MAX_MS: u32 = 5000;
/// Ghostty's `quick-terminal-animation-duration` default, 0.2 s.
pub const DURATION_DEFAULT_MS: u32 = 200;

/// `quick-terminal-position`: the edge it slides from.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Position {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
    Center,
}
/// `quick-terminal-screen`: which monitor it shows on.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Screen {
    /// The primary monitor.
    #[default]
    Main,
    /// The monitor under the pointer.
    Mouse,
    /// `macos-menu-bar`: the primary monitor on Windows.
    MenuBar,
}
/// `quick-terminal-keyboard-interactivity`.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Interactivity {
    /// Never takes keyboard focus.
    None,
    #[default]
    OnDemand,
    /// Behaves as `OnDemand` on Windows.
    Exclusive,
}
/// One `quick-terminal-size` value: a share of the screen or pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Size {
    Percent(f32),
    Pixels(u32),
}
impl Size {
    /// Ghostty's `Size.parse`: `N%` (not negative) or `Npx`; a bare number
    /// is an error.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        if let Some(pixels) = value.strip_suffix("px") {
            return pixels.parse().ok().map(Self::Pixels);
        }
        let percent = crate::number::float32(value.strip_suffix('%')?)?;
        (percent >= 0.0 && percent.is_finite()).then_some(Self::Percent(percent))
    }
    /// Ghostty's `toPixels` of `dimension`, at `dpi`: `px` are 96-DPI
    /// pixels (Ghostty's points or logical pixels), so they scale with the
    /// monitor; a share of the screen does not need to.
    #[must_use]
    pub fn pixels(self, dimension: u32, dpi: u16) -> u32 {
        match self {
            Self::Pixels(pixels) => {
                let scaled = (u64::from(pixels) * u64::from(dpi) + 48) / 96;
                u32::try_from(scaled).unwrap_or(u32::MAX)
            }
            Self::Percent(percent) => {
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    clippy::cast_precision_loss
                )] // Bounded below by 0; saturates above.
                let pixels = (f64::from(percent) / 100.0 * f64::from(dimension)) as u32;
                pixels
            }
        }
    }
}
/// The quick terminal's configuration.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct QuickTerminal {
    pub position: Position,
    /// The primary and secondary axis sizes; None takes Ghostty's default.
    pub size: (Option<Size>, Option<Size>),
    pub screen: Screen,
    /// The slide, in milliseconds; 0 shows it at once.
    pub duration_ms: u32,
    pub autohide: bool,
    pub interactivity: Interactivity,
}
impl Default for QuickTerminal {
    fn default() -> Self {
        Self {
            position: Position::default(),
            size: (None, None),
            screen: Screen::default(),
            duration_ms: DURATION_DEFAULT_MS,
            // Ghostty's default outside macOS.
            autohide: false,
            interactivity: Interactivity::default(),
        }
    }
}
impl QuickTerminal {
    /// Apply one of [`KEYS`]; false for an invalid value or another key. An
    /// empty value restores the default, as for every Ghostty key.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        let defaults = Self::default();
        match key {
            "quick-terminal-position" => {
                self.position = match value {
                    "" => defaults.position,
                    "top" => Position::Top,
                    "bottom" => Position::Bottom,
                    "left" => Position::Left,
                    "right" => Position::Right,
                    "center" => Position::Center,
                    _ => return false,
                };
            }
            "quick-terminal-size" => {
                let Some(size) = parse_size(value) else {
                    return false;
                };
                self.size = size;
            }
            "quick-terminal-screen" => {
                self.screen = match value {
                    "" => defaults.screen,
                    "main" => Screen::Main,
                    "mouse" => Screen::Mouse,
                    "macos-menu-bar" => Screen::MenuBar,
                    _ => return false,
                };
            }
            "quick-terminal-animation-duration" => {
                let Some(duration) = duration_ms(value) else {
                    return false;
                };
                self.duration_ms = duration;
            }
            "quick-terminal-autohide" => {
                self.autohide = match value {
                    "" => defaults.autohide,
                    "true" => true,
                    "false" => false,
                    _ => return false,
                };
            }
            "quick-terminal-keyboard-interactivity" => {
                self.interactivity = match value {
                    "" => defaults.interactivity,
                    "none" => Interactivity::None,
                    "on-demand" => Interactivity::OnDemand,
                    "exclusive" => Interactivity::Exclusive,
                    _ => return false,
                };
            }
            // Validated only: no effect on Windows (ADR 0021).
            "quick-terminal-space-behavior" => return matches!(value, "" | "move" | "remain"),
            "gtk-quick-terminal-layer" => {
                return matches!(value, "" | "overlay" | "top" | "bottom" | "background");
            }
            "gtk-quick-terminal-namespace" => return true,
            _ => return false,
        }
        true
    }
    /// Ghostty's `QuickTerminalSize.calculate` for a screen of `width` by
    /// `height` at `dpi`, kept within it (at least one pixel each way).
    /// Ghostty's defaults (400, 800) are 96-DPI pixels too.
    #[must_use]
    pub fn dimensions(&self, width: u32, height: u32, dpi: u16) -> (u32, u32) {
        let (primary, secondary) = self.size;
        let size = |value: Option<Size>, dimension: u32, default: u32| {
            value
                .unwrap_or(Size::Pixels(default))
                .pixels(dimension, dpi)
        };
        let (w, h) = match self.position {
            Position::Left | Position::Right => (
                size(primary, width, 400),
                secondary.map_or(height, |v| v.pixels(height, dpi)),
            ),
            Position::Top | Position::Bottom => (
                secondary.map_or(width, |v| v.pixels(width, dpi)),
                size(primary, height, 400),
            ),
            Position::Center if width >= height => {
                (size(primary, width, 800), size(secondary, height, 400))
            }
            Position::Center => (size(secondary, width, 400), size(primary, height, 800)),
        };
        (w.clamp(1, width.max(1)), h.clamp(1, height.max(1)))
    }
    /// Where it rests on a screen whose work area is `area` (physical
    /// pixels, on a monitor at `dpi`), and where its slide starts: just
    /// outside the edge it comes from (`center`: in place).
    #[must_use]
    pub fn place(&self, area: Rect, dpi: u16) -> (Rect, Rect) {
        let width = u32::try_from(area.right - area.left).unwrap_or(0);
        let height = u32::try_from(area.bottom - area.top).unwrap_or(0);
        let (w, h) = self.dimensions(width, height, dpi);
        let (w, h) = (
            i32::try_from(w).unwrap_or(i32::MAX),
            i32::try_from(h).unwrap_or(i32::MAX),
        );
        // Centered on the secondary axis, as macOS rounds it.
        let x = area.left + (area.right - area.left - w) / 2;
        let y = area.top + (area.bottom - area.top - h) / 2;
        let at = |left: i32, top: i32| Rect {
            left,
            top,
            right: left + w,
            bottom: top + h,
        };
        match self.position {
            Position::Top => (at(x, area.top), at(x, area.top - h)),
            Position::Bottom => (at(x, area.bottom - h), at(x, area.bottom)),
            Position::Left => (at(area.left, y), at(area.left - w, y)),
            Position::Right => (at(area.right - w, y), at(area.right, y)),
            Position::Center => (at(x, y), at(x, y)),
        }
    }
}
/// Whether `value` is valid for `key`, one of [`KEYS`] (`+validate-config`).
#[must_use]
pub fn valid(key: &str, value: &str) -> bool {
    QuickTerminal::default().set(key, value)
}
/// `quick-terminal-size`: one or two sizes separated by `,`; empty is the
/// default (both None).
fn parse_size(value: &str) -> Option<(Option<Size>, Option<Size>)> {
    if value.is_empty() {
        return Some((None, None));
    }
    let mut parts = value.split(',');
    let primary = Size::parse(parts.next()?.trim())?;
    let secondary = match parts.next() {
        Some(part) => Some(Size::parse(part.trim())?),
        None => None,
    };
    if parts.next().is_some() {
        return None;
    }
    Some((Some(primary), secondary))
}
/// Seconds as Ghostty's `f64`, in milliseconds within `0..=DURATION_MAX_MS`.
fn duration_ms(value: &str) -> Option<u32> {
    if value.is_empty() {
        return Some(DURATION_DEFAULT_MS);
    }
    let seconds = crate::number::float(value)?;
    if seconds.is_nan() {
        return None;
    }
    // no_std has no f64::round: half a millisecond up, then truncate.
    let ms = (seconds * 1000.0 + 0.5).clamp(0.0, f64::from(DURATION_MAX_MS));
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped above.
    let ms = ms as u32;
    Some(ms)
}

/// A screen rectangle, right and bottom exclusive.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}
impl Rect {
    #[must_use]
    pub fn intersects(&self, other: &Self) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.top < other.bottom
            && other.top < self.bottom
    }
    /// The smallest rectangle holding both: what a slide sweeps over.
    #[must_use]
    pub fn union(&self, other: &Self) -> Self {
        Self {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

/// macOS's `easeIn` timing curve, cubic Bézier (0.42, 0) (1, 1): the share
/// of the way covered after `t` of the time (both `0..=1`).
#[must_use]
pub fn ease_in(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    // x(s) = 3(1-s)s²·1 + 3(1-s)²s·0.42 + s³; solve x(s) = t by bisection
    // (x is increasing), then y(s) = 3(1-s)s² + s³.
    let x = |s: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * 0.42 + 3.0 * (1.0 - s) * s * s + s * s * s;
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        let mid = f32::midpoint(low, high);
        if x(mid) < t {
            low = mid;
        } else {
            high = mid;
        }
    }
    let s = f32::midpoint(low, high);
    (3.0 * (1.0 - s) * s * s + s * s * s).clamp(0.0, 1.0)
}

/// One slide between two rectangles of the same size.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Slide {
    pub from: Rect,
    pub to: Rect,
    /// The clock when it started, in milliseconds.
    pub start_ms: u64,
    pub duration_ms: u32,
}
impl Slide {
    /// Where it is at `now_ms`, and whether it has arrived.
    #[must_use]
    pub fn at(&self, now_ms: u64) -> (Rect, bool) {
        let elapsed = now_ms.saturating_sub(self.start_ms);
        if self.duration_ms == 0 || elapsed >= u64::from(self.duration_ms) {
            return (self.to, true);
        }
        #[allow(clippy::cast_precision_loss)] // Both below DURATION_MAX_MS.
        let share = ease_in(elapsed as f32 / self.duration_ms as f32);
        // The share in 1/65536ths, so the step is integer arithmetic.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0..=65536.
        let fixed = i64::from((share * 65536.0) as u32);
        let lerp = |a: i32, b: i32| {
            let value = i64::from(a) + ((i64::from(b) - i64::from(a)) * fixed + 32768) / 65536;
            i32::try_from(value).unwrap_or(b)
        };
        let left = lerp(self.from.left, self.to.left);
        let top = lerp(self.from.top, self.to.top);
        let rect = Rect {
            left,
            top,
            right: left + (self.to.right - self.to.left),
            bottom: top + (self.to.bottom - self.to.top),
        };
        (rect, false)
    }
}
