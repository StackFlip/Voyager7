//! Terminal-owned selection pins. Snapshots never escape a terminal borrow.
use crate::{Error, Terminal, check, ffi};
use core::{ffi::c_void, ptr};
/// `GhosttySelection`: two grid refs, valid until the terminal next changes.
#[repr(C)]
#[derive(Default)]
pub(crate) struct Snapshot {
    pub(crate) size: usize,
    pub(crate) start: ffi::GridRef,
    pub(crate) end: ffi::GridRef,
    rectangle: bool,
}
pub(crate) fn snapshot() -> Snapshot {
    Snapshot {
        size: size_of::<Snapshot>(),
        ..Snapshot::default()
    }
}
use snapshot as selection;
impl Terminal {
    /// Install inclusive viewport cell endpoints, or clear the active selection.
    /// # Errors
    /// Returns invalid coordinates or allocation failure.
    pub fn select(&mut self, range: Option<(u32, u32)>, cols: u16) -> Result<(), Error> {
        self.select_shape(range, cols, false)
    }
    /// [`Self::select`] for a linear (false) or rectangular (block, true)
    /// selection; a block takes `range` as two opposite corners.
    /// # Errors
    /// Returns invalid coordinates or allocation failure.
    pub fn select_shape(
        &mut self,
        range: Option<(u32, u32)>,
        cols: u16,
        rectangle: bool,
    ) -> Result<(), Error> {
        if cols == 0 {
            return Err(Error(-1));
        }
        let Some((start, end)) = range else {
            // SAFETY: Option 21 accepts NULL to clear terminal-owned pins.
            return unsafe { check(ffi::ghostty_terminal_set(self.raw, 21, ptr::null())) };
        };
        let position = |index: u32| -> Result<ffi::Position, Error> {
            Ok(ffi::Position {
                x: u16::try_from(index % u32::from(cols)).map_err(|_| Error(-1))?,
                y: index / u32::from(cols),
            })
        };
        self.install(1, position(start)?, position(end)?, rectangle)
    }
    /// Install a selection from screen coordinates (column, row; scrollback
    /// row 0 at the top), keeping `start` as the anchor, as mark mode moves
    /// it, and scroll just enough to show the end.
    /// # Errors
    /// Returns invalid coordinates or allocation failure.
    pub fn select_screen(
        &mut self,
        start: (u16, u32),
        end: (u16, u32),
        rectangle: bool,
    ) -> Result<(), Error> {
        let position = |(x, y): (u16, u32)| ffi::Position { x, y };
        self.install(2, position(start), position(end), rectangle)?;
        self.reveal(end.1)
    }
    /// Whether the selection is a rectangle (block).
    #[must_use]
    pub fn selection_rectangle(&self) -> bool {
        let mut selected = selection();
        // SAFETY: Data key 31 fills the sized selection snapshot.
        self.selection_pins_valid()
            && unsafe { self.get(31, &mut selected) }.is_ok()
            && selected.rectangle
    }
    /// Select all selectable content, scrollback included, as Ghostty's
    /// `select_all` does. Returns false when there is nothing to select.
    /// # Errors
    /// Returns a terminal error or allocation failure.
    pub fn select_all(&mut self) -> Result<bool, Error> {
        let mut all = selection();
        // SAFETY: The sized output snapshot matches GhosttySelection.
        let found = unsafe { ghostty_terminal_select_all(self.raw, &raw mut all) };
        if found != 0 {
            return Ok(false);
        }
        let mut points = [ffi::Position { x: 0, y: 0 }; 2];
        for (reference, output) in [&all.start, &all.end].into_iter().zip(points.iter_mut()) {
            // SAFETY: Fresh refs from the call above; screen coordinates (tag 2).
            unsafe {
                check(ghostty_terminal_point_from_grid_ref(
                    self.raw, reference, 2, output,
                ))?;
            }
        }
        let [start, end] = points;
        self.install(2, start, end, false)?;
        Ok(true)
    }
    /// Move the selection's end as Ghostty's `adjust_selection` does
    /// (`Selection.adjust` through the public API), then scroll the viewport
    /// just enough to show the end. Returns false without a selection.
    /// # Errors
    /// Returns a terminal query error or allocation failure.
    pub fn adjust_selection(&mut self, adjust: v7_core::bindings::Adjust) -> Result<bool, Error> {
        use v7_core::bindings::Adjust;
        if !self.selection_pins_valid() {
            return Ok(false);
        }
        let mut selected = selection();
        // SAFETY: Data key 31 fills the sized selection snapshot.
        if unsafe { self.get(31, &mut selected) }.is_err() {
            return Ok(false);
        }
        // `GhosttySelectionAdjust`.
        let code: u32 = match adjust {
            Adjust::Left => 0,
            Adjust::Right => 1,
            Adjust::Up => 2,
            Adjust::Down => 3,
            Adjust::Home => 4,
            Adjust::End => 5,
            Adjust::PageUp => 6,
            Adjust::PageDown => 7,
            Adjust::BeginningOfLine => 8,
            Adjust::EndOfLine => 9,
        };
        // SAFETY: The snapshot was just read from this terminal's active
        // screen and nothing has mutated it since.
        unsafe {
            check(ghostty_terminal_selection_adjust(
                self.raw,
                &raw mut selected,
                code,
            ))?;
        }
        let mut points = [ffi::Position { x: 0, y: 0 }; 2];
        for (reference, output) in [&selected.start, &selected.end]
            .into_iter()
            .zip(points.iter_mut())
        {
            // SAFETY: Fresh refs from the adjustment; screen coordinates.
            unsafe {
                check(ghostty_terminal_point_from_grid_ref(
                    self.raw, reference, 2, output,
                ))?;
            }
        }
        let [start, end] = points;
        // Tracked again in screen coordinates: start stays the anchor.
        self.install(2, start, end, selected.rectangle)?;
        self.reveal(end.y)?;
        Ok(true)
    }
    /// Scroll the viewport just enough to show screen row `row`.
    fn reveal(&mut self, row: u32) -> Result<(), Error> {
        let (_, rows) = self.size()?;
        let top = self.viewport_top()?;
        let last = top + u32::from(rows.max(1)) - 1;
        if row < top {
            self.scroll_to(crate::viewport::Scroll::Row(u64::from(row)));
        } else if row > last {
            let first = row - (u32::from(rows.max(1)) - 1);
            self.scroll_to(crate::viewport::Scroll::Row(u64::from(first)));
        }
        Ok(())
    }
    /// The selection's start (where it began) and end (what moves), each as
    /// (column, row) in screen coordinates, or None without a selection.
    /// # Errors
    /// Returns a terminal query error.
    pub fn selection_ends(&self) -> Result<Option<[(u16, u32); 2]>, Error> {
        Ok(self
            .selection_points()?
            .map(|(start, end)| [(start.x, start.y), (end.x, end.y)]))
    }
    /// The viewport's first row in screen coordinates.
    /// # Errors
    /// Returns a terminal query error.
    pub fn viewport_top(&self) -> Result<u32, Error> {
        let mut first = ffi::GridRef {
            size: size_of::<ffi::GridRef>(),
            ..ffi::GridRef::default()
        };
        let origin = ffi::Point {
            tag: 1,
            value: ffi::Coordinate {
                coordinate: ffi::Position { x: 0, y: 0 },
            },
        };
        let mut point = ffi::Position { x: 0, y: 0 };
        // SAFETY: The ref is used before any mutation; screen coordinates out.
        unsafe {
            check(ffi::ghostty_terminal_grid_ref(
                self.raw,
                origin,
                &raw mut first,
            ))?;
            check(ghostty_terminal_point_from_grid_ref(
                self.raw,
                &raw const first,
                2,
                &raw mut point,
            ))?;
        }
        Ok(point.y)
    }
    /// The selection's endpoints in screen coordinates (scrollback row 0 at
    /// the top), or None without a selection.
    /// # Errors
    /// Returns a terminal query error.
    pub(crate) fn selection_points(&self) -> Result<Option<(ffi::Position, ffi::Position)>, Error> {
        if !self.selection_pins_valid() {
            return Ok(None);
        }
        let mut selected = selection();
        // SAFETY: Data key 31 fills the sized selection snapshot.
        if unsafe { self.get(31, &mut selected) }.is_err() {
            return Ok(None);
        }
        let mut points = [ffi::Position { x: 0, y: 0 }; 2];
        for (reference, output) in [&selected.start, &selected.end]
            .into_iter()
            .zip(points.iter_mut())
        {
            // SAFETY: Refs are used before any mutation; screen coordinates.
            unsafe {
                check(ghostty_terminal_point_from_grid_ref(
                    self.raw, reference, 2, output,
                ))?;
            }
        }
        let [start, end] = points;
        Ok(Some((start, end)))
    }
    /// Track both endpoints and install them as the terminal's selection.
    fn install(
        &mut self,
        tag: u32,
        start: ffi::Position,
        end: ffi::Position,
        rectangle: bool,
    ) -> Result<(), Error> {
        let mut selection = selection();
        selection.rectangle = rectangle;
        for (slot, (position, reference)) in
            [(start, &mut selection.start), (end, &mut selection.end)]
                .into_iter()
                .enumerate()
        {
            let point = ffi::Point {
                tag,
                value: ffi::Coordinate {
                    coordinate: position,
                },
            };
            reference.size = size_of::<ffi::GridRef>();
            // SAFETY: Viewport coordinate and sized reference match the public ABI.
            unsafe {
                check(ghostty_tracked_grid_ref_set(
                    *self.selection_pins.get(slot).ok_or(Error(-1))?,
                    self.raw,
                    point,
                ))?;
                check(ffi::ghostty_terminal_grid_ref(self.raw, point, reference))?;
            }
        }
        // SAFETY: Both refs are fresh snapshots; set copies them into owned tracked pins.
        unsafe {
            check(ffi::ghostty_terminal_set(
                self.raw,
                21,
                ptr::from_ref(&selection).cast(),
            ))
        }
    }
    /// Whether the active screen has a valid selection, including offscreen text.
    #[must_use]
    pub fn has_selection(&self) -> bool {
        let mut selected = selection();
        // SAFETY: Data key 31 fills the sized selection snapshot.
        self.selection_pins_valid() && unsafe { self.get(31, &mut selected) }.is_ok()
    }
    /// Visible intersection of terminal-owned selection, clipped to the viewport.
    /// # Errors
    /// Returns terminal query errors.
    pub fn selected_visible(&self, cols: u16, rows: u16) -> Result<Option<(u32, u32)>, Error> {
        if !self.selection_pins_valid() {
            return Ok(None);
        }
        let mut selected = selection();
        // SAFETY: Data key 31 fills the sized selection snapshot.
        if unsafe { self.get(31, &mut selected) }.is_err() {
            return Ok(None);
        }
        let mut first = ffi::GridRef {
            size: size_of::<ffi::GridRef>(),
            ..ffi::GridRef::default()
        };
        let origin = ffi::Point {
            tag: 1,
            value: ffi::Coordinate {
                coordinate: ffi::Position { x: 0, y: 0 },
            },
        };
        let mut points = [ffi::Position { x: 0, y: 0 }; 3];
        // SAFETY: All refs are used before any mutation, outputs match point coordinates.
        unsafe {
            check(ffi::ghostty_terminal_grid_ref(
                self.raw,
                origin,
                &raw mut first,
            ))?;
            for (reference, output) in [&first, &selected.start, &selected.end]
                .into_iter()
                .zip(points.iter_mut())
            {
                check(ghostty_terminal_point_from_grid_ref(
                    self.raw, reference, 2, output,
                ))?;
            }
        }
        let [origin, start, end] = points;
        let index = |p: ffi::Position| i64::from(p.y) * i64::from(cols) + i64::from(p.x);
        let (a, b, offset) = (index(start), index(end), index(origin));
        let limit = i64::from(cols) * i64::from(rows);
        let (a, b) = (
            (a.min(b) - offset).max(0),
            (a.max(b) - offset).min(limit - 1),
        );
        if a > b {
            return Ok(None);
        }
        Ok(Some((
            u32::try_from(a).map_err(|_| Error(-1))?,
            u32::try_from(b).map_err(|_| Error(-1))?,
        )))
    }
}
impl Terminal {
    /// The selection's anchor and end as viewport cell indexes, in the
    /// terminal's order, and whether it is a block; None when no part is
    /// visible. A linear selection clips to the viewport's first and last
    /// cells; a block keeps its columns and clips its rows.
    /// # Errors
    /// Returns terminal query errors.
    pub fn visible_selection(
        &self,
        cols: u16,
        rows: u16,
    ) -> Result<Option<(u32, u32, bool)>, Error> {
        if cols == 0 || rows == 0 {
            return Ok(None);
        }
        let Some((start, end)) = self.selection_points()? else {
            return Ok(None);
        };
        let rectangle = self.selection_rectangle();
        let top = i64::from(self.viewport_top()?);
        let (cols, rows) = (i64::from(cols), i64::from(rows));
        let (sy, ey) = (i64::from(start.y) - top, i64::from(end.y) - top);
        if (sy < 0 && ey < 0) || (sy >= rows && ey >= rows) {
            return Ok(None);
        }
        let clip = |x: u16, y: i64| -> i64 {
            let x = i64::from(x).min(cols - 1);
            if rectangle {
                y.clamp(0, rows - 1) * cols + x
            } else {
                (y * cols + x).clamp(0, cols * rows - 1)
            }
        };
        let index = |v: i64| u32::try_from(v).map_err(|_| Error(-1));
        Ok(Some((
            index(clip(start.x, sy))?,
            index(clip(end.x, ey))?,
            rectangle,
        )))
    }
}
/// `ghostty_terminal_point_from_grid_ref`, for the search's highlights.
/// # Safety
/// `reference` must be a fresh ref of `terminal`, read before any mutation.
pub(crate) unsafe fn point_from_grid_ref(
    terminal: *mut c_void,
    reference: *const ffi::GridRef,
    tag: u32,
    output: *mut ffi::Position,
) -> i32 {
    // SAFETY: Forwarded under the caller's contract.
    unsafe { ghostty_terminal_point_from_grid_ref(terminal, reference, tag, output) }
}
unsafe extern "C" {
    fn ghostty_terminal_select_all(terminal: *mut c_void, selection: *mut Snapshot) -> i32;
    fn ghostty_terminal_selection_adjust(
        terminal: *mut c_void,
        selection: *mut Snapshot,
        adjustment: u32,
    ) -> i32;
    pub(crate) fn ghostty_terminal_point_from_grid_ref(
        terminal: *mut c_void,
        reference: *const ffi::GridRef,
        tag: u32,
        output: *mut ffi::Position,
    ) -> i32;
}

