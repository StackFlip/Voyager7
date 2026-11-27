//! Visible logical cell projection of the terminal-owned tracked selection.
use crate::screen::Screen;
#[cfg(test)]
use alloc::string::String;
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Option<u32>,
    pub end: u32,
    pub dragging: bool,
    drag_origin: Option<(u32, u32)>,
    granularity: u8,
    moved: bool,
}
impl Selection {
    pub fn contains(self, index: u32) -> bool {
        self.anchor
            .is_some_and(|a| (a.min(self.end)..=a.max(self.end)).contains(&index))
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn start(&mut self, index: u32) {
        self.moved = false;
        self.drag_origin = None;
        self.granularity = 0;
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
            let word = |i: u32| {
                screen.cells.get(i as usize).is_some_and(|c| {
                    c.wide == 2
                        || c.text
                            .chars()
                            .next()
                            .is_some_and(|c| c != '\0' && !boundaries.contains(c))
                })
            };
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
