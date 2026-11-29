//! `+list-themes`' interactive preview (ADR 0015), drawn into a cell grid
//! the console layer writes out. Layout, keys and texts follow Ghostty
//! v1.4.0's `src/cli/list_themes.zig` (MIT, Copyright (c) 2024 Mitchell
//! Hashimoto, Ghostty contributors): a 32-column list, the selected theme's
//! name, palette, a `bat` sample and lorem ipsum in its colours, and help,
//! search and save windows.
extern crate alloc;
use crate::colors::{Colors, Rgb};
use alloc::{format, string::String, vec::Vec};

/// Cell attributes.
pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
pub const UNDERLINE: u8 = 4;
pub const DOUBLE_UNDERLINE: u8 = 8;
pub const CURLY_UNDERLINE: u8 = 16;
pub const DOTTED_UNDERLINE: u8 = 32;
pub const DASHED_UNDERLINE: u8 = 64;
/// Ghostty's: fewer results than this show from the top.
const SMALL_LIST_THRESHOLD: usize = 10;
const LIST_WIDTH: u16 = 32;
const LOREM: &str = include_str!("../data/lorem_ipsum.txt");

/// One theme in the list.
#[derive(Clone, Debug)]
pub struct Theme {
    pub name: String,
    /// The user's themes folder, else the built-in collection.
    pub user: bool,
    /// Its file, or `(built in)`.
    pub path: String,
    /// Ghostty's defaults with the theme applied.
    pub colors: Colors,
    /// Problems loading it.
    pub problems: Vec<String>,
    /// Why it cannot be read at all.
    pub error: Option<String>,
}
impl Theme {
    /// Ghostty's `--color` test.
    #[must_use]
    pub fn dark(&self) -> bool {
        crate::themes::dark_background(self.colors.background)
    }
    /// `user` or `resources`, as Ghostty prints the location.
    #[must_use]
    pub fn location(&self) -> &'static str {
        if self.user { "user" } else { "resources" }
    }
}

/// `--color`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Dark,
    Light,
}
impl Filter {
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "all" => Some(Self::All),
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }
    #[must_use]
    pub fn includes(self, theme: &Theme) -> bool {
        match self {
            Self::All => true,
            Self::Dark => theme.dark(),
            Self::Light => !theme.dark(),
        }
    }
}

/// A key press, as the console layer reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Ctrl(char),
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Home,
    End,
    Enter,
    Escape,
    F1,
    Backspace,
    Delete,
}
/// A mouse event at a cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mouse {
    Move(u16, u16),
    Release(u16, u16),
    WheelUp,
    WheelDown,
}
/// What the console layer must do after a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Copy(String),
    /// Write `auto\theme.ghostty` with this theme.
    Save(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Normal,
    Help,
    Search,
    Save,
}