#[repr(C)]
struct Format {
    size: usize,
    emit: u32,
    unwrap: bool,
    trim: bool,
    selection: *const Snapshot,
}
impl Terminal {
    /// Explicit clipboard transaction allocation, sized to the selected content.
    /// # Errors
    /// Returns a formatting, UTF-8 or allocation error.
    pub fn selected_text(&self, trim: bool) -> Result<alloc::string::String, Error> {
        self.selected_as(false, trim)
    }
    /// The selection with its styles as SGR sequences (and OSC 8 links),
    /// Ghostty's `vt` copy format, palette colours as indexes.
    /// # Errors
    /// Returns a formatting, UTF-8 or allocation error.
    pub fn selected_vt(&self, trim: bool) -> Result<alloc::string::String, Error> {
        let mut vt = self.selected_as(true, trim)?;
        // The C API's terminal formatter starts with the palette as OSC 4;
        // Ghostty's `vt` copy (a screen formatter) has only the selection.
        let mut start = 0;
        while let Some(rest) = vt.get(start..).filter(|r| r.starts_with("\x1b]4;")) {
            let Some(end) = rest.find("\x1b\\") else {
                break;
            };
            start += end + 2;
        }
        vt.drain(..start);
        Ok(vt)
    }
    fn selected_as(&self, vt: bool, trim: bool) -> Result<alloc::string::String, Error> {
        if !self.selection_pins_valid() {
            return Err(Error(-1));
        }
        let options = || Format {
            size: size_of::<Format>(),
            emit: u32::from(vt),
            unwrap: true,
            trim,
            selection: ptr::null(),
        };
        let mut count = 0;
        // SAFETY: NULL queries capacity; terminal and options match the public ABI.
        unsafe {
            ghostty_terminal_selection_format_buf(
                self.raw,
                options(),
                ptr::null_mut(),
                0,
                &raw mut count,
            );
        }
        let mut bytes = alloc::vec::Vec::new();
        bytes.try_reserve_exact(count).map_err(|_| Error(-1))?;
        bytes.resize(count, 0);
        // SAFETY: Output has the queried capacity and no mutation occurred since query.
        unsafe {
            check(ghostty_terminal_selection_format_buf(
                self.raw,
                options(),
                bytes.as_mut_ptr(),
                bytes.len(),
                &raw mut count,
            ))?;
        }
        bytes.truncate(count);
        alloc::string::String::from_utf8(bytes).map_err(|_| Error(-1))
    }
}
unsafe extern "C" {
    fn ghostty_terminal_selection_format_buf(
        terminal: *mut c_void,
        options: Format,
        buffer: *mut u8,
        capacity: usize,
        written: *mut usize,
    ) -> i32;
}

