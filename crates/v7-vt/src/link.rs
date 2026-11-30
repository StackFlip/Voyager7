//! The text Ghostty searches for links under the mouse: an OSC 8 hyperlink
//! on the cell, else the logical line through it.
use crate::{Error, Terminal, check, ffi, selection::ghostty_terminal_point_from_grid_ref};
use alloc::{string::String, vec::Vec};
use core::ffi::c_void;

/// Rows of a soft-wrapped line read on each side of the pointer's row. A
/// longer line is searched only around the pointer: a URL longer than this
/// many rows is not one anybody points at.
const LINE_ROWS_AROUND: u32 = 32;
/// Longest OSC 8 URI copied; libghostty-vt's own limit is far below this.
const URI_BYTES_MAX: usize = 65536;

#[repr(C)]
struct SelectLineOptions {
    size: usize,
    reference: ffi::GridRef,
    whitespace: *const u32,
    whitespace_len: usize,
    semantic_prompt_boundary: bool,
}
unsafe extern "C" {
    fn ghostty_terminal_select_line(
        terminal: *mut c_void,
        options: *const SelectLineOptions,
        selection: *mut crate::selection::Snapshot,
    ) -> i32;
    fn ghostty_grid_ref_hyperlink_uri(
        reference: *const ffi::GridRef,
        out: *mut u8,
        capacity: usize,
        len: *mut usize,
    ) -> i32;
}

/// One logical line as characters, with the index of the pointer's first
/// character in it.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub text: Vec<char>,
    pub pointer: usize,
    /// The screen cell (column, row) of each character.
    pub cells: Vec<(u16, u32)>,
    /// Screen row of viewport row 0.
    pub top: u32,
}

/// A link under the mouse as Ghostty finds it: its target and the viewport
/// cells (`row * cols + column`) it underlines.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Link {
    pub url: String,
    pub cells: Vec<u32>,
    /// A file path from Ghostty's path branches, not a URL.
    pub path: bool,
    /// An OSC 8 hyperlink (`link-previews = osc8` shows only these).
    pub osc8: bool,
}

