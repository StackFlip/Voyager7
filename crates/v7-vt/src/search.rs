//! Ghostty's terminal search (`search.h`): the active area and scrollback of
//! both screens, kept in sync with output, screen switches, resize and
//! pruning by libghostty-vt itself. Matching is Ghostty's: byte-exact except
//! ASCII letters, which compare case-insensitively.
//!
//! The caller drives it in bounded steps ([`Search::step`]) so a long
//! scrollback is searched across several UI passes instead of blocking one.
//! Every call that reads the terminal takes it, so the borrow checker
//! serializes them with output and resize, as the C API requires.
use crate::{Error, Terminal, allocator, check, ffi, selection};
use alloc::{boxed::Box, vec::Vec};
use core::{ffi::c_void, ptr};

/// A highlight class of [`Search::highlights`]: a match.
pub const MATCH: u8 = 1;
/// A highlight class of [`Search::highlights`]: the selected match.
pub const SELECTED: u8 = 2;
/// The most viewport matches read for highlighting. Ghostty lists the
/// matches on the pages covering the viewport; a one-letter needle over a
/// full page of that letter stays well under this.
pub const VIEWPORT_MATCHES_MAX: usize = 65_536;
/// The most matches read for scrollbar marks. A search with more marks
/// none: each read match is a selection snapshot held in memory.
pub const MATCHES_MAX: usize = 65_536;
/// The most matches placed on the scrollbar per read; more are sampled
/// evenly, as a track has far fewer pixel rows than this.
pub const MARK_ROWS_MAX: usize = 4096;
/// The longest needle, in bytes; the find field holds fewer characters.
pub const NEEDLE_BYTES_MAX: usize = 4096;

/// Progress of a search (`GhosttySearchStatus`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// More work is possible without reading the terminal.
    Running,
    /// Waiting for the next feed.
    FeedRequired,
    /// Caught up with the terminal as of the last feed.
    Complete,
}
impl Status {
    fn from_raw(raw: i32) -> Self {
        match raw {
            0 => Self::Running,
            1 => Self::FeedRequired,
            _ => Self::Complete,
        }
    }
}

