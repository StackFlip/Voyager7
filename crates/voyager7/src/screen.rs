//! Initialization-only adapter for the existing deterministic VT snapshot format.
use alloc::{string::String, vec, vec::Vec};
#[derive(Debug, Clone)]
pub struct Cell {
    pub text: String,
    pub wide: u8,
    pub foreground: [u8; 3],
    pub background: [u8; 3],
}
#[derive(Debug)]
pub struct Screen {
    pub cols: u16,
    pub rows: u16,
    pub cells: Vec<Cell>,
}
impl Screen {
    pub fn parse(dump: &str) -> Result<Self, ()> {
        let mut lines = dump.lines();
        let mut dimensions = lines.nth(1).ok_or(())?.split_whitespace().skip(1);
        let cols: u16 = dimensions.next().ok_or(())?.parse().map_err(|_| ())?;
        let rows: u16 = dimensions.next().ok_or(())?.parse().map_err(|_| ())?;
        if cols == 0 || rows == 0 || cols > 256 || rows > 64 {
            return Err(());
        }
        let mut screen = Self {
            cols,
            rows,
            cells: vec![
                Cell {
                    text: String::new(),
                    wide: 0,
                    foreground: [192; 3],
                    background: [0; 3]
                };
                usize::from(cols) * usize::from(rows)
            ],
        };
        for line in lines.take_while(|line| !line.starts_with("scrollback ")) {
            if line.starts_with("row ") {
                screen.row(line)?;
            }
            if line.starts_with("style ") {
                screen.style(line)?;
            }
        }
        Ok(screen)
    }
    fn row(&mut self, line: &str) -> Result<(), ()> {
        let row: usize = line
            .split_whitespace()
            .nth(1)
            .ok_or(())?
            .parse()
            .map_err(|_| ())?;
        let mut tail = line.get(line.find('[').ok_or(())?..).ok_or(())?;
        for column in 0..usize::from(self.cols) {
            let end = tail.find(']').ok_or(())?;
            let text = decode(tail.get(1..end).ok_or(())?)?;
            let wide = tail
                .as_bytes()
                .get(end + 2)
                .copied()
                .ok_or(())?
                .checked_sub(b'0')
                .ok_or(())?;
            let cell = self
                .cells
                .get_mut(row * usize::from(self.cols) + column)
                .ok_or(())?;
            cell.text = text;
            cell.wide = wide;
            tail = tail.get(end + 3..).ok_or(())?.trim_start();
        }
        Ok(())
    }
    fn style(&mut self, line: &str) -> Result<(), ()> {
        let mut parts = line.split_whitespace().skip(1);
        let row: usize = parts.next().ok_or(())?.parse().map_err(|_| ())?;
        let (start, end) = parts.next().ok_or(())?.split_once("..").ok_or(())?;
        let start: usize = start.parse().map_err(|_| ())?;
        let end: usize = end.parse().map_err(|_| ())?;
        let fg = color(
            parts.next().ok_or(())?.strip_prefix("fg=").ok_or(())?,
            [192; 3],
        )?;
        let bg = color(
            parts.next().ok_or(())?.strip_prefix("bg=").ok_or(())?,
            [0; 3],
        )?;
        let (fg, bg) = if line.contains(" reverse=1") {
            (bg, fg)
        } else {
            (fg, bg)
        };
        for column in start..=end {
            let cell = self
                .cells
                .get_mut(row * usize::from(self.cols) + column)
                .ok_or(())?;
            cell.foreground = if line.contains(" invisible=1") {
                bg
            } else {
                fg
            };
            cell.background = bg;
        }
        Ok(())
    }
}
fn decode(mut text: &str) -> Result<String, ()> {
    let mut result = String::new();
    while !text.is_empty() {
        if let Some(tail) = text.strip_prefix("\\u{") {
            let (hex, rest) = tail.split_once('}').ok_or(())?;
            result.push(char::from_u32(u32::from_str_radix(hex, 16).map_err(|_| ())?).ok_or(())?);
            text = rest;
        } else {
            let ch = text.chars().next().ok_or(())?;
            result.push(ch);
            text = text.get(ch.len_utf8()..).ok_or(())?;
        }
    }
    Ok(result)
}
fn color(text: &str, default: [u8; 3]) -> Result<[u8; 3], ()> {
    if text == "default" {
        return Ok(default);
    }
    if let Some(hex) = text.strip_prefix('#') {
        let [_, r, g, b] = u32::from_str_radix(hex, 16).map_err(|_| ())?.to_be_bytes();
        return Ok([r, g, b]);
    }
    let index: u8 = text.strip_prefix('p').ok_or(())?.parse().map_err(|_| ())?;
    Ok(palette(index))
}
fn palette(index: u8) -> [u8; 3] {
    const ANSI: [[u8; 3]; 16] = [
        [0, 0, 0],
        [128, 0, 0],
        [0, 128, 0],
        [128, 128, 0],
        [0, 0, 128],
        [128, 0, 128],
        [0, 128, 128],
        [192, 192, 192],
        [128, 128, 128],
        [255, 0, 0],
        [0, 255, 0],
        [255, 255, 0],
        [0, 0, 255],
        [255, 0, 255],
        [0, 255, 255],
        [255, 255, 255],
    ];
    if let Some(color) = ANSI.get(usize::from(index)) {
        return *color;
    }
    if index >= 232 {
        return [8 + (index - 232) * 10; 3];
    }
    let n = index - 16;
    [n / 36, n / 6 % 6, n % 6].map(|v| if v == 0 { 0 } else { 55 + 40 * v })
}
