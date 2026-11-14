//! Cold VT-to-native handoff. Unchanged VT cells retain their full renderer style.
use alloc::{vec, vec::Vec};
use v7_backend_scraper::{Cell, LEADING, TRAILING};
use v7_vt::{Terminal, render::RenderState};
use windows_sys::Win32::{
    Foundation::{GetLastError, HANDLE},
    System::Console::{
        CONSOLE_CURSOR_INFO, CONSOLE_SCREEN_BUFFER_INFO, COORD, GetConsoleCursorInfo,
        GetConsoleScreenBufferInfo, SetConsoleCursorInfo, SetConsoleCursorPosition,
        SetConsoleTextAttribute, WriteConsoleOutputW,
    },
};
const CELLS: usize = 512 * 200;
pub(super) struct Mirror {
    state: RenderState,
    cells: Vec<Cell>,
}
impl Mirror {
    pub(super) fn new() -> Result<Self, u32> {
        Ok(Self {
            state: RenderState::new().map_err(|_| 8_u32)?,
            cells: vec![Cell::default(); CELLS],
        })
    }
    pub(super) fn apply(
        &mut self,
        console: HANDLE,
        terminal: &mut Terminal,
        defaults: u16,
    ) -> Result<(), u32> {
        self.state.update(terminal).map_err(|_| 8_u32)?;
        let width = self.state.columns;
        let height = self.state.row_count;
        let length = usize::from(width) * usize::from(height);
        if length > CELLS {
            return Err(87);
        }
        while let Some(row) = self.state.next_dirty_row().map_err(|_| 87_u32)? {
            self.row(row, width, defaults)?;
        }
        // SAFETY: The console is owned by the agent and all buffers/coordinates are bounded.
        unsafe {
            let mut info: CONSOLE_SCREEN_BUFFER_INFO = core::mem::zeroed();
            if GetConsoleScreenBufferInfo(console, &raw mut info) == 0 {
                return Err(GetLastError());
            }
            if info.srWindow.Right - info.srWindow.Left + 1
                != i16::try_from(width).map_err(|_| 87_u32)?
                || info.srWindow.Bottom - info.srWindow.Top + 1
                    != i16::try_from(height).map_err(|_| 87_u32)?
            {
                return Err(1237);
            }
            let mut region = info.srWindow;
            let size = COORD {
                X: i16::try_from(width).map_err(|_| 87_u32)?,
                Y: i16::try_from(height).map_err(|_| 87_u32)?,
            };
            if WriteConsoleOutputW(
                console,
                self.cells.as_ptr().cast(),
                size,
                COORD { X: 0, Y: 0 },
                &raw mut region,
            ) == 0
            {
                return Err(GetLastError());
            }
            let cursor = self.state.cursor;
            if SetConsoleCursorPosition(
                console,
                COORD {
                    X: info.srWindow.Left + i16::try_from(cursor.column).map_err(|_| 87_u32)?,
                    Y: info.srWindow.Top + i16::try_from(cursor.row).map_err(|_| 87_u32)?,
                },
            ) == 0
            {
                return Err(GetLastError());
            }
            let attributes = v7_backend_scraper::attributes::from_rendition(
                terminal.rendition().map_err(|_| 87_u32)?,
                &terminal.colors,
                defaults,
            );
            if SetConsoleTextAttribute(console, attributes) == 0 {
                return Err(GetLastError());
            }
            let mut style: CONSOLE_CURSOR_INFO = core::mem::zeroed();
            if GetConsoleCursorInfo(console, &raw mut style) == 0 {
                return Err(GetLastError());
            }
            style.bVisible = i32::from(cursor.visible);
            if SetConsoleCursorInfo(console, &raw const style) == 0 {
                return Err(GetLastError());
            }
        }
        self.state.clean().map_err(|_| 87_u32)
    }
    fn row(&mut self, row: u16, width: u16, defaults: u16) -> Result<(), u32> {
        for column in 0..width {
            let mut text = [0; 32];
            let (length, wide, style) = self.state.cell(column, &mut text).map_err(|_| 87_u32)?;
            if wide == 2 {
                continue;
            }
            let point = core::str::from_utf8(text.get(..length).ok_or(87_u32)?)
                .map_err(|_| 87_u32)?
                .chars()
                .next()
                .unwrap_or(' ');
            let mut units = [0; 2];
            let units = point.encode_utf16(&mut units);
            let fg = v7_backend_scraper::attributes::nearest(
                style.foreground,
                &self.state.colors,
                defaults & 15,
                true,
            );
            let bg = v7_backend_scraper::attributes::nearest(
                style.background,
                &self.state.colors,
                (defaults >> 4) & 15,
                false,
            );
            let attributes = fg
                | (bg << 4)
                | if style.inverse() { 0x4000 } else { 0 }
                | if style.underline != 0 { 0x8000 } else { 0 };
            let index = usize::from(row) * usize::from(width) + usize::from(column);
            *self.cells.get_mut(index).ok_or(87_u32)? = Cell {
                character: *units.first().unwrap_or(&32),
                attributes: attributes | if wide == 1 { LEADING } else { 0 },
            };
            if wide == 1 && column + 1 < width {
                *self.cells.get_mut(index + 1).ok_or(87_u32)? = Cell {
                    character: units.get(1).copied().unwrap_or(0),
                    attributes: attributes | TRAILING,
                };
            }
        }
        Ok(())
    }
}
