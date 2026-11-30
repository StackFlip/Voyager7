//! Visible logical cell projection of the terminal-owned tracked selection.
use crate::screen::Screen;
#[cfg(test)]
use alloc::string::String;
// Independent states of one selection gesture.
#[allow(clippy::struct_excessive_bools)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Option<u32>,
    pub end: u32,
    pub dragging: bool,
    drag_origin: Option<(u32, u32)>,
    granularity: u8,
    moved: bool,
    /// A rectangular (block) selection: `anchor` and `end` are opposite
    /// corners of a block of logical columns, `cols` wide rows.
    pub rectangle: bool,
    pub cols: u16,
    /// Mark mode (`v7_toggle_mark_mode`): the keyboard moves the end,
    /// which is drawn with a box.
    pub mark: bool,
}
impl Selection {
    pub fn contains(self, index: u32) -> bool {
        let Some(anchor) = self.anchor else {
            return false;
        };
        if self.rectangle && self.cols != 0 {
            let cols = u32::from(self.cols);
            let (rows, columns) = self.block(anchor, cols);
            return rows.contains(&(index / cols)) && columns.contains(&(index % cols));
        }
        (anchor.min(self.end)..=anchor.max(self.end)).contains(&index)
    }
    /// A block's row and column ranges.
    fn block(
        self,
        anchor: u32,
        cols: u32,
    ) -> (
        core::ops::RangeInclusive<u32>,
        core::ops::RangeInclusive<u32>,
    ) {
        let (ar, ac) = (anchor / cols, anchor % cols);
        let (er, ec) = (self.end / cols, self.end % cols);
        (ar.min(er)..=ar.max(er), ac.min(ec)..=ac.max(ec))
    }
    /// The inclusive cell range for the terminal (`Terminal::select_shape`).
    pub fn range(self) -> Option<(u32, u32)> {
        self.anchor.map(|a| (a, self.end))
    }
    /// Begin a drag as a block (Alt or Ctrl+Alt held) or a stream.
    pub fn start_shape(&mut self, index: u32, rectangle: bool, cols: u16) {
        self.start(index);
        self.rectangle = rectangle;
        self.cols = cols;
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn start(&mut self, index: u32) {
        self.moved = false;
        self.drag_origin = None;
        self.granularity = 0;
        self.rectangle = false;
        self.mark = false;
        self.anchor = Some(index);
        self.end = index;
        self.dragging = true;
    }
    /// Select `start..=end` as the unit a drag extends (a double-clicked URL).
    pub fn span(&mut self, start: u32, end: u32) {
        self.anchor = Some(start);
        self.end = end;
        self.drag_origin = Some((start, end));
    }
    pub fn release(&mut self) {
        if self.dragging && self.granularity == 0 && !self.moved {
            self.clear();
        }
        self.dragging = false;
    }
    pub fn shift_extend(&mut self, index: u32, screen: &Screen, boundaries: &str) {
        self.moved = true;
        self.dragging = true;
        self.extend(index, screen, boundaries);
    }
    #[cfg(test)]
    pub fn expand(&mut self, screen: &Screen, line: bool) {
        self.expand_with_boundaries(screen, line, "\t '\"│`|:;,()[]{}<>$");
    }
    pub fn expand_with_boundaries(&mut self, screen: &Screen, line: bool, boundaries: &str) {
        let Some(anchor) = self.anchor else {
            return;
        };
        let cols = u32::from(screen.cols);
        let mut start = anchor;
        let mut end = anchor;
        if line {
            let mut row = anchor / cols;
            while row > 0
                && screen
                    .row_flags
                    .get(row as usize)
                    .is_some_and(|f| f & 2 != 0)
            {
                row -= 1;
            }
            start = row * cols;
            row = anchor / cols;
            while row + 1 < u32::from(screen.rows)
                && screen
                    .row_flags
                    .get(row as usize)
                    .is_some_and(|f| f & 1 != 0)
            {
                row += 1;
            }
            end = (row + 1) * cols - 1;
        } else {
            let word = |i: u32| word_cell(screen, i, boundaries);
            if word(anchor) {
                while start > 0
                    && word(start - 1)
                    && (start % cols != 0
                        || screen
                            .row_flags
                            .get((start / cols) as usize)
                            .is_some_and(|f| f & 2 != 0))
                {
                    start -= 1;
                }
                let limit = cols * u32::from(screen.rows);
                while end + 1 < limit
                    && word(end + 1)
                    && ((end + 1) % cols != 0
                        || screen
                            .row_flags
                            .get((end / cols) as usize)
                            .is_some_and(|f| f & 1 != 0))
                {
                    end += 1;
                }
            }
        }
        self.anchor = Some(start);
        self.end = end;
        self.drag_origin = Some((start, end));
        self.granularity = if line { 2 } else { 1 };
    }
    /// Mark mode's Ctrl+Left/Right from viewport cell `index`: the start of
    /// the previous or next word (`selection-word-chars`), across rows,
    /// stopping at the viewport's first or last cell.
    pub fn word_step(screen: &Screen, index: u32, forward: bool, boundaries: &str) -> u32 {
        let last = (u32::from(screen.cols) * u32::from(screen.rows)).saturating_sub(1);
        let word = |i: u32| word_cell(screen, i, boundaries);
        let mut i = index.min(last);
        if forward {
            while i < last && word(i) {
                i += 1;
            }
            while i < last && !word(i) {
                i += 1;
            }
        } else {
            while i > 0 && !word(i - 1) {
                i -= 1;
            }
            while i > 0 && word(i - 1) {
                i -= 1;
            }
        }
        i
    }
    /// Extend from the original unit, including both edges when direction reverses.
    pub fn extend(&mut self, index: u32, screen: &Screen, boundaries: &str) {
        self.moved |= self.anchor != Some(index);
        let Some((start, end)) = self.drag_origin else {
            self.end = index;
            return;
        };
        let mut target = Self::default();
        target.start(index);
        target.expand_with_boundaries(screen, self.granularity == 2, boundaries);
        if index < start {
            self.anchor = Some(end);
            self.end = target.anchor.unwrap_or(index);
        } else {
            self.anchor = Some(start);
            self.end = target.end;
        }
    }
    #[cfg(test)]
    pub fn text(self, screen: &Screen, output: &mut String) -> Result<(), ()> {
        self.text_with_trim(screen, output, true)
    }
    #[cfg(test)]
    pub fn text_with_trim(
        self,
        screen: &Screen,
        output: &mut String,
        trim: bool,
    ) -> Result<(), ()> {
        output.clear();
        let Some(anchor) = self.anchor else {
            return Ok(());
        };
        let start = anchor.min(self.end);
        let end = anchor.max(self.end);
        let cols = u32::from(screen.cols);
        for index in start..=end {
            let cell = screen.cells.get(index as usize).ok_or(())?;
            let text = if cell.wide == 2 || cell.wide == 3 {
                ""
            } else if cell.text.is_empty() {
                " "
            } else {
                &cell.text
            };
            if output.len() + text.len() + 2 > output.capacity() {
                return Err(());
            }
            output.push_str(text);
            if index == end || (index + 1) % cols == 0 {
                let wrapped = screen
                    .row_flags
                    .get((index / cols) as usize)
                    .is_some_and(|f| f & 1 != 0);
                if !wrapped || index == end {
                    if trim || output.trim().is_empty() {
                        output.truncate(output.trim_end_matches(' ').len());
                    }
                    if index != end {
                        output.push_str("\r\n");
                    }
                }
            }
        }
        Ok(())
    }
}
/// A cell of a word: not a `selection-word-chars` boundary, not empty; a
/// wide character's spacer belongs to its word.
fn word_cell(screen: &Screen, index: u32, boundaries: &str) -> bool {
    screen.cells.get(index as usize).is_some_and(|c| {
        c.wide == 2
            || c.text
                .chars()
                .next()
                .is_some_and(|c| c != '\0' && !boundaries.contains(c))
    })
}