/// The preview's state.
#[derive(Debug)]
pub struct Preview {
    themes: Vec<Theme>,
    filtered: Vec<usize>,
    current: usize,
    window: usize,
    hex: bool,
    mode: Mode,
    filter: Filter,
    search: Vec<char>,
    caret: usize,
    highlight: Option<u16>,
    /// Ghostty's UI colours follow the terminal's light or dark scheme.
    pub dark_ui: bool,
    pub quit: bool,
}
impl Preview {
    /// `themes` sorted as listed.
    #[must_use]
    pub fn new(themes: Vec<Theme>, filter: Filter, dark_ui: bool) -> Self {
        let mut preview = Self {
            themes,
            filtered: Vec::new(),
            current: 0,
            window: 0,
            hex: false,
            mode: Mode::Normal,
            filter,
            search: Vec::new(),
            caret: 0,
            highlight: None,
            dark_ui,
            quit: false,
        };
        preview.update_filtered();
        preview
    }
    /// The selected theme.
    #[must_use]
    pub fn selected(&self) -> Option<&Theme> {
        self.themes.get(*self.filtered.get(self.current)?)
    }
    /// The names shown, in order.
    pub fn shown(&self) -> impl Iterator<Item = &str> {
        self.filtered
            .iter()
            .filter_map(|i| self.themes.get(*i))
            .map(|t| t.name.as_str())
    }
    /// Ghostty's `updateFiltered`: keep the selected theme and its row.
    fn update_filtered(&mut self) {
        let relative = self.current.saturating_sub(self.window);
        let selected = self.selected().map(|t| t.name.clone());
        let before = core::mem::take(&mut self.filtered);
        let query: String = self.search.iter().flat_map(|c| c.to_lowercase()).collect();
        let tokens: Vec<&str> = query.split(' ').filter(|t| !t.is_empty()).collect();
        for (index, theme) in self.themes.iter().enumerate() {
            if self.filter.includes(theme) && tokens.iter().all(|t| fuzzy(&theme.name, t)) {
                self.filtered.push(index);
            }
        }
        if before == self.filtered {
            return;
        }
        let found = selected.and_then(|name| {
            self.filtered
                .iter()
                .position(|i| self.themes.get(*i).is_some_and(|t| t.name == name))
        });
        (self.current, self.window) = match found {
            Some(at) if self.filtered.len() > SMALL_LIST_THRESHOLD => {
                (at, at.saturating_sub(relative))
            }
            Some(at) => (at, 0),
            None => (0, 0),
        };
    }
    fn up(&mut self, count: usize) {
        self.current = self.current.saturating_sub(count);
    }
    fn down(&mut self, count: usize) {
        self.current = (self.current + count).min(self.filtered.len().saturating_sub(1));
    }
    /// One key press.
    pub fn key(&mut self, key: Key) -> Effect {
        if key == Key::Ctrl('c') {
            self.quit = true;
            return Effect::None;
        }
        match self.mode {
            Mode::Normal => return self.normal(key),
            Mode::Help => match key {
                Key::Char('q') => self.quit = true,
                Key::Char('?') | Key::Escape | Key::F1 | Key::Ctrl('h') => self.mode = Mode::Normal,
                _ => {}
            },
            Mode::Search => self.search_key(key),
            Mode::Save => match key {
                Key::Char('q') => self.quit = true,
                Key::Escape | Key::Enter => self.mode = Mode::Normal,
                Key::Char('w') => {
                    return self
                        .selected()
                        .map_or(Effect::None, |t| Effect::Save(t.name.clone()));
                }
                _ => {}
            },
        }
        Effect::None
    }
    fn normal(&mut self, key: Key) -> Effect {
        match key {
            Key::Char('q') | Key::Escape => self.quit = true,
            Key::Char('?') | Key::F1 | Key::Ctrl('h') => self.mode = Mode::Help,
            Key::Char('/') => self.mode = Mode::Search,
            Key::Enter if !self.filtered.is_empty() => self.mode = Mode::Save,
            Key::Ctrl('x' | '/') => {
                self.search.clear();
                self.caret = 0;
                self.update_filtered();
            }
            Key::Home | Key::Char('g') => self.current = 0,
            Key::End | Key::Char('G') => self.current = self.filtered.len().saturating_sub(1),
            Key::Char('j' | '+') | Key::Down => self.down(1),
            Key::PageDown | Key::Ctrl('d') => self.down(20),
            Key::Char('k' | '-') | Key::Up => self.up(1),
            Key::PageUp | Key::Ctrl('u') => self.up(20),
            Key::Char('h' | 'x') => self.hex = true,
            Key::Char('d') => self.hex = false,
            Key::Char('c') => {
                return self
                    .selected()
                    .map_or(Effect::None, |t| Effect::Copy(t.name.clone()));
            }
            Key::Char('C') => {
                return self
                    .selected()
                    .map_or(Effect::None, |t| Effect::Copy(t.path.clone()));
            }
            Key::Char('f') => {
                self.filter = match self.filter {
                    Filter::All => Filter::Dark,
                    Filter::Dark => Filter::Light,
                    Filter::Light => Filter::All,
                };
                self.update_filtered();
            }
            _ => {}
        }
        Effect::None
    }
    fn search_key(&mut self, key: Key) {
        match key {
            Key::Escape | Key::Enter => {
                self.mode = Mode::Normal;
                return;
            }
            Key::Ctrl('x' | '/') => {
                self.search.clear();
                self.caret = 0;
            }
            Key::Char(c) if !c.is_control() => {
                self.search.insert(self.caret.min(self.search.len()), c);
                self.caret += 1;
            }
            Key::Backspace if self.caret > 0 => {
                self.caret -= 1;
                self.search.remove(self.caret);
            }
            Key::Delete if self.caret < self.search.len() => {
                self.search.remove(self.caret);
            }
            Key::Left => self.caret = self.caret.saturating_sub(1),
            Key::Right => self.caret = (self.caret + 1).min(self.search.len()),
            Key::Home | Key::Ctrl('a') => self.caret = 0,
            Key::End | Key::Ctrl('e') => self.caret = self.search.len(),
            _ => return,
        }
        self.update_filtered();
    }
    /// A mouse event; rows and columns are the window's.
    pub fn mouse(&mut self, event: Mouse) {
        self.highlight = None;
        if self.mode != Mode::Normal {
            return;
        }
        match event {
            Mouse::WheelUp => self.up(1),
            Mouse::WheelDown => self.down(1),
            Mouse::Move(col, row) if col < LIST_WIDTH => self.highlight = Some(row),
            Mouse::Release(col, row) if col < LIST_WIDTH => {
                let at = self.window + usize::from(row);
                if at < self.filtered.len() {
                    self.current = at;
                }
                self.highlight = Some(row);
            }
            _ => {}
        }
    }
}

/// zf's plain match, as Ghostty ranks: the token's characters in order,
/// without regard to case.
fn fuzzy(name: &str, token: &str) -> bool {
    let mut chars = name.chars().flat_map(char::to_lowercase);
    token.chars().all(|t| chars.any(|c| c == t))
}

