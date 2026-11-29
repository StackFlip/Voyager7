//! Initialization-only adapter for the existing deterministic VT snapshot format.
use alloc::{string::String, vec::Vec};
#[derive(Debug, Clone)]
pub struct Cell {
    pub text: String,
    pub wide: u8,
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub style: v7_vt::render::Style,
}
#[derive(Debug)]
pub struct Screen {
    pub colors: v7_core::colors::Colors,
    pub foreground: [u8; 3],
    pub background: [u8; 3],
    pub cursor_color: Option<[u8; 3]>,
    pub cols: u16,
    pub rows: u16,
    pub cells: Vec<Cell>,
    pub row_flags: Vec<u8>,
    pub alternate: bool,
    pub dirty: Vec<bool>,
    pub cursor: v7_vt::render::Cursor,
    /// Kitty images to draw, in drawing order (ADR 0017).
    pub images: Vec<v7_vt::render::Placement>,
    /// The last update changed `images`.
    pub images_changed: bool,
}
impl Screen {
    pub fn capture(state: &mut v7_vt::render::RenderState) -> Result<Self, ()> {
        let cols = state.columns;
        let rows = state.row_count;
        if cols == 0 || rows == 0 || cols > 256 {
            return Err(());
        }
        let mut screen = Self {
            colors: state.colors.clone(),
            foreground: state.foreground,
            background: state.background,
            cursor_color: state.cursor_color,
            cols,
            rows,
            cells: (0..usize::from(cols) * usize::from(rows))
                .map(|_| Cell {
                    text: String::with_capacity(256),
                    wide: 0,
                    foreground: [192; 3],
                    background: [0; 3],
                    style: v7_vt::render::Style::default(),
                })
                .collect(),
            cursor: state.cursor,
            row_flags: alloc::vec![0; usize::from(rows)],
            alternate: state.alternate,
            dirty: alloc::vec![true; usize::from(rows)],
            images: Vec::new(),
            images_changed: true,
        };
        screen.update(state)?;
        screen.dirty.fill(true);
        // A fresh screen draws the current list even if it did not change.
        screen.images.clone_from(&state.placements);
        screen.images_changed = true;
        Ok(screen)
    }
    /// Copy dirty rows from the render state. Returns true when the VT grid
    /// size changed without a window resize (DECCOLM with mode 40 switches
    /// between 80 and 132 columns); the screen is then re-captured at the new
    /// size and the caller must rebuild its geometry and frame.
    pub fn update(&mut self, state: &mut v7_vt::render::RenderState) -> Result<bool, ()> {
        if (state.columns, state.row_count) != (self.cols, self.rows) {
            *self = Self::capture(state)?;
            return Ok(true);
        }
        let surface_changed = self.foreground != state.foreground
            || self.background != state.background
            || self.alternate != state.alternate;
        self.colors = state.colors.clone();
        self.foreground = state.foreground;
        self.background = state.background;
        self.cursor_color = state.cursor_color;
        self.cursor = state.cursor;
        self.alternate = state.alternate;
        self.images_changed = state.placements_changed;
        if state.placements_changed {
            self.images.clone_from(&state.placements);
        }
        self.dirty.fill(surface_changed);
        while let Some(row) = state.next_dirty_row().map_err(|_| ())? {
            let flags = state.row_flags().map_err(|_| ())?;
            let previous_flags = self.row_flags.get_mut(usize::from(row)).ok_or(())?;
            let mut changed = surface_changed || *previous_flags != flags;
            *previous_flags = flags;
            for column in 0..self.cols {
                let mut text = [0; 256];
                let (len, wide, style) = state.cell(column, &mut text).map_err(|_| ())?;
                let cell = self
                    .cells
                    .get_mut(usize::from(row) * usize::from(self.cols) + usize::from(column))
                    .ok_or(())?;
                let text = core::str::from_utf8(text.get(..len).ok_or(())?).map_err(|_| ())?;
                // A kitty placeholder cell shows part of an image, not a glyph.
                let text = if text.starts_with('\u{10EEEE}') {
                    ""
                } else {
                    text
                };
                let wide = u8::try_from(wide).map_err(|_| ())?;
                if cell.text != text || cell.wide != wide || cell.style != style {
                    changed = true;
                    cell.text.clear();
                    cell.text.push_str(text);
                    cell.wide = wide;
                    cell.style = style;
                }
                let (fg, bg) = if style.inverse() {
                    (style.background, style.foreground)
                } else {
                    (style.foreground, style.background)
                };
                cell.foreground = if style.invisible() { bg } else { fg };
                cell.background = bg;
            }
            *self.dirty.get_mut(usize::from(row)).ok_or(())? = changed;
        }
        Ok(false)
    }
}

