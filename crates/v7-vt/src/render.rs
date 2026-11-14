//! Owned render snapshot and reusable iterators. Reads never allocate; update may
//! grow Ghostty storage when the terminal is resized or acquires new graphemes.
use crate::{Error, Terminal, allocator, check, ffi};
use core::{ffi::c_void, ptr};
type Raw = *mut c_void;
unsafe extern "C" {
    fn ghostty_render_state_new(allocator: *const ffi::Allocator, out: *mut Raw) -> i32;
    fn ghostty_render_state_free(state: Raw);
    fn ghostty_render_state_set(state: Raw, option: u32, value: *const c_void) -> i32;
    fn ghostty_render_state_update(state: Raw, terminal: Raw) -> i32;
    fn ghostty_render_state_clean(state: Raw) -> i32;
    fn ghostty_render_state_get(state: Raw, key: u32, out: *mut c_void) -> i32;
    fn ghostty_render_state_row_iterator_new(
        allocator: *const ffi::Allocator,
        out: *mut Raw,
    ) -> i32;
    fn ghostty_render_state_row_iterator_free(rows: Raw);
    fn ghostty_render_state_row_iterator_next(rows: Raw) -> bool;
    fn ghostty_render_state_row_iterator_next_dirty(rows: Raw, y: *mut u16) -> bool;
    fn ghostty_render_state_row_get(rows: Raw, key: u32, out: *mut c_void) -> i32;
    fn ghostty_render_state_row_cells_new(allocator: *const ffi::Allocator, out: *mut Raw) -> i32;
    fn ghostty_render_state_row_cells_free(cells: Raw);
    fn ghostty_render_state_row_cells_select(cells: Raw, x: u16) -> i32;
    fn ghostty_render_state_row_cells_get(cells: Raw, key: u32, out: *mut c_void) -> i32;
}
#[repr(C)]
#[derive(Debug, Default, Clone, Copy)]
pub struct Cursor {
    size: usize,
    pub positioned: bool,
    pub column: u16,
    pub row: u16,
    pub wide_tail: bool,
    pub visible: bool,
    pub blinking: bool,
    pub password: bool,
    /// 0 bar, 1 block, 2 underline, 3 hollow block.
    pub shape: u32,
}
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub underline_color: [u8; 3],
    pub underline: i32,
    flags: u8,
}
impl Style {
    #[must_use]
    pub fn bold(self) -> bool {
        self.flags & 1 != 0
    }
    #[must_use]
    pub fn italic(self) -> bool {
        self.flags & 2 != 0
    }
    #[must_use]
    pub fn inverse(self) -> bool {
        self.flags & 4 != 0
    }
    #[must_use]
    pub fn invisible(self) -> bool {
        self.flags & 8 != 0
    }
    #[must_use]
    pub fn strike(self) -> bool {
        self.flags & 16 != 0
    }
}
#[derive(Debug)]
pub struct RenderState {
    raw: Raw,
    rows: Raw,
    cells: Raw,
    allocator: alloc::boxed::Box<ffi::Allocator>,
    pub columns: u16,
    pub row_count: u16,
    pub cursor: Cursor,
    pub alternate: bool,
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub colors: v7_core::colors::Colors,
    pub cursor_color: Option<[u8; 3]>,
    palette: [[u8; 3]; 256],
}
impl RenderState {
    /// # Errors
    /// Returns allocation failure from Ghostty.
    pub fn new() -> Result<Self, Error> {
        let mut state = Self {
            raw: ptr::null_mut(),
            rows: ptr::null_mut(),
            cells: ptr::null_mut(),
            allocator: alloc::boxed::Box::new(allocator::allocator()),
            columns: 0,
            row_count: 0,
            cursor: Cursor::default(),
            alternate: false,
            foreground: [192; 3],
            background: [0; 3],
            colors: v7_core::colors::Colors::default(),
            cursor_color: None,
            palette: [[0; 3]; 256],
        };
        let allocator = ptr::from_ref(state.allocator.as_ref());
        // SAFETY: Box keeps the allocator address stable; Drop handles partial initialization.
        unsafe {
            check(ghostty_render_state_new(allocator, &raw mut state.raw))?;
            check(ghostty_render_state_row_iterator_new(
                allocator,
                &raw mut state.rows,
            ))?;
            check(ghostty_render_state_row_cells_new(
                allocator,
                &raw mut state.cells,
            ))?;
        }
        Ok(state)
    }
    /// Capture terminal changes. Exclusive access prevents mutation during capture.
    /// # Errors
    /// Returns snapshot allocation or query failures.
    pub fn update(&mut self, terminal: &mut Terminal) -> Result<(), Error> {
        self.colors = terminal.colors.clone();
        let mut cursor_color = [0; 3];
        // SAFETY: Public terminal data key 20 writes one RGB value, or returns no value.
        let result = unsafe {
            ffi::ghostty_terminal_get(terminal.raw, 20, ptr::from_mut(&mut cursor_color).cast())
        };
        self.cursor_color = if result == 0 {
            Some(cursor_color)
        } else {
            None
        };
        self.alternate = terminal.active_screen()? != 0;
        self.cursor.size = size_of::<Cursor>();
        // SAFETY: All handles are owned and keys match render.h output types.
        unsafe {
            check(ghostty_render_state_update(self.raw, terminal.raw))?;
            query(self.raw, 1, &mut self.columns, ghostty_render_state_get)?;
            query(self.raw, 2, &mut self.row_count, ghostty_render_state_get)?;
            query(self.raw, 5, &mut self.background, ghostty_render_state_get)?;
            query(self.raw, 6, &mut self.foreground, ghostty_render_state_get)?;
            query(self.raw, 9, &mut self.palette, ghostty_render_state_get)?;
            query(self.raw, 18, &mut self.cursor, ghostty_render_state_get)?;
            query(self.raw, 4, &mut self.rows, ghostty_render_state_get)
        }
    }
    /// Visit every captured row for an explicit native grid mutation.
    /// # Errors
    /// Returns a public render-state option error.
    pub fn visit_all(&mut self) -> Result<(), Error> {
        let full = 2_u32;
        // SAFETY: Public render.h option 0 accepts GhosttyRenderStateDirty.
        unsafe {
            check(ghostty_render_state_set(
                self.raw,
                0,
                ptr::from_ref(&full).cast(),
            ))
        }
    }
    /// Read the complete pen of a cell on the selected row, preserving indexed colours.
    /// # Errors
    /// Returns an invalid cell or style error.
    pub fn cell_rendition(&mut self, column: u16) -> Result<crate::rendition::Rendition, Error> {
        let mut style = ffi::Style {
            size: size_of::<ffi::Style>(),
            ..ffi::Style::default()
        };
        // SAFETY: The selected row is live and public key 2 accepts a sized GhosttyStyle.
        unsafe {
            check(ghostty_render_state_row_cells_select(self.cells, column))?;
            query(
                self.cells,
                2,
                &mut style,
                ghostty_render_state_row_cells_get,
            )?;
        }
        crate::rendition::Rendition::from_native(&style)
    }
    /// Advance to the next dirty row; clean rows are skipped by Ghostty.
    /// # Errors
    /// Returns a row query error.
    pub fn next_dirty_row(&mut self) -> Result<Option<u16>, Error> {
        let mut row = 0;
        // SAFETY: Iterators remain owned and snapshot cannot update during this borrow.
        unsafe {
            if !ghostty_render_state_row_iterator_next_dirty(self.rows, &raw mut row) {
                return Ok(None);
            }
            query(self.rows, 3, &mut self.cells, ghostty_render_state_row_get)?;
        }
        Ok(Some(row))
    }
    /// Select any captured viewport row for a cold native grid operation.
    /// # Errors
    /// Returns an invalid row or public iterator error.
    pub fn select_row(&mut self, index: u16) -> Result<(), Error> {
        if index >= self.row_count {
            return Err(Error(-1));
        }
        // SAFETY: Public getter rewinds the owned iterator; all reads use this stable snapshot.
        unsafe {
            query(self.raw, 4, &mut self.rows, ghostty_render_state_get)?;
            for _ in 0..=index {
                if !ghostty_render_state_row_iterator_next(self.rows) {
                    return Err(Error(-1));
                }
            }
            query(self.rows, 3, &mut self.cells, ghostty_render_state_row_get)
        }
    }
    /// Flags for the selected dirty row: wrap=1, continuation=2, prompt=4.
    /// # Errors
    /// Returns a raw row or flag query error.
    pub fn row_flags(&self) -> Result<u8, Error> {
        let mut row = 0_u64;
        let mut flags = 0;
        // SAFETY: RAW row key 2 writes a packed u64 row; keys 1/2/6 write bool.
        unsafe {
            query(self.rows, 2, &mut row, ghostty_render_state_row_get)?;
            for (key, bit) in [(1, 1), (2, 2), (6, 4)] {
                let mut value = false;
                check(ffi::ghostty_row_get(
                    row,
                    key,
                    ptr::from_mut(&mut value).cast(),
                ))?;
                if value {
                    flags |= bit;
                }
            }
        }
        Ok(flags)
    }
    /// Read a cell on the selected row, including its entire UTF-8 grapheme.
    /// # Errors
    /// Returns invalid position or insufficient caller buffer capacity.
    pub fn cell(&mut self, column: u16, text: &mut [u8]) -> Result<(usize, u32, Style), Error> {
        let mut style = ffi::Style {
            size: size_of::<ffi::Style>(),
            ..ffi::Style::default()
        };
        let (mut raw, mut wide) = (0_u64, 0_u32);
        let (mut foreground, mut background) = (self.foreground, self.background);
        let mut buffer = Buffer {
            pointer: text.as_mut_ptr(),
            capacity: text.len(),
            len: 0,
        };
        // SAFETY: Buffer describes writable caller storage; literal keys match the C header.
        unsafe {
            check(ghostty_render_state_row_cells_select(self.cells, column))?;
            query(self.cells, 1, &mut raw, ghostty_render_state_row_cells_get)?;
            query(
                self.cells,
                2,
                &mut style,
                ghostty_render_state_row_cells_get,
            )?;
            query(
                self.cells,
                9,
                &mut buffer,
                ghostty_render_state_row_cells_get,
            )?;
            check(ffi::ghostty_cell_get(
                raw,
                3,
                ptr::from_mut(&mut wide).cast(),
            ))?;
            let _ = query(
                self.cells,
                5,
                &mut background,
                ghostty_render_state_row_cells_get,
            );
            let _ = query(
                self.cells,
                6,
                &mut foreground,
                ghostty_render_state_row_cells_get,
            );
        }
        let underline_color = self.underline_color(&style, foreground);
        Ok((
            buffer.len,
            wide,
            Style {
                foreground,
                background,
                underline_color,
                underline: style.underline,
                flags: u8::from(style.bold)
                    | (u8::from(style.italic) << 1)
                    | (u8::from(style.inverse) << 2)
                    | (u8::from(style.invisible) << 3)
                    | (u8::from(style.strike) << 4),
            },
        ))
    }
    fn underline_color(&self, style: &ffi::Style, foreground: [u8; 3]) -> [u8; 3] {
        let [r, g, b, ..] = style.underline_color.value;
        match style.underline_color.tag {
            1 => self
                .palette
                .get(usize::from(r))
                .copied()
                .unwrap_or(foreground),
            2 => [r, g, b],
            _ => foreground,
        }
    }
    /// Acknowledge only after a successful complete frame upload.
    /// # Errors
    /// Returns an error if the snapshot handle is invalid.
    pub fn clean(&mut self) -> Result<(), Error> {
        // SAFETY: Snapshot is exclusively borrowed and live.
        unsafe { check(ghostty_render_state_clean(self.raw)) }
    }
}
#[repr(C)]
struct Buffer {
    pointer: *mut u8,
    capacity: usize,
    len: usize,
}
unsafe fn query<T>(
    raw: Raw,
    key: u32,
    out: &mut T,
    get: unsafe extern "C" fn(Raw, u32, *mut c_void) -> i32,
) -> Result<(), Error> {
    // SAFETY: Internal callers pair each header key with its documented output type.
    unsafe { check(get(raw, key, ptr::from_mut(out).cast())) }
}
impl Drop for RenderState {
    fn drop(&mut self) {
        // SAFETY: These are sole owning handles; C permits null on partial initialization.
        unsafe {
            ghostty_render_state_row_cells_free(self.cells);
            ghostty_render_state_row_iterator_free(self.rows);
            ghostty_render_state_free(self.raw);
        }
    }
}
