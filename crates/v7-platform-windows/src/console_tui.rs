//! A full-screen console program for `+list-themes` (ADR 0016): draws a
//! `v7_core::theme_preview::Grid` and reads keys and the mouse.
//!
//! With virtual terminal output (Windows 10 conhost, Windows Terminal,
//! Voyager7) the grid goes out as 24-bit colour in the alternate screen,
//! only the rows that changed; the terminal's default colours as SGR 39 and
//! 49. Without it (Windows 7 conhost, and a Voyager7 tab on Windows 7) it is
//! written with `WriteConsoleOutputW` into a private screen buffer whose
//! 16-entry colour table is chosen per frame from the colours on screen;
//! the default colours keep the console's own attribute and table entries.
//! Input is `ReadConsoleInputW` either way. Everything is restored when it
//! drops.
// Console coordinates and attribute words are Win32's 16-bit types.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap
)]
use crate::cli::{attach_parent, write_units};
use alloc::{string::String, vec::Vec};
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, Ordering};
use v7_core::colors::Rgb;
use v7_core::theme_preview::{
    BOLD, CURLY_UNDERLINE, Cell, DASHED_UNDERLINE, DOTTED_UNDERLINE, DOUBLE_UNDERLINE, Grid,
    ITALIC, Key, Mouse, UNDERLINE, console16,
};
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE, INVALID_HANDLE_VALUE,
    },
    Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    System::Console::{
        CHAR_INFO, CHAR_INFO_0, CONSOLE_CURSOR_INFO, CONSOLE_SCREEN_BUFFER_INFO,
        CONSOLE_SCREEN_BUFFER_INFOEX, CONSOLE_TEXTMODE_BUFFER, COORD, CreateConsoleScreenBuffer,
        DISABLE_NEWLINE_AUTO_RETURN, ENABLE_EXTENDED_FLAGS, ENABLE_MOUSE_INPUT,
        ENABLE_VIRTUAL_TERMINAL_PROCESSING, ENABLE_WINDOW_INPUT, GetConsoleCursorInfo,
        GetConsoleMode, GetConsoleScreenBufferInfo, GetConsoleScreenBufferInfoEx, GetConsoleTitleW,
        GetStdHandle, INPUT_RECORD, KEY_EVENT, MOUSE_EVENT, ReadConsoleInputW, SMALL_RECT,
        STD_OUTPUT_HANDLE, SetConsoleActiveScreenBuffer, SetConsoleCtrlHandler,
        SetConsoleCursorInfo, SetConsoleCursorPosition, SetConsoleMode,
        SetConsoleScreenBufferInfoEx, SetConsoleScreenBufferSize, SetConsoleTitleW,
        SetConsoleWindowInfo, WINDOW_BUFFER_SIZE_EVENT, WriteConsoleOutputW,
    },
    System::Threading::WaitForSingleObject,
};

/// What the console reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Key(Key),
    Mouse(Mouse),
    Resize,
}

static STOP: AtomicBool = AtomicBool::new(false);
unsafe extern "system" fn control(_: u32) -> i32 {
    // Ctrl+Break and closing: leave the loop so the console is restored.
    STOP.store(true, Ordering::Relaxed);
    1
}

/// The console while the preview owns it.
#[derive(Debug)]
pub struct Console {
    input: HANDLE,
    output: HANDLE,
    /// The private screen buffer (no virtual terminal output).
    buffer: Option<HANDLE>,
    vt: bool,
    /// Voyager7 or Windows Terminal: font fallback shows every glyph, and
    /// every underline style is understood.
    rich: bool,
    input_mode: u32,
    output_mode: u32,
    title: Vec<u16>,
    /// The cursor's size and visibility before.
    cursor: (u32, i32),
    /// The console's colour table before, restored on exit.
    table: Option<[u32; 16]>,
    /// The console's text attributes before: its default foreground and
    /// background slots.
    attributes: u16,
    applied: Option<[u32; 16]>,
    previous: Option<Grid>,
    buttons: u32,
}

