//! Ghostty's `theme` key (ADR 0016): the value, where a named theme is found
//! and the built-in collection, Ghostty v1.4.0's themes plus Windows
//! Terminal's Campbell, Campbell Powershell and Vintage, packed by `cargo xtask themes`.
//!
//! Theme data: iTerm2-Color-Schemes release-20261019-151001-86a776d (MIT,
//! Copyright (c) 2011 to Present Mark Badolato; each theme's copyright belongs
//! to its author) and Windows Terminal v1.25.3131.0 defaults.json (MIT,
//! Copyright (c) Microsoft Corporation). See licenses/Third-party.txt.
extern crate alloc;
use alloc::{format, string::String, vec::Vec};

/// The configuration key.
pub const KEY: &str = "theme";

/// The packed collection: zlib over [`encode`]'s layout.
pub const PACKED: &[u8] = include_bytes!("../data/themes.v7t.z");
/// The decompressed collection is never larger than this.
pub const UNPACKED_MAX: usize = 512 * 1024;
const MAGIC: &[u8; 4] = b"V7T1";

/// The colour slots a packed theme may set, in theme-file order: `palette`
/// 0 to 15, then these keys.
pub const SLOT_KEYS: [&str; 6] = [
    "background",
    "foreground",
    "cursor-color",
    "cursor-text",
    "selection-background",
    "selection-foreground",
];
const SLOTS: usize = 16 + SLOT_KEYS.len();

/// The keys a theme file cannot set; Ghostty ignores them silently.
pub const IGNORED_KEYS: [&str; 2] = ["theme", "config-file"];

/// A `theme` value Ghostty would reject.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Invalid;

/// A `theme` value: one name or path for both modes, or a light/dark pair.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub light: String,
    pub dark: String,
}
impl Theme {
    /// Ghostty's `Theme.parseCLI`. Empty is the default (no theme): `None`.
    /// # Errors
    /// An invalid light/dark pair.
    pub fn parse(value: &str) -> Result<Option<Self>, Invalid> {
        if value.is_empty() {
            return Ok(None);
        }
        // A colon at index 1 is a drive letter (Ghostty's Windows rule).
        let colon = value.find(':').is_some_and(|i| i != 1);
        if value.contains([',', '=']) || colon {
            return pair(value).map(Some).map_err(|()| Invalid);
        }
        let name = value.trim_matches(WHITESPACE);
        Ok(Some(Self {
            light: name.into(),
            dark: name.into(),
        }))
    }
    /// The theme for Windows' app mode.
    #[must_use]
    pub fn name(&self, dark: bool) -> &str {
        if dark { &self.dark } else { &self.light }
    }
    /// Light and dark name different themes.
    #[must_use]
    pub fn conditional(&self) -> bool {
        self.light != self.dark
    }
}
/// Ghostty's `cli.args.whitespace`.
const WHITESPACE: [char; 2] = [' ', '\t'];

/// `light:NAME,dark:NAME` as Ghostty's `parseAutoStruct` reads it.
fn pair(value: &str) -> Result<Theme, ()> {
    let mut light = None;
    let mut dark = None;
    for entry in split_commas(value)? {
        let (key, value) = entry.split_once(':').ok_or(())?;
        let value = value.trim_matches(WHITESPACE);
        let value = if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
            unescape(value.get(1..value.len() - 1).ok_or(())?)?
        } else {
            String::from(value)
        };
        match key.trim_matches(WHITESPACE) {
            "light" => light = Some(value),
            "dark" => dark = Some(value),
            _ => return Err(()),
        }
    }
    Ok(Theme {
        light: light.ok_or(())?,
        dark: dark.ok_or(())?,
    })
}
/// Ghostty's `CommaSplitter`: commas inside double quotes do not split.
fn split_commas(value: &str) -> Result<Vec<&str>, ()> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    let mut escaped = false;
    for (index, c) in value.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ',' if !quoted => {
                parts.push(value.get(start..index).ok_or(())?);
                start = index + 1;
            }
            _ => {}
        }
    }
    if quoted {
        return Err(());
    }
    parts.push(value.get(start..).ok_or(())?);
    Ok(parts)
}
/// The escapes a Zig string literal allows that a theme name could use.
fn unescape(value: &str) -> Result<String, ()> {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next().ok_or(())? {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            c @ ('\\' | '"' | '\'') => out.push(c),
            _ => return Err(()),
        }
    }
    Ok(out)
}

