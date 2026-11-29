//! Ghostty's `scrollbar` key (`Config.zig`: `system` or `never`, default
//! `system`) and the pure geometry of Voyager7's terminal scrollbar.
//!
//! Ghostty draws an overlay scrollbar on both of its platforms: GTK's
//! `Gtk.ScrolledWindow` with overlay scrolling, and macOS's `NSScrollView`
//! forced to `.overlay`. Neither takes layout space; both show while the
//! view scrolls or the pointer is over the gutter, then fade. Voyager7
//! does the same on every Windows version: a thin bar over the right edge
//! of each split that widens under the pointer, so the grid never moves
//! when it appears.
//!
//! The track also carries marks, as Windows Terminal's scrollbar does:
//! search matches, shell-integration prompts (failed commands in their own
//! colour) and the selection. [`Lane`] folds them to one entry per pixel
//! row, so drawing costs the track's height at most, whatever the
//! scrollback holds.
extern crate alloc;
use alloc::vec::Vec;

/// The key this module implements.
pub const KEY: &str = "scrollbar";
/// How long the bar stays after the last scroll or hover, as GTK's overlay
/// indicator waits before fading.
pub const SHOW_MS: u64 = 1000;
/// The fade-out.
pub const FADE_MS: u64 = 300;
/// One fade step: about 30 frames per second, cheap on WARP.
pub const FADE_FRAME_MS: u32 = 33;
/// The tallest track drawn, in pixels: every lane is bounded by it.
pub const TRACK_MAX: usize = 8192;

/// `scrollbar`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Respect the system: an overlay bar shown while scrolling or hovered.
    #[default]
    System,
    /// No scrollbar; the wheel and keybinds still scroll.
    Never,
}
impl Mode {
    /// A config value; empty resets to the default. None for anything else.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "" | "system" => Some(Self::System),
            "never" => Some(Self::Never),
            _ => None,
        }
    }
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Never => "never",
        }
    }
}

/// libghostty-vt's `GhosttyTerminalScrollbar`, in rows: the scrollable
/// total, the viewport's top row in it, and the viewport's height.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct State {
    pub total: u64,
    pub offset: u64,
    pub len: u64,
}
impl State {
    /// There is something to scroll: false on the alternate screen, which
    /// has no scrollback in Ghostty, and before output fills the view.
    #[must_use]
    pub fn scrollable(self) -> bool {
        self.len > 0 && self.total > self.len
    }
    /// The topmost viewport row.
    #[must_use]
    pub fn last_offset(self) -> u64 {
        self.total.saturating_sub(self.len)
    }
    /// Rows between the viewport's bottom and the newest row; zero while
    /// the view follows output.
    #[must_use]
    pub fn from_bottom(self) -> u64 {
        self.last_offset().saturating_sub(self.offset)
    }
}

/// The bar's sizes in physical pixels at one DPI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    /// The bar's width at rest (GTK's indicator mode).
    pub thin: i32,
    /// Its width under the pointer, with its track drawn.
    pub wide: i32,
    /// The gap to the pane's edges.
    pub margin: i32,
    /// The strip at the right edge that shows and widens the bar.
    pub zone: i32,
    pub min_thumb: i32,
    /// A mark's height.
    pub mark: i32,
}
impl Metrics {
    /// Sizes for `dpi` (96 is 100%; less counts as 96).
    /// # Panics
    /// Never: every size scales up from a positive base.
    #[must_use]
    pub fn at_dpi(dpi: u16) -> Self {
        let dpi = i32::from(dpi.max(96));
        let scale = |px: i32| (px * dpi + 48) / 96;
        let metrics = Self {
            thin: scale(4),
            wide: scale(10),
            margin: scale(2),
            zone: scale(14),
            min_thumb: scale(24),
            mark: scale(2),
        };
        assert!(metrics.thin >= 1);
        assert!(metrics.wide > metrics.thin);
        metrics
    }
}

/// Where the bar is, in pane pixels: `[left, top, right, bottom)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub track: [i32; 4],
    pub thumb: [i32; 4],
}