/// One drawn cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Rgb,
    pub bg: Rgb,
    pub attrs: u8,
}
/// A style: colours and attributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Style {
    pub fg: Rgb,
    pub bg: Rgb,
    pub attrs: u8,
}
impl Style {
    const fn new(fg: Rgb, bg: Rgb) -> Self {
        Self { fg, bg, attrs: 0 }
    }
    const fn with(self, attrs: u8) -> Self {
        Self {
            attrs: self.attrs | attrs,
            ..self
        }
    }
}
/// A window's cells, row by row, and where the text cursor is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grid {
    pub width: u16,
    pub height: u16,
    pub cells: Vec<Cell>,
    pub cursor: Option<(u16, u16)>,
    /// The colours a 16-colour console must keep exact, most important
    /// first: the previewed theme's background, foreground and palette.
    pub priority: Vec<Rgb>,
}
/// A child area of the grid; drawing is clipped to it.
#[derive(Clone, Copy, Debug)]
struct Area {
    x: u16,
    y: u16,
    width: u16,
    height: u16,
}
impl Grid {
    #[must_use]
    pub fn new(width: u16, height: u16) -> Self {
        let blank = Cell {
            ch: ' ',
            fg: [0; 3],
            bg: [0; 3],
            attrs: 0,
        };
        Self {
            width,
            height,
            cells: alloc::vec![blank; usize::from(width) * usize::from(height)],
            cursor: None,
            priority: Vec::new(),
        }
    }
    fn whole(&self) -> Area {
        Area {
            x: 0,
            y: 0,
            width: self.width,
            height: self.height,
        }
    }
    fn fill(&mut self, area: Area, style: Style) {
        for row in 0..area.height {
            for col in 0..area.width {
                self.set(area, col, row, ' ', style);
            }
        }
    }
    fn set(&mut self, area: Area, col: u16, row: u16, ch: char, style: Style) {
        if col >= area.width || row >= area.height {
            return;
        }
        let (x, y) = (area.x + col, area.y + row);
        if x >= self.width || y >= self.height {
            return;
        }
        let index = usize::from(y) * usize::from(self.width) + usize::from(x);
        if let Some(cell) = self.cells.get_mut(index) {
            *cell = Cell {
                ch,
                fg: style.fg,
                bg: style.bg,
                attrs: style.attrs,
            };
        }
    }
    /// Text at a row and column of `area`, clipped; returns the next column.
    fn print(&mut self, area: Area, row: u16, col: u16, text: &str, style: Style) -> u16 {
        let mut col = col;
        for ch in text.chars() {
            self.set(area, col, row, ch, style);
            col = col.saturating_add(1);
        }
        col
    }
    /// A child area, clipped to this one, with Ghostty's rounded border
    /// when `border` is set; returns the area inside the border.
    fn child(
        &mut self,
        area: Area,
        at: (u16, u16),
        size: (u16, u16),
        border: Option<Style>,
    ) -> Area {
        let x = area.x.saturating_add(at.0);
        let y = area.y.saturating_add(at.1);
        let width = size.0.min((area.x + area.width).saturating_sub(x));
        let height = size.1.min((area.y + area.height).saturating_sub(y));
        let outer = Area {
            x,
            y,
            width,
            height,
        };
        let Some(style) = border else {
            return outer;
        };
        for col in 0..width {
            let (top, bottom) = match col {
                0 => ('╭', '╰'),
                c if c + 1 == width => ('╮', '╯'),
                _ => ('─', '─'),
            };
            self.set(outer, col, 0, top, style);
            self.set(outer, col, height.saturating_sub(1), bottom, style);
        }
        for row in 1..height.saturating_sub(1) {
            self.set(outer, 0, row, '│', style);
            self.set(outer, width.saturating_sub(1), row, '│', style);
        }
        Area {
            x: x + 1,
            y: y + 1,
            width: width.saturating_sub(2),
            height: height.saturating_sub(2),
        }
    }
}