/// Whether Ghostty treats `path` as absolute on Windows: rooted (`\x`,
/// `/x`, `\\server`) or a drive letter with a separator.
#[must_use]
pub fn absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    matches!(bytes.first(), Some(b'\\' | b'/'))
        || (bytes.first().is_some_and(u8::is_ascii_alphabetic)
            && bytes.get(1) == Some(&b':')
            && matches!(bytes.get(2), Some(b'\\' | b'/')))
}

/// Where a theme was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// A file: the user's themes folder or an absolute path.
    File { path: String, text: String },
    /// The built-in collection, by index.
    Bundled(usize),
}

/// What [`locate`] reads: the themes folder, the home folder for `~\`, a file
/// reader (Windows errors 2 and 3 are "not found") and the collection.
pub struct Lookup<'a, R: FnMut(&str) -> Result<Vec<u8>, u32>> {
    pub folder: &'a str,
    pub home: &'a str,
    pub read: R,
    pub collection: Option<&'a Collection>,
}
impl<R: FnMut(&str) -> Result<Vec<u8>, u32>> core::fmt::Debug for Lookup<'_, R> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Lookup")
            .field("folder", &self.folder)
            .finish_non_exhaustive()
    }
}

/// Ghostty's `theme.open`: an absolute path only there, else the themes
/// folder, then the built-in collection. Errors are Ghostty's diagnostics.
/// # Errors
/// Each place tried, worded as Ghostty does.
pub fn locate<R: FnMut(&str) -> Result<Vec<u8>, u32>>(
    name: &str,
    lookup: &mut Lookup<'_, R>,
) -> Result<Found, Vec<String>> {
    let expanded;
    let name = match (
        name.strip_prefix("~\\").or_else(|| name.strip_prefix("~/")),
        lookup.home,
    ) {
        (Some(rest), home) if !home.is_empty() => {
            expanded = format!("{}\\{rest}", home.trim_end_matches(['\\', '/']));
            expanded.as_str()
        }
        _ => name,
    };
    if absolute(name) {
        return match (lookup.read)(name) {
            Ok(bytes) => file(name, name, &bytes),
            Err(2 | 3) => Err(alloc::vec![format!(
                "failed to load theme from the path \"{name}\""
            )]),
            Err(code) => Err(alloc::vec![format!(
                "failed to load theme from the path \"{name}\": Windows error {code}"
            )]),
        };
    }
    if name.contains(['\\', '/']) {
        return Err(alloc::vec![format!(
            "theme \"{name}\" cannot include path separators unless it is an absolute path"
        )]);
    }
    let mut tried = Vec::new();
    if !lookup.folder.is_empty() {
        let path = format!("{}\\{name}", lookup.folder.trim_end_matches(['\\', '/']));
        match (lookup.read)(&path) {
            Ok(bytes) => return file(name, &path, &bytes),
            Err(2 | 3) => tried.push(format!("theme \"{name}\" not found, tried path \"{path}\"")),
            Err(code) => {
                return Err(alloc::vec![format!(
                    "failed to load theme \"{name}\" from the file \"{path}\": Windows error {code}"
                )]);
            }
        }
    }
    if let Some(index) = lookup.collection.and_then(|c| c.find(name)) {
        return Ok(Found::Bundled(index));
    }
    tried.push(format!(
        "theme \"{name}\" not found in the built-in collection (voyager7 +list-themes lists it)"
    ));
    Err(tried)
}
fn file(name: &str, path: &str, bytes: &[u8]) -> Result<Found, Vec<String>> {
    match core::str::from_utf8(bytes) {
        Ok(text) if bytes.len() <= crate::config::FILE_BYTES_MAX => Ok(Found::File {
            path: path.into(),
            text: text.trim_start_matches('\u{feff}').into(),
        }),
        _ => Err(alloc::vec![format!(
            "not reading theme \"{name}\" from \"{path}\": not a UTF-8 file of at most 1 MiB"
        )]),
    }
}

/// The entries of a theme file, Ghostty syntax, without the keys a theme
/// cannot set. Problems go to `config.diagnostics`.
#[must_use]
pub fn entries(path: &str, text: &str) -> crate::config::Config {
    let mut config = crate::config::Config::default();
    config.file(path, text.as_bytes());
    let keep: Vec<bool> = config
        .entries
        .iter()
        .map(|(key, _)| !IGNORED_KEYS.contains(&key.as_str()))
        .collect();
    let mut flags = keep.iter();
    config
        .entries
        .retain(|_| flags.next().copied().unwrap_or(false));
    let mut flags = keep.iter();
    config
        .sources
        .retain(|_| flags.next().copied().unwrap_or(false));
    let mut flags = keep.iter();
    config
        .lines
        .retain(|_| flags.next().copied().unwrap_or(false));
    config
}