/// The bar for `state` in a pane of `pane` pixels; None with nothing to
/// scroll or no room.
/// # Panics
/// Never: the thumb is placed inside the track.
#[must_use]
pub fn layout(state: State, pane: (u32, u32), metrics: Metrics, wide: bool) -> Option<Layout> {
    if !state.scrollable() {
        return None;
    }
    let width = i32::try_from(pane.0).ok()?;
    let height = i32::try_from(pane.1).ok()?;
    let bar = if wide { metrics.wide } else { metrics.thin };
    let right = width - metrics.margin;
    let (top, bottom) = (metrics.margin, height - metrics.margin);
    let length = bottom - top;
    if right - bar < 0 || length < metrics.min_thumb * 2 {
        return None;
    }
    let length_wide = i64::from(length);
    let total = i64::try_from(state.total).ok()?;
    let len = i64::try_from(state.len).ok()?;
    let thumb = i64::from(metrics.min_thumb).max(length_wide * len / total);
    let free = length_wide - thumb;
    let last = i64::try_from(state.last_offset()).ok()?.max(1);
    let offset = i64::try_from(state.offset.min(state.last_offset())).ok()?;
    let thumb_top = i64::from(top) + free * offset / last;
    let thumb_top = i32::try_from(thumb_top).ok()?;
    let thumb = i32::try_from(thumb).ok()?;
    let track = [right - bar, top, right, bottom];
    let layout = Layout {
        track,
        thumb: [right - bar, thumb_top, right, thumb_top + thumb],
    };
    assert!(layout.thumb[1] >= top);
    assert!(layout.thumb[3] <= bottom);
    Some(layout)
}

/// The pointer is in the strip that shows the bar.
#[must_use]
pub fn in_zone(metrics: Metrics, pane: (u32, u32), x: i32, y: i32) -> bool {
    let width = i32::try_from(pane.0).unwrap_or(i32::MAX);
    let height = i32::try_from(pane.1).unwrap_or(i32::MAX);
    x >= width - metrics.zone && x < width && y >= 0 && y < height
}

/// What a press at `x`, `y` hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Thumb,
    /// The track above the thumb: a page back.
    Above,
    /// The track below it: a page on.
    Below,
}
/// What the pointer is over: the bar's own width or the zone left of it,
/// between the track's ends.
#[must_use]
pub fn hit(layout: Layout, x: i32, y: i32) -> Option<Hit> {
    let [_, top, right, bottom] = layout.track;
    let reach = (layout.track[2] - layout.track[0]).max(1) * 2;
    if x >= right || x < layout.track[0] - reach || y < top || y >= bottom {
        return None;
    }
    Some(if y < layout.thumb[1] {
        Hit::Above
    } else if y < layout.thumb[3] {
        Hit::Thumb
    } else {
        Hit::Below
    })
}

/// The viewport's top row with the thumb grabbed `grab` pixels below its
/// top and the pointer at `y`.
#[must_use]
pub fn drag_row(state: State, layout: Layout, grab: i32, y: i32) -> u64 {
    let thumb = layout.thumb[3] - layout.thumb[1];
    let free = i64::from((layout.track[3] - layout.track[1] - thumb).max(1));
    let moved = i64::from(y - grab - layout.track[1]).clamp(0, free);
    let last = i64::try_from(state.last_offset()).unwrap_or(i64::MAX);
    // Rounded to the nearest row.
    let row = (moved * last * 2 + free) / (free * 2);
    u64::try_from(row.clamp(0, last)).unwrap_or(0)
}

/// The viewport's top row with the thumb centred on `y` (Shift+click).
#[must_use]
pub fn jump_row(state: State, layout: Layout, y: i32) -> u64 {
    drag_row(state, layout, (layout.thumb[3] - layout.thumb[1]) / 2, y)
}

/// Rows one track click moves: a viewport less one row, as Windows'
/// classic scrollbar pages, and at least one.
#[must_use]
pub fn page_rows(state: State) -> u64 {
    state.len.saturating_sub(1).max(1)
}

