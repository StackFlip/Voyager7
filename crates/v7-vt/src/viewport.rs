//! Keybind actions on the terminal itself: viewport scrolling, select all,
//! and formatting the screen, history or selection for `write_*_file`.
use crate::{Error, Terminal, allocator, check, ffi};
use alloc::vec::Vec;
use core::{ffi::c_void, ptr};

/// Where `scroll_viewport` moves the viewport (`GhosttyTerminalScrollViewportTag`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scroll {
    Top,
    Bottom,
    /// Rows; negative is up.
    Delta(i64),
    /// Absolute row from the top of the scrollback.
    Row(u64),
    /// Shell prompts (OSC 133); negative is back. Needs shell integration.
    Prompts(i64),
}
#[repr(C)]
struct ScrollValue {
    tag: u32,
    value: [i64; 2],
}
unsafe extern "C" {
    fn ghostty_terminal_scroll_viewport(terminal: *mut c_void, scroll: ScrollValue);
}

/// `GhosttyFormatterFormat`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Emit {
    Plain = 0,
    Vt = 1,
    Html = 2,
}
#[repr(C)]
#[derive(Default)]
struct ScreenExtra {
    size: usize,
    cursor: bool,
    style: bool,
    hyperlink: bool,
    protection: bool,
    kitty_keyboard: bool,
    charsets: bool,
}
#[repr(C)]
#[derive(Default)]
struct TerminalExtra {
    size: usize,
    palette: bool,
    modes: bool,
    scrolling_region: bool,
    tabstops: bool,
    pwd: bool,
    keyboard: bool,
    screen: ScreenExtra,
}
#[repr(C)]
struct FormatterOptions {
    size: usize,
    emit: u32,
    unwrap: bool,
    trim: bool,
    extra: TerminalExtra,
    selection: *const crate::selection::Snapshot,
}
unsafe extern "C" {
    fn ghostty_formatter_terminal_new(
        allocator: *const ffi::Allocator,
        formatter: *mut *mut c_void,
        terminal: *mut c_void,
        options: FormatterOptions,
    ) -> i32;
    fn ghostty_formatter_format_buf(
        formatter: *mut c_void,
        buffer: *mut u8,
        capacity: usize,
        written: *mut usize,
    ) -> i32;
    fn ghostty_formatter_free(formatter: *mut c_void);
}