/// The built-in themes, unpacked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Collection {
    names: Vec<String>,
    /// Per theme: the slot mask and its colours.
    themes: Vec<(u32, Vec<[u8; 3]>)>,
}
impl Collection {
    /// Unpack [`PACKED`].
    /// # Errors
    /// A corrupt table.
    pub fn bundled() -> Result<Self, String> {
        let bytes = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(PACKED, UNPACKED_MAX)
            .map_err(|_| String::from("the built-in themes are corrupt"))?;
        Self::decode(&bytes)
    }
    /// Read [`encode`]'s layout.
    /// # Errors
    /// A corrupt table.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let corrupt = || String::from("the built-in themes are corrupt");
        let rest = bytes.strip_prefix(MAGIC).ok_or_else(corrupt)?;
        let (count, mut rest) = rest.split_first_chunk::<2>().ok_or_else(corrupt)?;
        let count = usize::from(u16::from_le_bytes(*count));
        let mut names = Vec::with_capacity(count);
        for _ in 0..count {
            let end = rest.iter().position(|b| *b == b'\n').ok_or_else(corrupt)?;
            let name = rest.get(..end).ok_or_else(corrupt)?;
            names.push(String::from(
                core::str::from_utf8(name).map_err(|_| corrupt())?,
            ));
            rest = rest.get(end + 1..).ok_or_else(corrupt)?;
        }
        let mut themes = Vec::with_capacity(count);
        for _ in 0..count {
            let (mask, after) = rest.split_first_chunk::<4>().ok_or_else(corrupt)?;
            let mask = u32::from_le_bytes(*mask);
            let set = usize::try_from(mask.count_ones()).map_err(|_| corrupt())?;
            let (colors, after) = after.split_at_checked(set * 3).ok_or_else(corrupt)?;
            let colors = colors
                .chunks_exact(3)
                .map(|c| [c.first().copied(), c.get(1).copied(), c.get(2).copied()])
                .map(|[r, g, b]| Some([r?, g?, b?]))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(corrupt)?;
            themes.push((mask, colors));
            rest = after;
        }
        if !rest.is_empty() || mask_overflow(&themes) {
            return Err(corrupt());
        }
        Ok(Self { names, themes })
    }
    /// The theme names, sorted without regard to ASCII case.
    #[must_use]
    pub fn names(&self) -> &[String] {
        &self.names
    }
    /// A theme by name: exactly, else without regard to case (as the Windows
    /// file system would find a file).
    #[must_use]
    pub fn find(&self, name: &str) -> Option<usize> {
        self.names.iter().position(|n| n == name).or_else(|| {
            self.names
                .iter()
                .position(|n| crate::profiles::same(n, name))
        })
    }
    /// Theme `index` as a Ghostty theme file.
    #[must_use]
    pub fn text(&self, index: usize) -> String {
        use core::fmt::Write;
        let mut text = String::new();
        let Some((mask, colors)) = self.themes.get(index) else {
            return text;
        };
        let mut colors = colors.iter();
        for slot in 0..SLOTS {
            if mask & (1 << slot) == 0 {
                continue;
            }
            let Some([r, g, b]) = colors.next() else {
                break;
            };
            let _ = if let Some(key) = slot.checked_sub(16).and_then(|i| SLOT_KEYS.get(i)) {
                writeln!(text, "{key} = #{r:02x}{g:02x}{b:02x}")
            } else {
                writeln!(text, "palette = {slot}=#{r:02x}{g:02x}{b:02x}")
            };
        }
        text
    }
}
fn mask_overflow(themes: &[(u32, Vec<[u8; 3]>)]) -> bool {
    themes.iter().any(|(mask, _)| mask >> SLOTS != 0)
}

