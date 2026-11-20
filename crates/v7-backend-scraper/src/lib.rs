//! Bounded console snapshots and allocation-free snapshot-to-VT conversion.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
mod diff;
use alloc::{vec, vec::Vec};
pub use diff::{Diff, Hints};

/// Caps bound scan work and snapshot storage (4 MiB per snapshot).
pub const CELLS_MAX: usize = 1_048_576;
pub const COLUMNS_MAX: u16 = 512;
pub const ROWS_MAX: u16 = 32_767;
pub const LEADING: u16 = 0x0100;
pub const TRAILING: u16 = 0x0200;

/// WCHAR and WORD from `CHAR_INFO`; colour nibbles use Windows BGR ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct Cell {
    pub character: u16,
    pub attributes: u16,
}
impl Default for Cell {
    fn default() -> Self {
        Self {
            character: 32,
            attributes: 7,
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Dimensions,
    OutputLimit,
    MissingHistory,
    ScrollLimit,
    ResizeScroll,
}
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "scraper: {self:?}")
    }
}
impl core::error::Error for Error {}

/// Inclusive console buffer coordinates, like `SMALL_RECT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: u16,
    pub top: u16,
    pub right: u16,
    pub bottom: u16,
}
impl Rect {
    #[must_use]
    pub fn columns(self) -> u16 {
        self.right - self.left + 1
    }
    /// # Panics
    /// Requires a validated snapshot and a row inside the viewport.
    #[must_use]
    #[allow(clippy::indexing_slicing)] // Bounds are asserted before the slice.
    pub fn rows(self) -> u16 {
        self.bottom - self.top + 1
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Block,
    Underline,
    Bar,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub column: u16,
    pub row: u16,
    pub visible: bool,
    pub shape: Shape,
    pub blinking: bool,
    /// Raw Console API size; None for VT-native snapshots.
    pub size: Option<u32>,
}
/// Full buffer storage; only the inclusive viewport is emitted. Mutate in place.
#[derive(Debug, Clone)]
pub struct Snapshot {
    pub cells: Vec<Cell>,
    pub columns: u16,
    pub rows: u16,
    pub viewport: Rect,
    pub cursor: Cursor,
    /// RGB triples indexed in Windows colour order, not ANSI order.
    pub palette: [[u8; 3]; 16],
    /// Attributes the console gives to the next written cell and to rows it scrolls in.
    pub attributes: u16,
}
impl Snapshot {
    /// Allocate only at initialization or explicit reconfiguration.
    /// # Errors
    /// Rejects zero dimensions and dimensions exceeding the named caps.
    pub fn new(columns: u16, rows: u16) -> Result<Self, Error> {
        let count = usize::from(columns) * usize::from(rows);
        if columns == 0
            || columns > COLUMNS_MAX
            || rows == 0
            || rows > ROWS_MAX
            || count > CELLS_MAX
        {
            return Err(Error::Dimensions);
        }
        let mut palette = [[0; 3]; 16];
        for (i, rgb) in palette.iter_mut().enumerate() {
            let low = if i & 8 == 0 { 0 } else { 85 };
            *rgb = [
                low + if i & 4 == 0 { 0 } else { 170 },
                low + if i & 2 == 0 { 0 } else { 170 },
                low + if i & 1 == 0 { 0 } else { 170 },
            ];
        }
        Ok(Self {
            cells: vec![Cell::default(); count],
            columns,
            rows,
            viewport: Rect {
                left: 0,
                top: 0,
                right: columns - 1,
                bottom: rows - 1,
            },
            cursor: Cursor {
                column: 0,
                row: 0,
                visible: true,
                shape: Shape::Block,
                blinking: false,
                size: None,
            },
            palette,
            attributes: 7,
        })
    }
    /// # Errors
    /// Returns an error for inconsistent public snapshot metadata.
    pub fn validate(&self) -> Result<(), Error> {
        let v = self.viewport;
        if self.columns == 0
            || self.columns > COLUMNS_MAX
            || self.rows == 0
            || self.rows > ROWS_MAX
            || self.cells.len() > CELLS_MAX
            || self.cells.len() != usize::from(self.columns) * usize::from(self.rows)
            || v.left > v.right
            || v.top > v.bottom
            || v.right >= self.columns
            || v.bottom >= self.rows
            || self.cursor.column >= self.columns
            || self.cursor.row >= self.rows
        {
            return Err(Error::Dimensions);
        }
        Ok(())
    }
    /// Copy the visible native projection into an initialized viewport-sized frame.
    /// Native window movement is independent of the terminal's geometry epoch.
    /// # Errors
    /// Rejects invalid snapshots or a target with different viewport dimensions.
    pub fn project(&self, target: &mut Self) -> Result<(), Error> {
        self.validate()?;
        target.validate()?;
        let width = self.viewport.columns();
        let height = self.viewport.rows();
        if target.columns != width || target.rows != height {
            return Err(Error::Dimensions);
        }
        for row in 0..height {
            let start = usize::from(row) * usize::from(width);
            target
                .cells
                .get_mut(start..start + usize::from(width))
                .ok_or(Error::Dimensions)?
                .copy_from_slice(self.row(row));
        }
        let inside = self.cursor.column >= self.viewport.left
            && self.cursor.column <= self.viewport.right
            && self.cursor.row >= self.viewport.top
            && self.cursor.row <= self.viewport.bottom;
        target.cursor = self.cursor;
        target.cursor.column = if inside {
            self.cursor.column - self.viewport.left
        } else {
            0
        };
        target.cursor.row = if inside {
            self.cursor.row - self.viewport.top
        } else {
            0
        };
        target.cursor.visible &= inside;
        target.palette = self.palette;
        target.attributes = self.attributes;
        target.validate()
    }
    /// # Panics
    /// Requires a validated snapshot and a row inside the viewport.
    #[must_use]
    #[allow(clippy::indexing_slicing)] // Bounds are asserted before the slice.
    pub fn row(&self, row: u16) -> &[Cell] {
        assert!(row < self.viewport.rows());
        let start = usize::from(row + self.viewport.top) * usize::from(self.columns)
            + usize::from(self.viewport.left);
        let end = start + usize::from(self.viewport.columns());
        assert!(end <= self.cells.len());
        &self.cells[start..end]
    }
}
/// Windows BGR colour index to ANSI RGB colour index (involution).
#[must_use]
pub const fn ansi(index: u16) -> u16 {
    (index & 0b1010) | ((index & 1) << 2) | ((index & 4) >> 2)
}

pub mod clock;
pub mod input;
pub mod notices;

pub mod acquisition;

pub mod cwd;

pub mod ownership;

pub mod attributes;

pub mod screen;
pub mod stream;
pub mod title;
