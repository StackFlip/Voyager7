//! The Settings window's theme picker and palette grid (ADR 0016): the
//! themes `+list-themes` knows, user themes first, searched and filtered
//! like Ghostty's `--color`; the `theme` value as one name or a
//! `light:NAME,dark:NAME` pair; and where each of the 256 palette colours
//! comes from once the theme and the configuration's colour keys apply.
extern crate alloc;
use crate::colors::{Colors, Rgb};
use crate::theme_preview::{Filter, Theme};
use alloc::{format, string::String, vec::Vec};

/// What a picker row draws: the theme's colours, read once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    /// From the user's themes folder.
    pub user: bool,
    pub background: Rgb,
    pub foreground: Rgb,
    pub cursor: Rgb,
    /// The 16 colours programs pick from.
    pub palette: [Rgb; 16],
    /// Why it cannot be used, for a broken user file.
    pub error: Option<String>,
}
impl Entry {
    /// Ghostty's `+list-themes --color` test.
    #[must_use]
    pub fn dark(&self) -> bool {
        crate::themes::dark_background(self.background)
    }
    /// Shown for `filter` and the search text (any case, any part).
    #[must_use]
    pub fn shows(&self, filter: Filter, search: &str) -> bool {
        let kept = match filter {
            Filter::All => true,
            Filter::Dark => self.dark(),
            Filter::Light => !self.dark(),
        };
        kept && (search.is_empty() || contains(&self.name, search))
    }
}
/// `needle` in `haystack` without regard to ASCII case.
fn contains(haystack: &str, needle: &str) -> bool {
    let needle = needle.trim().to_ascii_lowercase();
    haystack.to_ascii_lowercase().contains(&needle)
}
/// The colours a row shows for `colors` (Ghostty's defaults when it is the
/// "no theme" row).
#[must_use]
pub fn entry(name: &str, user: bool, colors: &Colors) -> Entry {
    let mut palette = [[0; 3]; 16];
    for (slot, color) in palette.iter_mut().zip(&colors.palette) {
        *slot = *color;
    }
    let cursor = colors.cursor.map_or(colors.foreground, |c| {
        c.resolve(colors.foreground, colors.background)
    });
    Entry {
        name: name.into(),
        user,
        background: colors.background,
        foreground: colors.foreground,
        cursor,
        palette,
        error: None,
    }
}
/// Every theme as the picker lists it: the user's themes first, then the
/// built-in ones, each group in `+list-themes` order. A user theme hides a
/// built-in one of the same name, as the lookup does.
#[must_use]
pub fn entries(themes: &[Theme]) -> Vec<Entry> {
    let mut list: Vec<Entry> = Vec::with_capacity(themes.len());
    for user in [true, false] {
        for theme in themes.iter().filter(|t| t.user == user) {
            if !user
                && list
                    .iter()
                    .any(|e| e.user && crate::profiles::same(&e.name, &theme.name))
            {
                continue;
            }
            let mut row = entry(&theme.name, theme.user, &theme.colors);
            row.error.clone_from(&theme.error);
            list.push(row);
        }
    }
    list
}