/// Pack themes (name, theme-file text), sorted as `+list-themes` lists them.
/// Every line must be `palette = N=#rrggbb` or a [`SLOT_KEYS`] key with
/// `#rrggbb`, so unpacking gives the same configuration back.
/// # Errors
/// A theme with any other line, a duplicate name or too many themes.
pub fn encode(themes: &[(String, String)]) -> Result<Vec<u8>, String> {
    let mut sorted: Vec<&(String, String)> = themes.iter().collect();
    crate::sort::by(&mut sorted, |a, b| order(&a.0, &b.0));
    let count = u16::try_from(sorted.len()).map_err(|_| String::from("too many themes"))?;
    let mut out = Vec::from(MAGIC.as_slice());
    out.extend_from_slice(&count.to_le_bytes());
    for pair in sorted.windows(2) {
        if let [a, b] = pair
            && crate::profiles::same(&a.0, &b.0)
        {
            return Err(format!("duplicate theme {}", a.0));
        }
    }
    for (name, _) in &sorted {
        if name.contains(['\n', '\\', '/']) || name.is_empty() {
            return Err(format!("invalid theme name {name:?}"));
        }
        out.extend_from_slice(name.as_bytes());
        out.push(b'\n');
    }
    for (name, text) in &sorted {
        let slots = slots(text).map_err(|line| format!("{name}: cannot pack {line:?}"))?;
        let mut mask = 0_u32;
        let mut colors = Vec::new();
        for (slot, color) in slots.iter().enumerate() {
            if let Some(color) = color {
                mask |= 1 << slot;
                colors.extend_from_slice(color);
            }
        }
        out.extend_from_slice(&mask.to_le_bytes());
        out.extend_from_slice(&colors);
    }
    Ok(out)
}
fn slots(text: &str) -> Result<[Option<[u8; 3]>; SLOTS], String> {
    let mut slots = [None; SLOTS];
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let bad = || String::from(line);
        let (key, value) = line.split_once('=').ok_or_else(bad)?;
        let (slot, value) = if key.trim() == "palette" {
            let (index, value) = value.split_once('=').ok_or_else(bad)?;
            let index: usize = index.trim().parse().map_err(|_| bad())?;
            if index >= 16 {
                return Err(bad());
            }
            (index, value)
        } else {
            let at = SLOT_KEYS
                .iter()
                .position(|k| *k == key.trim())
                .ok_or_else(bad)?;
            (16 + at, value)
        };
        let hex = value
            .trim()
            .strip_prefix('#')
            .filter(|h| h.len() == 6)
            .ok_or_else(bad)?;
        let rgb = u32::from_str_radix(hex, 16).map_err(|_| bad())?;
        let [_, r, g, b] = rgb.to_be_bytes();
        let target = slots.get_mut(slot).ok_or_else(bad)?;
        if target.is_some() {
            return Err(bad());
        }
        *target = Some([r, g, b]);
    }
    Ok(slots)
}
/// Ghostty's `+list-themes` order: ASCII case-insensitive.
#[must_use]
pub fn order(a: &str, b: &str) -> core::cmp::Ordering {
    a.bytes()
        .map(|c| c.to_ascii_lowercase())
        .cmp(b.bytes().map(|c| c.to_ascii_lowercase()))
}