impl Preview {
    fn ui(&self) -> (Style, Style, Style, Style) {
        let (fg, bg, hover, selected) = if self.dark_ui {
            ([0xff; 3], [0; 3], [0x22; 3], [0x33; 3])
        } else {
            ([0; 3], [0xff; 3], [0xbb; 3], [0xaa; 3])
        };
        (
            Style::new(fg, bg),
            Style::new(fg, hover),
            Style::new([0, 0xaa, 0], selected),
            Style::new([0xff, 0, 0], bg),
        )
    }
    /// Draw the whole window.
    pub fn draw(&mut self, grid: &mut Grid) {
        grid.cursor = None;
        grid.priority.clear();
        if let Some(theme) = self.selected() {
            let colors = &theme.colors;
            grid.priority.push(colors.background);
            grid.priority.push(colors.foreground);
            grid.priority.extend(colors.palette.iter().take(16));
        }
        let whole = grid.whole();
        let list = grid.child(whole, (0, 0), (LIST_WIDTH, grid.height), None);
        self.scroll(list.height);
        self.draw_list(grid, list);
        let x = list.width;
        let preview = grid.child(
            whole,
            (x, 0),
            (grid.width.saturating_sub(x), grid.height),
            None,
        );
        if let Some(theme) = self.selected().cloned() {
            draw_theme(grid, preview, &theme, self.hex, self.ui().3);
        } else {
            let standard = self.ui().0;
            grid.fill(whole, standard);
            let text = "No theme found!";
            let col = (grid.width / 2).saturating_sub(7);
            grid.print(whole, grid.height / 2, col, text, standard);
        }
        match self.mode {
            Mode::Normal => {}
            Mode::Help => self.draw_help(grid),
            Mode::Search => self.draw_search(grid),
            Mode::Save => self.draw_save(grid),
        }
    }
    /// Keep the selected row visible.
    fn scroll(&mut self, height: u16) {
        if self.filtered.is_empty() {
            self.current = 0;
            self.window = 0;
            return;
        }
        let height = usize::from(height.max(1));
        if self.current > self.window + height - 1 {
            self.window = self.current + 1 - height;
        }
        if self.current < self.window {
            self.window = self.current;
        }
        if self.window >= self.filtered.len() {
            self.window = self.filtered.len() - 1;
        }
    }
    fn draw_list(&self, grid: &mut Grid, list: Area) {
        let (standard, hover, selected, _) = self.ui();
        grid.fill(list, standard);
        for row in 0..list.height {
            let index = self.window + usize::from(row);
            let Some(theme) = self.filtered.get(index).and_then(|i| self.themes.get(*i)) else {
                break;
            };
            let style = if index == self.current {
                selected
            } else if self.highlight == Some(row) {
                hover
            } else {
                standard
            };
            if index == self.current {
                grid.print(list, row, 0, "❯ ", style);
                for col in 2..list.width.saturating_sub(2) {
                    grid.set(list, col, row, ' ', style);
                }
            }
            grid.print(list, row, 2, &theme.name, style);
            if index == self.current {
                grid.print(list, row, list.width.saturating_sub(2), " ❮", style);
            }
        }
    }
}

/// The selected theme's preview: header, problems, palette, sample, lorem.
fn draw_theme(grid: &mut Grid, area: Area, theme: &Theme, hex: bool, error: Style) {
    if let Some(problem) = &theme.error {
        grid.fill(area, Style::new(error.fg, error.bg));
        let middle = area.height / 2;
        for (offset, text) in [
            format!("Unable to open {} from:", theme.name),
            theme.path.clone(),
            problem.clone(),
        ]
        .iter()
        .enumerate()
        {
            let col = (area.width / 2).saturating_sub(width(text) / 2);
            let row = (middle + u16::try_from(offset).unwrap_or(0)).saturating_sub(1);
            grid.print(area, row, col, text, error);
        }
        return;
    }
    let colors = &theme.colors;
    let standard = Style::new(colors.foreground, colors.background);
    let header = grid.child(area, (0, 0), (area.width, 4), None);
    grid.fill(header, standard);
    let centre = |text: &str| (header.width / 2).saturating_sub(width(text) / 2);
    grid.print(
        header,
        1,
        centre(&theme.name),
        &theme.name,
        standard.with(BOLD | ITALIC),
    );
    grid.print(header, 2, centre(&theme.path), &theme.path, standard);
    let mut next = header.height;
    if !theme.problems.is_empty() {
        let count = u16::try_from(theme.problems.len()).unwrap_or(u16::MAX);
        let block = grid.child(area, (0, next), (area.width, count.saturating_add(2)), None);
        let text = "Problems were encountered trying to load the theme:";
        grid.print(
            block,
            0,
            (block.width / 2).saturating_sub(width(text) / 2),
            text,
            error,
        );
        for (row, problem) in (2..).zip(&theme.problems) {
            grid.print(block, row, 2, problem, error);
        }
        next = next.saturating_add(block.height);
    }
    let palette = grid.child(area, (0, next), (area.width, 6), None);
    grid.fill(palette, standard);
    for (index, color) in (0_u16..).zip(colors.palette.iter().take(16)) {
        let (row, col) = (3 * (index / 8), 8 * (index % 8));
        let number = if hex {
            format!(" {index:02x}")
        } else {
            format!("{index:3}")
        };
        grid.print(palette, row, col, &number, standard);
        let swatch = Style::new(*color, colors.background);
        grid.print(palette, row, col + 4, "████", swatch);
        grid.print(palette, row + 1, col + 4, "████", swatch);
    }
    next = next.saturating_add(palette.height);
    let sample = grid.child(area, (0, next), (area.width, 28), None);
    draw_sample(grid, sample, colors);
    next = next.saturating_add(sample.height);
    if next < area.height {
        let rest = grid.child(area, (0, next), (area.width, area.height - next), None);
        draw_lorem(grid, rest, colors);
    }
}