impl Terminal {
    fn viewport_ref(&self, column: u16, row: u16) -> Result<ffi::GridRef, Error> {
        let mut reference = ffi::GridRef {
            size: size_of::<ffi::GridRef>(),
            ..ffi::GridRef::default()
        };
        // SAFETY: Viewport coordinate tag and sized output match the public ABI.
        unsafe {
            check(ffi::ghostty_terminal_grid_ref(
                self.raw,
                point(1, column, u32::from(row)),
                &raw mut reference,
            ))?;
        }
        Ok(reference)
    }
    /// The OSC 8 hyperlink URI on a viewport cell, or None.
    /// # Errors
    /// Returns an invalid position or allocation failure.
    pub fn hyperlink_at(&self, column: u16, row: u16) -> Result<Option<String>, Error> {
        let mut bytes = Vec::new();
        Ok(uri(&self.viewport_ref(column, row)?, &mut bytes)?
            .then(|| String::from_utf8_lossy(&bytes).into()))
    }
    /// Ghostty's link under a viewport cell (`linkAtPos`): the cell's OSC 8
    /// hyperlink when `osc8` (`link-osc8`), underlining every viewport cell
    /// with that target, else when `url` (`link-url`) the URL in its line.
    /// # Errors
    /// Returns an invalid position or allocation failure.
    pub fn link_at(
        &self,
        column: u16,
        row: u16,
        osc8: bool,
        url: bool,
    ) -> Result<Option<Link>, Error> {
        let (cols, rows) = self.size()?;
        if osc8 && let Some(target) = self.hyperlink_at(column, row)? {
            let mut cells = Vec::new();
            let mut bytes = Vec::new();
            for y in 0..rows {
                let mut row_handle = 0_u64;
                let mut any = false;
                let first = self.viewport_ref(0, y)?;
                // SAFETY: Fresh viewport ref; bool output per the header.
                unsafe {
                    check(ffi::ghostty_grid_ref_row(
                        &raw const first,
                        &raw mut row_handle,
                    ))?;
                    check(ffi::ghostty_row_get(
                        row_handle,
                        5,
                        core::ptr::from_mut(&mut any).cast(),
                    ))?;
                }
                for x in (0..cols).filter(|_| any) {
                    if uri(&self.viewport_ref(x, y)?, &mut bytes)? && bytes == target.as_bytes() {
                        cells.push(u32::from(y) * u32::from(cols) + u32::from(x));
                    }
                }
            }
            return Ok(Some(Link {
                url: target,
                cells,
                path: false,
                osc8: true,
            }));
        }
        let Some(line) = (if url {
            self.line_at(column, row)?
        } else {
            None
        }) else {
            return Ok(None);
        };
        let Some((range, path)) = v7_core::url::link_at(&line.text, line.pointer) else {
            return Ok(None);
        };
        let mut found = Link {
            path,
            ..Link::default()
        };
        for i in range {
            let (Some(c), Some(&(x, y))) = (line.text.get(i), line.cells.get(i)) else {
                break;
            };
            found.url.push(*c);
            let y = y.wrapping_sub(line.top);
            let index = y.wrapping_mul(u32::from(cols)) + u32::from(x);
            if y < u32::from(rows) && found.cells.last() != Some(&index) {
                found.cells.push(index);
            }
        }
        Ok(Some(found))
    }
}
/// The OSC 8 URI of a cell into `bytes`; false without one.
fn uri(reference: &ffi::GridRef, bytes: &mut Vec<u8>) -> Result<bool, Error> {
    bytes.clear();
    let mut length = 0;
    // SAFETY: A NULL buffer with no capacity queries the length; the
    // result is GHOSTTY_OUT_OF_SPACE for a link and success without one.
    unsafe {
        ghostty_grid_ref_hyperlink_uri(reference, core::ptr::null_mut(), 0, &raw mut length);
    }
    if length == 0 || length > URI_BYTES_MAX {
        return Ok(false);
    }
    bytes.try_reserve_exact(length).map_err(|_| Error(-1))?;
    bytes.resize(length, 0);
    // SAFETY: The buffer has the queried capacity; nothing mutated since.
    unsafe {
        check(ghostty_grid_ref_hyperlink_uri(
            reference,
            bytes.as_mut_ptr(),
            bytes.len(),
            &raw mut length,
        ))?;
    }
    bytes.truncate(length);
    Ok(true)
}
impl Terminal {
    /// The logical line through a viewport cell, soft wraps joined and
    /// bounded by shell prompts, as Ghostty's link search reads it: blank
    /// cells are spaces and wide characters count once.
    /// # Errors
    /// Returns an invalid position or allocation failure.
    pub fn line_at(&self, column: u16, row: u16) -> Result<Option<Line>, Error> {
        let reference = self.viewport_ref(column, row)?;
        let mut pointer = ffi::Position { x: 0, y: 0 };
        // SAFETY: Fresh ref; screen coordinates out.
        unsafe {
            check(ghostty_terminal_point_from_grid_ref(
                self.raw,
                &raw const reference,
                2,
                &raw mut pointer,
            ))?;
        }
        let empty: [u32; 0] = [];
        let options = SelectLineOptions {
            size: size_of::<SelectLineOptions>(),
            reference,
            // Non-NULL and empty: trim nothing (NULL means the default set).
            whitespace: empty.as_ptr(),
            whitespace_len: 0,
            semantic_prompt_boundary: true,
        };
        let mut line = crate::selection::snapshot();
        // SAFETY: Sized options and output; the ref is fresh.
        if unsafe { ghostty_terminal_select_line(self.raw, &raw const options, &raw mut line) } != 0
        {
            return Ok(None);
        }
        let mut ends = [ffi::Position { x: 0, y: 0 }; 2];
        for (reference, output) in [&line.start, &line.end].into_iter().zip(ends.iter_mut()) {
            // SAFETY: Fresh refs from the call above; screen coordinates.
            unsafe {
                check(ghostty_terminal_point_from_grid_ref(
                    self.raw, reference, 2, output,
                ))?;
            }
        }
        let [mut start, mut end] = ends;
        if start.y + LINE_ROWS_AROUND < pointer.y {
            start = ffi::Position {
                x: 0,
                y: pointer.y - LINE_ROWS_AROUND,
            };
        }
        let (cols, _) = self.size()?;
        if end.y > pointer.y + LINE_ROWS_AROUND {
            end = ffi::Position {
                x: cols.saturating_sub(1),
                y: pointer.y + LINE_ROWS_AROUND,
            };
        }
        let mut line = self.line_text(start, end, pointer, cols)?;
        line.top = pointer.y.saturating_sub(u32::from(row));
        Ok(Some(line))
    }
    /// Read screen cells `start..=end` row by row.
    fn line_text(
        &self,
        start: ffi::Position,
        end: ffi::Position,
        pointer: ffi::Position,
        cols: u16,
    ) -> Result<Line, Error> {
        let rows = end.y.saturating_sub(start.y) + 1;
        let mut line = Line::default();
        line.text
            .try_reserve(usize::from(cols) * usize::try_from(rows).map_err(|_| Error(-1))?)
            .map_err(|_| Error(-1))?;
        for y in start.y..=end.y {
            let first = if y == start.y { start.x } else { 0 };
            let last = if y == end.y {
                end.x
            } else {
                cols.saturating_sub(1)
            };
            for x in first..=last {
                if (x, y) == (pointer.x, pointer.y) {
                    line.pointer = line.text.len();
                }
                self.cell_text(point(2, x, y), &mut line.text)?;
                line.cells.resize(line.text.len(), (x, y));
            }
        }
        Ok(line)
    }
    /// Append one cell's characters: a space when blank, none for the
    /// spacer half of a wide character.
    fn cell_text(&self, at: ffi::Point, text: &mut Vec<char>) -> Result<(), Error> {
        let mut reference = ffi::GridRef {
            size: size_of::<ffi::GridRef>(),
            ..ffi::GridRef::default()
        };
        let mut cell = 0_u64;
        let mut width = 0_u32;
        let mut graphemes = [0_u32; 16];
        let mut count = 0;
        // SAFETY: Screen coordinate tag; outputs match the pinned headers.
        unsafe {
            check(ffi::ghostty_terminal_grid_ref(
                self.raw,
                at,
                &raw mut reference,
            ))?;
            check(ffi::ghostty_grid_ref_cell(
                &raw const reference,
                &raw mut cell,
            ))?;
            check(ffi::ghostty_cell_get(
                cell,
                3,
                core::ptr::from_mut(&mut width).cast(),
            ))?;
            // A cluster longer than the buffer writes nothing and reads as
            // a blank, which ends a URL as any unusual text would.
            let _ = ffi::ghostty_grid_ref_graphemes(
                &raw const reference,
                graphemes.as_mut_ptr(),
                graphemes.len(),
                &raw mut count,
            );
        }
        // Spacer tails and heads of wide characters carry no text.
        if width >= 2 {
            return Ok(());
        }
        let before = text.len();
        for codepoint in graphemes
            .get(..count.min(graphemes.len()))
            .unwrap_or_default()
        {
            if let Some(c) = char::from_u32(*codepoint).filter(|c| *c != '\0') {
                text.push(c);
            }
        }
        if text.len() == before {
            text.push(' ');
        }
        Ok(())
    }
}
fn point(tag: u32, x: u16, y: u32) -> ffi::Point {
    ffi::Point {
        tag,
        value: ffi::Coordinate {
            coordinate: ffi::Position { x, y },
        },
    }
}