/// Ghostty's `+list-themes --color` test: luminance below one half is dark.
#[must_use]
pub fn dark_background([red, green, blue]: [u8; 3]) -> bool {
    // 0.2126 R + 0.7152 G + 0.0722 B < 0.5, each channel 0..1, in integers.
    let sum = 2126 * u32::from(red) + 7152 * u32::from(green) + 722 * u32::from(blue);
    sum * 2 < 10_000 * 255
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn values_parse_as_ghostty_does() {
        let one = |n: &str| Theme {
            light: n.into(),
            dark: n.into(),
        };
        assert_eq!(Theme::parse(""), Ok(None));
        assert_eq!(Theme::parse("  foo  "), Ok(Some(one("foo"))));
        assert_eq!(Theme::parse("Rose Pine"), Ok(Some(one("Rose Pine"))));
        assert_eq!(Theme::parse(r"C:\t\x"), Ok(Some(one(r"C:\t\x"))));
        let pair = Theme::parse(" light:foo,  dark : bar  ").unwrap().unwrap();
        assert_eq!((pair.light.as_str(), pair.dark.as_str()), ("foo", "bar"));
        assert!(pair.conditional());
        assert_eq!(pair.name(true), "bar");
        let quoted = Theme::parse(r#"dark:"a,b",light:c"#).unwrap().unwrap();
        assert_eq!(quoted.dark, "a,b");
        for bad in [
            "light:foo",
            "foo,bar",
            "light=foo,dark=bar",
            "dark:a,light:b,x:c",
        ] {
            assert_eq!(Theme::parse(bad), Err(Invalid), "{bad}");
        }
        // A colon at index 1 is a drive letter, not a pair (Ghostty).
        assert_eq!(Theme::parse("a:b"), Ok(Some(one("a:b"))));
        assert!(absolute(r"C:\x") && absolute(r"\\s\x") && absolute("/x"));
        assert!(!absolute("C:x") && !absolute("x/y"));
    }

    #[test]
    fn the_collection_has_ghosttys_themes_and_campbell() {
        let collection = Collection::bundled().unwrap();
        assert_eq!(collection.names().len(), 822);
        let names = collection.names();
        assert!(names.windows(2).all(|w| order(&w[0], &w[1]).is_lt()));
        let dracula = collection.find("dracula").unwrap();
        let text = collection.text(dracula);
        assert!(text.starts_with("palette = 0=#21222c\n"), "{text}");
        assert!(text.contains("background = #282a36\nforeground = #f8f8f2\n"));
        assert!(text.ends_with("selection-foreground = #ffffff\n"));
        let campbell = collection.text(collection.find("Campbell Powershell").unwrap());
        assert!(campbell.contains("background = #012456\n"));
        assert!(campbell.contains("palette = 12=#3b78ff\n"));
        assert!(!campbell.contains("selection"));
        assert_eq!(
            collection
                .text(collection.find("Campbell").unwrap())
                .lines()
                .count(),
            19
        );
        assert!(collection.find("Campbell Powershell").is_some());
        let vintage = collection.text(collection.find("Vintage").unwrap());
        assert!(vintage.contains("palette = 1=#800000\n"));
        assert!(vintage.contains("background = #000000\nforeground = #c0c0c0\n"));
        assert_eq!(collection.find("Nope"), None);
    }

    #[test]
    fn packing_refuses_what_it_cannot_restore() {
        let ok = vec![(
            "B".into(),
            "palette = 1=#010203\nbackground = #ffffff\n".into(),
        )];
        let packed = encode(&ok).unwrap();
        let collection = Collection::decode(&packed).unwrap();
        assert_eq!(
            collection.text(0),
            "palette = 1=#010203\nbackground = #ffffff\n"
        );
        for bad in [
            "font-size = 3\n",
            "background = red\n",
            "palette = 16=#000000\n",
            "background = #000000\nbackground = #000000\n",
        ] {
            assert!(encode(&[("x".into(), bad.into())]).is_err(), "{bad}");
        }
        assert!(encode(&[("a".into(), String::new()), ("A".into(), String::new())]).is_err());
        assert!(Collection::decode(&packed[..packed.len() - 1]).is_err());
    }

    fn lookup<'a>(
        files: &'a [(&'a str, &'a str)],
        collection: &'a Collection,
    ) -> Lookup<'a, impl FnMut(&str) -> Result<Vec<u8>, u32> + 'a> {
        Lookup {
            folder: r"C:\cfg\themes",
            home: r"C:\Users\me",
            read: move |path: &str| {
                files
                    .iter()
                    .find(|(p, _)| *p == path)
                    .map(|(_, t)| t.as_bytes().to_vec())
                    .ok_or(2)
            },
            collection: Some(collection),
        }
    }

    #[test]
    fn user_themes_win_then_the_collection() {
        let collection = Collection::bundled().unwrap();
        let files = [
            (r"C:\cfg\themes\Dracula", "background = #000001\n"),
            (r"C:\abs\mine", "background = #000002\n"),
            (r"C:\Users\me\t\x", "background = #000003\n"),
        ];
        let mut look = lookup(&files, &collection);
        let found = locate("Dracula", &mut look).unwrap();
        assert!(matches!(found, Found::File { ref path, .. } if path == r"C:\cfg\themes\Dracula"));
        assert_eq!(
            locate("Nord", &mut look),
            Ok(Found::Bundled(collection.find("Nord").unwrap()))
        );
        assert!(matches!(
            locate(r"C:\abs\mine", &mut look),
            Ok(Found::File { .. })
        ));
        assert!(matches!(
            locate(r"~\t\x", &mut look),
            Ok(Found::File { .. })
        ));
        assert_eq!(
            locate(r"C:\abs\none", &mut look),
            Err(vec![String::from(
                r#"failed to load theme from the path "C:\abs\none""#
            )])
        );
        assert_eq!(
            locate(r"sub\x", &mut look),
            Err(vec![String::from(
                r#"theme "sub\x" cannot include path separators unless it is an absolute path"#
            )])
        );
        let missing = locate("Nope", &mut look).unwrap_err();
        assert_eq!(
            missing[0],
            r#"theme "Nope" not found, tried path "C:\cfg\themes\Nope""#
        );
        assert!(missing[1].contains("not found in the built-in collection"));
    }

    #[test]
    fn theme_files_cannot_set_theme_or_includes() {
        let config = entries(
            r"C:\t\x",
            "theme = other\nconfig-file = y\nbackground = #010203\nfont-size = 20\n",
        );
        let keys: Vec<&str> = config.entries.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["background", "font-size"]);
        assert_eq!(config.lines, [3, 4]);
        assert!(dark_background([0x28, 0x2a, 0x36]));
        assert!(!dark_background([0xff, 0xff, 0xff]));
    }
}
