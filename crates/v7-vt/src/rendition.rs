//! Preserve the current pen across temporary native-console overlays.
use crate::{Error, Terminal, ffi};
use core::fmt::{self, Write};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Default,
    Index(u8),
    Rgb([u8; 3]),
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rendition {
    pub foreground: Color,
    pub background: Color,
    underline_color: Color,
    flags: u16,
    underline: i32,
}
impl Rendition {
    #[must_use]
    pub fn bold(self) -> bool {
        self.flags & 1 != 0
    }
    #[must_use]
    pub fn inverse(self) -> bool {
        self.flags & 16 != 0
    }
    #[must_use]
    pub fn underlined(self) -> bool {
        self.underline != 0
    }
    /// A blank in this pen looks like an erased cell: no background colour,
    /// and no inverse, underline, strike or overline to draw across it.
    #[must_use]
    pub fn plain_blank(self) -> bool {
        self.background == Color::Default
            && self.flags & (16 | 64 | 128) == 0
            && self.underline == 0
    }
}
impl fmt::Display for Rendition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("\x1b[0")?;
        for (mask, code) in [
            (1, 1),
            (2, 3),
            (4, 2),
            (8, 5),
            (16, 7),
            (32, 8),
            (64, 9),
            (128, 53),
        ] {
            if self.flags & mask != 0 {
                write!(f, ";{code}")?;
            }
        }
        if self.underline != 0 {
            write!(f, ";4:{}", self.underline)?;
        }
        for (code, color) in [
            (38, self.foreground),
            (48, self.background),
            (58, self.underline_color),
        ] {
            match color {
                Color::Default => {}
                Color::Index(index) => write!(f, ";{code};5;{index}")?,
                Color::Rgb([r, g, b]) => write!(f, ";{code};2;{r};{g};{b}")?,
            }
        }
        f.write_char('m')
    }
}
fn color(native: &ffi::AlignedColor) -> Result<Color, Error> {
    let [r, g, b, ..] = native.value;
    match native.tag {
        0 => Ok(Color::Default),
        1 => Ok(Color::Index(r)),
        2 => Ok(Color::Rgb([r, g, b])),
        _ => Err(Error(-1)),
    }
}
impl Terminal {
    /// Snapshot the current SGR pen without disturbing either saved cursor.
    /// # Errors
    /// Returns a public terminal getter or invalid-colour error.
    pub fn rendition(&self) -> Result<Rendition, Error> {
        let mut native = ffi::Style {
            size: size_of::<ffi::Style>(),
            ..ffi::Style::default()
        };
        // SAFETY: Public terminal.h key 10 writes the initialized size-tagged GhosttyStyle.
        unsafe {
            self.get(10, &mut native)?;
        }
        Rendition::from_native(&native)
    }
}
impl Rendition {
    pub(crate) fn from_native(native: &ffi::Style) -> Result<Self, Error> {
        let flags = u16::from(native.bold)
            | (u16::from(native.italic) << 1)
            | (u16::from(native.faint) << 2)
            | (u16::from(native.blink) << 3)
            | (u16::from(native.inverse) << 4)
            | (u16::from(native.invisible) << 5)
            | (u16::from(native.strike) << 6)
            | (u16::from(native.overline) << 7);
        Ok(Self {
            foreground: color(&native.foreground)?,
            background: color(&native.background)?,
            underline_color: color(&native.underline_color)?,
            flags,
            underline: native.underline,
        })
    }
}