impl Terminal {
    /// Move the viewport. Zero deltas and missing prompts change nothing.
    pub fn scroll_to(&mut self, scroll: Scroll) {
        let (tag, value) = match scroll {
            Scroll::Top => (0, 0),
            Scroll::Bottom => (1, 0),
            Scroll::Delta(rows) => (2, rows),
            Scroll::Row(row) => (3, i64::try_from(row).unwrap_or(i64::MAX)),
            Scroll::Prompts(prompts) => (4, prompts),
        };
        // SAFETY: Tagged union layout matches terminal.h on supported 64-bit targets.
        unsafe {
            ghostty_terminal_scroll_viewport(
                self.raw,
                ScrollValue {
                    tag,
                    value: [value, 0],
                },
            );
        }
    }
    /// Rows of scrollback above the active area.
    /// # Errors
    /// Returns a terminal query error.
    pub fn scrollback_rows(&self) -> Result<usize, Error> {
        let mut rows = 0_usize;
        // SAFETY: Data key 15 (SCROLLBACK_ROWS) fills a size_t.
        unsafe { self.get(15, &mut rows) }?;
        Ok(rows)
    }
    /// Scroll the viewport so the selection's first row is at its top, as
    /// Ghostty's `scroll_to_selection` does. Returns false without a selection.
    /// # Errors
    /// Returns a terminal query error.
    pub fn scroll_to_selection(&mut self) -> Result<bool, Error> {
        let Some((start, end)) = self.selection_points()? else {
            return Ok(false);
        };
        let top = if (start.y, start.x) <= (end.y, end.x) {
            start
        } else {
            end
        };
        self.scroll_to(Scroll::Row(u64::from(top.y)));
        Ok(true)
    }
    /// Format the whole screen (scrollback and active area), only the
    /// scrollback (None without any, or on the alternate screen), or the
    /// selection (None without one), as Ghostty's `write_*_file` actions do:
    /// soft wraps joined and trailing spaces kept.
    /// # Errors
    /// Returns a formatting or allocation error.
    pub fn format(&self, content: Content, emit: Emit) -> Result<Option<Vec<u8>>, Error> {
        let mut selection = crate::selection::snapshot();
        let range = match content {
            Content::Screen => ptr::null(),
            Content::History => {
                let rows = self.scrollback_rows()?;
                if rows == 0 || self.active_screen()? != 0 {
                    return Ok(None);
                }
                let (cols, _) = self.size()?;
                self.history_range(cols, rows, &mut selection)?;
                ptr::from_ref(&selection)
            }
            Content::Selection => {
                if !self.has_selection() {
                    return Ok(None);
                }
                // SAFETY: Data key 31 fills the sized selection snapshot.
                unsafe { self.get(31, &mut selection) }?;
                ptr::from_ref(&selection)
            }
        };
        let options = || FormatterOptions {
            size: size_of::<FormatterOptions>(),
            emit: emit as u32,
            unwrap: true,
            trim: false,
            extra: TerminalExtra {
                size: size_of::<TerminalExtra>(),
                screen: ScreenExtra {
                    size: size_of::<ScreenExtra>(),
                    ..ScreenExtra::default()
                },
                ..TerminalExtra::default()
            },
            selection: range,
        };
        let allocator = alloc::boxed::Box::new(allocator::allocator());
        let mut formatter = ptr::null_mut();
        // SAFETY: Options match formatter.h; the selection outlives the formatter.
        unsafe {
            check(ghostty_formatter_terminal_new(
                ptr::from_ref(allocator.as_ref()),
                &raw mut formatter,
                self.raw,
                options(),
            ))?;
        }
        let result = (|| {
            let mut count = 0;
            // SAFETY: NULL queries the size; the formatter is live.
            unsafe {
                ghostty_formatter_format_buf(formatter, ptr::null_mut(), 0, &raw mut count);
            }
            let mut bytes = Vec::new();
            bytes.try_reserve_exact(count).map_err(|_| Error(-1))?;
            bytes.resize(count, 0);
            // SAFETY: The buffer has the queried size; nothing mutated the terminal since.
            unsafe {
                check(ghostty_formatter_format_buf(
                    formatter,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &raw mut count,
                ))?;
            }
            bytes.truncate(count);
            Ok(Some(bytes))
        })();
        // SAFETY: Created above and freed once.
        unsafe {
            ghostty_formatter_free(formatter);
        }
        drop(allocator);
        result
    }
    fn history_range(
        &self,
        cols: u16,
        rows: usize,
        selection: &mut crate::selection::Snapshot,
    ) -> Result<(), Error> {
        let corner = |x, y| ffi::Point {
            tag: 3,
            value: ffi::Coordinate {
                coordinate: ffi::Position { x, y },
            },
        };
        let last = u32::try_from(rows - 1).map_err(|_| Error(-1))?;
        selection.start.size = size_of::<ffi::GridRef>();
        selection.end.size = size_of::<ffi::GridRef>();
        // SAFETY: History points inside the scrollback; refs are sized.
        unsafe {
            check(ffi::ghostty_terminal_grid_ref(
                self.raw,
                corner(0, 0),
                &raw mut selection.start,
            ))?;
            check(ffi::ghostty_terminal_grid_ref(
                self.raw,
                corner(cols.saturating_sub(1), last),
                &raw mut selection.end,
            ))?;
        }
        Ok(())
    }
}
/// What [`Terminal::format`] writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Content {
    Screen,
    History,
    Selection,
}
