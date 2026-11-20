//! Explicit native fills remain visible even when the hidden console already held blanks.
use alloc::string::String;
use core::fmt::Write;
use v7_vt::{Terminal, render::RenderState};
const ROW_BYTES: usize = 128 * 1024;
#[derive(Clone, Copy)]
pub(super) struct Fill {
    pub(super) column: u16,
    pub(super) row: u16,
    pub(super) count: u32,
    pub(super) width: u16,
    pub(super) top: u16,
    pub(super) value: u16,
    pub(super) attributes: bool,
}
#[derive(Clone, Copy)]
pub(super) struct Scroll {
    pub(super) source: [i16; 4],
    pub(super) clip: [i16; 4],
    pub(super) destination: [i16; 2],
    pub(super) character: u16,
    pub(super) attributes: u16,
    pub(super) width: u16,
    pub(super) height: u16,
    pub(super) top: u16,
    pub(super) left: u16,
}
pub(super) struct Grid {
    state: RenderState,
    bytes: String,
    defaults: u16,
}
impl Grid {
    pub(super) fn new(defaults: u16) -> Result<Self, u32> {
        Ok(Self {
            state: RenderState::new().map_err(|_| 8_u32)?,
            bytes: String::with_capacity(ROW_BYTES),
            defaults,
        })
    }
    pub(super) fn fill(
        &mut self,
        terminal: &mut Terminal,
        fill: Fill,
        mut send: impl FnMut(&[u8]) -> Result<(), u32>,
    ) -> Result<(), u32> {
        if fill.width == 0 || fill.column >= fill.width {
            return Err(87);
        }
        self.state.update(terminal).map_err(|_| 8_u32)?;
        self.state.visit_all().map_err(|_| 87_u32)?;
        let cursor = self.state.cursor;
        let pen = terminal.rendition().map_err(|_| 87_u32)?;
        let wrap = terminal.mode(7);
        let mut touched = NO_ROWS;
        while let Some(row) = self.state.next_dirty_row().map_err(|_| 87_u32)? {
            self.bytes.clear();
            self.bytes.push_str("\x1b[?7l");
            self.row(row, fill)?;
            assert!(self.bytes.len() <= ROW_BYTES);
            mark(&mut touched, row, self.bytes.len() > 5);
            terminal.write(self.bytes.as_bytes());
            send(self.bytes.as_bytes())?;
        }
        self.bytes.clear();
        write!(
            self.bytes,
            "\x1b[{};{}H{pen}\x1b[?7{}",
            cursor.row + 1,
            cursor.column + 1,
            if wrap { 'h' } else { 'l' }
        )
        .map_err(|_| 8_u32)?;
        terminal.write(self.bytes.as_bytes());
        send(self.bytes.as_bytes())?;
        self.state.clean().map_err(|_| 87_u32)?;
        self.erase_padding(terminal, &touched, send)
    }
    pub(super) fn scroll(
        &mut self,
        terminal: &mut Terminal,
        scroll: Scroll,
        mut send: impl FnMut(&[u8]) -> Result<(), u32>,
    ) -> Result<(), u32> {
        self.state.update(terminal).map_err(|_| 8_u32)?;
        let cursor = self.state.cursor;
        let pen = terminal.rendition().map_err(|_| 87_u32)?;
        let wrap = terminal.mode(7);
        let mut touched = NO_ROWS;
        for row in 0..self.state.row_count {
            self.bytes.clear();
            self.bytes.push_str("\x1b[?7l");
            self.scroll_row(row, scroll)?;
            assert!(self.bytes.len() <= ROW_BYTES);
            mark(&mut touched, row, self.bytes.len() > 5);
            terminal.write(self.bytes.as_bytes());
            send(self.bytes.as_bytes())?;
        }
        self.bytes.clear();
        write!(
            self.bytes,
            "\x1b[{};{}H{pen}\x1b[?7{}",
            cursor.row + 1,
            cursor.column + 1,
            if wrap { 'h' } else { 'l' }
        )
        .map_err(|_| 8_u32)?;
        terminal.write(self.bytes.as_bytes());
        send(self.bytes.as_bytes())?;
        self.state.clean().map_err(|_| 87_u32)?;
        self.erase_padding(terminal, &touched, send)
    }
    /// Erase the default blanks that end each viewport row before a VT-owned reflow.
    ///
    /// Native acquisition writes every console cell, so a cmd row arrives padded
    /// to the console width with spaces. The UI reflows VT-owned text on resize,
    /// and Ghostty reflows written spaces as text: narrowing would wrap every
    /// row, push the whole screen into history and leave the cursor at the
    /// origin. A blank that shows only the default background looks the same as
    /// an erased cell, which reflow trims. The model and the UI get the same bytes.
    pub(super) fn erase_trailing_blanks(
        &mut self,
        terminal: &mut Terminal,
        send: impl FnMut(&[u8]) -> Result<(), u32>,
    ) -> Result<(), u32> {
        self.erase_padding(terminal, &[u64::MAX; 4], send)
    }
    /// `erase_trailing_blanks` for the rows set in `rows`. The native fills and
    /// copies below paint default blanks as text, and so does acquisition; rows
    /// that scroll into history keep that padding, where only this is erased
    /// before the next VT-owned narrowing would reflow it.
    fn erase_padding(
        &mut self,
        terminal: &mut Terminal,
        rows: &Rows,
        mut send: impl FnMut(&[u8]) -> Result<(), u32>,
    ) -> Result<(), u32> {
        // Restoring the cursor afterwards would cancel a deferred wrap.
        if terminal.pending_wrap().map_err(|_| 87_u32)? {
            return Ok(());
        }
        self.state.update(terminal).map_err(|_| 8_u32)?;
        let cursor = self.state.cursor;
        let pen = terminal.rendition().map_err(|_| 87_u32)?;
        self.bytes.clear();
        let mut text = [0; 32];
        for row in 0..self.state.row_count {
            if !marked(rows, row) {
                continue;
            }
            self.state.select_row(row).map_err(|_| 87_u32)?;
            // A soft-wrapped row continues on the next one; reflow keeps its cells.
            if self.state.row_flags().map_err(|_| 87_u32)? & 1 != 0 {
                continue;
            }
            let mut end = self.state.columns;
            let mut written = false;
            while end > 0 {
                let (length, wide, _) = self.state.cell(end - 1, &mut text).map_err(|_| 87_u32)?;
                let blank = wide == 0 && matches!(text.get(..length), Some(b"" | b" "));
                if !blank
                    || !self
                        .state
                        .cell_rendition(end - 1)
                        .map_err(|_| 87_u32)?
                        .plain_blank()
                {
                    break;
                }
                written |= length != 0;
                end -= 1;
            }
            if written {
                write!(self.bytes, "\x1b[{};{}H\x1b[0m\x1b[K", row + 1, end + 1)
                    .map_err(|_| 8_u32)?;
            }
        }
        if !self.bytes.is_empty() {
            write!(
                self.bytes,
                "\x1b[{};{}H{pen}",
                cursor.row + 1,
                cursor.column + 1
            )
            .map_err(|_| 8_u32)?;
            assert!(self.bytes.len() <= ROW_BYTES);
            terminal.write(self.bytes.as_bytes());
            send(self.bytes.as_bytes())?;
        }
        self.state.clean().map_err(|_| 87_u32)
    }
    pub(super) fn native_cells(
        &mut self,
        terminal: &mut Terminal,
        payload: &[u8],
        mut send: impl FnMut(&[u8]) -> Result<(), u32>,
    ) -> Result<(), u32> {
        let word = |offset| -> Result<u16, u32> {
            Ok(u16::from_le_bytes(
                payload
                    .get(offset..offset + 2)
                    .ok_or(13_u32)?
                    .try_into()
                    .map_err(|_| 13_u32)?,
            ))
        };
        let column = word(0)?;
        let row = word(2)?;
        let cells = payload.get(4..).ok_or(13_u32)?;
        if !cells.len().is_multiple_of(4) {
            return Err(13);
        }
        let cursor = terminal.cursor_position().map_err(|_| 87_u32)?;
        let pen = terminal.rendition().map_err(|_| 87_u32)?;
        let wrap = terminal.mode(7);
        self.bytes.clear();
        self.bytes.push_str("\x1b[?7l");
        for index in 0..cells.len() / 4 {
            let character = word(4 + index * 4)?;
            let attributes = word(6 + index * 4)?;
            write!(
                self.bytes,
                "\x1b[{};{}H{}{}",
                row + 1,
                usize::from(column) + index + 1,
                v7_backend_scraper::attributes::Attributes {
                    value: attributes,
                    defaults: self.defaults
                },
                scalar(character)
            )
            .map_err(|_| 8_u32)?;
        }
        write!(
            self.bytes,
            "\x1b[{};{}H{pen}\x1b[?7{}",
            cursor.1 + 1,
            cursor.0 + 1,
            if wrap { 'h' } else { 'l' }
        )
        .map_err(|_| 8_u32)?;
        if self.bytes.len() > ROW_BYTES {
            return Err(87);
        }
        terminal.write(self.bytes.as_bytes());
        send(self.bytes.as_bytes())?;
        let mut touched = NO_ROWS;
        mark(&mut touched, row, cells.len() >= 4);
        self.erase_padding(terminal, &touched, send)
    }
    fn scroll_row(&mut self, row: u16, scroll: Scroll) -> Result<(), u32> {
        let dy = i32::from(scroll.destination[1]) - i32::from(scroll.source[1]);
        let dx = i32::from(scroll.destination[0]) - i32::from(scroll.source[0]);
        let y = i32::from(scroll.top) + i32::from(row);
        let source_y = y - dy;
        let selected = source_y >= i32::from(scroll.top)
            && source_y < i32::from(scroll.top) + i32::from(self.state.row_count);
        if selected {
            self.state
                .select_row(u16::try_from(source_y - i32::from(scroll.top)).map_err(|_| 87_u32)?)
                .map_err(|_| 87_u32)?;
        }
        for column in 0..self.state.columns {
            let x = i32::from(scroll.left) + i32::from(column);
            if !inside(x, y, scroll.clip) {
                continue;
            }
            let copy = inside(x - dx, source_y, scroll.source)
                && x - dx >= 0
                && source_y >= 0
                && x - dx < i32::from(scroll.width)
                && source_y < i32::from(scroll.height);
            if copy {
                let source_column = x - dx - i32::from(scroll.left);
                if !selected || source_column < 0 || source_column >= i32::from(self.state.columns)
                {
                    continue; // The producer follows with native-cell patches for these sources.
                }
                self.copy_cell(
                    row,
                    column,
                    u16::try_from(source_column).map_err(|_| 87_u32)?,
                )?;
            } else if inside(x, y, scroll.source) {
                write!(
                    self.bytes,
                    "\x1b[{};{}H{}{}",
                    row + 1,
                    column + 1,
                    v7_backend_scraper::attributes::Attributes {
                        value: scroll.attributes,
                        defaults: self.defaults
                    },
                    scalar(scroll.character)
                )
                .map_err(|_| 8_u32)?;
            }
        }
        Ok(())
    }
    fn copy_cell(&mut self, row: u16, column: u16, source: u16) -> Result<(), u32> {
        let mut text = [0; 32];
        let (length, wide, _) = self.state.cell(source, &mut text).map_err(|_| 87_u32)?;
        if wide == 2 {
            return Ok(());
        }
        write!(
            self.bytes,
            "\x1b[{};{}H{}",
            row + 1,
            column + 1,
            self.state.cell_rendition(source).map_err(|_| 87_u32)?
        )
        .map_err(|_| 8_u32)?;
        if length == 0 {
            self.bytes.push(' ');
        } else {
            self.bytes.push_str(
                core::str::from_utf8(text.get(..length).ok_or(87_u32)?).map_err(|_| 87_u32)?,
            );
        }
        Ok(())
    }
    fn row(&mut self, row: u16, fill: Fill) -> Result<(), u32> {
        let start = u32::from(fill.row) * u32::from(fill.width) + u32::from(fill.column);
        let end = start.checked_add(fill.count).ok_or(87_u32)?;
        for column in 0..self.state.columns.min(fill.width) {
            let index =
                (u32::from(fill.top) + u32::from(row)) * u32::from(fill.width) + u32::from(column);
            if index < start || index >= end {
                continue;
            }
            let mut text = [0; 32];
            let (length, wide, _) = self.state.cell(column, &mut text).map_err(|_| 87_u32)?;
            if fill.attributes && wide == 2 {
                continue;
            }
            write!(self.bytes, "\x1b[{};{}H", row + 1, column + 1).map_err(|_| 8_u32)?;
            if fill.attributes {
                write!(
                    self.bytes,
                    "{}",
                    v7_backend_scraper::attributes::Attributes {
                        value: fill.value,
                        defaults: self.defaults
                    }
                )
                .map_err(|_| 8_u32)?;
                if length == 0 {
                    self.bytes.push(' ');
                } else {
                    self.bytes.push_str(
                        core::str::from_utf8(text.get(..length).ok_or(87_u32)?)
                            .map_err(|_| 87_u32)?,
                    );
                }
            } else {
                write!(
                    self.bytes,
                    "{}{}",
                    self.state.cell_rendition(column).map_err(|_| 87_u32)?,
                    scalar(fill.value)
                )
                .map_err(|_| 8_u32)?;
            }
        }
        Ok(())
    }
}
/// One bit per viewport row; a console window has at most 200.
type Rows = [u64; 4];
const NO_ROWS: Rows = [0; 4];
fn mark(rows: &mut Rows, row: u16, set: bool) {
    if set && let Some(word) = rows.get_mut(usize::from(row / 64)) {
        *word |= 1 << (row % 64);
    }
}
fn marked(rows: &Rows, row: u16) -> bool {
    rows.get(usize::from(row / 64))
        .is_some_and(|word| word & (1 << (row % 64)) != 0)
}
fn scalar(unit: u16) -> char {
    if unit < 32 || unit == 127 {
        ' '
    } else {
        char::from_u32(u32::from(unit)).unwrap_or('\u{fffd}')
    }
}
fn inside(x: i32, y: i32, rect: [i16; 4]) -> bool {
    x >= i32::from(rect[0])
        && x <= i32::from(rect[2])
        && y >= i32::from(rect[1])
        && y <= i32::from(rect[3])
}
#[cfg(test)]
mod tests {
    use super::{Fill, Grid};
    use v7_vt::{ColorSource, Terminal};
    #[test]
    fn fills_erase_stale_native_blanks_and_preserve_untouched_vt() {
        let mut terminal = Terminal::new(8, 3).unwrap();
        terminal.write(b"\x1b[38;2;12;34;56mABCDEFGH\r\nnext\x1b[2;3H");
        let mut grid = Grid::new(7).unwrap();
        let fill = Fill {
            column: 2,
            row: 0,
            count: 3,
            width: 8,
            top: 0,
            value: 32,
            attributes: false,
        };
        grid.fill(&mut terminal, fill, |_| Ok(())).unwrap();
        assert_eq!(terminal.inspector_cell(0, 0).unwrap().text, "A");
        assert_eq!(terminal.inspector_cell(2, 0).unwrap().text, " ");
        assert_eq!(
            terminal.inspector_cell(4, 0).unwrap().foreground,
            ColorSource::Rgb([12, 34, 56])
        );
        assert_eq!(terminal.cursor_position().unwrap(), (2, 1));
        assert!(terminal.mode(7));
        grid.fill(
            &mut terminal,
            Fill {
                value: 0x1e,
                attributes: true,
                ..fill
            },
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(terminal.inspector_cell(2, 0).unwrap().text, " ");
        assert_eq!(
            terminal.inspector_cell(2, 0).unwrap().foreground,
            ColorSource::Palette(11)
        );
        assert_eq!(
            terminal.inspector_cell(0, 0).unwrap().foreground,
            ColorSource::Rgb([12, 34, 56])
        );
        grid.fill(
            &mut terminal,
            Fill {
                column: 0,
                count: 24,
                value: 32,
                ..fill
            },
            |_| Ok(()),
        )
        .unwrap();
        // Default blanks that end a row are erased, not written: they look the
        // same and do not reflow as text (padding_tests). Row 0 ends in the blue
        // cells of the coloured fill, so its blanks up to them stay written.
        for row in 0..3 {
            for col in 0..8 {
                let coloured = row == 0 && col < 5;
                assert_eq!(
                    terminal.inspector_cell(col, row).unwrap().text,
                    if coloured { " " } else { "" },
                    "{col},{row}"
                );
            }
        }
    }
}
#[cfg(test)]
mod scroll_tests {
    use super::{Grid, Scroll};
    use v7_vt::{ColorSource, Terminal};
    #[test]
    fn full_buffer_cls_and_clipped_scroll_follow_native_copy_then_fill_rules() {
        let mut terminal = Terminal::new(8, 3).unwrap();
        terminal.write(b"\x1b[31mfirst\r\n\x1b[38;2;12;34;56msecond\r\nthird\x1b[2;3H");
        let mut grid = Grid::new(7).unwrap();
        let scroll = Scroll {
            source: [0, 1, 7, 2],
            clip: [0, 0, 7, 7],
            destination: [0, 0],
            character: 32,
            attributes: 7,
            width: 8,
            height: 8,
            top: 0,
            left: 0,
        };
        grid.scroll(&mut terminal, scroll, |_| Ok(())).unwrap();
        assert_eq!(terminal.inspector_cell(0, 0).unwrap().text, "s");
        assert_eq!(
            terminal.inspector_cell(0, 0).unwrap().foreground,
            ColorSource::Rgb([12, 34, 56])
        );
        assert_eq!(terminal.inspector_cell(0, 1).unwrap().text, "t");
        assert_eq!(terminal.inspector_cell(0, 2).unwrap().text, "");
        assert_eq!(terminal.cursor_position().unwrap(), (2, 1));
        grid.scroll(
            &mut terminal,
            Scroll {
                source: [0, 0, 7, 7],
                destination: [0, -8],
                ..scroll
            },
            |_| Ok(()),
        )
        .unwrap();
        for y in 0..3 {
            for x in 0..8 {
                assert_eq!(terminal.inspector_cell(x, y).unwrap().text, "");
            }
        }
    }
}

#[cfg(test)]
mod native_patch_tests {
    use super::{Fill, Grid, Scroll};
    use v7_vt::{ColorSource, Terminal};
    #[test]
    fn outside_source_native_patch_preserves_other_truecolor_cells_and_pen() {
        let mut terminal = Terminal::new(8, 3).unwrap();
        terminal.write(b"\x1b[38;2;12;34;56mABCDEFGH\x1b[2;3H");
        let mut grid = Grid::new(7).unwrap();
        grid.scroll(
            &mut terminal,
            Scroll {
                source: [0, 5, 1, 5],
                clip: [0, 0, 7, 9],
                destination: [0, 0],
                character: 32,
                attributes: 7,
                width: 8,
                height: 10,
                top: 0,
                left: 0,
            },
            |_| Ok(()),
        )
        .unwrap();
        grid.native_cells(
            &mut terminal,
            &[0, 0, 0, 0, b'X', 0, 7, 0, b'Y', 0, 7, 0],
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(terminal.inspector_cell(0, 0).unwrap().text, "X");
        assert_eq!(terminal.inspector_cell(1, 0).unwrap().text, "Y");
        assert_eq!(terminal.inspector_cell(2, 0).unwrap().text, "C");
        assert_eq!(
            terminal.inspector_cell(2, 0).unwrap().foreground,
            ColorSource::Rgb([12, 34, 56])
        );
        assert_eq!(terminal.cursor_position().unwrap(), (2, 1));
        assert!(terminal.mode(7));
        grid.fill(
            &mut terminal,
            Fill {
                column: 0,
                row: 0,
                count: 2,
                width: 8,
                top: 0,
                value: 27,
                attributes: false,
            },
            |_| Ok(()),
        )
        .unwrap();
        assert_eq!(terminal.inspector_cell(0, 0).unwrap().text, " ");
        assert_eq!(terminal.inspector_cell(1, 0).unwrap().text, " ");
        assert_eq!(terminal.inspector_cell(2, 0).unwrap().text, "C");
    }
}

#[cfg(test)]
mod reflow_tests {
    use super::Grid;
    use alloc::{string::String, vec::Vec};
    use core::fmt::Write;
    use v7_vt::{ColorSource, Terminal};
    const CMD: [&str; 10] = [
        "Microsoft Windows [Version 6.1.7601]",
        "Copyright (c) 2009 Microsoft Corporation.  All rights reserved.",
        "",
        "C:\\v7>echo hello",
        "hello",
        "",
        "C:\\v7>echo uni-\u{e9}\u{4e2d}-ok",
        "uni-\u{e9}\u{4e2d}-ok",
        "",
        "C:\\v7>",
    ];
    /// The UI terminal on a Win7 VT-owned resize barrier (backend.rs, scraper.rs).
    fn ui(columns: u16, rows: u16) -> Terminal {
        let mut terminal = Terminal::new(columns, rows).unwrap();
        terminal.set_resize_pull_scrollback(false).unwrap();
        terminal.set_resize_reflow(true);
        terminal
    }
    /// Native acquisition paints every console row across the full width.
    fn native_cmd_screen(terminal: &mut Terminal) {
        let mut paint = String::from("\x1b[?7l");
        for y in 0..24 {
            let text = CMD.get(y).copied().unwrap_or("");
            let pad = 80 - text.chars().count() - text.chars().filter(|c| *c == '\u{4e2d}').count();
            write!(paint, "\x1b[{};1H\x1b[0m{text}{}", y + 1, " ".repeat(pad)).unwrap();
        }
        paint.push_str("\x1b[10;8H\x1b[31m\x1b[?7h");
        terminal.write(paint.as_bytes());
    }
    fn text(terminal: &Terminal, row: u16) -> String {
        let columns = terminal.size().unwrap().0;
        let mut line = String::new();
        for x in 0..columns {
            line.push_str(&terminal.inspector_cell(x, row).unwrap().text);
        }
        String::from(line.trim_end())
    }
    #[test]
    fn vt_owned_reflow_keeps_native_cmd_rows_and_cursor_on_screen() {
        let mut model = ui(80, 24);
        let mut screen = ui(80, 24);
        native_cmd_screen(&mut model);
        native_cmd_screen(&mut screen);
        let mut sent = Vec::new();
        Grid::new(7)
            .unwrap()
            .erase_trailing_blanks(&mut model, |bytes| {
                sent.extend_from_slice(bytes);
                Ok(())
            })
            .unwrap();
        screen.write(&sent);
        let mut red = ui(1, 1);
        red.write(b"\x1b[31m");
        let pen = red.rendition().unwrap();
        for terminal in [&mut model, &mut screen] {
            assert_eq!(terminal.cursor_position().unwrap(), (7, 9));
            assert!(terminal.mode(7));
            assert_eq!(terminal.rendition().unwrap(), pen);
            terminal.resize(66, 16).unwrap();
            assert_eq!(terminal.inspector_screen().scrollback_rows, 0);
            assert_eq!(terminal.cursor_position().unwrap(), (7, 9));
            for (y, line) in (0..).zip(CMD) {
                assert_eq!(text(terminal, y), line, "row {y}");
            }
            terminal.resize(108, 29).unwrap();
            assert_eq!(terminal.cursor_position().unwrap(), (7, 9));
            assert_eq!(text(terminal, 0), CMD[0]);
            assert_eq!(text(terminal, 10), "");
        }
    }
    #[test]
    fn coloured_and_inverse_blanks_stay_written() {
        let mut terminal = ui(8, 3);
        terminal.write(
            b"\x1b[?7lab\x1b[44m      \r\n\x1b[0mcd\x1b[7m      \r\n\x1b[0mef      \x1b[1;1H",
        );
        Grid::new(7)
            .unwrap()
            .erase_trailing_blanks(&mut terminal, |_| Ok(()))
            .unwrap();
        assert_eq!(terminal.inspector_cell(7, 0).unwrap().text, " ");
        assert_eq!(
            terminal.inspector_cell(7, 0).unwrap().background,
            ColorSource::Palette(4)
        );
        assert_eq!(terminal.inspector_cell(7, 1).unwrap().text, " ");
        assert_eq!(terminal.inspector_cell(1, 2).unwrap().text, "f");
        assert_eq!(terminal.inspector_cell(2, 2).unwrap().text, "");
        assert_eq!(terminal.cursor_position().unwrap(), (0, 0));
    }
}

#[cfg(test)]
mod padding_tests {
    use super::{Fill, Grid, Scroll};
    use alloc::{string::String, vec::Vec};
    use v7_vt::Terminal;
    fn ui(columns: u16, rows: u16) -> Terminal {
        let mut terminal = Terminal::new(columns, rows).unwrap();
        terminal.set_resize_pull_scrollback(false).unwrap();
        terminal.set_resize_reflow(true);
        terminal
    }
    fn wrapped(terminal: &Terminal) -> Vec<String> {
        terminal
            .dump()
            .unwrap()
            .lines()
            .filter(|line| line.starts_with("row ") && line.contains(" wrap=1 "))
            .map(String::from)
            .collect()
    }
    /// cmd's `cls` (a whole-buffer scroll) and a whole-screen fill paint default
    /// blanks. Rows that later scroll into history must not carry them as text,
    /// or a VT-owned narrowing wraps each one into a blank continuation row.
    #[test]
    fn cleared_rows_reach_history_without_padding() {
        let cls = Scroll {
            source: [0, 0, 19, 7],
            clip: [0, 0, 19, 7],
            destination: [0, -8],
            character: 32,
            attributes: 7,
            width: 20,
            height: 8,
            top: 0,
            left: 0,
        };
        let fill = Fill {
            column: 0,
            row: 0,
            count: 60,
            width: 20,
            top: 0,
            value: 32,
            attributes: false,
        };
        for clear in 0..2 {
            let mut terminal = ui(20, 3);
            terminal.write(b"first\r\nsecond\r\nthird\x1b[1;1H");
            let mut grid = Grid::new(7).unwrap();
            if clear == 0 {
                grid.scroll(&mut terminal, cls, |_| Ok(())).unwrap();
            } else {
                grid.fill(&mut terminal, fill, |_| Ok(())).unwrap();
            }
            for x in 0..20 {
                assert_eq!(terminal.inspector_cell(x, 0).unwrap().text.trim(), "");
            }
            terminal.write(b"\x1b[3;1Ha\r\nb\r\nc\r\nd");
            assert_eq!(terminal.inspector_screen().scrollback_rows, 3);
            terminal.resize(10, 3).unwrap();
            assert_eq!(wrapped(&terminal), Vec::<String>::new(), "clear {clear}");
            assert_eq!(
                terminal.inspector_screen().scrollback_rows,
                3,
                "clear {clear}"
            );
        }
    }
}
