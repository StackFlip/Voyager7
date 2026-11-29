//! Portable tab-strip geometry and motion. All coordinates are physical pixels;
//! the host supplies the physical UI unit (12 at 96 DPI) and its available rect.
//! Empty caption space belongs to the host, never to the widget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Host {
    Client,
    Caption,
}
impl Host {
    #[must_use]
    pub const fn new_tab_on_double_click(self) -> bool {
        matches!(self, Self::Client)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
impl Rect {
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
    #[must_use]
    pub fn right(self) -> f32 {
        self.x + self.width
    }
    #[must_use]
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.y + self.height
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub row: Rect,
    pub viewport: Rect,
    pub width: f32,
    pub gap: f32,
    pub button: f32,
    pub maximum_scroll: f32,
    pub count: u16,
    pub unit: f32,
}
impl Layout {
    /// # Panics
    /// Panics for nonfinite or out-of-range units, widths or session counts.
    /// Counts are bounded by the session coordinator. Tiny hosts clip controls.
    #[must_use]
    pub fn new(row: Rect, unit: f32, count: u16) -> Self {
        assert!(unit.is_finite() && unit > 0.0 && unit <= 96.0);
        assert!(count <= 64);
        assert!(row.width.is_finite() && row.width >= 0.0);
        let gap = pixels(unit / 3.0) + 1.0;
        let button = pixels(unit * 2.4);
        let n = f32::from(count.max(1));
        let width = libm::floorf((row.width - button - n * gap) / n)
            .clamp(pixels(unit * 10.0), pixels(unit * 16.0));
        let total = n * (width + gap) + button;
        let reserve = if total > row.width {
            2.0 * pixels(unit * 1.8) + pixels(unit * 0.7)
        } else {
            0.0
        };
        let viewport = Rect::new(
            row.x + reserve,
            row.y,
            (row.width - reserve).max(0.0),
            row.height,
        );
        Self {
            row,
            viewport,
            width,
            gap,
            button,
            maximum_scroll: (total - viewport.width).max(0.0),
            count,
            unit,
        }
    }
    #[must_use]
    pub fn scroll(self, offset: f32) -> f32 {
        offset.clamp(0.0, self.maximum_scroll)
    }
    #[must_use]
    pub fn tab(self, index: u16, scroll: f32) -> Rect {
        let inset = pixels(self.unit / 3.0);
        Rect::new(
            self.viewport.x + f32::from(index) * self.pitch() - scroll,
            self.row.y + inset,
            self.width,
            (self.row.height - inset).max(0.0),
        )
    }
    #[must_use]
    pub fn pitch(self) -> f32 {
        self.width + self.gap
    }
    #[must_use]
    pub fn reveal(self, index: u16, scroll: f32) -> f32 {
        let left = f32::from(index) * self.pitch();
        let right = left + self.width;
        // Prefer edges of both neighbors if the viewport can hold them.
        let margin = self
            .pitch()
            .min(((self.viewport.width - self.width) * 0.5).max(0.0));
        let low = (right + margin - self.viewport.width).max(0.0);
        let high = (left - margin).max(0.0);
        self.scroll(scroll.clamp(low.min(high), high.max(low)))
    }
}

/// Half away from zero, matching UI geometry in the reference specification.
#[must_use]
pub fn pixels(value: f32) -> f32 {
    libm::roundf(value)
}

/// Where the title bar puts a title `text` wide (Windows 10+ with one tab;
/// `caption::title_bar`): centred on the whole window `[0, width)`, as
/// Ghostty's GTK header bar centres its title on the bar rather than on the
/// space its buttons leave. Kept inside `[left, right)`, the span the ☰ and
/// the "+" ▾ leave: pushed away from the side it would touch, and at `left`
/// when it is wider than the span (the caller truncates it to `right - left`
/// with "…" first). Whole pixels, so the text never lands between them.
#[must_use]
pub fn centred_title(width: f32, left: f32, right: f32, text: f32) -> f32 {
    libm::floorf((width - text) * 0.5)
        .min(libm::floorf(right - text))
        .max(libm::ceilf(left))
}

/// The caller excludes the source tab; the result is an insertion index.
#[must_use]
pub fn drop_slot(tabs: &[(f32, f32)], pointer: f32) -> usize {
    tabs.iter()
        .position(|(left, width)| pointer < left + width * 0.5)
        .unwrap_or(tabs.len())
}

#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub value: f32,
}
impl Motion {
    #[must_use]
    pub const fn new(value: f32) -> Self {
        Self { value }
    }
    /// Returns whether another animation frame is needed. No idle timer required.
    /// # Panics
    /// Panics for nonfinite targets/times or negative elapsed time.
    #[allow(clippy::float_cmp)] // Exact equality indicates the explicit snap, not approximate convergence.
    pub fn step(&mut self, target: f32, dt: f32, enabled: bool) -> bool {
        assert!(dt.is_finite() && dt >= 0.0 && target.is_finite());
        if enabled {
            self.value += (target - self.value) * (1.0 - libm::exp2f(-50.0 * dt.max(0.001)));
        }
        if !enabled || (target - self.value).abs() < 0.25 {
            self.value = target;
        }
        self.value != target
    }
}

/// A coloured tab's state, for [`tab_fill`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabState {
    Active,
    Hover,
    Inactive,
}
/// The fill of a tab with a colour (`v7-profile-tab-color`), as Windows
/// Terminal fills the whole tab: the active tab in the colour, an inactive
/// one in a darker, less saturated shade, a hovered one between the two.
#[must_use]
pub fn tab_fill(color: [u8; 3], state: TabState) -> [u8; 3] {
    // A gray of about the same perceived lightness (close to CIE L*).
    let gray = libm::cbrtf(relative_luminance(color)) * 255.0;
    let shade = |c: u8, t: f32| {
        let c = f32::from(c);
        let inactive = (c + (gray - c) * 0.35) * 0.68;
        channel(c + (inactive - c) * t)
    };
    let t = match state {
        TabState::Active => return color,
        TabState::Hover => 0.5,
        TabState::Inactive => 1.0,
    };
    color.map(|c| shade(c, t))
}
/// A 0..255 channel value as a byte, rounded and clamped.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped to 0..=255.
fn channel(value: f32) -> u8 {
    libm::roundf(value.clamp(0.0, 255.0)) as u8
}
/// WCAG 2 relative luminance of an sRGB colour.
#[must_use]
pub fn relative_luminance(rgb: [u8; 3]) -> f32 {
    let [r, g, b] = rgb.map(|c| {
        let c = f32::from(c) / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            libm::powf((c + 0.055) / 1.055, 2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}
/// WCAG 2 contrast ratio of two colours (1 to 21).
#[must_use]
pub fn contrast(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (a, b) = (relative_luminance(a), relative_luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
/// Black or white, whichever contrasts more with `fill` (Windows Terminal's
/// choice for a coloured tab's title, icon and close button).
#[must_use]
pub fn readable_on(fill: [u8; 3]) -> [u8; 3] {
    if contrast(fill, [0; 3]) >= contrast(fill, [255; 3]) {
        [0; 3]
    } else {
        [255; 3]
    }
}

#[cfg(test)]
mod colour_tests {
    use super::*;

    #[test]
    fn coloured_tab_text_is_black_or_white_by_contrast() {
        assert_eq!(readable_on([255, 235, 59]), [0; 3]); // yellow
        assert_eq!(readable_on([45, 108, 223]), [255; 3]); // WT blue
        assert_eq!(readable_on([16, 16, 64]), [255; 3]);
        assert_eq!(readable_on([240, 240, 240]), [0; 3]);
        // The better of black and white always reaches at least sqrt(21) : 1.
        for r in (0..=255_u8).step_by(17) {
            for g in (0..=255_u8).step_by(17) {
                for b in (0..=255_u8).step_by(17) {
                    for state in [TabState::Active, TabState::Hover, TabState::Inactive] {
                        let fill = tab_fill([r, g, b], state);
                        assert!(contrast(fill, readable_on(fill)) >= 4.5, "{fill:?}");
                    }
                }
            }
        }
    }
    #[test]
    fn inactive_is_darker_and_hover_lies_between() {
        for color in [
            [45, 108, 223],
            [208, 64, 64],
            [255, 235, 59],
            [240, 240, 240],
        ] {
            let active = relative_luminance(tab_fill(color, TabState::Active));
            let hover = relative_luminance(tab_fill(color, TabState::Hover));
            let inactive = relative_luminance(tab_fill(color, TabState::Inactive));
            assert!(inactive < hover && hover < active, "{color:?}");
            // Clearly apart from the active tab.
            assert!(
                contrast(
                    tab_fill(color, TabState::Active),
                    tab_fill(color, TabState::Inactive)
                ) > 1.5
            );
        }
        assert_eq!(tab_fill([45, 108, 223], TabState::Active), [45, 108, 223]);
    }
}
