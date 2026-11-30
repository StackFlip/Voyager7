//! Font settings validated before application reconfiguration.
extern crate alloc;
use alloc::{string::String, vec::Vec};
pub const KEYS: &[&str] = &[
    "font-family",
    "font-size",
    "font-feature",
    "font-variation",
    "font-variation-bold",
    "font-variation-italic",
    "font-variation-bold-italic",
    "font-style",
    "font-style-bold",
    "font-style-italic",
    "font-style-bold-italic",
];
/// The four styles' suffixes, in style order: regular, bold, italic, bold
/// italic (`font-variation*`, `font-style*`).
const STYLE_SUFFIXES: [&str; 4] = ["", "-bold", "-italic", "-bold-italic"];
/// At most this many `font-variation` entries per style.
pub const VARIATIONS_MAX: usize = 64;
/// Ghostty's `FontStyle`: which face a style uses.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FontStyle {
    /// The family's own face for the style (`default`).
    #[default]
    Default,
    /// The style is turned off: its text draws in the regular style (`false`).
    Disabled,
    /// The face whose style name is this, such as `Medium` or `Heavy`.
    Named(String),
}
/// A style index (0 regular, 1 bold, 2 italic, 3 bold italic) and the key
/// stem, for `font-variation*` and `font-style*`.
fn styled(key: &str) -> Option<(&'static str, usize)> {
    for stem in ["font-variation", "font-style"] {
        if let Some(rest) = key.strip_prefix(stem) {
            let index = STYLE_SUFFIXES.iter().position(|s| *s == rest)?;
            return Some((stem, index));
        }
    }
    None
}
/// Ghostty's `RepeatableFontVariation` entry: `id=value`, a four-letter
/// axis and a number, whitespace around each ignored.
#[must_use]
pub fn variation(value: &str) -> Option<([u8; 4], f32)> {
    let (id, number) = value.split_once('=')?;
    let id = <[u8; 4]>::try_from(id.trim().as_bytes()).ok()?;
    let number = crate::number::float32(number.trim()).filter(|n| n.is_finite())?;
    Some((id, number))
}
/// Voyager7 extensions parsed by [`FontConfig::set`] too (ADR 0009 namespace).
pub const NOSTALGIA_KEYS: &[&str] = &["v7-nostalgia", "v7-nostalgia-font"];
#[derive(Debug, Clone, PartialEq)]
pub struct FontConfig {
    pub family: String,
    pub families: Vec<String>,
    pub size: f32,
    pub features: Vec<(String, u32)>,
    /// `v7-nostalgia`: draw text with a bitmap font on an integer pixel grid.
    pub nostalgia: bool,
    /// `v7-nostalgia-font`: which bitmap font nostalgia mode draws with.
    pub nostalgia_font: NostalgiaFont,
    /// `font-variation`, `-bold`, `-italic`, `-bold-italic`: axes per style.
    pub variations: [Vec<([u8; 4], f32)>; 4],
    /// `font-style`, `-bold`, `-italic`, `-bold-italic`.
    pub styles: [FontStyle; 4],
}
/// The bitmap strike for `v7-nostalgia-font`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum NostalgiaFont {
    /// ANAKRON 8x12 (OFL), the sidecar `fonts\anakron-8x12.v7bf.z`.
    #[default]
    Anakron,
    /// The Windows "Terminal" raster font (conhost's 8x12 OEM strike).
    Terminal,
}
impl Default for FontConfig {
    fn default() -> Self {
        Self {
            family: String::new(),
            families: Vec::new(),
            size: 12.0,
            features: Vec::new(),
            nostalgia: false,
            nostalgia_font: NostalgiaFont::Anakron,
            variations: Default::default(),
            styles: Default::default(),
        }
    }
}
impl FontConfig {
    /// Whether style `index` (1 bold, 2 italic, 3 bold italic) is turned
    /// off with `font-style* = false`.
    #[must_use]
    pub fn style_disabled(&self, index: usize) -> bool {
        self.styles.get(index) == Some(&FontStyle::Disabled)
    }
    fn set_styled(&mut self, stem: &str, index: usize, value: &str) -> bool {
        if stem == "font-style" {
            let Some(slot) = self.styles.get_mut(index) else {
                return false;
            };
            *slot = match value {
                "" | "default" => FontStyle::Default,
                "false" => FontStyle::Disabled,
                name if name.len() <= 128 => FontStyle::Named(name.into()),
                _ => return false,
            };
            return true;
        }
        let Some(list) = self.variations.get_mut(index) else {
            return false;
        };
        if value.is_empty() {
            list.clear();
            return true;
        }
        match variation(value) {
            Some(axis) if list.len() < VARIATIONS_MAX => {
                list.push(axis);
                true
            }
            _ => false,
        }
    }
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        if let Some((stem, index)) = styled(key) {
            return self.set_styled(stem, index, value);
        }
        match key {
            "font-family" => {
                if value.is_empty() {
                    self.families.clear();
                    self.family.clear();
                } else {
                    if self.families.len() >= 256 {
                        return false;
                    }
                    if self.families.is_empty() {
                        self.family = value.into();
                    }
                    self.families.push(value.into());
                }
            }
            "font-size" => {
                let Some(size) =
                    crate::number::float32(if value.is_empty() { "12" } else { value })
                else {
                    return false;
                };
                if !size.is_finite() || !(1.0..=128.0).contains(&size) {
                    return false;
                }
                self.size = size;
            }
            "font-feature" => {
                if value.is_empty() {
                    self.features.clear();
                    return true;
                }
                let (tag, enabled) = value.split_once('=').unwrap_or((value, "1"));
                let (tag, enabled) = tag.strip_prefix('-').map_or((tag, enabled), |t| (t, "0"));
                let tag = tag.strip_prefix('+').unwrap_or(tag);
                if tag.len() != 4 || !tag.bytes().all(|b| b.is_ascii_alphanumeric()) {
                    return false;
                }
                let Ok(enabled) = enabled.parse() else {
                    return false;
                };
                if self.features.len() >= 256 {
                    return false;
                }
                self.features.push((tag.into(), enabled));
            }
            "v7-nostalgia" => match value {
                "" | "false" => self.nostalgia = false,
                "true" => self.nostalgia = true,
                _ => return false,
            },
            "v7-nostalgia-font" => match value {
                "" | "anakron" => self.nostalgia_font = NostalgiaFont::Anakron,
                "terminal" => self.nostalgia_font = NostalgiaFont::Terminal,
                _ => return false,
            },
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variations_parse_as_ghostty_s() {
        let mut font = FontConfig::default();
        assert!(font.set("font-variation", "wght=200"));
        assert!(font.set("font-variation", " wdth = 87.5 "));
        assert!(font.set("font-variation-bold-italic", "slnt=-12"));
        assert_eq!(font.variations[0], [(*b"wght", 200.0), (*b"wdth", 87.5)]);
        assert_eq!(font.variations[3], [(*b"slnt", -12.0)]);
        assert!(font.variations[1].is_empty());
        for bad in ["wght", "wgh=1", "wghtt=1", "wght=heavy", "wght=inf"] {
            assert!(!font.set("font-variation-italic", bad), "{bad}");
        }
        assert!(font.set("font-variation", ""));
        assert!(font.variations[0].is_empty());
    }

    #[test]
    fn styles_are_default_off_or_named() {
        let mut font = FontConfig::default();
        assert!(font.set("font-style", "Medium"));
        assert!(font.set("font-style-bold", "false"));
        assert!(font.set("font-style-italic", "default"));
        assert_eq!(font.styles[0], FontStyle::Named("Medium".into()));
        assert!(font.style_disabled(1));
        assert!(!font.style_disabled(2));
        assert!(font.set("font-style-bold", ""));
        assert!(!font.style_disabled(1));
        assert!(!font.set("font-style-heavy", "x"));
    }

    #[test]
    fn variations_are_bounded() {
        let mut font = FontConfig::default();
        for _ in 0..VARIATIONS_MAX {
            assert!(font.set("font-variation", "wght=300"));
        }
        assert!(!font.set("font-variation", "wght=300"));
    }
}
