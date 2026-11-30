//! Ghostty color configuration. Factual defaults/X11 data retain the Ghostty MIT credit.
extern crate alloc;
use alloc::{format, string::String, vec::Vec};
pub const KEYS: &[&str] = &[
    "background",
    "foreground",
    "palette",
    "cursor-color",
    "cursor-text",
    "selection-foreground",
    "selection-background",
    "search-foreground",
    "search-background",
    "search-selected-foreground",
    "search-selected-background",
];
const X11_PACKED: &[u8] = include_bytes!("../data/colors.z");
/// The X11 colour names, one `name = #rrggbb` line each (`colors.txt`, which
/// the executable carries deflated). Empty only if the embedded table is
/// corrupt.
#[must_use]
pub fn x11() -> String {
    miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(X11_PACKED, 64 * 1024)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_default()
}
pub type Rgb = [u8; 3];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Rgb(Rgb),
    CellForeground,
    CellBackground,
}
impl Color {
    #[must_use]
    pub fn resolve(self, foreground: Rgb, background: Rgb) -> Rgb {
        match self {
            Self::Rgb(rgb) => rgb,
            Self::CellForeground => foreground,
            Self::CellBackground => background,
        }
    }
    fn parse(value: &str) -> Option<Self> {
        match value {
            "cell-foreground" => Some(Self::CellForeground),
            "cell-background" => Some(Self::CellBackground),
            _ => rgb(value).map(Self::Rgb),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Colors {
    pub background: Rgb,
    pub foreground: Rgb,
    pub palette: [Rgb; 256],
    pub cursor: Option<Color>,
    pub cursor_text: Option<Color>,
    pub selection_foreground: Option<Color>,
    pub selection_background: Option<Color>,
    /// Ghostty's `search-*` colors: candidate matches and the selected one.
    pub search_foreground: Color,
    pub search_background: Color,
    pub search_selected_foreground: Color,
    pub search_selected_background: Color,
}
impl Default for Colors {
    fn default() -> Self {
        let base: [u32; 16] = [
            0x001d_1f21,
            0x00cc_6666,
            0x00b5_bd68,
            0x00f0_c674,
            0x0081_a2be,
            0x00b2_94bb,
            0x008a_beb7,
            0x00c5_c8c6,
            0x0066_6666,
            0x00d5_4e53,
            0x00b9_ca4a,
            0x00e7_c547,
            0x007a_a6da,
            0x00c3_97d8,
            0x0070_c0b1,
            0x00ea_eaea,
        ];
        let mut palette = [[0; 3]; 256];
        for (index, target) in palette.iter_mut().enumerate() {
            *target = if let Some(value) = base.get(index) {
                let [_, r, g, b] = value.to_be_bytes();
                [r, g, b]
            } else if index < 232 {
                let n = index - 16;
                [level(n / 36), level((n / 6) % 6), level(n % 6)]
            } else {
                [u8::try_from(8 + (index - 232) * 10).unwrap_or(0); 3]
            };
        }
        Self {
            background: [40, 44, 52],
            foreground: [255; 3],
            palette,
            cursor: None,
            cursor_text: None,
            selection_foreground: None,
            selection_background: None,
            search_foreground: Color::Rgb([0, 0, 0]),
            search_background: Color::Rgb([0xff, 0xe0, 0x82]),
            search_selected_foreground: Color::Rgb([0, 0, 0]),
            search_selected_background: Color::Rgb([0xf2, 0xa5, 0x7e]),
        }
    }
}
fn level(n: usize) -> u8 {
    if n == 0 {
        0
    } else {
        u8::try_from(55 + n * 40).unwrap_or(0)
    }
}
impl Colors {
    /// Apply one ordered config entry; invalid input leaves the value unchanged.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        let defaults = Self::default();
        match key {
            "background" | "foreground" => {
                let default = if key == "background" {
                    defaults.background
                } else {
                    defaults.foreground
                };
                let Some(color) = (if value.is_empty() {
                    Some(default)
                } else {
                    rgb(value)
                }) else {
                    return false;
                };
                if key == "background" {
                    self.background = color;
                } else {
                    self.foreground = color;
                }
            }
            "palette" => {
                if value.is_empty() {
                    self.palette = defaults.palette;
                    return true;
                }
                let Some((index, value)) = value.split_once('=') else {
                    return false;
                };
                let Some(index) = palette_index(index.trim()) else {
                    return false;
                };
                let Some(color) = rgb(value) else {
                    return false;
                };
                if let Some(target) = self.palette.get_mut(usize::from(index)) {
                    *target = color;
                }
            }
            "search-foreground"
            | "search-background"
            | "search-selected-foreground"
            | "search-selected-background" => return self.set_search(key, value),
            _ => {
                let target = match key {
                    "cursor-color" => &mut self.cursor,
                    "cursor-text" => &mut self.cursor_text,
                    "selection-foreground" => &mut self.selection_foreground,
                    "selection-background" => &mut self.selection_background,
                    _ => return false,
                };
                *target = if value.is_empty() {
                    None
                } else {
                    let Some(color) = Color::parse(value) else {
                        return false;
                    };
                    Some(color)
                };
            }
        }
        true
    }
    /// Ghostty's `search-*` colors; an empty value restores the default.
    fn set_search(&mut self, key: &str, value: &str) -> bool {
        let defaults = Self::default();
        let (target, default) = match key {
            "search-foreground" => (&mut self.search_foreground, defaults.search_foreground),
            "search-background" => (&mut self.search_background, defaults.search_background),
            "search-selected-foreground" => (
                &mut self.search_selected_foreground,
                defaults.search_selected_foreground,
            ),
            _ => (
                &mut self.search_selected_background,
                defaults.search_selected_background,
            ),
        };
        let Some(color) = (if value.is_empty() {
            Some(default)
        } else {
            Color::parse(value)
        }) else {
            return false;
        };
        *target = color;
        true
    }
    #[must_use]
    pub fn entries(&self) -> Vec<(String, String)> {
        let mut entries = Vec::new();
        for (key, color) in [
            ("background", Some(Color::Rgb(self.background))),
            ("foreground", Some(Color::Rgb(self.foreground))),
            ("cursor-color", self.cursor),
            ("cursor-text", self.cursor_text),
            ("selection-foreground", self.selection_foreground),
            ("selection-background", self.selection_background),
            ("search-foreground", Some(self.search_foreground)),
            ("search-background", Some(self.search_background)),
            (
                "search-selected-foreground",
                Some(self.search_selected_foreground),
            ),
            (
                "search-selected-background",
                Some(self.search_selected_background),
            ),
        ] {
            let value = match color {
                None => String::new(),
                Some(Color::Rgb(rgb)) => hex(rgb),
                Some(Color::CellForeground) => String::from("cell-foreground"),
                Some(Color::CellBackground) => String::from("cell-background"),
            };
            entries.push((String::from(key), value));
        }
        for (index, color) in self.palette.iter().enumerate() {
            entries.push((String::from("palette"), format!("{index}={}", hex(*color))));
        }
        entries
    }
}
fn hex(rgb: Rgb) -> String {
    let [r, g, b] = rgb;
    format!("#{r:02x}{g:02x}{b:02x}")
}
fn palette_index(value: &str) -> Option<u8> {
    for (prefix, radix) in [("0x", 16), ("0o", 8), ("0b", 2)] {
        if let Some(value) = value.strip_prefix(prefix) {
            return u8::from_str_radix(value, radix).ok();
        }
    }
    value.parse().ok()
}
/// The `#rrggbb` of an X11 colour name. No name starts with `#`, holds a
/// `:` or is made of hex digits alone (tested below), so hex and `rgb:`
/// values, which is every theme, never unpack the table.
fn named(value: &str) -> Option<String> {
    if value.starts_with('#') || value.contains(':') || value.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    x11()
        .lines()
        .filter_map(|l| l.split_once(" = "))
        .find(|(name, _)| *name == value)
        .map(|(_, color)| String::from(color))
}
/// Ghostty accepts X11 names, hex, and X11 rgb/rgbi notation.
#[must_use]
pub fn rgb(value: &str) -> Option<Rgb> {
    let value = value.trim_matches([' ', '\t']);
    let named = named(value);
    let value = named.as_deref().unwrap_or(value);
    if let Some(value) = value.strip_prefix("rgb:") {
        return components(value, false);
    }
    if let Some(value) = value.strip_prefix("rgbi:") {
        return components(value, true);
    }
    let hash = value.starts_with('#');
    let value = value.strip_prefix('#').unwrap_or(value);
    if !(matches!(value.len(), 3 | 6) || hash && matches!(value.len(), 9 | 12)) {
        return None;
    }
    let width = value.len() / 3;
    let mut result = [0; 3];
    for (index, target) in result.iter_mut().enumerate() {
        *target = component(value.get(index * width..(index + 1) * width)?)?;
    }
    Some(result)
}
fn component(value: &str) -> Option<u8> {
    if value.is_empty() || value.len() > 4 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(value, 16).ok()?;
    u8::try_from(n * 255 / ((1 << (value.len() * 4)) - 1)).ok()
}
fn components(value: &str, intensity: bool) -> Option<Rgb> {
    let mut values = value.split('/');
    let mut result = [0; 3];
    for target in &mut result {
        let value = values.next()?;
        *target = if intensity {
            let n = crate::number::float(value)?;
            if !(0.0..=1.0).contains(&n) {
                return None;
            }
            // Float casts are bounded above and below by the check.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                (n * 255.0) as u8
            }
        } else {
            component(value)?
        };
    }
    if values.next().is_some() {
        return None;
    }
    Some(result)
}

/// `over` at `alpha` (0..=1) on `under`, per channel, rounded.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // Clamped to 0..=255.
pub fn blend(over: Rgb, under: Rgb, alpha: f32) -> Rgb {
    let alpha = if alpha.is_finite() {
        alpha.clamp(0.0, 1.0)
    } else {
        1.0
    };
    let mut out = [0_u8; 3];
    for ((o, a), b) in out.iter_mut().zip(over).zip(under) {
        let mixed = f32::from(a) * alpha + f32::from(b) * (1.0 - alpha);
        *o = libm::roundf(mixed).clamp(0.0, 255.0) as u8;
    }
    out
}

#[cfg(test)]
mod blend_tests {
    #[test]
    fn opacity_mixes_with_the_cell() {
        assert_eq!(
            super::blend([255, 255, 255], [0, 0, 0], 1.0),
            [255, 255, 255]
        );
        assert_eq!(super::blend([255, 255, 255], [0, 0, 0], 0.0), [0, 0, 0]);
        assert_eq!(
            super::blend([200, 100, 0], [0, 100, 200], 0.5),
            [100, 100, 100]
        );
        assert_eq!(super::blend([1, 2, 3], [4, 5, 6], f32::NAN), [1, 2, 3]);
    }
}
#[cfg(test)]
mod x11_tests {
    #[test]
    fn the_packed_table_is_colors_txt() {
        assert_eq!(super::x11(), include_str!("colors.txt"));
    }
    #[test]
    fn names_resolve_and_never_look_like_hex_or_rgb_values() {
        for line in super::x11().lines() {
            let (name, color) = line.split_once(" = ").unwrap();
            assert!(!name.starts_with('#') && !name.contains(':'), "{name}");
            assert!(!name.bytes().all(|b| b.is_ascii_hexdigit()), "{name}");
            assert_eq!(super::rgb(name), super::rgb(color), "{name}");
        }
        assert_eq!(super::rgb("red"), Some([255, 0, 0]));
        assert_eq!(super::rgb("fad"), Some([255, 170, 221]));
        assert_eq!(super::rgb("not a colour"), None);
    }
}