impl Screen {
    // Unambiguous full key: lengths delimit text; all rendered attributes follow.
    pub fn row_key(&self, row: u16, key: &mut Vec<u8>) -> Result<(), ()> {
        key.clear();
        for cell in self
            .cells
            .chunks_exact(usize::from(self.cols))
            .nth(usize::from(row))
            .ok_or(())?
        {
            assert!(cell.text.len() <= 256);
            key.extend_from_slice(
                &u16::try_from(cell.text.len())
                    .map_err(|_| ())?
                    .to_le_bytes(),
            );
            key.extend_from_slice(cell.text.as_bytes());
            key.push(cell.wide);
            key.extend_from_slice(&cell.foreground);
            key.extend_from_slice(&cell.background);
            key.extend_from_slice(&cell.style.underline_color);
            key.extend_from_slice(&cell.style.underline.to_le_bytes());
            key.extend_from_slice(&[
                u8::from(cell.style.bold()),
                u8::from(cell.style.italic()),
                u8::from(cell.style.invisible()),
                u8::from(cell.style.strike()),
            ]);
        }
        Ok(())
    }
}

impl Screen {
    pub fn context(&self, row: u16) -> v7_text::bidi::Context<'_> {
        let linked = |left: u16, right: u16| {
            !self.alternate
                && self
                    .row_flags
                    .get(usize::from(left))
                    .is_some_and(|f| f & 1 != 0)
                && self
                    .row_flags
                    .get(usize::from(right))
                    .is_some_and(|f| f & 2 != 0)
        };
        let edge = |row: u16, last: bool| {
            let cells = self
                .cells
                .chunks_exact(usize::from(self.cols))
                .nth(usize::from(row))?;
            let cell = if last {
                cells.iter().rev().find(|c| c.wide != 2 && c.wide != 3)
            } else {
                cells.first()
            }?;
            Some(cell.text.as_str())
        };
        v7_text::bidi::Context {
            before: if row > 0 && linked(row - 1, row) {
                edge(row - 1, true)
            } else {
                None
            },
            after: if row + 1 < self.rows && linked(row, row + 1) {
                edge(row + 1, false)
            } else {
                None
            },
        }
    }
}

impl Screen {
    // Ghostty can allocate several VT cells to one Unicode grapheme. Reassemble
    // logical text before resolving fonts, retaining the VT's cell allocation.
    pub fn visit_font_clusters(
        &self,
        dirty_only: bool,
        mut visit: impl FnMut(&str) -> Result<(), ()>,
    ) -> Result<(), ()> {
        use v7_text::UnicodeSegmentation;
        let mut bytes = [0_u8; 16 * 1024];
        for (row, dirty) in self
            .cells
            .chunks_exact(usize::from(self.cols))
            .zip(&self.dirty)
        {
            if dirty_only && (!dirty || row.iter().all(|cell| cell.text.is_ascii())) {
                continue;
            }
            let mut len = 0;
            for cell in row.iter().filter(|c| c.wide != 2 && c.wide != 3) {
                let text = if cell.text.is_empty() {
                    " "
                } else {
                    &cell.text
                };
                let end = len + text.len();
                bytes
                    .get_mut(len..end)
                    .ok_or(())?
                    .copy_from_slice(text.as_bytes());
                len = end;
            }
            let text = core::str::from_utf8(bytes.get(..len).ok_or(())?).map_err(|_| ())?;
            for cluster in text.graphemes(true) {
                visit(cluster)?;
            }
        }
        Ok(())
    }
}