/// A `theme` value as the picker edits it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Choice {
    /// No theme: Ghostty's default colours.
    #[default]
    None,
    /// One theme for both app modes.
    Single(String),
    /// Ghostty's `light:NAME,dark:NAME`.
    Pair { light: String, dark: String },
    /// A value Ghostty rejects; kept as written until replaced.
    Invalid(String),
}
impl Choice {
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match crate::themes::Theme::parse(value.trim()) {
            Ok(None) => Self::None,
            Ok(Some(theme)) if theme.conditional() || is_pair(value) => Self::Pair {
                light: theme.light,
                dark: theme.dark,
            },
            Ok(Some(theme)) => Self::Single(theme.light),
            Err(_) => Self::Invalid(value.into()),
        }
    }
    /// The value written to the configuration (empty for no theme).
    #[must_use]
    pub fn value(&self) -> String {
        match self {
            Self::None => String::new(),
            Self::Single(name) if is_pair(name) => {
                format!("light:{},dark:{}", quoted(name), quoted(name))
            }
            Self::Single(name) => name.clone(),
            Self::Pair { light, dark } => format!("light:{},dark:{}", quoted(light), quoted(dark)),
            Self::Invalid(value) => value.clone(),
        }
    }
    /// The theme in use for an app mode (None: Ghostty's colours).
    #[must_use]
    pub fn name(&self, dark: bool) -> Option<&str> {
        match self {
            Self::Single(name) => Some(name),
            Self::Pair { light, dark: night } => Some(if dark { night } else { light }),
            Self::None | Self::Invalid(_) => None,
        }
    }
    /// Pick `name` (None: no theme) for both modes, or with `pair` for the
    /// mode `dark` says, keeping the other side.
    #[must_use]
    pub fn pick(&self, name: Option<&str>, pair: Option<bool>) -> Self {
        let Some(dark) = pair else {
            return name.map_or(Self::None, |n| Self::Single(n.into()));
        };
        // A pair needs both names: an empty side takes the other one.
        let (mut light, mut night) = (
            self.name(false).map(String::from),
            self.name(true).map(String::from),
        );
        let slot = if dark { &mut night } else { &mut light };
        *slot = name.map(String::from);
        match (light, night) {
            (None, None) => Self::None,
            (Some(light), None) => Self::Pair {
                dark: light.clone(),
                light,
            },
            (None, Some(dark)) => Self::Pair {
                light: dark.clone(),
                dark,
            },
            (Some(light), Some(dark)) => Self::Pair { light, dark },
        }
    }
    /// The same themes as one name (both sides alike) or as a pair. Turning
    /// the pair off keeps the side the app mode (`dark`) uses now.
    #[must_use]
    pub fn split(&self, pair: bool, dark: bool) -> Self {
        match (self, pair) {
            (Self::Single(name), true) => Self::Pair {
                light: name.clone(),
                dark: name.clone(),
            },
            (Self::Pair { .. }, false) => self
                .name(dark)
                .map_or(Self::None, |n| Self::Single(n.into())),
            _ => self.clone(),
        }
    }
}
/// Whether Ghostty would read `value` as a light/dark pair.
fn is_pair(value: &str) -> bool {
    value.contains([',', '=']) || value.find(':').is_some_and(|i| i != 1)
}
/// A name inside a pair, quoted (as Ghostty's parser unquotes) when it
/// holds a comma, quote or backslash, or has spaces at its ends.
fn quoted(name: &str) -> String {
    if !name.contains([',', '"', '\\']) && name.trim() == name {
        return name.into();
    }
    let mut out = String::from("\"");
    for c in name.chars() {
        if matches!(c, '"' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// Where an effective palette colour comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Ghostty's default.
    Default,
    /// The theme.
    Theme,
    /// A `palette = N=COLOR` line in the configuration.
    Config,
}
/// The colours a terminal ends up with: Ghostty's defaults, then the
/// theme's entries, then the configuration's colour keys (`config`, in
/// order), and where each palette colour came from.
#[must_use]
pub fn effective(
    theme: &[(String, String)],
    config: &[(String, String)],
) -> (Colors, [Origin; 256]) {
    let mut colors = Colors::default();
    let mut origins = [Origin::Default; 256];
    for (entries, origin) in [(theme, Origin::Theme), (config, Origin::Config)] {
        for (key, value) in entries {
            if !crate::colors::KEYS.contains(&key.as_str()) || !colors.set(key, value) {
                continue;
            }
            if key != "palette" {
                continue;
            }
            if value.is_empty() {
                origins = [Origin::Default; 256];
            } else if let Some(slot) = palette_index(value).and_then(|i| origins.get_mut(i)) {
                *slot = origin;
            }
        }
    }
    (colors, origins)
}
/// The index of a `palette` value (`N=COLOR`).
#[must_use]
pub fn palette_index(value: &str) -> Option<usize> {
    let (index, _) = value.split_once('=')?;
    index.trim().parse().ok().filter(|i: &usize| *i < 256)
}
/// The `palette` lines with entry `index` set to `color` (None: removed),
/// in place of every earlier line for that index.
#[must_use]
pub fn set_palette(lines: &str, index: usize, color: Option<Rgb>) -> String {
    let mut out: Vec<String> = lines
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && palette_index(line) != Some(index))
        .map(String::from)
        .collect();
    if let Some([r, g, b]) = color {
        out.push(format!("{index}=#{r:02x}{g:02x}{b:02x}"));
    }
    crate::sort::by_key(&mut out, |line| palette_index(line).unwrap_or(usize::MAX));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn theme(name: &str, user: bool, background: Rgb) -> Theme {
        let colors = Colors {
            background,
            ..Colors::default()
        };
        Theme {
            name: name.into(),
            user,
            path: String::new(),
            colors,
            problems: Vec::new(),
            error: None,
        }
    }

    #[test]
    fn user_themes_come_first_and_hide_a_built_in_namesake() {
        let list = entries(&[
            theme("Alpha", false, [0; 3]),
            theme("dracula", true, [0; 3]),
            theme("Dracula", false, [0; 3]),
            theme("Zeta", true, [255; 3]),
        ]);
        let names: Vec<_> = list.iter().map(|e| (e.name.as_str(), e.user)).collect();
        assert_eq!(names, [("dracula", true), ("Zeta", true), ("Alpha", false)]);
        assert!(list[0].dark());
        assert!(!list[1].dark());
        assert!(list[1].shows(Filter::Light, "et"));
        assert!(!list[1].shows(Filter::Dark, ""));
        assert!(list[2].shows(Filter::All, "ALP"));
        assert!(!list[2].shows(Filter::All, "beta"));
    }

    #[test]
    fn values_parse_and_write_as_ghostty_reads_them() {
        assert_eq!(Choice::parse(""), Choice::None);
        assert_eq!(Choice::parse("Dracula"), Choice::Single("Dracula".into()));
        assert_eq!(
            Choice::parse("light:Alpha, dark:Beta"),
            Choice::Pair {
                light: "Alpha".into(),
                dark: "Beta".into()
            }
        );
        assert!(matches!(Choice::parse("light:x"), Choice::Invalid(_)));
        assert_eq!(
            Choice::parse("C:\\themes\\mine").value(),
            "C:\\themes\\mine"
        );
        let pair = Choice::Pair {
            light: "a,b".into(),
            dark: "Beta".into(),
        };
        assert_eq!(pair.value(), "light:\"a,b\",dark:Beta");
        assert_eq!(Choice::parse(&pair.value()), pair);
        // A single name Ghostty would read as a pair is written as one.
        let odd = Choice::Single("x=y".into());
        assert_eq!(odd.value(), "light:x=y,dark:x=y");
        assert_eq!(Choice::parse(&odd.value()).name(true), Some("x=y"));
    }

    #[test]
    fn picking_sets_one_side_or_both() {
        let none = Choice::None;
        assert_eq!(none.pick(Some("A"), None), Choice::Single("A".into()));
        let pair = none.pick(Some("A"), Some(true));
        assert_eq!(
            pair,
            Choice::Pair {
                light: "A".into(),
                dark: "A".into()
            }
        );
        let pair = pair.pick(Some("B"), Some(false));
        assert_eq!(pair.value(), "light:B,dark:A");
        assert_eq!(pair.pick(None, None), Choice::None);
        assert_eq!(pair.split(false, false), Choice::Single("B".into()));
        assert_eq!(pair.split(false, true), Choice::Single("A".into()));
        assert_eq!(
            Choice::Single("C".into()).split(true, false).value(),
            "light:C,dark:C"
        );
    }

    #[test]
    fn effective_palette_layers_theme_then_configuration() {
        let theme = vec![
            ("palette".into(), "1=#110000".into()),
            ("palette".into(), "2=#220000".into()),
            ("background".into(), "#000011".into()),
        ];
        let config = vec![
            ("palette".into(), "2=#002200".into()),
            ("foreground".into(), "#eeeeee".into()),
        ];
        let (colors, origins) = effective(&theme, &config);
        assert_eq!(colors.palette[1], [0x11, 0, 0]);
        assert_eq!(colors.palette[2], [0, 0x22, 0]);
        assert_eq!(colors.background, [0, 0, 0x11]);
        assert_eq!(colors.foreground, [0xee; 3]);
        assert_eq!(origins[0], Origin::Default);
        assert_eq!(origins[1], Origin::Theme);
        assert_eq!(origins[2], Origin::Config);
        // An empty `palette =` resets every colour.
        let (_, origins) = effective(&theme, &[("palette".into(), String::new())]);
        assert_eq!(origins[1], Origin::Default);
    }

    #[test]
    fn palette_lines_change_one_entry() {
        let lines = "4=red\n1=#010101\n4=blue";
        assert_eq!(
            set_palette(lines, 4, Some([0xab, 0xcd, 0xef])),
            "1=#010101\n4=#abcdef"
        );
        assert_eq!(set_palette(lines, 4, None), "1=#010101");
        assert_eq!(set_palette("", 255, Some([0; 3])), "255=#000000");
        assert_eq!(palette_index(" 7 = red"), Some(7));
        assert_eq!(palette_index("256=red"), None);
    }
}
