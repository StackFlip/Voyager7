//! One surface's scrollbar: Ghostty's `scrollbar` as an overlay bar on the
//! right edge of its split (`v7_core::scrollbar` has the geometry and why
//! it is an overlay), with search, prompt and selection marks on its track.
//!
//! Each pass [`Bar::observe`] reads the terminal's scrollbar state, which
//! libghostty-vt keeps in O(1), and decides what shows. Marks are resolved
//! only while the bar is visible, at most every [`MARKS_REFRESH_MS`] while
//! output flows, and immediately when the search, the prompts or the
//! selection change. The drawing is a short list of quads with a serial;
//! the frame copies it when the serial moves and paints it over the grid.
use crate::platform;
use alloc::vec::Vec;
use v7_core::scrollbar::{self as geometry, Hit, Kind, Lane, Layout, Metrics, Mode, State};

/// The most quads one bar draws: track, thumb and mark runs. Each frame
/// reserves this many instances for it.
pub const QUADS_MAX: usize = 256;
/// How often marks are resolved again while output changes them.
const MARKS_REFRESH_MS: u64 = 100;

/// What a quad shows; the frame picks the theme's colour for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    Track,
    Thumb,
    /// Under the pointer or dragged.
    ThumbActive,
    Mark(Kind),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quad {
    /// Pane pixels: left, top, right, bottom.
    pub rect: [i32; 4],
    pub paint: Paint,
}
/// The bar as one frame draws it; `alpha` fades every quad.
#[derive(Debug, Default)]
pub struct Drawing {
    pub quads: Vec<Quad>,
    pub alpha: u8,
    pub serial: u64,
}
impl Drawing {
    /// Take `other`'s quads into this drawing's own allocation.
    pub fn copy_from(&mut self, other: &Self) {
        self.quads.clear();
        if self.quads.capacity() < QUADS_MAX {
            self.quads.reserve_exact(QUADS_MAX);
        }
        self.quads.extend_from_slice(&other.quads);
        self.alpha = other.alpha;
        self.serial = other.serial;
    }
}

/// A press on the bar, held until its release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Press {
    /// The thumb, grabbed this many pixels below its top.
    Thumb(i32),
    /// The track: one page per press, as a classic scrollbar.
    Track,
}

// Hover, the find bar and a held press are independent inputs.
#[derive(Debug)]
pub struct Bar {
    mode: Mode,
    dpi: u16,
    metrics: Metrics,
    pane: (u32, u32),
    state: State,
    hovered: bool,
    press: Option<Press>,
    /// The last scroll or hover, in `platform::fonts::milliseconds`;
    /// `u64::MAX` before any.
    activity: u64,
    layout: Option<Layout>,
    prompts: Vec<v7_vt::marks::PromptRow>,
    prompt_serial: u64,
    matches: Vec<u64>,
    selected: Option<u64>,
    search: Option<(u64, Option<usize>, Option<usize>)>,
    selection: Option<(u64, u64)>,
    /// When the marks were last resolved; they are stale while `stale`.
    marks_at: u64,
    stale: bool,
    lane: Lane,
    drawing: Drawing,
}
impl Default for Bar {
    fn default() -> Self {
        Self {
            mode: Mode::default(),
            dpi: 0,
            metrics: Metrics::at_dpi(96),
            pane: (0, 0),
            state: State::default(),
            hovered: false,
            press: None,
            activity: u64::MAX,
            layout: None,
            prompts: Vec::with_capacity(v7_vt::marks::PROMPT_MARKS_MAX),
            prompt_serial: u64::MAX,
            matches: Vec::with_capacity(v7_vt::search::MARK_ROWS_MAX),
            selected: None,
            search: None,
            selection: None,
            marks_at: 0,
            stale: true,
            lane: Lane::default(),
            drawing: Drawing {
                quads: Vec::with_capacity(QUADS_MAX),
                alpha: 0,
                serial: 1,
            },
        }
    }
}

/// One pass's inputs besides the terminal and its search.
#[derive(Clone, Copy, Debug)]
pub struct Pass {
    pub mode: Mode,
    /// The pane's size in pixels.
    pub pane: (u32, u32),
    /// The pointer in pane pixels, None when it is elsewhere.
    pub pointer: Option<(i32, i32)>,
    /// The terminal changed since the last pass.
    pub changed: bool,
    pub now: u64,
    /// The window's DPI (ADR 0020): a move to a monitor at another scale
    /// measures the bar again.
    pub dpi: u16,
}