/// Sample styles, named as Ghostty's.
#[derive(Clone, Copy)]
enum S {
    Standard,
    Bold,
    Color(usize),
    Color6Underline,
    Selection,
    Cursor,
}
/// Ghostty's `bat` sample and prompt: (row, column, segments). Rows 1, 3
/// and 25 continue with `─` from column 10 to the edge.
#[rustfmt::skip]
const SAMPLE: [(u16, &[(&str, S)]); 28] = [
    (0, &[("→", S::Color(2)), (" ", S::Standard), ("bat", S::Color(4)), (" ", S::Standard), ("ziggzagg.zig", S::Color6Underline)]),
    (1, &[("───────┬", S::Color(238))]),
    (2, &[("       │ ", S::Color(238)), ("File: ", S::Standard), ("ziggzagg.zig", S::Bold)]),
    (3, &[("───────┼", S::Color(238))]),
    (4, &[("   1   │ ", S::Color(238)), ("const", S::Color(5)), (" std ", S::Standard), ("= @import", S::Color(5)), ("(", S::Standard), ("\"std\"", S::Color(10)), (");", S::Standard)]),
    (5, &[("   2   │", S::Color(238))]),
    (6, &[("   3   │ ", S::Color(238)), ("pub ", S::Color(5)), ("fn ", S::Color(12)), ("main", S::Color(2)), ("(init: ", S::Standard), ("std.process.Init", S::Color(12)), (") ", S::Standard), ("!", S::Color(5)), ("void", S::Color(12)), (" {", S::Standard)]),
    (7, &[("   4   │     ", S::Color(238)), ("var ", S::Color(5)), ("buf:", S::Standard), (" [1024]u8", S::Color(12)), (" =", S::Color(5)), (" undefined;", S::Standard)]),
    (8, &[("   5   │     ", S::Color(238)), ("var ", S::Color(5)), ("stdout ", S::Standard), ("=", S::Color(5)), (" std.Io.File.stdout().writer(init.io, &buf);", S::Standard)]),
    (9, &[("   6   │     ", S::Color(238)), ("const ", S::Color(5)), ("w ", S::Standard), ("=", S::Color(5)), (" &stdout.interface;", S::Standard)]),
    (10, &[("   7   │", S::Color(238))]),
    (11, &[("   8   │     ", S::Color(238)), ("var ", S::Color(5)), ("i:", S::Standard), (" usize", S::Color(12)), (" =", S::Color(5)), (" 1", S::Color(4)), (";", S::Standard)]),
    (12, &[("   9   │     ", S::Color(238)), ("while ", S::Color(5)), ("(i ", S::Standard), ("<= ", S::Color(5)), ("16", S::Color(4)), (") : (i ", S::Standard), ("+= ", S::Color(5)), ("1", S::Color(4)), (") {", S::Standard)]),
    (13, &[("  10   │         ", S::Color(238)), ("if ", S::Color(5)), ("(i ", S::Standard), ("% ", S::Color(5)), ("15 ", S::Color(4)), ("== ", S::Color(5)), ("0", S::Color(4)), (") {", S::Standard)]),
    (14, &[("  11   │             ", S::Color(238)), ("try ", S::Color(5)), ("w.writeAll(", S::Standard), ("\"ZiggZagg", S::Color(10)), ("\\n", S::Color(12)), ("\"", S::Color(10)), (");", S::Standard)]),
    (15, &[("  12   │         ", S::Color(238)), ("} ", S::Standard), ("else if ", S::Color(5)), ("(i ", S::Standard), ("% ", S::Color(5)), ("3 ", S::Color(4)), ("== ", S::Color(5)), ("0", S::Color(4)), (") {", S::Standard)]),
    (16, &[("  13   │             ", S::Color(238)), ("try ", S::Color(5)), ("w.writeAll(", S::Standard), ("\"Zigg", S::Color(10)), ("\\n", S::Color(12)), ("\"", S::Color(10)), (");", S::Standard)]),
    (17, &[("  14   │         ", S::Color(238)), ("} ", S::Standard), ("else if ", S::Color(5)), ("(i ", S::Standard), ("% ", S::Color(5)), ("5 ", S::Color(4)), ("== ", S::Color(5)), ("0", S::Color(4)), (") {", S::Standard)]),
    (18, &[("  15   │             ", S::Color(238)), ("try ", S::Color(5)), ("w.writeAll(", S::Standard), ("\"Zagg", S::Color(10)), ("\\n", S::Color(12)), ("\"", S::Color(10)), (");", S::Standard)]),
    (19, &[("  16   │         ", S::Color(238)), ("} ", S::Standard), ("else ", S::Color(5)), ("{", S::Standard)]),
    (20, &[("  17   │             ", S::Color(238)), ("try ", S::Color(5)), ("w.print(\"{d}\\n\", .{i})", S::Selection), (";", S::Cursor)]),
    (21, &[("  18   │         ", S::Color(238)), ("}", S::Standard)]),
    (22, &[("  19   │     ", S::Color(238)), ("}", S::Standard)]),
    (23, &[("  20   │     ", S::Color(238)), ("try ", S::Color(5)), ("w.flush();", S::Standard)]),
    (24, &[("  21   │ ", S::Color(238)), ("}", S::Standard)]),
    (25, &[("───────┴", S::Color(238))]),
    (26, &[("ghostty ", S::Color(6)), ("on ", S::Standard), ("\u{f418} main ", S::Color(4)), ("[+] ", S::Color(1)), ("via ", S::Standard), ("\u{e6a9} v0.16.0 ", S::Color(3)), ("via ", S::Standard), ("\u{f313}  impure (ghostty-env)", S::Color(4))]),
    (27, &[("✦ ", S::Color(4)), ("at ", S::Standard), ("10:36:15 ", S::Color(3)), ("→", S::Color(2))]),
];
fn draw_sample(grid: &mut Grid, area: Area, colors: &Colors) {
    let background = colors.background;
    let standard = Style::new(colors.foreground, background);
    grid.fill(area, standard);
    let palette = |i: usize| colors.palette.get(i).copied().unwrap_or(colors.foreground);
    // Ghostty: the selection and cursor default to the inverse colours.
    let resolve = |c: Option<crate::colors::Color>, default: Rgb| {
        c.map_or(default, |c| c.resolve(colors.foreground, background))
    };
    let style = |s: S| match s {
        S::Standard => standard,
        S::Bold => standard.with(BOLD),
        S::Color(i) => Style::new(palette(i), background),
        S::Color6Underline => Style::new(palette(6), background).with(UNDERLINE),
        S::Selection => Style::new(
            resolve(colors.selection_foreground, background),
            resolve(colors.selection_background, colors.foreground),
        ),
        S::Cursor => Style::new(
            resolve(colors.cursor_text, background),
            resolve(colors.cursor, colors.foreground),
        ),
    };
    for (row, segments) in SAMPLE {
        let mut col = 2;
        for (text, s) in segments {
            col = grid.print(area, row, col, text, style(*s));
        }
        if matches!(row, 1 | 3 | 25) {
            for col in 10..area.width {
                grid.set(area, col, row, '─', style(S::Color(238)));
            }
        }
    }
}
fn draw_lorem(grid: &mut Grid, area: Area, colors: &Colors) {
    let standard = Style::new(colors.foreground, colors.background);
    grid.fill(area, standard);
    let words: Vec<&str> = LOREM.split([' ', '\n']).collect();
    let (mut row, mut col) = (1_u16, 2_u16);
    let mut index = 0;
    while row < area.height {
        let word = words.get(index % words.len().max(1)).copied().unwrap_or("");
        index += 1;
        let length = width(word);
        if col.saturating_add(length) > area.width {
            row += 1;
            col = 2;
        }
        let style = match word {
            "ipsum" => Style::new(
                colors.palette.get(2).copied().unwrap_or([0; 3]),
                colors.background,
            ),
            "consectetur" => standard.with(BOLD),
            "reprehenderit" => standard.with(ITALIC),
            "Praesent" => standard.with(BOLD | ITALIC),
            "auctor" => standard.with(UNDERLINE),
            "dui" => standard.with(DOUBLE_UNDERLINE),
            "erat" => standard.with(DASHED_UNDERLINE),
            "enim" => standard.with(DOTTED_UNDERLINE),
            "odio" => standard.with(CURLY_UNDERLINE),
            _ => standard,
        };
        grid.print(area, row, col, word, style);
        col = col.saturating_add(length + 1);
    }
}
fn width(text: &str) -> u16 {
    u16::try_from(text.chars().count()).unwrap_or(u16::MAX)
}