/// The pixel row of screen row `row` on `track`.
#[must_use]
pub fn mark_y(state: State, track: [i32; 4], row: u64) -> i32 {
    let length = i64::from((track[3] - track[1]).max(1));
    let total = i64::try_from(state.total.max(1)).unwrap_or(i64::MAX);
    let row = i64::try_from(row.min(state.total.saturating_sub(1))).unwrap_or(0);
    let y = i64::from(track[1]) + row * length / total;
    i32::try_from(y.min(i64::from(track[3]) - 1)).unwrap_or(track[1])
}

/// The bar's opacity at `now` for activity at `last` (`u64::MAX` before
/// any), and when to look again. A `held` bar (hovered, dragged) stays.
#[must_use]
pub fn alpha(now: u64, last: u64, held: bool) -> (u8, Option<u32>) {
    if held {
        return (255, None);
    }
    if last > now {
        return (0, None);
    }
    let idle = now - last;
    if idle < SHOW_MS {
        let due = u32::try_from(SHOW_MS - idle).unwrap_or(u32::MAX);
        return (255, Some(due));
    }
    let fading = idle - SHOW_MS;
    if fading >= FADE_MS {
        return (0, None);
    }
    let left = (FADE_MS - fading) * 255 / FADE_MS;
    (u8::try_from(left).unwrap_or(255), Some(FADE_FRAME_MS))
}

/// A mark's kind, in drawing priority: a later kind covers an earlier one
/// on the same pixel row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    /// The selection's extent, a band behind the ticks.
    Selection = 1,
    /// A prompt whose command's result is not known.
    Prompt = 2,
    /// A prompt whose command exited 0.
    PromptOk = 3,
    /// A prompt whose command failed.
    PromptFailed = 4,
    Search = 5,
    SearchSelected = 6,
}
impl Kind {
    fn from_raw(raw: u8) -> Option<Self> {
        Some(match raw {
            1 => Self::Selection,
            2 => Self::Prompt,
            3 => Self::PromptOk,
            4 => Self::PromptFailed,
            5 => Self::Search,
            6 => Self::SearchSelected,
            _ => return None,
        })
    }
}

/// One pixel row per track row, holding the top mark painted there.
#[derive(Debug, Default)]
pub struct Lane {
    top: i32,
    rows: Vec<u8>,
}
impl Lane {
    /// Clear the lane for the track rows `top..bottom`, capped at
    /// [`TRACK_MAX`]. Allocates only when the track grows.
    /// # Panics
    /// Never: the length is capped first.
    pub fn reset(&mut self, top: i32, bottom: i32) {
        let length = usize::try_from(bottom - top).unwrap_or(0).min(TRACK_MAX);
        self.top = top;
        self.rows.clear();
        self.rows.resize(length, 0);
        assert!(self.rows.len() <= TRACK_MAX);
    }
    /// Paint `kind` over the rows `y0..y1`, clipped to the lane.
    pub fn paint(&mut self, y0: i32, y1: i32, kind: Kind) {
        let start = usize::try_from(y0 - self.top).unwrap_or(0);
        let end = usize::try_from(y1 - self.top).unwrap_or(0);
        let end = end.min(self.rows.len());
        if let Some(rows) = self.rows.get_mut(start.min(end)..end) {
            for row in rows {
                *row = (*row).max(kind as u8);
            }
        }
    }
    /// Runs of one kind, top to bottom: `(y0, y1, kind)`.
    pub fn runs(&self) -> impl Iterator<Item = (i32, i32, Kind)> + '_ {
        let mut index = 0;
        core::iter::from_fn(move || {
            while let Some(&raw) = self.rows.get(index) {
                let start = index;
                index += 1;
                let Some(kind) = Kind::from_raw(raw) else {
                    continue;
                };
                while self.rows.get(index) == Some(&raw) {
                    index += 1;
                }
                let y = |i: usize| self.top + i32::try_from(i).unwrap_or(0);
                return Some((y(start), y(index), kind));
            }
            None
        })
    }
}