impl Bar {
    /// The drawing for the frame.
    pub fn drawing(&self) -> &Drawing {
        &self.drawing
    }
    /// Follow the terminal for one pass; returns when to look again (ms).
    pub fn observe(
        &mut self,
        pass: Pass,
        terminal: &mut v7_vt::Terminal,
        search: &mut crate::search::SurfaceSearch,
    ) -> Option<u32> {
        self.mode = pass.mode;
        let state = terminal.scrollbar().unwrap_or_default();
        if pass.mode == Mode::Never || !state.scrollable() {
            self.state = state;
            self.press = None;
            self.hovered = false;
            self.layout = None;
            self.publish(0);
            return None;
        }
        if pass.pane != self.pane || self.dpi != pass.dpi {
            self.pane = pass.pane;
            self.dpi = pass.dpi;
            self.metrics = Metrics::at_dpi(self.dpi);
            self.stale = true;
        }
        if state.from_bottom() != self.state.from_bottom() {
            self.activity = pass.now;
        }
        if state != self.state || pass.changed {
            self.stale = true;
        }
        self.state = state;
        let hovered = pass
            .pointer
            .is_some_and(|(x, y)| geometry::in_zone(self.metrics, pass.pane, x, y));
        if hovered || self.hovered {
            self.activity = pass.now;
        }
        self.hovered = hovered;
        // Matches show on the track while a search has them.
        let searching = search.generation().is_some_and(|g| g.1 > Some(0));
        let held = self.hovered || self.press.is_some() || searching;
        let (alpha, mut wake) = geometry::alpha(pass.now, self.activity, held);
        if alpha == 0 {
            self.layout = None;
            self.publish(0);
            return wake;
        }
        if let Some(due) = self.refresh_marks(terminal, search, pass.now) {
            wake = Some(wake.map_or(due, |w| w.min(due)));
        }
        self.draw(alpha);
        wake
    }
    /// Resolve the marks when something moved them and the last resolve is
    /// old enough; otherwise say when to.
    fn refresh_marks(
        &mut self,
        terminal: &mut v7_vt::Terminal,
        search: &mut crate::search::SurfaceSearch,
        now: u64,
    ) -> Option<u32> {
        let generation = search.generation();
        let selection = terminal.selection_rows().ok().flatten();
        // A running search's count grows every pass: that waits for the
        // refresh; a new search or a newly selected match does not.
        let urgent = terminal.prompt_serial() != self.prompt_serial
            || generation.map(|g| g.2) != self.search.map(|g| g.2)
            || generation.is_some() != self.search.is_some()
            || selection != self.selection
            || self.drawing.alpha == 0;
        let stale = self.stale || generation != self.search;
        if !urgent && !stale {
            return None;
        }
        let since = now.saturating_sub(self.marks_at);
        if !urgent && since < MARKS_REFRESH_MS {
            return u32::try_from(MARKS_REFRESH_MS - since).ok();
        }
        terminal.prompt_rows(&mut self.prompts);
        self.prompt_serial = terminal.prompt_serial();
        self.selected = if generation.is_some() {
            search.match_rows(terminal, &mut self.matches)
        } else {
            self.matches.clear();
            None
        };
        self.search = generation;
        self.selection = selection;
        self.marks_at = now;
        self.stale = false;
        None
    }
    /// Lay out the bar and its marks; publish the drawing when it changed.
    fn draw(&mut self, alpha: u8) {
        let wide = self.hovered || self.press.is_some();
        self.layout = geometry::layout(self.state, self.pane, self.metrics, wide);
        let Some(layout) = self.layout else {
            self.publish(0);
            return;
        };
        let mut quads: [Option<Quad>; 2] = [None; 2];
        if wide {
            quads[0] = Some(Quad {
                rect: layout.track,
                paint: Paint::Track,
            });
        }
        quads[1] = Some(Quad {
            rect: layout.thumb,
            paint: if wide {
                Paint::ThumbActive
            } else {
                Paint::Thumb
            },
        });
        self.paint_lane(layout);
        let [_, top, right, bottom] = layout.track;
        let left = if wide {
            layout.track[0]
        } else {
            right - (self.metrics.wide * 6 / 10).max(self.metrics.thin)
        };
        let mut next = [Quad {
            rect: [0; 4],
            paint: Paint::Track,
        }; QUADS_MAX];
        let mut count = 0;
        let runs = self.lane.runs().map(|(y0, y1, kind)| Quad {
            rect: [left, y0.max(top), right, y1.min(bottom)],
            paint: Paint::Mark(kind),
        });
        for quad in quads.into_iter().flatten().chain(runs) {
            let Some(slot) = next.get_mut(count) else {
                break;
            };
            *slot = quad;
            count += 1;
        }
        let next = next.get(..count).unwrap_or_default();
        if self.drawing.quads != next || self.drawing.alpha != alpha {
            self.drawing.quads.clear();
            self.drawing.quads.extend_from_slice(next);
            self.drawing.alpha = alpha;
            self.drawing.serial += 1;
        }
        assert!(self.drawing.quads.len() <= QUADS_MAX);
    }
    /// Fold the marks into the lane, one entry per track pixel row.
    fn paint_lane(&mut self, layout: Layout) {
        let [_, top, _, bottom] = layout.track;
        let (state, mark) = (self.state, self.metrics.mark);
        let y = |row: u64| geometry::mark_y(state, layout.track, row);
        self.lane.reset(top, bottom);
        if let Some((first, last)) = self.selection {
            let y0 = y(first);
            self.lane
                .paint(y0, (y(last) + mark).max(y0 + mark), Kind::Selection);
        }
        for prompt in &self.prompts {
            let kind = match prompt.outcome {
                v7_vt::marks::Outcome::Unknown => Kind::Prompt,
                v7_vt::marks::Outcome::Succeeded => Kind::PromptOk,
                v7_vt::marks::Outcome::Failed => Kind::PromptFailed,
            };
            let y0 = y(prompt.row);
            self.lane.paint(y0, y0 + mark, kind);
        }
        for row in &self.matches {
            let y0 = y(*row);
            self.lane.paint(y0, y0 + mark, Kind::Search);
        }
        if let Some(row) = self.selected {
            let y0 = y(row);
            self.lane.paint(y0, y0 + mark, Kind::SearchSelected);
        }
    }
    /// Hide the drawing (alpha 0 empties it).
    fn publish(&mut self, alpha: u8) {
        assert!(alpha == 0);
        if !self.drawing.quads.is_empty() || self.drawing.alpha != 0 {
            self.drawing.quads.clear();
            self.drawing.alpha = 0;
            self.drawing.serial += 1;
        }
    }
    /// A mouse event in pane pixels. Some when the bar took it, with
    /// whether it scrolled the terminal; None leaves it to the terminal.
    pub fn pointer(
        &mut self,
        event: platform::Mouse,
        terminal: &mut v7_vt::Terminal,
    ) -> Option<bool> {
        use v7_vt::viewport::Scroll;
        let now = platform::fonts::milliseconds();
        if let Some(press) = self.press {
            if event.action == 1 {
                self.press = None;
                self.activity = now;
                return Some(false);
            }
            let layout = self.layout?;
            if let (Press::Thumb(grab), 2) = (press, event.action) {
                let row = geometry::drag_row(self.state, layout, grab, event.y);
                terminal.scroll_to(Scroll::Row(row));
                return Some(true);
            }
            return Some(false);
        }
        let layout = self.layout?;
        if event.action != 0 || event.button != 1 || event.wheel != 0 {
            return None;
        }
        let hit = geometry::hit(layout, event.x, event.y)?;
        self.activity = now;
        let page = i64::try_from(geometry::page_rows(self.state)).unwrap_or(1);
        // Shift+click jumps there, as on Windows' and GTK's scrollbars.
        let shift = event.mods & 1 != 0;
        match hit {
            Hit::Thumb => {
                self.press = Some(Press::Thumb(event.y - layout.thumb[1]));
                return Some(false);
            }
            _ if shift => {
                let row = geometry::jump_row(self.state, layout, event.y);
                self.press = Some(Press::Thumb((layout.thumb[3] - layout.thumb[1]) / 2));
                terminal.scroll_to(Scroll::Row(row));
            }
            Hit::Above => {
                self.press = Some(Press::Track);
                terminal.scroll_to(Scroll::Delta(-page));
            }
            Hit::Below => {
                self.press = Some(Press::Track);
                terminal.scroll_to(Scroll::Delta(page));
            }
        }
        Some(true)
    }
}