/// Ghostty's help window rows: keys and what they do.
pub const HELP: [(&str, &str); 19] = [
    ("^C, q, ESC", "Quit."),
    ("F1, ?, ^H", "Toggle help window."),
    ("f", "Cycle through theme filters."),
    ("k, ↑", "Move up 1 theme."),
    ("ScrollUp", "Move up 1 theme."),
    ("PgUp, ^U", "Move up 20 themes."),
    ("j, ↓", "Move down 1 theme."),
    ("ScrollDown", "Move down 1 theme."),
    ("PgDown, ^D", "Move down 20 themes."),
    ("h, x", "Show palette numbers in hexadecimal."),
    ("d", "Show palette numbers in decimal."),
    ("c", "Copy theme name to the clipboard."),
    ("C", "Copy theme path to the clipboard."),
    ("Home, g", "Go to the start of the list."),
    ("End, G", "Go to the end of the list."),
    ("/", "Start search."),
    ("^X, ^/", "Clear search."),
    ("⏎", "Save theme or close search window."),
    ("w", "Write theme to auto config file."),
];
impl Preview {
    fn centred(grid: &Grid, size: (u16, u16)) -> (u16, u16) {
        (
            (grid.width / 2).saturating_sub(size.0 / 2),
            (grid.height / 2).saturating_sub(size.1 / 2),
        )
    }
    fn draw_help(&self, grid: &mut Grid) {
        let standard = self.ui().0;
        let at = Self::centred(grid, (60, 22));
        let inner = grid.child(grid.whole(), at, (60, 22), Some(standard));
        grid.fill(inner, standard);
        for (row, (keys, help)) in (1..).zip(HELP) {
            grid.print(inner, row, 2, keys, standard);
            grid.print(inner, row, 15, "—", standard);
            grid.print(inner, row, 17, help, standard);
        }
    }
    fn draw_search(&self, grid: &mut Grid) {
        let standard = self.ui().0;
        let size = (grid.width.saturating_sub(40), 3);
        let at = (20, grid.height.saturating_sub(5));
        let inner = grid.child(grid.whole(), at, size, Some(standard));
        grid.fill(inner, standard);
        // Scroll the text so the caret stays inside the box.
        let caret = u16::try_from(self.caret).unwrap_or(u16::MAX);
        let skip = caret.saturating_sub(inner.width.saturating_sub(1));
        let text: String = self.search.iter().skip(usize::from(skip)).collect();
        grid.print(inner, 0, 0, &text, standard);
        if inner.width > 0 && inner.height > 0 {
            grid.cursor = Some((inner.x + caret - skip, inner.y));
        }
    }
    fn draw_save(&self, grid: &mut Grid) {
        let Some(theme) = self.selected() else {
            return;
        };
        let standard = self.ui().0;
        let at = Self::centred(grid, (92, 17));
        let inner = grid.child(grid.whole(), at, (92, 17), Some(standard));
        grid.fill(inner, standard);
        for (row, line) in (1..).zip(save_text(&theme.name)) {
            grid.print(inner, row, 2, &line, standard);
        }
    }
}
/// The save window's text: Ghostty's, naming Voyager7's configuration.
#[must_use]
pub fn save_text(name: &str) -> [String; 14] {
    [
        "To apply this theme, add the following line to your Voyager7 configuration:".into(),
        String::new(),
        format!("theme = {name}"),
        String::new(),
        "Save the configuration file and then reload it to apply the new theme.".into(),
        String::new(),
        "Or press 'w' to write an auto theme file to your system's preferred default config path."
            .into(),
        "Then add the following line to your Voyager7 configuration and reload:".into(),
        String::new(),
        "config-file = ?auto/theme.ghostty".into(),
        String::new(),
        "For more details on configuration and themes, run voyager7 +explain-config theme or see:"
            .into(),
        String::new(),
        "https://github.com/MrPancakes39/Voyager7".into(),
    ]
}

