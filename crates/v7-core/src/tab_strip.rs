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