/// One search bound to one terminal. It and the terminal may be dropped in
/// either order; a search is not rebound to another terminal.
pub struct Search {
    raw: *mut c_void,
    /// The terminal this search was created with, checked on every call.
    terminal: *mut c_void,
    /// Viewport matches, grown on demand up to [`VIEWPORT_MATCHES_MAX`].
    matches: Vec<selection::Snapshot>,
    /// Every match, for scrollbar marks, grown on demand up to [`MATCHES_MAX`].
    all: Vec<selection::Snapshot>,
    _allocator: Box<ffi::Allocator>,
}
impl core::fmt::Debug for Search {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Search")
            .field("total", &self.total())
            .field("selected", &self.selected())
            .finish_non_exhaustive()
    }
}
impl Drop for Search {
    fn drop(&mut self) {
        // SAFETY: This is the sole owning handle; Ghostty detaches it if the
        // terminal was freed first.
        unsafe {
            ghostty_search_free(self.raw);
        }
    }
}
#[repr(C)]
struct SelectionBuffer {
    pointer: *mut selection::Snapshot,
    capacity: usize,
    len: usize,
}
impl Search {
    /// An idle search over `terminal`.
    /// # Panics
    /// Panics if Ghostty violates its successful creation contract.
    /// # Errors
    /// Returns allocation failure.
    pub fn new(terminal: &Terminal) -> Result<Self, Error> {
        let allocator = Box::new(allocator::allocator());
        let mut raw = ptr::null_mut();
        // SAFETY: The boxed allocator outlives the search; the terminal is live.
        unsafe {
            check(ghostty_search_new(
                ptr::from_ref(allocator.as_ref()),
                &raw mut raw,
                terminal.raw,
            ))?;
        }
        assert!(!raw.is_null());
        Ok(Self {
            raw,
            terminal: terminal.raw,
            matches: Vec::new(),
            all: Vec::new(),
            _allocator: allocator,
        })
    }
    fn bound(&self, terminal: &Terminal) {
        assert!(self.terminal == terminal.raw);
    }
    /// Search for `needle`; an empty one clears the search. The same needle
    /// again keeps the results found so far, so a find field can resubmit.
    /// # Errors
    /// Returns a needle longer than [`NEEDLE_BYTES_MAX`] or allocation failure.
    pub fn set_needle(&mut self, terminal: &mut Terminal, needle: &str) -> Result<(), Error> {
        self.bound(terminal);
        if needle.len() > NEEDLE_BYTES_MAX {
            return Err(Error(-2));
        }
        let view = ffi::StringView {
            pointer: needle.as_ptr(),
            len: needle.len(),
        };
        let value = if needle.is_empty() {
            ptr::null()
        } else {
            ptr::from_ref(&view).cast::<c_void>()
        };
        // SAFETY: Option 0 copies the string; the terminal is exclusively borrowed.
        unsafe { check(ghostty_search_set(self.raw, 0, value)) }
    }
    /// One bounded step: read the terminal once, then tick up to `ticks`
    /// times while the search can progress without it.
    /// # Panics
    /// Panics on zero `ticks` or a terminal this search is not bound to.
    /// # Errors
    /// Returns a detached search (its terminal was freed).
    pub fn step(&mut self, terminal: &mut Terminal, ticks: u32) -> Result<Status, Error> {
        self.bound(terminal);
        assert!(ticks > 0);
        // SAFETY: Feeding reads the exclusively borrowed bound terminal.
        unsafe {
            check(ghostty_search_feed(self.raw))?;
        }
        let mut status = 0_i32;
        for _ in 0..ticks {
            // SAFETY: Ticking touches only search-owned memory.
            unsafe {
                check(ghostty_search_tick(self.raw, &raw mut status))?;
            }
            if status != 0 {
                break;
            }
        }
        Ok(Status::from_raw(status))
    }
    /// Up to `ticks` more steps on data already read, without the terminal.
    /// # Panics
    /// Panics on zero `ticks`.
    /// # Errors
    /// Returns a detached search (its terminal was freed).
    pub fn tick(&mut self, ticks: u32) -> Result<Status, Error> {
        assert!(ticks > 0);
        let mut status = 0_i32;
        for _ in 0..ticks {
            // SAFETY: Ticking touches only search-owned memory.
            unsafe {
                check(ghostty_search_tick(self.raw, &raw mut status))?;
            }
            if status != 0 {
                break;
            }
        }
        Ok(Status::from_raw(status))
    }
    /// Select the next match (toward older content) or the previous one,
    /// wrapping, and scroll it into view if it is not visible. False when
    /// there is no match.
    /// # Errors
    /// Returns a detached search or allocation failure.
    pub fn navigate(&mut self, terminal: &mut Terminal, next: bool) -> Result<bool, Error> {
        self.bound(terminal);
        // SAFETY: Options 1 and 2 take NULL and read the bound terminal.
        let result = unsafe { ghostty_search_set(self.raw, if next { 1 } else { 2 }, ptr::null()) };
        if result == -4 {
            return Ok(false);
        }
        check(result)?;
        Ok(true)
    }
    /// Matches found so far on the active screen.
    #[must_use]
    pub fn total(&self) -> usize {
        let mut total = 0_usize;
        // SAFETY: Data 2 writes a size_t; reads touch only search memory.
        let result = unsafe { ghostty_search_get(self.raw, 2, ptr::from_mut(&mut total).cast()) };
        if result == 0 { total } else { 0 }
    }
    /// The selected match's index, 0 the newest, as a find bar shows it
    /// (index + 1 of [`Search::total`]).
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        let mut index = 0_usize;
        // SAFETY: Data 3 writes a size_t, or returns NO_VALUE without a selection.
        let result = unsafe { ghostty_search_get(self.raw, 3, ptr::from_mut(&mut index).cast()) };
        (result == 0).then_some(index)
    }
    /// Classify every viewport cell, row-major in `cells` (the terminal's
    /// columns times rows): 0, [`MATCH`] or [`SELECTED`]. Matches reflect the
    /// last [`Search::step`]. A spacer cell after a wide character keeps the
    /// class the caller gives it from the head cell.
    /// # Errors
    /// Returns a size mismatch, a terminal query error or allocation failure.
    pub fn highlights(&mut self, terminal: &Terminal, cells: &mut [u8]) -> Result<(), Error> {
        self.bound(terminal);
        cells.fill(0);
        let (cols, rows) = terminal.size()?;
        if cells.len() != usize::from(cols) * usize::from(rows) {
            return Err(Error(-2));
        }
        let count = self.viewport_matches()?;
        let origin = terminal.viewport_origin()?;
        for index in 0..count {
            let found = self.matches.get(index).ok_or(Error(-2))?;
            let range = terminal.screen_range(&found.start, &found.end)?;
            mark(cells, origin, range, MATCH, cols);
        }
        let mut selected = selection::snapshot();
        // SAFETY: Data 4 fills the sized selection snapshot, or returns NO_VALUE.
        let result =
            unsafe { ghostty_search_get(self.raw, 4, ptr::from_mut(&mut selected).cast()) };
        if result == 0 {
            let range = terminal.screen_range(&selected.start, &selected.end)?;
            mark(cells, origin, range, SELECTED, cols);
        }
        Ok(())
    }
    /// The screen rows of the matches as of the last [`Search::step`], at
    /// most [`MARK_ROWS_MAX`] of them sampled evenly, into `out` (cleared),
    /// and the selected match's row. Nothing past [`MATCHES_MAX`] matches.
    /// # Panics
    /// Panics for a terminal this search is not bound to.
    /// # Errors
    /// Returns a terminal query error or allocation failure.
    pub fn match_rows(
        &mut self,
        terminal: &Terminal,
        out: &mut Vec<u64>,
    ) -> Result<Option<u64>, Error> {
        self.bound(terminal);
        out.clear();
        let count = self.read_all()?;
        let stride = count.div_ceil(MARK_ROWS_MAX).max(1);
        let mut index = 0;
        while let Some(found) = self.all.get(index)
            && index < count
        {
            out.push(terminal.screen_row(&found.start)?);
            index += stride;
        }
        assert!(out.len() <= MARK_ROWS_MAX);
        let mut selected = selection::snapshot();
        // SAFETY: Data 4 fills the sized selection snapshot, or returns NO_VALUE.
        let result =
            unsafe { ghostty_search_get(self.raw, 4, ptr::from_mut(&mut selected).cast()) };
        if result != 0 {
            return Ok(None);
        }
        Ok(Some(terminal.screen_row(&selected.start)?))
    }
    /// Read every match into `all`, growing it once when it is too small;
    /// zero past [`MATCHES_MAX`]. Returns the number read.
    fn read_all(&mut self) -> Result<usize, Error> {
        for _ in 0..2 {
            let mut buffer = SelectionBuffer {
                pointer: if self.all.is_empty() {
                    ptr::null_mut()
                } else {
                    self.all.as_mut_ptr()
                },
                capacity: self.all.len(),
                len: 0,
            };
            // SAFETY: Data 5 fills at most `capacity` sized snapshots.
            let result =
                unsafe { ghostty_search_get(self.raw, 5, ptr::from_mut(&mut buffer).cast()) };
            match result {
                0 => return Ok(buffer.len.min(self.all.len())),
                -3 if buffer.len <= MATCHES_MAX => {
                    let more = buffer.len - self.all.len();
                    self.all.try_reserve_exact(more).map_err(|_| Error(-1))?;
                    self.all.resize_with(buffer.len, selection::snapshot);
                }
                -3 | -4 => return Ok(0),
                code => return Err(Error(code)),
            }
        }
        Err(Error(-3))
    }
    /// Read the viewport match list into `matches`, growing it once when it
    /// is too small. Returns the number read.
    fn viewport_matches(&mut self) -> Result<usize, Error> {
        for _ in 0..2 {
            let mut buffer = SelectionBuffer {
                pointer: if self.matches.is_empty() {
                    ptr::null_mut()
                } else {
                    self.matches.as_mut_ptr()
                },
                capacity: self.matches.len(),
                len: 0,
            };
            // SAFETY: Data 6 fills at most `capacity` sized snapshots.
            let result =
                unsafe { ghostty_search_get(self.raw, 6, ptr::from_mut(&mut buffer).cast()) };
            match result {
                0 => return Ok(buffer.len.min(self.matches.len())),
                -3 if buffer.len <= VIEWPORT_MATCHES_MAX => {
                    let more = buffer.len - self.matches.len();
                    self.matches
                        .try_reserve_exact(more)
                        .map_err(|_| Error(-1))?;
                    self.matches.resize_with(buffer.len, selection::snapshot);
                }
                -4 => return Ok(0),
                code => return Err(Error(code)),
            }
        }
        Err(Error(-3))
    }
}
/// Mark the inclusive screen-coordinate span `range` in viewport `cells`,
/// clipped to the viewport whose first cell is screen index `origin`.
fn mark(cells: &mut [u8], origin: u64, range: (u64, u64), class: u8, cols: u16) {
    let (first, last) = (range.0.min(range.1), range.0.max(range.1));
    let limit = u64::try_from(cells.len()).unwrap_or(u64::MAX);
    if last < origin || first >= origin + limit {
        return;
    }
    assert!(cols > 0);
    let start = usize::try_from(first.saturating_sub(origin)).unwrap_or(usize::MAX);
    let end = usize::try_from((last - origin).min(limit - 1)).unwrap_or(usize::MAX);
    if let Some(span) = cells.get_mut(start..=end) {
        span.fill(class);
    }
}
impl Terminal {
    /// The viewport's first cell as a row-major screen-coordinate index.
    fn viewport_origin(&self) -> Result<u64, Error> {
        let point = ffi::Point {
            tag: 1,
            value: ffi::Coordinate {
                coordinate: ffi::Position { x: 0, y: 0 },
            },
        };
        let mut reference = ffi::GridRef {
            size: size_of::<ffi::GridRef>(),
            ..ffi::GridRef::default()
        };
        // SAFETY: A fresh ref at the viewport origin, used before any mutation.
        unsafe {
            check(ffi::ghostty_terminal_grid_ref(
                self.raw,
                point,
                &raw mut reference,
            ))?;
        }
        Ok(self.screen_range(&reference, &reference)?.0)
    }
    /// A grid ref's screen row.
    fn screen_row(&self, reference: &ffi::GridRef) -> Result<u64, Error> {
        let mut point = ffi::Position { x: 0, y: 0 };
        // SAFETY: A ref from the search, read before any mutation; tag 2 is
        // screen coordinates.
        unsafe {
            check(selection::point_from_grid_ref(
                self.raw,
                reference,
                2,
                &raw mut point,
            ))?;
        }
        Ok(u64::from(point.y))
    }
    /// Two grid refs as row-major screen-coordinate indices.
    fn screen_range(&self, start: &ffi::GridRef, end: &ffi::GridRef) -> Result<(u64, u64), Error> {
        let (cols, _) = self.size()?;
        let mut points = [ffi::Position { x: 0, y: 0 }; 2];
        for (reference, output) in [start, end].into_iter().zip(points.iter_mut()) {
            // SAFETY: Refs from the search or the terminal, read before any
            // mutation; tag 2 is screen coordinates.
            unsafe {
                check(selection::point_from_grid_ref(
                    self.raw, reference, 2, output,
                ))?;
            }
        }
        let index = |p: ffi::Position| u64::from(p.y) * u64::from(cols) + u64::from(p.x);
        let [first, last] = points;
        Ok((index(first), index(last)))
    }
}
unsafe extern "C" {
    fn ghostty_search_new(
        allocator: *const ffi::Allocator,
        search: *mut *mut c_void,
        terminal: *mut c_void,
    ) -> i32;
    fn ghostty_search_free(search: *mut c_void);
    fn ghostty_search_tick(search: *mut c_void, status: *mut i32) -> i32;
    fn ghostty_search_feed(search: *mut c_void) -> i32;
    fn ghostty_search_set(search: *mut c_void, option: i32, value: *const c_void) -> i32;
    fn ghostty_search_get(search: *mut c_void, data: i32, value: *mut c_void) -> i32;
}