/// A user theme file as read: its name, path and text (or why not).
pub type UserTheme = (String, String, Result<String, String>);
/// The path shown for a built-in theme, which has no file.
pub const BUILT_IN_PATH: &str = "(built in)";

/// Every theme, user ones first where names are equal, sorted as Ghostty
/// lists them (ASCII case-insensitive).
#[must_use]
pub fn list(collection: Option<&crate::themes::Collection>, user: Vec<UserTheme>) -> Vec<Theme> {
    let mut themes = Vec::with_capacity(user.len() + collection.map_or(0, |c| c.names().len()));
    for (name, path, text) in user {
        let mut theme = match text {
            Ok(text) => resolve(&name, &path, &text),
            Err(error) => {
                let mut theme = resolve(&name, &path, "");
                theme.error = Some(error);
                theme
            }
        };
        theme.user = true;
        themes.push(theme);
    }
    if let Some(collection) = collection {
        for (index, name) in collection.names().iter().enumerate() {
            themes.push(resolve(name, BUILT_IN_PATH, &collection.text(index)));
        }
    }
    themes.sort_by(|a, b| crate::themes::order(&a.name, &b.name).then(b.user.cmp(&a.user)));
    themes
}
/// A theme's colours over Ghostty's defaults, and its problems.
fn resolve(name: &str, path: &str, text: &str) -> Theme {
    let config = crate::themes::entries(path, text);
    let mut colors = Colors::default();
    let mut problems = config.diagnostics.clone();
    for (index, (key, value)) in config.entries.iter().enumerate() {
        if crate::colors::KEYS.contains(&key.as_str()) && !colors.set(key, value) {
            let mut problem = crate::settings_editor::invalid(key, value);
            if let Some(line) = config.lines.get(index) {
                let _ = core::fmt::Write::write_fmt(&mut problem, format_args!(" (line {line})"));
            }
            problems.push(problem);
        }
    }
    Theme {
        name: name.into(),
        user: false,
        path: path.into(),
        colors,
        problems,
        error: None,
    }
}
/// The plain listing: `NAME (user|resources)`, with `--path` its path.
#[must_use]
pub fn plain(themes: &[Theme], filter: Filter, path: bool) -> String {
    let mut text = String::new();
    for theme in themes.iter().filter(|t| filter.includes(t)) {
        text.push_str(&theme.name);
        text.push_str(" (");
        text.push_str(theme.location());
        text.push(')');
        if path {
            text.push(' ');
            text.push_str(&theme.path);
        }
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn themes() -> Vec<Theme> {
        let collection = crate::themes::Collection::bundled().unwrap();
        let user = vec![
            (
                "Dracula".into(),
                r"C:\c\themes\Dracula".into(),
                Ok("background = #ffffff\nforeground = nope\n".into()),
            ),
            (
                "zz broken".into(),
                r"C:\c\themes\zz broken".into(),
                Err("Windows error 5".into()),
            ),
        ];
        list(Some(&collection), user)
    }
    fn text(grid: &Grid, row: u16) -> String {
        let start = usize::from(row) * usize::from(grid.width);
        grid.cells[start..start + usize::from(grid.width)]
            .iter()
            .map(|c| c.ch)
            .collect()
    }

    #[test]
    fn plain_lists_user_and_built_in_themes() {
        let themes = themes();
        let all = plain(&themes, Filter::All, false);
        assert_eq!(all.lines().count(), 823);
        assert!(all.starts_with("0x96f (resources)\n"), "{}", &all[..40]);
        assert!(all.contains("Dracula (user)\nDracula (resources)\n"));
        let paths = plain(&themes, Filter::Light, true);
        assert!(paths.contains("Dracula (user) C:\\c\\themes\\Dracula\n"));
        assert!(!paths.contains("Campbell Powershell (resources) (built in)\n"));
        let dark = plain(&themes, Filter::Dark, false);
        assert!(dark.contains("Campbell Powershell (resources)\n"));
        assert!(!dark.contains("Dracula (user)"));
        let user = themes
            .iter()
            .find(|t| t.user && t.name == "Dracula")
            .unwrap();
        assert_eq!(user.problems.len(), 1);
        assert!(user.problems[0].starts_with("foreground: invalid value"));
        assert!(user.problems[0].ends_with("(line 2)"));
    }

    #[test]
    fn keys_move_search_and_save_as_ghostty() {
        let mut preview = Preview::new(themes(), Filter::All, false);
        assert_eq!(preview.selected().unwrap().name, "0x96f");
        preview.key(Key::Down);
        preview.key(Key::PageDown);
        assert_eq!(preview.current, 21);
        preview.key(Key::Char('G'));
        assert_eq!(preview.selected().unwrap().name, "zz broken");
        preview.key(Key::Char('g'));
        for c in "/camp ps".chars() {
            preview.key(Key::Char(c));
        }
        assert_eq!(preview.shown().collect::<Vec<_>>(), ["Campbell Powershell"]);
        preview.key(Key::Enter);
        assert_eq!(preview.mode, Mode::Normal);
        assert_eq!(
            preview.key(Key::Char('c')),
            Effect::Copy("Campbell Powershell".into())
        );
        assert_eq!(
            preview.key(Key::Char('C')),
            Effect::Copy(BUILT_IN_PATH.into())
        );
        preview.key(Key::Enter);
        assert_eq!(
            preview.key(Key::Char('w')),
            Effect::Save("Campbell Powershell".into())
        );
        preview.key(Key::Escape);
        preview.key(Key::Ctrl('x'));
        assert_eq!(preview.shown().count(), 823);
        // The selection survives the filter change.
        assert_eq!(preview.selected().unwrap().name, "Campbell Powershell");
        preview.key(Key::Char('f'));
        assert!(preview.shown().count() < 823);
        preview.key(Key::Char('q'));
        assert!(preview.quit);
    }

    #[test]
    fn the_preview_draws_ghosttys_layout() {
        let mut preview = Preview::new(themes(), Filter::All, false);
        for c in "/campbell".chars() {
            preview.key(Key::Char(c));
        }
        preview.key(Key::Escape);
        let mut grid = Grid::new(120, 50);
        preview.draw(&mut grid);
        let first = text(&grid, 0);
        assert!(
            first.starts_with("❯ Campbell                     ❮"),
            "{first}"
        );
        assert!(text(&grid, 1).starts_with("  Campbell Powershell"));
        // The name, centred over the preview, then its path.
        assert_eq!(text(&grid, 1).find("  Campbell  "), Some(70));
        assert!(text(&grid, 2).contains("(built in)"));
        assert!(
            text(&grid, 4).contains("  0 ████  1 ████"),
            "{}",
            text(&grid, 4)
        );
        assert!(text(&grid, 7).contains(" 15 ████"));
        assert!(text(&grid, 30).contains("17   │             try w.print(\"{d}\\n\", .{i});"));
        assert!(text(&grid, 10).contains("→ bat ziggzagg.zig"));
        let cell = grid.cells[usize::from(grid.width) * 4 + 36];
        assert_eq!((cell.ch, cell.fg, cell.bg), ('█', [0x0c; 3], [0x0c; 3]));
        // The selected row is green on grey.
        assert_eq!(grid.cells[0].fg, [0, 0xaa, 0]);
        preview.key(Key::F1);
        preview.draw(&mut grid);
        assert!((0..50).any(|r| text(&grid, r).contains("PgDown, ^D   — Move down 20 themes.")));
        preview.key(Key::Escape);
        preview.key(Key::Char('/'));
        preview.draw(&mut grid);
        assert_eq!(grid.cursor, Some((29, 46)));
        // A theme that cannot be read says so.
        preview.key(Key::Ctrl('x'));
        preview.key(Key::Escape);
        preview.key(Key::End);
        preview.draw(&mut grid);
        assert!((0..50).any(|r| text(&grid, r).contains("Unable to open zz broken from:")));
    }
}