impl Terminal {
    pub(crate) fn init_selection_pins(&mut self) -> Result<(), Error> {
        for pin in &mut self.selection_pins {
            let point = ffi::Point {
                tag: 1,
                value: ffi::Coordinate {
                    coordinate: ffi::Position { x: 0, y: 0 },
                },
            };
            // SAFETY: Startup allocates exactly two reusable refs at valid viewport origin.
            unsafe {
                check(ghostty_terminal_grid_ref_track(self.raw, point, pin))?;
            }
        }
        Ok(())
    }
    fn selection_pins_valid(&self) -> bool {
        // SAFETY: Each non-NULL handle is owned until clear_selection_pins or Drop.
        self.selection_pins
            .iter()
            .all(|pin| !pin.is_null() && unsafe { ghostty_tracked_grid_ref_has_value(*pin) })
    }
    pub(crate) fn clear_selection_pins(&mut self) {
        for pin in &mut self.selection_pins {
            // SAFETY: NULL accepted; each owned handle is freed exactly once.
            unsafe {
                ghostty_tracked_grid_ref_free(*pin);
            }
            *pin = ptr::null_mut();
        }
    }
}
unsafe extern "C" {
    fn ghostty_terminal_grid_ref_track(
        terminal: *mut c_void,
        point: ffi::Point,
        reference: *mut *mut c_void,
    ) -> i32;
    fn ghostty_tracked_grid_ref_set(
        reference: *mut c_void,
        terminal: *mut c_void,
        point: ffi::Point,
    ) -> i32;
    fn ghostty_tracked_grid_ref_has_value(reference: *mut c_void) -> bool;
    fn ghostty_tracked_grid_ref_free(reference: *mut c_void);
}
