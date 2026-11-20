//! Replay of trusted classic-console text: the same bytes the native console
//! accepted are applied to the viewport frame and re-expressed as VT, so rows
//! that scroll away reach the terminal without ever being read back.
use crate::{Cell, Snapshot, attributes::Attributes};
use alloc::string::String;
use core::fmt::Write;

/// Cursor and pen of one streamed epoch, relative to the viewport frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stream {
    column: u16,
    row: u16,
    attributes: u16,
    defaults: u16,
    /// Row advances since the last `take_rows`, for the listener's pacing.
    rows: u32,
}
impl Stream {
    /// `frame` is a viewport projection whose cursor lies inside it.
    #[must_use]
    pub fn new(frame: &Snapshot, attributes: u16, defaults: u16) -> Option<Self> {
        if frame.validate().is_err()
            || frame.viewport.columns() != frame.columns
            || frame.viewport.rows() != frame.rows
        {
            return None;
        }
        Some(Self {
            column: frame.cursor.column,
            row: frame.cursor.row,
            attributes,
            defaults,
            rows: 0,
        })
    }
    pub fn take_rows(&mut self) -> u32 {
        core::mem::take(&mut self.rows)
    }
    /// Apply processed, wrapped output to `frame` and append the equivalent VT.
    /// The caller filters input with `v7_hook::legacy::replayable`; any other unit is ignored.
    /// # Errors
    /// Fails only if the frame no longer matches the geometry this stream started with.
    pub fn write(
        &mut self,
        frame: &mut Snapshot,
        text: &[u8],
        output: &mut String,
    ) -> Result<(), crate::Error> {
        let (width, height) = (frame.columns, frame.rows);
        if self.column >= width
            || self.row >= height
            || frame.cells.len() != usize::from(width) * usize::from(height)
        {
            return Err(crate::Error::Dimensions);
        }
        if text.is_empty() {
            return Ok(());
        }
        let _ = write!(
            output,
            "\x1b[?7l\x1b[{};{}H{}",
            self.row + 1,
            self.column + 1,
            Attributes {
                value: self.attributes,
                defaults: self.defaults,
            }
        );
        let mut remaining = text.iter();
        while let Some(&byte) = remaining.next() {
            match byte {
                10 => {
                    self.column = 0;
                    self.line(frame, output, remaining.as_slice());
                }
                13 => {
                    self.column = 0;
                    output.push('\r');
                }
                8 => {
                    if self.column != 0 {
                        self.column -= 1;
                        output.push('\x08');
                    }
                }
                32..=126 => {
                    let index =
                        usize::from(self.row) * usize::from(width) + usize::from(self.column);
                    if let Some(cell) = frame.cells.get_mut(index) {
                        *cell = Cell {
                            character: u16::from(byte),
                            attributes: self.attributes,
                        };
                    }
                    output.push(char::from(byte));
                    if self.column + 1 == width {
                        // The native cursor wraps at once; a terminal would defer it.
                        self.column = 0;
                        self.line(frame, output, remaining.as_slice());
                    } else {
                        self.column += 1;
                    }
                }
                _ => {}
            }
        }
        output.push_str("\x1b[0m\x1b[?7h");
        frame.cursor.column = self.column;
        frame.cursor.row = self.row;
        Ok(())
    }
    fn line(&mut self, frame: &mut Snapshot, output: &mut String, remaining: &[u8]) {
        self.rows = self.rows.saturating_add(1);
        output.push_str("\r\n");
        if self.row + 1 < frame.rows {
            self.row += 1;
            return;
        }
        let width = usize::from(frame.columns);
        frame.cells.copy_within(width.., 0);
        // Consecutive printable bytes in this transaction immediately replace
        // the start of the new row. Materialize only its surviving blanks.
        let overwritten = remaining
            .iter()
            .take(width)
            .take_while(|&&b| (32..=126).contains(&b))
            .count();
        if overwritten == width {
            return;
        }
        let start = frame.cells.len() - width + overwritten;
        for cell in frame.cells.iter_mut().skip(start) {
            *cell = Cell {
                character: 32,
                attributes: self.attributes,
            };
        }
        // A blank in a pen with the default background looks like an erased cell
        // and must stay one: written, it would reflow as text (see `Diff`).
        if self.attributes & 0xC0F0 == self.defaults & 0xF0 {
            if overwritten != 0 {
                let _ = write!(output, "\x1b[{}G", overwritten + 1);
            }
            output.push_str("\x1b[K\r");
            return;
        }
        // The native row arrives as blanks in the pen. Write the same cells rather
        // than leave the terminal's unwritten ones: a blank and its repetitions.
        if overwritten != 0 {
            let _ = write!(output, "\x1b[{}G", overwritten + 1);
        }
        output.push(' ');
        if width - overwritten > 1 {
            let _ = write!(output, "\x1b[{}b", width - overwritten - 1);
        }
        output.push('\r');
    }
}