/// A quad's premultiplied colour: the theme's foreground for the bar, as
/// GTK's overlay scrollbar tints with the text colour, so it follows the
/// theme and its light or dark side; the configured search and selection
/// colours and the palette's red and green for the marks.
pub fn rgba(paint: Paint, alpha: u8, screen: &crate::screen::Screen) -> [f32; 4] {
    let colors = &screen.colors;
    let (fg, bg) = (screen.foreground, screen.background);
    let resolve = |c: v7_core::colors::Color| c.resolve(fg, bg);
    let palette = |index: usize| colors.palette.get(index).copied().unwrap_or(fg);
    let (rgb, opacity) = match paint {
        Paint::Track => (fg, 0.12),
        Paint::Thumb => (fg, 0.40),
        Paint::ThumbActive => (fg, 0.60),
        Paint::Mark(Kind::Selection) => (colors.selection_background.map_or(fg, resolve), 0.55),
        Paint::Mark(Kind::Prompt) => (fg, 0.85),
        Paint::Mark(Kind::PromptOk) => (palette(2), 1.0),
        Paint::Mark(Kind::PromptFailed) => (palette(1), 1.0),
        Paint::Mark(Kind::Search) => (resolve(colors.search_background), 1.0),
        Paint::Mark(Kind::SearchSelected) => (resolve(colors.search_selected_background), 1.0),
    };
    let a = opacity * f32::from(alpha) / 255.0;
    let [r, g, b] = rgb.map(|c| f32::from(c) / 255.0 * a);
    [r, g, b, a]
}