impl Console {
    /// Take over the console standard output is, titled `title`. `rich`:
    /// the terminal is Voyager7 or Windows Terminal, not conhost.
    /// # Errors
    /// 6 when standard output is not a console; other Windows errors.
    pub fn open(rich: bool, title: &str) -> Result<Self, u32> {
        attach_parent();
        // SAFETY: Borrowed standard handles and owned CONIN$; output structs
        // are writable locals. Drop restores what this changes.
        unsafe {
            let output = GetStdHandle(STD_OUTPUT_HANDLE);
            let mut output_mode = 0;
            if GetConsoleMode(output, &raw mut output_mode) == 0 {
                return Err(6);
            }
            let input = CreateFileW(
                windows_sys::core::w!("CONIN$"),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                core::ptr::null(),
                OPEN_EXISTING,
                0,
                core::ptr::null_mut(),
            );
            if input == INVALID_HANDLE_VALUE {
                return Err(GetLastError());
            }
            let mut console = Self {
                input,
                output,
                buffer: None,
                vt: false,
                rich,
                input_mode: 0,
                output_mode,
                title: alloc::vec![0; 1024],
                cursor: (25, 1),
                table: None,
                attributes: 0x07,
                applied: None,
                previous: None,
                buttons: 0,
            };
            GetConsoleMode(input, &raw mut console.input_mode);
            let mut info: CONSOLE_SCREEN_BUFFER_INFOEX = core::mem::zeroed();
            info.cbSize = core::mem::size_of::<CONSOLE_SCREEN_BUFFER_INFOEX>() as u32;
            if GetConsoleScreenBufferInfoEx(output, &raw mut info) != 0 {
                console.table = Some(info.ColorTable);
                console.attributes = info.wAttributes & 0xff;
            }
            let length = GetConsoleTitleW(console.title.as_mut_ptr(), 1024) as usize;
            console.title.truncate(length);
            console.title.push(0);
            let mut cursor: CONSOLE_CURSOR_INFO = core::mem::zeroed();
            if GetConsoleCursorInfo(output, &raw mut cursor) != 0 {
                console.cursor = (cursor.dwSize, cursor.bVisible);
            }
            STOP.store(false, Ordering::Relaxed);
            SetConsoleCtrlHandler(Some(control), 1);
            // Keys arrive raw (Ctrl+C included), with the mouse and resizes;
            // the extended flag without quick edit lets clicks through.
            SetConsoleMode(
                input,
                ENABLE_WINDOW_INPUT | ENABLE_MOUSE_INPUT | ENABLE_EXTENDED_FLAGS,
            );
            SetConsoleTitleW(utf16(&alloc::format!("{title}\0")).as_ptr());
            console.vt = SetConsoleMode(
                output,
                output_mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING | DISABLE_NEWLINE_AUTO_RETURN,
            ) != 0;
            if console.vt {
                write_units(output, &utf16("\x1b[?1049h\x1b[?25l\x1b[H\x1b[2J"))?;
            } else {
                console.legacy_screen()?;
            }
            Ok(console)
        }
    }
    /// A private screen buffer as large as the console's own, with the
    /// window at its top left, made active. conhost cannot make a window
    /// larger than its buffer, so a buffer the size of the window could
    /// never grow; this one resizes as the shell's console did.
    fn legacy_screen(&mut self) -> Result<(), u32> {
        // SAFETY: Owned buffer handle; info structs are writable locals.
        unsafe {
            let mut info: CONSOLE_SCREEN_BUFFER_INFOEX = core::mem::zeroed();
            info.cbSize = core::mem::size_of::<CONSOLE_SCREEN_BUFFER_INFOEX>() as u32;
            GetConsoleScreenBufferInfoEx(self.output, &raw mut info);
            let buffer = CreateConsoleScreenBuffer(
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                core::ptr::null(),
                CONSOLE_TEXTMODE_BUFFER,
                core::ptr::null(),
            );
            if buffer == INVALID_HANDLE_VALUE {
                return Err(GetLastError());
            }
            self.buffer = Some(buffer);
            let window = info.srWindow;
            let (width, height) = (
                window.Right - window.Left + 1,
                window.Bottom - window.Top + 1,
            );
            let size = COORD {
                X: info.dwSize.X.max(width),
                Y: info.dwSize.Y.max(height),
            };
            let rect = SMALL_RECT {
                Left: 0,
                Top: 0,
                Right: width - 1,
                Bottom: height - 1,
            };
            SetConsoleScreenBufferSize(buffer, size);
            SetConsoleWindowInfo(buffer, 1, &raw const rect);
            if SetConsoleActiveScreenBuffer(buffer) == 0 {
                return Err(GetLastError());
            }
            self.output = buffer;
        }
        Ok(())
    }
    /// The visible window: columns and rows.
    #[must_use]
    pub fn size(&self) -> (u16, u16) {
        // SAFETY: A writable local for a borrowed or owned console buffer.
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { core::mem::zeroed() };
        if unsafe { GetConsoleScreenBufferInfo(self.output, &raw mut info) } == 0 {
            return (80, 25);
        }
        let window = info.srWindow;
        (
            (window.Right - window.Left + 1).max(1) as u16,
            (window.Bottom - window.Top + 1).max(1) as u16,
        )
    }
    /// The console's default background as its colour table has it. Exact
    /// in conhost; through a pseudoconsole (Windows Terminal, Voyager7 on
    /// Windows 10) it is the pseudoconsole's table, usually Campbell.
    #[must_use]
    pub fn background(&self) -> Option<Rgb> {
        let table = self.table?;
        table
            .get(usize::from(self.attributes >> 4 & 15))
            .copied()
            .map(console16::unpack)
    }
    /// Whether output is virtual terminal sequences.
    #[must_use]
    pub fn vt(&self) -> bool {
        self.vt
    }
    /// Ctrl+Break or the console closing asked to stop.
    #[must_use]
    pub fn stopped(&self) -> bool {
        STOP.load(Ordering::Relaxed)
    }
    /// Show a frame.
    /// # Errors
    /// The console's write error.
    pub fn draw(&mut self, grid: &Grid) -> Result<(), u32> {
        let result = if self.vt {
            self.draw_vt(grid)
        } else {
            self.draw_legacy(grid)
        };
        self.previous = Some(grid.clone());
        result
    }
    fn draw_vt(&self, grid: &Grid) -> Result<(), u32> {
        let previous = self
            .previous
            .as_ref()
            .filter(|p| p.width == grid.width && p.height == grid.height);
        let mut text = String::from("\x1b[?2026h\x1b[?25l");
        if previous.is_none() {
            text.push_str("\x1b[0m\x1b[2J");
        }
        let width = usize::from(grid.width).max(1);
        for (row, cells) in grid.cells.chunks(width).enumerate() {
            let same = previous
                .and_then(|p| p.cells.chunks(width).nth(row))
                .is_some_and(|before| before == cells);
            if same {
                continue;
            }
            let _ = write!(text, "\x1b[{};1H", row + 1);
            let mut last: Option<(Option<Rgb>, Option<Rgb>, u8)> = None;
            for cell in cells {
                if last != Some((cell.fg, cell.bg, cell.attrs)) {
                    self.sgr(&mut text, cell);
                    last = Some((cell.fg, cell.bg, cell.attrs));
                }
                text.push(char::from_u32(u32::from(self.glyph(cell.ch))).unwrap_or('?'));
            }
        }
        text.push_str("\x1b[0m");
        if let Some((x, y)) = grid.cursor {
            let _ = write!(text, "\x1b[{};{}H\x1b[?25h", y + 1, x + 1);
        }
        text.push_str("\x1b[?2026l");
        write_units(self.output, &utf16(&text))
    }
    fn sgr(&self, text: &mut String, cell: &Cell) {
        text.push_str("\x1b[0");
        // The terminal's own colours stay its own: SGR 39 and 49.
        match cell.fg {
            Some([r, g, b]) => {
                let _ = write!(text, ";38;2;{r};{g};{b}");
            }
            None => text.push_str(";39"),
        }
        match cell.bg {
            Some([r, g, b]) => {
                let _ = write!(text, ";48;2;{r};{g};{b}");
            }
            None => text.push_str(";49"),
        }
        if cell.attrs & BOLD != 0 {
            text.push_str(";1");
        }
        if cell.attrs & ITALIC != 0 {
            text.push_str(";3");
        }
        // conhost knows single and double underlines only.
        let underline = match cell.attrs {
            a if a & UNDERLINE != 0 => Some("4"),
            a if a & DOUBLE_UNDERLINE != 0 => Some(if self.rich { "4:2" } else { "21" }),
            a if a & CURLY_UNDERLINE != 0 => Some(if self.rich { "4:3" } else { "4" }),
            a if a & DOTTED_UNDERLINE != 0 => Some(if self.rich { "4:4" } else { "4" }),
            a if a & DASHED_UNDERLINE != 0 => Some(if self.rich { "4:5" } else { "4" }),
            _ => None,
        };
        if let Some(underline) = underline {
            text.push(';');
            text.push_str(underline);
        }
        text.push('m');
    }
    /// The glyph to write. conhost has no font fallback: Nerd Font icons
    /// become spaces and the preview's other symbols ones every console
    /// font has (code page 437's box drawing, blocks and arrows).
    fn glyph(&self, ch: char) -> u16 {
        if self.rich {
            return u16::try_from(u32::from(ch)).unwrap_or(u16::from(b'?'));
        }
        let ch = match ch {
            '\u{e000}'..='\u{f8ff}' => ' ',
            '❯' => '>',
            '❮' => '<',
            '✦' => '*',
            '—' => '-',
            '⏎' => '←',
            '╭' => '┌',
            '╮' => '┐',
            '╰' => '└',
            '╯' => '┘',
            other => other,
        };
        u16::try_from(u32::from(ch)).unwrap_or(u16::from(b'?'))
    }
    /// Windows 7 conhost: one rectangular write in a 16-colour table.
    fn draw_legacy(&mut self, grid: &Grid) -> Result<(), u32> {
        let original = self
            .table
            .unwrap_or(console16::LEGACY_TABLE)
            .map(console16::unpack);
        let defaults = (self.attributes & 15, self.attributes >> 4 & 15);
        let table = console16::table(grid, &original, defaults);
        let packed = table.map(|[r, g, b]| u32::from(r) | u32::from(g) << 8 | u32::from(b) << 16);
        // SAFETY: Owned buffer; the cell slice has width x height entries.
        unsafe {
            if self.applied != Some(packed) {
                let mut info: CONSOLE_SCREEN_BUFFER_INFOEX = core::mem::zeroed();
                info.cbSize = core::mem::size_of::<CONSOLE_SCREEN_BUFFER_INFOEX>() as u32;
                if GetConsoleScreenBufferInfoEx(self.output, &raw mut info) != 0 {
                    info.ColorTable = packed;
                    // Known quirk: the window comes back one short.
                    info.srWindow.Right += 1;
                    info.srWindow.Bottom += 1;
                    SetConsoleScreenBufferInfoEx(self.output, &raw const info);
                    self.applied = Some(packed);
                }
            }
            let cells: Vec<CHAR_INFO> = grid
                .cells
                .iter()
                .map(|cell| CHAR_INFO {
                    Char: CHAR_INFO_0 {
                        UnicodeChar: self.glyph(cell.ch),
                    },
                    Attributes: console16::attributes(cell, &table, defaults),
                })
                .collect();
            // The grid goes where the window is in the buffer.
            let (left, top) = self.window_origin();
            let mut rect = SMALL_RECT {
                Left: left,
                Top: top,
                Right: left + grid.width as i16 - 1,
                Bottom: top + grid.height as i16 - 1,
            };
            let size = COORD {
                X: grid.width as i16,
                Y: grid.height as i16,
            };
            if WriteConsoleOutputW(
                self.output,
                cells.as_ptr(),
                size,
                COORD { X: 0, Y: 0 },
                &raw mut rect,
            ) == 0
            {
                return Err(GetLastError());
            }
            let cursor = CONSOLE_CURSOR_INFO {
                dwSize: self.cursor.0.max(1),
                bVisible: i32::from(grid.cursor.is_some()),
            };
            SetConsoleCursorInfo(self.output, &raw const cursor);
            if let Some((x, y)) = grid.cursor {
                SetConsoleCursorPosition(
                    self.output,
                    COORD {
                        X: left + x as i16,
                        Y: top + y as i16,
                    },
                );
            }
        }
        Ok(())
    }
    /// The next event, waiting at most `timeout` milliseconds.
    /// # Errors
    /// The console's read error.
    pub fn next(&mut self, timeout: u32) -> Result<Option<Event>, u32> {
        // SAFETY: Owned CONIN$ handle; one record into a writable local.
        unsafe {
            if WaitForSingleObject(self.input, timeout) != 0 {
                return Ok(None);
            }
            let mut record: INPUT_RECORD = core::mem::zeroed();
            let mut read = 0;
            if ReadConsoleInputW(self.input, &raw mut record, 1, &raw mut read) == 0 {
                return Err(GetLastError());
            }
            if read == 0 {
                return Ok(None);
            }
            Ok(match u32::from(record.EventType) {
                KEY_EVENT => key(&record.Event.KeyEvent).map(Event::Key),
                MOUSE_EVENT => self.mouse(&record.Event.MouseEvent).map(Event::Mouse),
                WINDOW_BUFFER_SIZE_EVENT => {
                    self.previous = None;
                    Some(Event::Resize)
                }
                _ => None,
            })
        }
    }
    fn mouse(
        &mut self,
        event: &windows_sys::Win32::System::Console::MOUSE_EVENT_RECORD,
    ) -> Option<Mouse> {
        const MOVED: u32 = 1;
        const WHEELED: u32 = 4;
        let (left, top) = self.window_origin();
        let col = (event.dwMousePosition.X - left).max(0) as u16;
        let row = (event.dwMousePosition.Y - top).max(0) as u16;
        let before = self.buttons;
        self.buttons = event.dwButtonState & 0xffff;
        match event.dwEventFlags {
            WHEELED if (event.dwButtonState as i32) > 0 => Some(Mouse::WheelUp),
            WHEELED => Some(Mouse::WheelDown),
            0 if before & 1 != 0 && self.buttons & 1 == 0 => Some(Mouse::Release(col, row)),
            MOVED => Some(Mouse::Move(col, row)),
            _ => None,
        }
    }
    /// The window's top left cell in the buffer.
    fn window_origin(&self) -> (i16, i16) {
        // SAFETY: A writable local for a borrowed or owned console buffer.
        let mut info: CONSOLE_SCREEN_BUFFER_INFO = unsafe { core::mem::zeroed() };
        if unsafe { GetConsoleScreenBufferInfo(self.output, &raw mut info) } == 0 {
            return (0, 0);
        }
        (info.srWindow.Left, info.srWindow.Top)
    }
}
impl Drop for Console {
    fn drop(&mut self) {
        // SAFETY: Restores the modes, title, colours and screen this changed;
        // closes only handles this owns.
        unsafe {
            if self.vt {
                let _ = write_units(self.output, &utf16("\x1b[0m\x1b[?25h\x1b[?1049l"));
            }
            let original = GetStdHandle(STD_OUTPUT_HANDLE);
            if let Some(buffer) = self.buffer.take() {
                SetConsoleActiveScreenBuffer(original);
                CloseHandle(buffer);
            }
            if let Some(table) = self.table {
                // The colour table belongs to the console on Windows 7.
                let mut info: CONSOLE_SCREEN_BUFFER_INFOEX = core::mem::zeroed();
                info.cbSize = core::mem::size_of::<CONSOLE_SCREEN_BUFFER_INFOEX>() as u32;
                if GetConsoleScreenBufferInfoEx(original, &raw mut info) != 0
                    && info.ColorTable != table
                {
                    info.ColorTable = table;
                    info.srWindow.Right += 1;
                    info.srWindow.Bottom += 1;
                    SetConsoleScreenBufferInfoEx(original, &raw const info);
                }
            }
            SetConsoleMode(original, self.output_mode);
            let cursor = CONSOLE_CURSOR_INFO {
                dwSize: self.cursor.0.max(1),
                bVisible: self.cursor.1,
            };
            SetConsoleCursorInfo(original, &raw const cursor);
            SetConsoleMode(self.input, self.input_mode);
            SetConsoleTitleW(self.title.as_ptr());
            SetConsoleCtrlHandler(Some(control), 0);
            CloseHandle(self.input);
        }
    }
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// A key press as the preview reads it.
fn key(event: &windows_sys::Win32::System::Console::KEY_EVENT_RECORD) -> Option<Key> {
    const ALT: u32 = 0x1 | 0x2;
    const CTRL: u32 = 0x4 | 0x8;
    if event.bKeyDown == 0 {
        return None;
    }
    let state = event.dwControlKeyState;
    // SAFETY: KEY_EVENT records carry the UTF-16 member.
    let unit = unsafe { event.uChar.UnicodeChar };
    let ctrl = state & CTRL != 0 && state & ALT == 0;
    Some(match event.wVirtualKeyCode {
        0x26 => Key::Up,
        0x28 => Key::Down,
        0x25 => Key::Left,
        0x27 => Key::Right,
        0x21 => Key::PageUp,
        0x22 => Key::PageDown,
        0x24 => Key::Home,
        0x23 => Key::End,
        0x0d => Key::Enter,
        0x1b => Key::Escape,
        0x70 => Key::F1,
        0x08 => Key::Backspace,
        0x2e => Key::Delete,
        code @ 0x41..=0x5a if ctrl => Key::Ctrl(char::from(code as u8).to_ascii_lowercase()),
        0xbf if ctrl => Key::Ctrl('/'),
        // A control character without the Ctrl state (a pasted or posted
        // ^C) is still that Ctrl key.
        _ if (1..=26).contains(&unit) => Key::Ctrl(char::from(b'a' + unit as u8 - 1)),
        _ => Key::Char(char::from_u32(u32::from(unit)).filter(|c| *c != '\0')?),
    })
}

/// The regular files in `folder` (Ghostty's themes folder), at most `max`,
/// names only; hidden and system files included as Ghostty lists them.
#[must_use]
pub fn file_names(folder: &str, max: usize) -> Vec<String> {
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_DIRECTORY, FindClose, FindFirstFileW, FindNextFileW, WIN32_FIND_DATAW,
    };
    let mut names = Vec::new();
    if folder.is_empty() {
        return names;
    }
    let pattern: Vec<u16> = alloc::format!("{}\\*", folder.trim_end_matches(['\\', '/']))
        .encode_utf16()
        .chain(Some(0))
        .collect();
    // SAFETY: A terminated pattern, a writable find record; the handle is
    // closed below.
    unsafe {
        let mut data: WIN32_FIND_DATAW = core::mem::zeroed();
        let handle = FindFirstFileW(pattern.as_ptr(), &raw mut data);
        if handle == INVALID_HANDLE_VALUE {
            return names;
        }
        loop {
            if data.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 && names.len() < max {
                let length = data.cFileName.iter().position(|&c| c == 0).unwrap_or(0);
                let name = String::from_utf16_lossy(data.cFileName.get(..length).unwrap_or(&[]));
                // Ghostty skips macOS's folder metadata.
                if name != ".DS_Store" {
                    names.push(name);
                }
            }
            if FindNextFileW(handle, &raw mut data) == 0 {
                break;
            }
        }
        FindClose(handle);
    }
    names
}
