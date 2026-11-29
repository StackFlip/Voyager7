//! One surface's search, as Ghostty's `Surface.search` and its GTK overlay
//! hold it: the find bar's visibility and text, and libghostty-vt's search
//! driven in bounded slices on the UI thread.
//!
//! Ghostty runs the search on its own thread, refreshing every 24 ms while a
//! search is active. Voyager7 has no idle timer: a pass searches only after
//! the terminal changed (at most every [`REFRESH_MS`], like Ghostty) or while
//! work remains, and each pass stops after [`SLICE_US`], so a long scrollback
//! is searched across several passes without delaying input or output.
use crate::platform;
use alloc::{borrow::ToOwned, string::String, vec::Vec};
use v7_vt::search::{Search, Status};

/// Ghostty's search refresh interval (`REFRESH_INTERVAL`, 40 per second).
const REFRESH_MS: u64 = 24;
/// The search work one UI pass may do, in microseconds, after its feed.
const SLICE_US: i64 = 4_000;
/// Ticks between clock reads; one tick searches about one page.
const TICKS_PER_CHECK: u32 = 2;

// Independent flags of one state machine: shown, focus request, stale,
// unfinished and redrawn.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Default)]
pub struct SurfaceSearch {
    /// The search; None until a needle is set, as in Ghostty.
    search: Option<Search>,
    /// The find bar is shown (`start_search` until `end_search`).
    pub open: bool,
    /// The bar's text. Kept when the bar closes; reopening searches it again.
    needle: String,
    /// Move focus to the field on the next pass.
    focus: bool,
    /// The terminal changed since the last feed.
    dirty: bool,
    /// Work remains without a feed.
    running: bool,
    /// When the last feed ran (`platform::fonts::milliseconds`).
    fed_ms: u64,
    total: Option<usize>,
    selected: Option<usize>,
    /// Viewport highlight classes, row-major, as `Search::highlights` fills.
    cells: Vec<u8>,
    /// The next pass's highlights, compared with `cells` and swapped in.
    /// Both are sized at a resize only.
    next: Vec<u8>,
    /// `cells` changed since the renderer last took them.
    cells_changed: bool,
}
impl SurfaceSearch {
    /// A search exists: `end_search` and `navigate_search` can act.
    pub fn active(&self) -> bool {
        self.search.is_some()
    }
    /// `start_search`: show the bar and focus it. A bar opened again searches
    /// its kept text again, as GTK's overlay does.
    pub fn start(&mut self, terminal: &mut v7_vt::Terminal) {
        if !self.open {
            self.open = true;
            let needle = core::mem::take(&mut self.needle);
            self.set_needle(terminal, &needle);
        }
        self.focus = true;
    }
    /// `search_selection`: search for the selected text. False without one.
    pub fn start_selection(&mut self, terminal: &mut v7_vt::Terminal) -> bool {
        let Ok(text) = terminal.selected_text(false) else {
            return false;
        };
        if text.is_empty() {
            return false;
        }
        self.open = true;
        self.focus = true;
        self.set_needle(terminal, &text);
        true
    }
    /// `end_search`: drop the search and hide the bar. Returns whether a
    /// search existed (Ghostty's "performed").
    pub fn end(&mut self) -> bool {
        let performed = self.search.take().is_some();
        self.open = false;
        self.focus = false;
        self.running = false;
        self.clear_results();
        performed
    }
    /// `search:` and the find field: search for `needle`; empty ends the
    /// search without closing the bar.
    pub fn set_needle(&mut self, terminal: &mut v7_vt::Terminal, needle: &str) {
        let needle = truncate(needle, v7_vt::search::NEEDLE_BYTES_MAX);
        needle.clone_into(&mut self.needle);
        if needle.is_empty() {
            self.search = None;
            self.running = false;
            self.clear_results();
            return;
        }
        if self.search.is_none() {
            self.search = v7_vt::search::Search::new(terminal).ok();
        }
        if let Some(search) = &mut self.search
            && search.set_needle(terminal, needle).is_err()
        {
            platform::debug("Voyager7: search needle failed\n");
        }
        self.dirty = true;
        self.running = true;
    }
    /// `navigate_search`: select the next older (or newer) match and scroll
    /// it into view. False without a search.
    pub fn navigate(&mut self, terminal: &mut v7_vt::Terminal, next: bool) -> bool {
        let Some(search) = &mut self.search else {
            return false;
        };
        if search.navigate(terminal, next).is_err() {
            platform::debug("Voyager7: search navigation failed\n");
        }
        // The viewport may have moved: read it again on this pass.
        self.dirty = true;
        self.fed_ms = 0;
        true
    }
    /// The terminal's content or viewport changed.
    pub fn touch(&mut self) {
        self.dirty = self.search.is_some();
    }
    /// One UI pass: feed when due, tick for at most [`SLICE_US`], then read
    /// counts and highlights. Returns when the next pass should run, in
    /// milliseconds (0 at once), or None when the search is caught up.
    pub fn pass(&mut self, terminal: &mut v7_vt::Terminal) -> Option<u32> {
        let search = self.search.as_mut()?;
        let now = platform::fonts::milliseconds();
        let since = now.saturating_sub(self.fed_ms);
        if self.dirty && !self.running && since < REFRESH_MS {
            return u32::try_from(REFRESH_MS - since).ok();
        }
        if !self.dirty && !self.running {
            return None;
        }
        let start = platform::fonts::ticks();
        let mut status = search.step(terminal, 1);
        self.fed_ms = now;
        self.dirty = false;
        while status == Ok(Status::Running) && platform::fonts::elapsed_us(start) < SLICE_US {
            status = search.tick(TICKS_PER_CHECK);
        }
        let status = status.unwrap_or(Status::Complete);
        self.running = status != Status::Complete;
        (self.total, self.selected) = (Some(search.total()), search.selected());
        let (cols, rows) = terminal.size().unwrap_or((0, 0));
        let count = usize::from(cols) * usize::from(rows);
        if self.cells.len() != count {
            self.cells.resize(count, 0);
            self.next.resize(count, 0);
            self.cells_changed = true;
        }
        if search.highlights(terminal, &mut self.next).is_err() {
            self.next.fill(0);
        }
        if self.next != self.cells {
            core::mem::swap(&mut self.next, &mut self.cells);
            self.cells_changed = true;
        }
        self.running.then_some(0)
    }
    /// The highlights when they changed since the last call, else None.
    pub fn take_cells(&mut self) -> Option<&[u8]> {
        if !core::mem::take(&mut self.cells_changed) {
            return None;
        }
        Some(&self.cells)
    }
    /// What the scrollbar's search marks follow: when the search last read
    /// the terminal, its count and its selection. None without a search.
    pub fn generation(&self) -> Option<(u64, Option<usize>, Option<usize>)> {
        self.search.as_ref()?;
        Some((self.fed_ms, self.total, self.selected))
    }
    /// The matches' screen rows for the scrollbar (`Search::match_rows`)
    /// and the selected match's row; nothing without a search.
    pub fn match_rows(&mut self, terminal: &v7_vt::Terminal, out: &mut Vec<u64>) -> Option<u64> {
        out.clear();
        let search = self.search.as_mut()?;
        search.match_rows(terminal, out).unwrap_or_else(|_| {
            out.clear();
            None
        })
    }
    /// The current highlights, whether or not they changed.
    pub fn cells(&self) -> &[u8] {
        &self.cells
    }
    /// The bar's contents, once per pass; None while it is hidden.
    pub fn view(&mut self) -> Option<platform::SearchView<'_>> {
        if !self.open {
            return None;
        }
        Some(platform::SearchView {
            needle: &self.needle,
            total: self.total,
            selected: self.selected,
            focus: core::mem::take(&mut self.focus),
        })
    }
    fn clear_results(&mut self) {
        self.total = None;
        self.selected = None;
        if self.cells.iter().any(|c| *c != 0) {
            self.cells.fill(0);
            self.cells_changed = true;
        }
    }
}
/// `text` cut to at most `limit` bytes on a character boundary.
fn truncate(text: &str, limit: usize) -> &str {
    let mut end = text.len().min(limit);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.get(..end).unwrap_or_default()
}
