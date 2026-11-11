use crate::{COLUMNS_MAX, Cell, Error, LEADING, ROWS_MAX, Shape, Snapshot, TRAILING, ansi};
use alloc::{string::String, vec, vec::Vec};
use core::fmt::{self, Write};

#[derive(Debug, Default, Clone, Copy)]
pub struct Hints<'a> {
    /// Inclusive viewport-relative ranges. Advisory: never suppress reconciliation.
    pub dirty_rows: &'a [(u16, u16)],
    /// `WinEvent` convention: negative means upward scrolling, positive downward.
    pub dy: Option<i32>,
    /// All departing rows in chronological order, required when -dy > screen height.
    pub scrolled_out: Option<&'a [Cell]>,
}
/// Reusable capped output with startup colours and palette reset state across resizes.
#[derive(Debug)]
pub struct Diff {
    output: String,
    limit: usize,
    source_hashes: Vec<u64>,
    target_hashes: Vec<u64>,
    default_attributes: u16,
    startup_cursor_size: Option<u32>,
    cursor_overridden: bool,
    startup_palette: [[u8; 3]; 16],
    last_palette: Option<[[u8; 3]; 16]>,
}
impl Write for Diff {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        if text.len() > self.limit - self.output.len() {
            return Err(fmt::Error);
        }
        self.output.push_str(text);
        Ok(())
    }
}
impl Diff {
    /// 128 MiB is the hard output cap; callers should choose a smaller tick budget.
    /// # Errors
    /// Rejects zero or excessive budgets.
    pub fn new(limit: usize) -> Result<Self, Error> {
        if limit == 0 || limit > 128 * 1024 * 1024 {
            return Err(Error::OutputLimit);
        }
        Ok(Self {
            output: String::with_capacity(limit),
            limit,
            source_hashes: vec![0; usize::from(ROWS_MAX)],
            target_hashes: vec![0; usize::from(ROWS_MAX)],
            default_attributes: 7,
            startup_cursor_size: None,
            cursor_overridden: false,
            startup_palette: Snapshot::new(1, 1)?.palette,
            last_palette: None,
        })
    }
    /// Keep the configured cursor until a console client changes its size.
    pub fn set_startup_cursor_size(&mut self, size: u32) {
        self.startup_cursor_size = Some(size);
    }
    /// Capture before starting the shell. Defaults remain fixed across `color` and resize.
    pub fn set_startup_colors(&mut self, attributes: u16, palette: [[u8; 3]; 16]) {
        self.default_attributes = attributes & 0xff;
        self.startup_palette = palette;
    }
    /// Receiver must resize to the new viewport before consuming returned bytes.
    /// On error no bytes are returned; retry with a larger buffer at reconfiguration.
    /// # Errors
    /// Rejects invalid snapshots, scrolls across resize epochs, excessive scrolls,
    /// missing history, or output overflow.
    pub fn emit(
        &mut self,
        old: Option<&Snapshot>,
        new: &Snapshot,
        hints: Hints<'_>,
    ) -> Result<&[u8], Error> {
        self.output.clear();
        new.validate()?;
        if let Some(old) = old {
            old.validate()?;
        }
        let same_size = old.is_some_and(|s| {
            s.viewport.columns() == new.viewport.columns()
                && s.viewport.rows() == new.viewport.rows()
        });
        if old.is_some() && !same_size && hints.dy.is_some_and(|dy| dy != 0) {
            return Err(Error::ResizeScroll);
        }
        let same_projection = old.is_some_and(|s| {
            s.columns == new.columns && s.rows == new.rows && s.viewport == new.viewport
        });
        let scroll = if same_size && same_projection {
            hints.dy.unwrap_or_else(|| self.detect(old, new))
        } else {
            0
        };
        if scroll.unsigned_abs() > u32::from(ROWS_MAX) {
            return Err(Error::ScrollLimit);
        }
        if scroll < 0 && (scroll < -i32::from(new.viewport.rows()) || hints.scrolled_out.is_some())
        {
            let required = usize::try_from(-scroll).map_err(|_| Error::ScrollLimit)?
                * usize::from(new.viewport.columns());
            if hints.scrolled_out.is_none_or(|rows| rows.len() != required) {
                return Err(Error::MissingHistory);
            }
        }
        self.emit_inner(old, new, hints, same_size && same_projection, scroll)
            .map_err(|_| Error::OutputLimit)?;
        self.last_palette = Some(new.palette);
        Ok(self.output.as_bytes())
    }
    fn detect(&mut self, old: Option<&Snapshot>, new: &Snapshot) -> i32 {
        let Some(old) = old else {
            return 0;
        };
        let height = new.viewport.rows();
        if old.row(0) == new.row(0) {
            return 0;
        }
        for y in 0..height {
            if let Some(hash) = self.source_hashes.get_mut(usize::from(y)) {
                *hash = row_hash(old.row(y));
            }
            if let Some(hash) = self.target_hashes.get_mut(usize::from(y)) {
                *hash = row_hash(new.row(y));
            }
        }
        // Hash rejection bounds expensive cell comparisons; confirm collisions with real rows.
        // Two surviving rows are required; repeated/blank rows remain inherently ambiguous.
        for shift in 1..height.saturating_sub(1) {
            for upward in [true, false] {
                let matched = (0..height - shift).all(|y| {
                    let (a, b) = if upward {
                        (y + shift, y)
                    } else {
                        (y, y + shift)
                    };
                    self.source_hashes.get(usize::from(a)) == self.target_hashes.get(usize::from(b))
                });
                if matched
                    && (0..height - shift).all(|y| {
                        let (a, b) = if upward {
                            (y + shift, y)
                        } else {
                            (y, y + shift)
                        };
                        old.row(a) == new.row(b)
                    })
                {
                    return if upward {
                        -i32::from(shift)
                    } else {
                        i32::from(shift)
                    };
                }
            }
        }
        0
    }
    fn emit_inner(
        &mut self,
        old: Option<&Snapshot>,
        new: &Snapshot,
        hints: Hints<'_>,
        same_size: bool,
        scroll: i32,
    ) -> fmt::Result {
        self.palette(old, new)?;
        self.write_str("\x1b[0m\x1b[?7l")?;
        if scroll < 0 {
            // Preflight history separately in emit before returning any bytes.
            let count = u16::try_from(-scroll).map_err(|_| fmt::Error)?;
            self.scroll_up(new, hints, count)?;
        } else if scroll > 0 {
            write!(self, "\x1b[{scroll}T")?;
        }
        let mut attributes = None;
        for y in 0..new.viewport.rows() {
            let source_y = i32::from(y) - scroll;
            let previous =
                if same_size && source_y >= 0 && source_y < i32::from(new.viewport.rows()) {
                    old.map(|s| s.row(u16::try_from(source_y).unwrap_or_default()))
                } else {
                    None
                };
            self.row(y, previous, new.row(y), &mut attributes)?;
        }
        self.cursor(new)?;
        self.write_str("\x1b[0m\x1b[?7h")
    }
    fn palette(&mut self, old: Option<&Snapshot>, new: &Snapshot) -> fmt::Result {
        for i in 0..16_u16 {
            let index = usize::from(i);
            assert!(index < new.palette.len());
            if old.map_or(
                self.last_palette
                    .as_ref()
                    .unwrap_or(&self.startup_palette)
                    .get(index),
                |s| s.palette.get(index),
            ) != new.palette.get(index)
            {
                if new.palette.get(index) == self.startup_palette.get(index) {
                    write!(self, "\x1b]104;{}\x1b\\", ansi(i))?;
                    continue;
                }
                let [r, g, b] = *new.palette.get(index).ok_or(fmt::Error)?;
                write!(self, "\x1b]4;{};rgb:{r:02x}/{g:02x}/{b:02x}\x1b\\", ansi(i))?;
            }
        }
        Ok(())
    }
    fn scroll_up(&mut self, new: &Snapshot, hints: Hints<'_>, count: u16) -> fmt::Result {
        let height = new.viewport.rows();
        if count > height || hints.scrolled_out.is_some() {
            let history = hints.scrolled_out.ok_or(fmt::Error)?;
            let width = usize::from(new.viewport.columns());
            // Replace each departing top row before scrolling it into history.
            for y in 0..usize::from(count) {
                let start = y * width;
                let row = history.get(start..start + width).ok_or(fmt::Error)?;
                self.row(0, None, row, &mut None)?;
                writeln!(self, "\x1b[0m\x1b[{height};1H")?;
            }
        } else {
            write!(self, "\x1b[{height};1H")?;
            for _ in 0..count {
                self.write_str("\n")?;
            }
        }
        Ok(())
    }
    fn row(
        &mut self,
        y: u16,
        previous: Option<&[Cell]>,
        cells: &[Cell],
        attributes: &mut Option<u16>,
    ) -> fmt::Result {
        if previous == Some(cells) {
            return Ok(());
        }
        if self.row_ascii(y, previous, cells, attributes)? {
            return Ok(());
        }
        let mut positioned = false;
        for (x, cell) in cells.iter().enumerate() {
            let pair = cell.attributes & (LEADING | TRAILING) != 0
                || (0xD800..=0xDFFF).contains(&cell.character);
            let neighbor_changed = pair
                && (previous.and_then(|s| s.get(x.saturating_sub(1)))
                    != cells.get(x.saturating_sub(1))
                    || previous.and_then(|s| s.get(x + 1)) != cells.get(x + 1));
            if previous.and_then(|s| s.get(x)) == Some(cell) && !neighbor_changed {
                positioned = false;
                continue;
            }
            if cell.attributes & TRAILING != 0 {
                continue;
            }
            if (0xDC00..=0xDFFF).contains(&cell.character)
                && x > 0
                && cells
                    .get(x - 1)
                    .is_some_and(|c| (0xD800..=0xDBFF).contains(&c.character))
            {
                continue;
            }
            if !positioned {
                write!(self, "\x1b[{};{}H", y + 1, x + 1)?;
            }
            let style = cell.attributes & 0xC0FF;
            if *attributes != Some(style) {
                self.sgr(style, *attributes)?;
                *attributes = Some(style);
            }
            let point = scalar(cells, x);
            positioned = self.grid_character(y, x, cells, point)?;
        }
        Ok(())
    }
    fn grid_character(
        &mut self,
        y: u16,
        x: usize,
        cells: &[Cell],
        point: char,
    ) -> Result<bool, fmt::Error> {
        let cell = cells.get(x).ok_or(fmt::Error)?;
        let pair = cells.get(x + 1).is_some_and(|next| {
            (cell.attributes & LEADING != 0 && next.attributes & TRAILING != 0)
                || ((0xD800..=0xDBFF).contains(&cell.character)
                    && (0xDC00..=0xDFFF).contains(&next.character))
        });
        let span = if pair { 2 } else { 1 };
        let width = usize::from(v7_vt::codepoint_width(point));
        let mut bytes = [0; 4];
        if width == 0 {
            // A combining unit stored separately by conhost needs its own spacing base.
            // Wrap is enabled briefly so a mark at the right edge attaches to that cell.
            self.write_str("\x1b[?7h ")?;
            self.write_str(point.encode_utf8(&mut bytes))?;
            self.write_str("\x1b[?7l")?;
        } else {
            self.write_str(point.encode_utf8(&mut bytes))?;
            if width < span {
                self.write_str(" ")?;
            }
        }
        if width != span {
            write!(self, "\x1b[{};{}H", y + 1, (x + span + 1).min(cells.len()))?;
            return Ok(false);
        }
        Ok(true)
    }
    fn row_ascii(
        &mut self,
        y: u16,
        previous: Option<&[Cell]>,
        cells: &[Cell],
        attributes: &mut Option<u16>,
    ) -> Result<bool, fmt::Error> {
        let Some(first) = cells.first() else {
            return Ok(true);
        };
        let style = first.attributes & 0xC0FF;
        if !cells.iter().all(|c| {
            (32..=126).contains(&c.character)
                && c.attributes & 0xC0FF == style
                && c.attributes & (LEADING | TRAILING) == 0
        }) {
            return Ok(false);
        }
        if previous.is_some_and(|old| old.iter().zip(cells).any(|(a, b)| a == b)) {
            return Ok(false);
        }
        write!(self, "\x1b[{};1H", y + 1)?;
        if *attributes != Some(style) {
            self.sgr(style, *attributes)?;
            *attributes = Some(style);
        }
        let mut bytes = [0; COLUMNS_MAX as usize];
        for (byte, cell) in bytes.iter_mut().zip(cells) {
            *byte = cell.character.to_le_bytes()[0];
        }
        let text = core::str::from_utf8(bytes.get(..cells.len()).ok_or(fmt::Error)?)
            .map_err(|_| fmt::Error)?;
        self.write_str(text)?;
        Ok(true)
    }
    fn sgr(&mut self, attributes: u16, previous: Option<u16>) -> fmt::Result {
        self.write_str("\x1b[")?;
        let mut first = true;
        if previous.is_none_or(|old| old & 15 != attributes & 15) {
            let fg = ansi(attributes & 15);
            let code = if attributes & 15 == self.default_attributes & 15 {
                39
            } else if fg < 8 {
                30 + fg
            } else {
                90 + fg - 8
            };
            self.parameter(code, &mut first)?;
        }
        if previous.is_none_or(|old| old & 0xF0 != attributes & 0xF0) {
            let bg = ansi((attributes >> 4) & 15);
            let code = if attributes & 0xf0 == self.default_attributes & 0xf0 {
                49
            } else if bg < 8 {
                40 + bg
            } else {
                100 + bg - 8
            };
            self.parameter(code, &mut first)?;
        }
        for (mask, on, off) in [(0x4000, 7, 27), (0x8000, 4, 24)] {
            if previous.unwrap_or(0) & mask != attributes & mask {
                self.parameter(if attributes & mask == 0 { off } else { on }, &mut first)?;
            }
        }
        self.write_str("m")
    }
    fn parameter(&mut self, code: u16, first: &mut bool) -> fmt::Result {
        if !*first {
            self.write_str(";")?;
        }
        *first = false;
        write!(self, "{code}")
    }
    fn cursor(&mut self, new: &Snapshot) -> fmt::Result {
        let c = new.cursor;
        let v = new.viewport;
        let inside =
            c.column >= v.left && c.column <= v.right && c.row >= v.top && c.row <= v.bottom;
        if inside {
            write!(
                self,
                "\x1b[{};{}H",
                c.row - v.top + 1,
                c.column - v.left + 1
            )?;
        }
        let configured = c.size.is_some() && c.size == self.startup_cursor_size;
        if configured {
            if self.cursor_overridden {
                self.write_str("\x1b[0 q")?;
            }
        } else {
            let shape = match c.shape {
                Shape::Block => 2,
                Shape::Underline => 4,
                Shape::Bar => 6,
            } - u8::from(c.blinking);
            write!(self, "\x1b[{shape} q")?;
        }
        self.cursor_overridden = !configured;
        write!(
            self,
            "\x1b[?25{}",
            if inside && c.visible { 'h' } else { 'l' }
        )
    }
}
fn scalar(cells: &[Cell], x: usize) -> char {
    assert!(x < cells.len());
    let unit = cells.get(x).copied().unwrap_or_default().character;
    let point = if (0xD800..=0xDBFF).contains(&unit) {
        cells
            .get(x + 1)
            .filter(|c| (0xDC00..=0xDFFF).contains(&c.character))
            .map_or(0xFFFD, |c| {
                0x10000 + ((u32::from(unit) - 0xD800) << 10) + u32::from(c.character) - 0xDC00
            })
    } else {
        u32::from(unit)
    };
    if point < 32 || point == 127 {
        ' '
    } else {
        char::from_u32(point).unwrap_or('\u{FFFD}')
    }
}
fn row_hash(cells: &[Cell]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for cell in cells {
        hash ^= u64::from(cell.character) | (u64::from(cell.attributes) << 16);
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
}
