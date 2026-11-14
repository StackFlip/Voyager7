//! Native BGR attributes and the terminal's sixteen theme indices.
use core::fmt;
use v7_core::colors::Colors;
use v7_vt::rendition::{Color, Rendition};
#[derive(Debug, Clone, Copy)]
pub struct Attributes {
    pub value: u16,
    pub defaults: u16,
}
impl fmt::Display for Attributes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fg = crate::ansi(self.value & 15);
        let bg = crate::ansi((self.value >> 4) & 15);
        let fg = if self.value & 15 == self.defaults & 15 {
            39
        } else if fg < 8 {
            30 + fg
        } else {
            90 + fg - 8
        };
        let bg = if self.value & 0xf0 == self.defaults & 0xf0 {
            49
        } else if bg < 8 {
            40 + bg
        } else {
            100 + bg - 8
        };
        write!(f, "\x1b[0;{fg};{bg}")?;
        if self.value & 0x4000 != 0 {
            f.write_str(";7")?;
        }
        if self.value & 0x8000 != 0 {
            f.write_str(";4")?;
        }
        f.write_str("m")
    }
}
#[must_use]
pub fn nearest(rgb: [u8; 3], colors: &Colors, default: u16, foreground: bool) -> u16 {
    if rgb
        == if foreground {
            colors.foreground
        } else {
            colors.background
        }
    {
        return default;
    }
    let mut best = (u32::MAX, 0_u16);
    for (index, candidate) in colors.palette.iter().take(16).enumerate() {
        let distance: u32 = rgb
            .iter()
            .zip(candidate)
            .map(|(&a, &b)| {
                let difference = (i32::from(a) - i32::from(b)).unsigned_abs();
                difference * difference
            })
            .sum();
        if distance < best.0 {
            best = (distance, crate::ansi(u16::try_from(index).unwrap_or(0)));
        }
    }
    best.1
}
fn channel(color: Color, colors: &Colors, default: u16, foreground: bool) -> u16 {
    match color {
        Color::Default => default,
        Color::Index(index) if index < 16 => crate::ansi(u16::from(index)),
        Color::Index(index) => nearest(
            colors
                .palette
                .get(usize::from(index))
                .copied()
                .unwrap_or([0; 3]),
            colors,
            default,
            foreground,
        ),
        Color::Rgb(rgb) => nearest(rgb, colors, default, foreground),
    }
}
#[must_use]
pub fn from_rendition(style: Rendition, colors: &Colors, defaults: u16) -> u16 {
    let mut fg = channel(style.foreground, colors, defaults & 15, true);
    let bg = channel(style.background, colors, (defaults >> 4) & 15, false);
    if style.bold() {
        fg |= 8;
    }
    fg | (bg << 4)
        | if style.inverse() { 0x4000 } else { 0 }
        | if style.underlined() { 0x8000 } else { 0 }
}
