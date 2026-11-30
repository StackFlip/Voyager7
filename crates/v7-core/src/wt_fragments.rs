//! Windows Terminal's JSON fragment extensions (ADR 0018), read only: the
//! colour schemes, profiles and profile changes other apps hand Windows
//! Terminal, given to Voyager7's detected profiles.
//!
//! Fragments are other apps' files, so they are untrusted input: sizes,
//! counts and nesting are bounded, unknown keys are ignored, nothing is
//! started or loaded, and a file that does not parse is skipped whole.
//! Where they are: Windows Terminal's `FindFragmentsAndMergeIntoUserSettings`
//! (`CascadiaSettingsSerialization.cpp`): `Fragments\APP\*.json` under
//! `%LOCALAPPDATA%\Microsoft\Windows Terminal` and `%ProgramData%\…`, and
//! the `Fragments` folder in the public folder of a packaged app's
//! `com.microsoft.windows.terminal.settings` app extension. Windows
//! Terminal asks the app extension catalog (`WinRT`) for those; Voyager7
//! reads the package folder of each WSL distribution's own package from the
//! registry instead, which is where distributions ship them.
extern crate alloc;
use crate::profile_detect::{Probe, join};
use crate::profiles::{DefaultTheme, Detected, Icon, NAME_BYTES_MAX, PROFILES_MAX, ThemeOrigin};
use alloc::{format, string::String, vec::Vec};

/// A fragment file larger than this is skipped.
pub const FILE_BYTES_MAX: usize = 256 * 1024;
/// At most this many fragment files are read in all.
pub const FILES_MAX: usize = 32;
/// At most this many schemes and profiles are kept from all fragments.
pub const SCHEMES_MAX: usize = 64;
const PROFILES_READ_MAX: usize = 64;
/// An `AppxManifest.xml` larger than this is not read.
const MANIFEST_BYTES_MAX: usize = 256 * 1024;
/// JSON nesting deeper than this, or more values than this, fails the file.
const DEPTH_MAX: usize = 16;
const VALUES_MAX: usize = 16 * 1024;
/// Windows 10's first build: Windows Terminal and its fragments need it.
const WINDOWS_10: u32 = 10240;
/// The app extension Windows Terminal reads fragments from.
const EXTENSION: &str = "com.microsoft.windows.terminal.settings";
/// Where the registry lists a user's packages and their folders.
const PACKAGES: &str = r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository";
const LXSS: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Lxss";
/// Windows Terminal's fixed Command Prompt profile GUID (`defaults.json`).
const COMMAND_PROMPT_GUID: &str = "{0caa0dad-35be-5f56-a8ff-afceeeaa6101}";
/// `TERMINAL_PROFILE_NAMESPACE_GUID` (`DynamicProfileUtils.h`), big-endian.
const PROFILE_NAMESPACE: [u8; 16] = [
    0x2b, 0xde, 0x4a, 0x90, 0xd0, 0x5f, 0x40, 0x1c, 0x94, 0x92, 0xe4, 0x08, 0x84, 0xea, 0xd1, 0xd8,
];

/// Windows Terminal's colour scheme keys and the Ghostty key each sets.
pub const SCHEME_KEYS: [(&str, &str); 20] = [
    ("black", "palette = 0="),
    ("red", "palette = 1="),
    ("green", "palette = 2="),
    ("yellow", "palette = 3="),
    ("blue", "palette = 4="),
    ("purple", "palette = 5="),
    ("cyan", "palette = 6="),
    ("white", "palette = 7="),
    ("brightBlack", "palette = 8="),
    ("brightRed", "palette = 9="),
    ("brightGreen", "palette = 10="),
    ("brightYellow", "palette = 11="),
    ("brightBlue", "palette = 12="),
    ("brightPurple", "palette = 13="),
    ("brightCyan", "palette = 14="),
    ("brightWhite", "palette = 15="),
    ("background", "background = "),
    ("foreground", "foreground = "),
    ("cursorColor", "cursor-color = "),
    ("selectionBackground", "selection-background = "),
];

/// One fragment file to read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FragmentFile {
    /// The app that ships it: its `Fragments` subfolder or package family.
    pub source: String,
    /// The file.
    pub path: String,
    /// The package's folder, for `ms-appx:///` icons; empty when it is not
    /// from a package.
    pub package: String,
}

/// A colour scheme, as a Ghostty theme file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scheme {
    pub name: String,
    /// The app whose fragment defines it.
    pub source: String,
    /// `palette = …`, `background = …` and so on: a theme file's text.
    pub text: String,
}

/// One entry of a fragment's `profiles`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FragmentProfile {
    /// Its own GUID (a new profile), lower case with braces.
    pub guid: Option<String>,
    /// The profile it changes (`updates`).
    pub updates: Option<String>,
    pub name: Option<String>,
    pub command: Option<String>,
    pub directory: Option<String>,
    pub icon: Option<Icon>,
    /// `colorScheme`: one name, or (light, dark).
    pub scheme: Option<(String, String)>,
    pub hidden: Option<bool>,
    pub source: String,
    /// Which file it came from, counting from 0.
    pub file: usize,
}

/// Everything the fragments add.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fragments {
    pub schemes: Vec<Scheme>,
    pub profiles: Vec<FragmentProfile>,
    /// The files read, for `--diag-profiles` and `+version --full`.
    pub files: Vec<FragmentFile>,
    /// Files skipped, with why.
    pub problems: Vec<String>,
}
impl Fragments {
    /// A scheme by its name, exactly as Windows Terminal matches them.
    #[must_use]
    pub fn scheme(&self, name: &str) -> Option<&Scheme> {
        self.schemes.iter().find(|s| s.name == name)
    }
}

/// Windows Terminal's GUID for a generated profile named `name`
/// (`CreateDynamicProfile`): a version 5 UUID of its UTF-16 name.
#[must_use]
pub fn generated_guid(name: &str) -> String {
    let mut data = Vec::with_capacity(16 + name.len() * 2);
    data.extend_from_slice(&PROFILE_NAMESPACE);
    for unit in name.encode_utf16() {
        data.extend_from_slice(&unit.to_le_bytes());
    }
    let hash = sha1(&data);
    let mut text = String::with_capacity(38);
    text.push('{');
    for (index, byte) in hash.iter().take(16).enumerate() {
        if matches!(index, 4 | 6 | 8 | 10) {
            text.push('-');
        }
        // The version (5) and the RFC 4122 variant.
        let byte = match index {
            6 => (byte & 0x0f) | 0x50,
            8 => (byte & 0x3f) | 0x80,
            _ => *byte,
        };
        for nibble in [byte >> 4, byte & 0x0f] {
            text.push(char::from_digit(u32::from(nibble), 16).unwrap_or('0'));
        }
    }
    text.push('}');
    text
}
/// The GUID Windows Terminal gives a detected profile.
#[must_use]
pub fn profile_guid(name: &str) -> String {
    if name == "Command Prompt" {
        String::from(COMMAND_PROMPT_GUID)
    } else {
        generated_guid(name)
    }
}
/// A GUID as written in JSON, braces optional, as `{lower-case}`.
#[must_use]
pub fn guid(value: &str) -> Option<String> {
    let inner = value
        .strip_prefix('{')
        .and_then(|v| v.strip_suffix('}'))
        .unwrap_or(value);
    let shape = inner.len() == 36
        && inner.char_indices().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        });
    shape.then(|| format!("{{{}}}", inner.to_ascii_lowercase()))
}

/// SHA-1 (FIPS 180-4), only for Windows Terminal's profile GUIDs.
#[must_use]
#[allow(clippy::many_single_char_names)] // FIPS 180-4's names.
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut state: [u32; 5] = [
        0x6745_2301,
        0xefcd_ab89,
        0x98ba_dcfe,
        0x1032_5476,
        0xc3d2_e1f0,
    ];
    let mut message = Vec::with_capacity(data.len() + 72);
    message.extend_from_slice(data);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    let bits = (data.len() as u64).wrapping_mul(8);
    message.extend_from_slice(&bits.to_be_bytes());
    for block in message.chunks_exact(64) {
        let mut schedule = [0_u32; 80];
        for (word, bytes) in schedule.iter_mut().zip(block.chunks_exact(4)) {
            let mut four = [0_u8; 4];
            four.copy_from_slice(bytes);
            *word = u32::from_be_bytes(four);
        }
        for i in 16..80 {
            let at = |back: usize| schedule.get(i - back).copied().unwrap_or(0);
            let value = (at(3) ^ at(8) ^ at(14) ^ at(16)).rotate_left(1);
            if let Some(word) = schedule.get_mut(i) {
                *word = value;
            }
        }
        let mut working = state;
        for (round, word) in schedule.iter().enumerate() {
            let [a, b, c, d, e] = working;
            let (f, k) = match round {
                0..=19 => ((b & c) | (!b & d), 0x5a82_7999),
                20..=39 => (b ^ c ^ d, 0x6ed9_eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6_u32),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            working = [t, a, b.rotate_left(30), c, d];
        }
        for (value, add) in state.iter_mut().zip(working) {
            *value = value.wrapping_add(add);
        }
    }
    let mut out = [0_u8; 20];
    for (bytes, word) in out.chunks_exact_mut(4).zip(state) {
        bytes.copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// The fragment files on this system, at most [`FILES_MAX`]: none before
/// Windows 10.
#[must_use]
pub fn locate(probe: &impl Probe) -> Vec<FragmentFile> {
    let mut files = Vec::new();
    if probe.build() < WINDOWS_10 {
        return files;
    }
    for root in ["LOCALAPPDATA", "ProgramData"] {
        let base = probe.env(root);
        if base.is_empty() {
            continue;
        }
        let fragments = join(&base, r"Microsoft\Windows Terminal\Fragments");
        for app in probe.folders(&fragments) {
            folder(probe, &join(&fragments, &app), &app, "", &mut files);
        }
    }
    for (family, root) in wsl_packages(probe) {
        if let Some(public) = manifest_folder(probe, &root) {
            let path = join(&join(&root, &public), "Fragments");
            folder(probe, &path, &family, &root, &mut files);
        }
    }
    // WSL 2.4 and later write a fragment for each distribution they install
    // and name it in the registry (`TerminalProfilePath`): usually in the
    // per-user folder above, read here when it is elsewhere.
    for guid in probe.subkeys(LXSS) {
        let Some(path) = probe.registry(&join(LXSS, &guid), "TerminalProfilePath") else {
            continue;
        };
        let json = path
            .rsplit_once('.')
            .is_some_and(|(_, e)| e.eq_ignore_ascii_case("json"));
        if json
            && crate::themes::absolute(&path)
            && !files.iter().any(|f| f.path.eq_ignore_ascii_case(&path))
            && probe.file(&path)
            && files.len() < FILES_MAX
        {
            files.push(FragmentFile {
                source: String::from(WSL_SOURCE),
                path,
                package: String::new(),
            });
        }
    }
    files.truncate(FILES_MAX);
    files
}
/// The `Fragments` folder WSL writes its distributions' fragments to.
const WSL_SOURCE: &str = "Microsoft.WSL";
fn folder(
    probe: &impl Probe,
    path: &str,
    source: &str,
    package: &str,
    out: &mut Vec<FragmentFile>,
) {
    // In the order the folder lists them, as Windows Terminal reads them.
    for name in probe.files(path, ".json") {
        if out.len() >= FILES_MAX {
            return;
        }
        out.push(FragmentFile {
            source: source.into(),
            path: join(path, &name),
            package: package.into(),
        });
    }
}
/// The package folders of the WSL distributions installed from packages:
/// their `PackageFamilyName`'s main package (not a resource package).
fn wsl_packages(probe: &impl Probe) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    for guid in probe.subkeys(LXSS) {
        let Some(family) = probe.registry(&join(LXSS, &guid), "PackageFamilyName") else {
            continue;
        };
        if family.is_empty()
            || family.contains(['\\', '/'])
            || found.iter().any(|(f, _)| f.eq_ignore_ascii_case(&family))
        {
            continue;
        }
        let families = join(&join(PACKAGES, "Families"), &family);
        for full in probe.subkeys(&families) {
            // `_neutral_split.scale-100_` and `_neutral_~_` are resource
            // packages and bundles; the main package has an architecture.
            if full.contains("_split.") || full.contains("_~_") || full.contains('\\') {
                continue;
            }
            let key = join(&join(PACKAGES, "Packages"), &full);
            if let Some(root) = probe.registry(&key, "PackageRootFolder")
                && !root.is_empty()
                && probe.file(&join(&root, "AppxManifest.xml"))
            {
                found.push((family.clone(), root));
                break;
            }
        }
    }
    found
}
/// The `PublicFolder` of the package's Windows Terminal app extension.
fn manifest_folder(probe: &impl Probe, root: &str) -> Option<String> {
    let bytes = probe.read(&join(root, "AppxManifest.xml"), MANIFEST_BYTES_MAX)?;
    public_folder(core::str::from_utf8(&bytes).ok()?)
}
/// In a manifest's text: the `PublicFolder` attribute of the `AppExtension`
/// element named [`EXTENSION`]. Only a plain relative folder is accepted.
#[must_use]
pub fn public_folder(manifest: &str) -> Option<String> {
    let mut rest = manifest;
    while let Some(start) = rest.find('<') {
        let tail = rest.get(start + 1..)?;
        let end = tail.find('>')?;
        let tag = tail.get(..end)?;
        rest = tail.get(end..)?;
        let element = tag.split_whitespace().next().unwrap_or("");
        let local = element.rsplit(':').next().unwrap_or(element);
        if local != "AppExtension" || attribute(tag, "Name") != Some(EXTENSION) {
            continue;
        }
        let folder = attribute(tag, "PublicFolder")?.replace('/', "\\");
        let safe = !folder.is_empty()
            && folder.len() <= 128
            && !folder.starts_with('\\')
            && !folder.contains([':', '&', '%', '*', '?', '"', '<', '>', '|'])
            && folder.split('\\').all(|part| part != ".." && part != ".");
        return safe.then_some(folder);
    }
    None
}
fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    while let Some(at) = rest.find(name) {
        let before = rest.get(..at)?.chars().next_back();
        let after = rest.get(at + name.len()..)?.trim_start();
        rest = rest.get(at + name.len()..)?;
        if !before.is_some_and(char::is_whitespace) {
            continue;
        }
        let Some(value) = after.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let quote = value.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let value = value.get(1..)?;
        return value.find(quote).and_then(|end| value.get(..end));
    }
    None
}

/// Read and parse `files`. `file` tells whether an icon file exists and
/// `env` reads an environment variable.
#[must_use]
pub fn read(probe: &impl Probe, files: Vec<FragmentFile>) -> Fragments {
    let mut fragments = Fragments::default();
    for (index, file) in files.iter().enumerate() {
        let Some(bytes) = probe.read(&file.path, FILE_BYTES_MAX) else {
            fragments
                .problems
                .push(format!("{}: unreadable or larger than 256 KiB", file.path));
            continue;
        };
        let parsed = core::str::from_utf8(&bytes)
            .ok()
            .map(|text| text.trim_start_matches('\u{feff}'))
            .and_then(parse_json);
        let Some(Value::Object(root)) = parsed else {
            fragments
                .problems
                .push(format!("{}: not a JSON object", file.path));
            continue;
        };
        fragment(probe, &root, file, index, &mut fragments);
    }
    fragments.files = files;
    fragments
}
fn fragment(
    probe: &impl Probe,
    root: &[(String, Value)],
    file: &FragmentFile,
    index: usize,
    out: &mut Fragments,
) {
    if let Some(Value::Array(schemes)) = get(root, "schemes") {
        for scheme in schemes {
            if out.schemes.len() >= SCHEMES_MAX {
                break;
            }
            if let Value::Object(scheme) = scheme
                && let Some(parsed) = self::scheme(scheme, &file.source)
                && out.scheme(&parsed.name).is_none()
            {
                out.schemes.push(parsed);
            }
        }
    }
    let profiles = match get(root, "profiles") {
        Some(Value::Array(list)) => list.as_slice(),
        Some(Value::Object(object)) => match get(object, "list") {
            Some(Value::Array(list)) => list.as_slice(),
            _ => &[],
        },
        _ => &[],
    };
    let base = file.path.rsplit_once('\\').map_or("", |(folder, _)| folder);
    for profile in profiles {
        if out.profiles.len() >= PROFILES_READ_MAX {
            break;
        }
        let Value::Object(profile) = profile else {
            continue;
        };
        let text = |key| match get(profile, key) {
            Some(Value::String(s)) if s.len() <= 4096 && !s.contains('\0') => Some(s.clone()),
            _ => None,
        };
        let parsed = FragmentProfile {
            guid: text("guid").as_deref().and_then(guid),
            updates: text("updates").as_deref().and_then(guid),
            name: text("name").filter(|n| crate::profiles::file_name_valid(n)),
            command: text("commandline")
                .map(|c| expand(probe, c.trim()))
                .filter(|c| !c.is_empty()),
            directory: text("startingDirectory")
                .map(|d| if d == "~" { d } else { expand(probe, &d) })
                .filter(|d| !d.is_empty()),
            icon: text("icon").and_then(|i| icon(probe, &i, base, &file.package)),
            scheme: color_scheme(get(profile, "colorScheme")),
            hidden: match get(profile, "hidden") {
                Some(Value::Bool(on)) => Some(*on),
                _ => None,
            },
            source: file.source.clone(),
            file: index,
        };
        // Windows Terminal drops entries with neither a GUID nor `updates`,
        // except that a new profile's GUID comes from its name.
        if parsed.updates.is_some() || parsed.guid.is_some() || parsed.name.is_some() {
            out.profiles.push(parsed);
        }
    }
}
/// `%VAR%` expanded from the environment, as Windows Terminal does.
fn expand(probe: &impl Probe, text: &str) -> String {
    crate::profiles::expand(text, &probe.env("USERPROFILE"), |name| probe.env(name))
}
/// A profile's icon: an existing image, `.ico`, `.exe` or `.dll` file. A
/// relative path is in the fragment's folder; `ms-appx:///` is in its
/// package. Glyphs, emoji and URLs are skipped.
fn icon(probe: &impl Probe, value: &str, base: &str, package: &str) -> Option<Icon> {
    let value = value.trim();
    let path = if let Some(rest) = value.strip_prefix("ms-appx:///") {
        if package.is_empty() {
            return None;
        }
        join(package, &rest.replace('/', "\\"))
    } else if value.contains("://") || value.chars().count() <= 2 {
        return None;
    } else {
        let expanded = expand(probe, value);
        if crate::themes::absolute(&expanded) {
            expanded
        } else {
            join(base, &expanded.replace('/', "\\"))
        }
    };
    if path.contains("..") || path.starts_with(r"\\") {
        return None;
    }
    let icon = Icon::parse(&path)?;
    let extension = icon
        .path
        .rsplit_once('.')
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default();
    if !["ico", "png", "exe", "dll"].contains(&extension.as_str()) {
        return None;
    }
    if probe.file(&icon.path) {
        return Some(icon);
    }
    // A packaged image is often named without its resource qualifier.
    if extension == "png" && !package.is_empty() {
        let stem = icon.path.get(..icon.path.len() - 4)?;
        for qualifier in [
            ".targetsize-32",
            ".targetsize-24",
            ".scale-100",
            ".scale-200",
        ] {
            let path = format!("{stem}{qualifier}.png");
            if probe.file(&path) {
                return Some(Icon { path, index: 0 });
            }
        }
    }
    None
}
fn color_scheme(value: Option<&Value>) -> Option<(String, String)> {
    let valid = |name: &str| scheme_name(name).then(|| String::from(name));
    match value? {
        Value::String(name) => valid(name).map(|n| (n.clone(), n)),
        Value::Object(pair) => {
            let side = |key| match get(pair, key) {
                Some(Value::String(name)) => valid(name),
                _ => None,
            };
            Some((side("light")?, side("dark")?))
        }
        _ => None,
    }
}
/// A scheme name Voyager7 can use as a theme name: one line, no theme
/// value syntax and no path.
fn scheme_name(name: &str) -> bool {
    !name.trim().is_empty()
        && name.len() <= NAME_BYTES_MAX
        && name.trim() == name
        && !name.contains([',', '=', ':', '"', '\\', '/'])
        && !name.chars().any(char::is_control)
}
/// A Windows Terminal scheme as a Ghostty theme file.
fn scheme(object: &[(String, Value)], source: &str) -> Option<Scheme> {
    let Some(Value::String(name)) = get(object, "name") else {
        return None;
    };
    if !scheme_name(name) {
        return None;
    }
    let mut text = String::new();
    for (key, line) in SCHEME_KEYS {
        if let Some(Value::String(value)) = get(object, key)
            && let Some(rgb) = hex_color(value)
        {
            text.push_str(line);
            text.push_str(&rgb);
            text.push('\n');
        }
    }
    (!text.is_empty()).then(|| Scheme {
        name: name.clone(),
        source: source.into(),
        text,
    })
}
/// `#rgb`, `#rrggbb` or `#rrggbbaa` (alpha dropped) as `#rrggbb`.
fn hex_color(value: &str) -> Option<String> {
    let hex = value.trim().strip_prefix('#')?;
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let hex = hex.to_ascii_lowercase();
    match hex.len() {
        3 => Some(hex.chars().fold(String::from("#"), |mut s, c| {
            s.push(c);
            s.push(c);
            s
        })),
        6 | 8 => Some(format!("#{}", hex.get(..6)?)),
        _ => None,
    }
}

/// Give `detected` what the fragments add (ADR 0018): an `updates` entry
/// changes the profile with that GUID; a new profile changes the detected
/// profile with its GUID or name, else is added. A file that hides one
/// detected profile and adds one new profile replaces it: the detected
/// profile keeps its command and takes the new one's name. Schemes must be
/// a fragment's or a theme `known` names.
pub fn apply(fragments: &Fragments, detected: &mut Vec<Detected>, known: impl Fn(&str) -> bool) {
    let guids: Vec<String> = detected.iter().map(|d| profile_guid(&d.name)).collect();
    let theme = |profile: &FragmentProfile| profile_theme(fragments, profile, &known);
    let hid = updates(fragments, detected, &guids, &theme);
    let new = |file: usize| {
        fragments
            .profiles
            .iter()
            .filter(|p| p.file == file && p.updates.is_none())
            .count()
    };
    for profile in fragments.profiles.iter().filter(|p| p.updates.is_none()) {
        let own_guid = profile
            .guid
            .clone()
            .or_else(|| profile.name.as_deref().map(generated_guid));
        let matched = detected.iter().enumerate().position(|(i, d)| {
            own_guid.as_deref() == guids.get(i).map(String::as_str)
                || profile
                    .name
                    .as_deref()
                    .is_some_and(|n| crate::profiles::same(n, &d.name))
        });
        let replaced = hid
            .iter()
            .find(|(file, _)| *file == profile.file)
            .and_then(|(_, at)| *at)
            .filter(|_| new(profile.file) == 1);
        let hidden = profile.hidden.unwrap_or(false);
        if let Some(at) = matched.or(replaced) {
            if let Some(target) = detected.get_mut(at) {
                if matched.is_none()
                    && let Some(name) = &profile.name
                {
                    target.label = Some(name.clone());
                }
                change(target, profile, theme(profile), Some(hidden), false);
            }
            continue;
        }
        let (Some(name), Some(command)) = (&profile.name, &profile.command) else {
            continue;
        };
        if hidden || detected.len() >= PROFILES_MAX {
            continue;
        }
        let mut added = Detected {
            name: name.clone(),
            command: command.clone(),
            ..Detected::default()
        };
        change(&mut added, profile, theme(profile), None, true);
        detected.push(added);
    }
}
/// Apply the `updates` entries; for each file that hid exactly one
/// detected profile, that profile's index (None when it hid several).
fn updates(
    fragments: &Fragments,
    detected: &mut [Detected],
    guids: &[String],
    theme: &impl Fn(&FragmentProfile) -> Option<DefaultTheme>,
) -> Vec<(usize, Option<usize>)> {
    let mut hid: Vec<(usize, Option<usize>)> = Vec::new();
    for profile in &fragments.profiles {
        let Some(updates) = &profile.updates else {
            continue;
        };
        let Some(at) = guids.iter().position(|g| g == updates) else {
            continue;
        };
        if let Some(target) = detected.get_mut(at) {
            change(target, profile, theme(profile), profile.hidden, false);
        }
        if profile.hidden == Some(true) {
            match hid.iter_mut().find(|(file, _)| *file == profile.file) {
                Some(entry) => entry.1 = None,
                None => hid.push((profile.file, Some(at))),
            }
        }
    }
    hid
}
/// A fragment profile's `colorScheme` as a default theme, when every scheme
/// it names is a fragment's or `known`.
fn profile_theme(
    fragments: &Fragments,
    profile: &FragmentProfile,
    known: &impl Fn(&str) -> bool,
) -> Option<DefaultTheme> {
    let (light, dark) = profile.scheme.as_ref()?;
    let usable = |name: &str| fragments.scheme(name).is_some() || known(name);
    if !usable(light) || !usable(dark) {
        return None;
    }
    let source = fragments
        .scheme(dark)
        .or_else(|| fragments.scheme(light))
        .map_or_else(|| profile.source.clone(), |s| s.source.clone());
    Some(DefaultTheme {
        theme: if light == dark {
            light.clone()
        } else {
            format!("light:{light},dark:{dark}")
        },
        origin: ThemeOrigin::Fragment(source),
    })
}
fn change(
    target: &mut Detected,
    profile: &FragmentProfile,
    theme: Option<DefaultTheme>,
    hidden: Option<bool>,
    added: bool,
) {
    if theme.is_some() {
        target.theme = theme;
    }
    if let Some(icon) = &profile.icon {
        target.icon = Some(icon.clone());
    }
    // A detected profile keeps its own start: a WSL fragment's `~` is the
    // Linux home, which its `wsl.exe --cd ~` command already gives.
    if added && let Some(directory) = &profile.directory {
        target.directory = if directory == "~" {
            crate::profiles::Directory::Home
        } else {
            crate::profiles::Directory::Path(directory.clone())
        };
    }
    if let Some(hidden) = hidden {
        target.hidden = hidden;
    }
    target.fragment = Some(profile.source.clone());
}

/// A parsed JSON value. Numbers are not needed and are kept as nothing.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number,
    String(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}
/// The last value of `key` in an object, as JSON parsers keep it.
fn get<'a>(object: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
    object.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// JSON with comments and trailing commas, as Windows Terminal's parser
/// accepts it. None when it is not JSON or exceeds the bounds.
#[must_use]
pub fn parse_json(text: &str) -> Option<Value> {
    let mut parser = Parser {
        bytes: text.as_bytes(),
        at: 0,
        values: 0,
    };
    let value = parser.value(0)?;
    parser.space()?;
    (parser.at == parser.bytes.len()).then_some(value)
}
struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
    values: usize,
}
impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }
    /// Skip whitespace and comments; None for an unterminated comment.
    fn space(&mut self) -> Option<()> {
        loop {
            match (self.peek(), self.bytes.get(self.at + 1)) {
                (Some(b' ' | b'\t' | b'\r' | b'\n'), _) => self.at += 1,
                (Some(b'/'), Some(b'/')) => {
                    while self.peek().is_some_and(|b| b != b'\n') {
                        self.at += 1;
                    }
                }
                (Some(b'/'), Some(b'*')) => {
                    self.at += 2;
                    loop {
                        match (self.peek()?, self.bytes.get(self.at + 1)) {
                            (b'*', Some(b'/')) => {
                                self.at += 2;
                                break;
                            }
                            _ => self.at += 1,
                        }
                    }
                }
                _ => return Some(()),
            }
        }
    }
    fn value(&mut self, depth: usize) -> Option<Value> {
        self.values += 1;
        if depth > DEPTH_MAX || self.values > VALUES_MAX {
            return None;
        }
        self.space()?;
        match self.peek()? {
            b'{' => {
                self.at += 1;
                let mut object = Vec::new();
                loop {
                    self.space()?;
                    if self.peek()? == b'}' {
                        self.at += 1;
                        return Some(Value::Object(object));
                    }
                    let key = self.string()?;
                    self.space()?;
                    if self.peek()? != b':' {
                        return None;
                    }
                    self.at += 1;
                    let value = self.value(depth + 1)?;
                    object.push((key, value));
                    self.space()?;
                    match self.peek()? {
                        b',' => self.at += 1,
                        b'}' => {}
                        _ => return None,
                    }
                }
            }
            b'[' => {
                self.at += 1;
                let mut array = Vec::new();
                loop {
                    self.space()?;
                    if self.peek()? == b']' {
                        self.at += 1;
                        return Some(Value::Array(array));
                    }
                    array.push(self.value(depth + 1)?);
                    self.space()?;
                    match self.peek()? {
                        b',' => self.at += 1,
                        b']' => {}
                        _ => return None,
                    }
                }
            }
            b'"' => self.string().map(Value::String),
            b't' => self.word(b"true", Value::Bool(true)),
            b'f' => self.word(b"false", Value::Bool(false)),
            b'n' => self.word(b"null", Value::Null),
            b'-' | b'0'..=b'9' => {
                let start = self.at;
                while self
                    .peek()
                    .is_some_and(|b| matches!(b, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'))
                {
                    self.at += 1;
                }
                (self.at > start).then_some(Value::Number)
            }
            _ => None,
        }
    }
    fn word(&mut self, word: &[u8], value: Value) -> Option<Value> {
        let end = self.at + word.len();
        (self.bytes.get(self.at..end)? == word).then(|| {
            self.at = end;
            value
        })
    }
    fn string(&mut self) -> Option<String> {
        if self.peek()? != b'"' {
            return None;
        }
        self.at += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let byte = self.peek()?;
            self.at += 1;
            match byte {
                b'"' => return String::from_utf8(out).ok(),
                b'\\' => {
                    let escape = self.peek()?;
                    self.at += 1;
                    let c = match escape {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => self.unicode()?,
                        _ => return None,
                    };
                    let mut buffer = [0_u8; 4];
                    out.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
                }
                0..0x20 => return None,
                _ => out.push(byte),
            }
        }
    }
    fn hex4(&mut self) -> Option<u32> {
        let digits = core::str::from_utf8(self.bytes.get(self.at..self.at + 4)?).ok()?;
        self.at += 4;
        u32::from_str_radix(digits, 16).ok()
    }
    fn unicode(&mut self) -> Option<char> {
        let first = self.hex4()?;
        if (0xd800..0xdc00).contains(&first) {
            if self.bytes.get(self.at..self.at + 2)? != b"\\u" {
                return Some('\u{fffd}');
            }
            self.at += 2;
            let second = self.hex4()?;
            let code = 0x1_0000 + ((first - 0xd800) << 10) + second.checked_sub(0xdc00)?;
            return Some(char::from_u32(code).unwrap_or('\u{fffd}'));
        }
        Some(char::from_u32(first).unwrap_or('\u{fffd}'))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use core::fmt::Write;

    #[test]
    fn sha1_matches_fips_vectors() {
        let hex = |b: [u8; 20]| {
            b.iter().fold(String::new(), |mut s, x| {
                let _ = write!(s, "{x:02x}");
                s
            })
        };
        assert_eq!(hex(sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(
            hex(sha1(b"abc")),
            "a9993e364706816aba3e25717850c26c9cd0d89d"
        );
        assert_eq!(
            hex(sha1(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
        );
    }

    #[test]
    fn generated_guids_are_windows_terminals() {
        // The GUID Ubuntu's fragment `updates`, and Windows PowerShell's.
        assert_eq!(
            generated_guid("Ubuntu"),
            "{2c4de342-38b7-51cf-b940-2309a097f518}"
        );
        assert_eq!(
            profile_guid("Windows PowerShell"),
            "{61c54bbd-c2c6-5271-96e7-009a87ff44bf}"
        );
        assert_eq!(profile_guid("Command Prompt"), COMMAND_PROMPT_GUID);
        assert_eq!(
            guid("2C4DE342-38B7-51CF-B940-2309A097F518").as_deref(),
            Some("{2c4de342-38b7-51cf-b940-2309a097f518}")
        );
        assert_eq!(guid("{2c4de342}"), None);
    }

    #[test]
    fn json_with_comments_trailing_commas_and_bounds() {
        let value = parse_json(
            "{ // a comment\n \"a\": [1, -2.5e3, true, null, \"x\\u00e9\\ud83d\\ude00\",], /* b */ \"b\": {},\n}",
        );
        let Some(Value::Object(object)) = value else {
            panic!("not an object");
        };
        assert_eq!(
            get(&object, "a"),
            Some(&Value::Array(vec![
                Value::Number,
                Value::Number,
                Value::Bool(true),
                Value::Null,
                Value::String("x\u{e9}\u{1f600}".into()),
            ]))
        );
        assert_eq!(parse_json("{\"a\": 1"), None);
        assert_eq!(parse_json("{\"a\": 1} x"), None);
        assert_eq!(parse_json("/* open"), None);
        assert_eq!(parse_json("{\"a\": \"line\nbreak\"}"), None);
        let deep = "[".repeat(64) + &"]".repeat(64);
        assert_eq!(parse_json(&deep), None);
    }

    #[test]
    fn manifest_public_folder() {
        let manifest = r#"<Extensions>
          <uap3:Extension Category="windows.appExecutionAlias"><uap3:AppExecutionAlias/></uap3:Extension>
          <uap3:Extension Category="windows.appExtension">
            <uap3:AppExtension Name="com.microsoft.windows.terminal.settings" Id="Ubuntu" DisplayName="Ubuntu" PublicFolder="Terminal" />
          </uap3:Extension></Extensions>"#;
        assert_eq!(public_folder(manifest).as_deref(), Some("Terminal"));
        let other = r#"<uap3:AppExtension Name="com.example" PublicFolder="Public"/>"#;
        assert_eq!(public_folder(other), None);
        let escape = r#"<uap3:AppExtension Name="com.microsoft.windows.terminal.settings" PublicFolder="..\..\Windows"/>"#;
        assert_eq!(public_folder(escape), None);
    }

    /// A pretend system for reading fragments.
    #[derive(Default)]
    struct Disk {
        env: Vec<(&'static str, &'static str)>,
        files: Vec<(String, String)>,
        registry: Vec<(String, &'static str, String)>,
        subkeys: Vec<(String, Vec<String>)>,
        build: u32,
    }
    impl Probe for Disk {
        fn env(&self, name: &str) -> String {
            self.env
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .map_or_else(String::new, |(_, v)| (*v).into())
        }
        fn file(&self, path: &str) -> bool {
            self.files.iter().any(|(p, _)| p.eq_ignore_ascii_case(path))
        }
        fn folders(&self, path: &str) -> Vec<String> {
            let prefix = format!("{path}\\").to_lowercase();
            let mut names: Vec<String> = Vec::new();
            for (file, _) in &self.files {
                if let Some(rest) = file.to_lowercase().strip_prefix(&prefix)
                    && let Some((folder, _)) = rest.split_once('\\')
                    && !names.iter().any(|n| n == folder)
                {
                    names.push(folder.into());
                }
            }
            names
        }
        fn registry(&self, key: &str, value: &str) -> Option<String> {
            self.registry
                .iter()
                .find(|(k, v, _)| k == key && *v == value)
                .map(|(.., data)| data.clone())
        }
        fn subkeys(&self, key: &str) -> Vec<String> {
            self.subkeys
                .iter()
                .find(|(k, _)| k == key)
                .map_or_else(Vec::new, |(_, s)| s.clone())
        }
        fn build(&self) -> u32 {
            if self.build == 0 { 19045 } else { self.build }
        }
        fn files(&self, folder: &str, extension: &str) -> Vec<String> {
            let prefix = format!("{folder}\\").to_lowercase();
            self.files
                .iter()
                .filter_map(|(file, _)| {
                    let rest: String = file.to_lowercase().strip_prefix(&prefix)?.into();
                    (!rest.contains('\\') && rest.ends_with(extension)).then_some(rest)
                })
                .collect()
        }
        fn read(&self, path: &str, max: usize) -> Option<Vec<u8>> {
            self.files
                .iter()
                .find(|(p, _)| p.eq_ignore_ascii_case(path))
                .filter(|(_, text)| text.len() <= max)
                .map(|(_, text)| text.as_bytes().to_vec())
        }
    }

    /// Ubuntu's fragment as the Store package ships it (abridged).
    const UBUNTU: &str = r##"{
        "profiles": [
          {
            "updates": "{2c4de342-38b7-51cf-b940-2309a097f518}",
            // We have to hide this autogenerated profile.
            "hidden": true
          },
          {
            "name": "Ubuntu",
            "colorScheme": "Ubuntu-ColorScheme",
            "commandline": "ubuntu.exe",
            "icon": "ms-appx:///Assets/Square44x44Logo.targetsize-32.png",
            "font": { "face": "Cascadia Mono", "size": 12 }
          }
        ],
        "schemes": [
          { "name": "Ubuntu-ColorScheme",
            "background": "#300A24", "black": "#1B1B1B", "purple": "#7F5985",
            "brightWhite": "#EEEEEC", "cursorColor": "#FFFFFF", "foreground": "#FFFFFF",
            "selectionBackground": "#FFFFFF", "unknownKey": "#123456", "red": "not a colour" }
        ]
      }"##;
    const ROOT: &str =
        r"C:\Program Files\WindowsApps\CanonicalGroupLimited.Ubuntu_2604.1.75.0_x64__79rhkp1fndgsc";

    fn ubuntu_disk() -> Disk {
        let lxss = format!(r"{LXSS}\{{9bbf2b16-f52d-413d-acb5-61646e5ea2aa}}");
        let family = "CanonicalGroupLimited.Ubuntu_79rhkp1fndgsc";
        let full = "CanonicalGroupLimited.Ubuntu_2604.1.75.0_x64__79rhkp1fndgsc";
        Disk {
            env: vec![
                ("LOCALAPPDATA", r"C:\Users\Sal\AppData\Local"),
                ("ProgramData", r"C:\ProgramData"),
            ],
            files: vec![
                (
                    format!(r"{ROOT}\AppxManifest.xml"),
                    String::from(
                        r#"<uap3:AppExtension Name="com.microsoft.windows.terminal.settings" PublicFolder="Terminal" />"#,
                    ),
                ),
                (
                    format!(r"{ROOT}\Terminal\Fragments\terminal.json"),
                    UBUNTU.into(),
                ),
                (
                    format!(r"{ROOT}\Assets\Square44x44Logo.targetsize-32.png"),
                    String::new(),
                ),
                (
                    String::from(
                        r"C:\ProgramData\Microsoft\Windows Terminal\Fragments\Git\git-bash.json",
                    ),
                    String::from(
                        r#"{"profiles": [{"guid": "{2ece5bfe-50ed-5f3a-ab87-5cd4baafed2b}", "name": "Git Bash",
                            "commandline": "C:\\Program Files\\Git\\bin\\bash.exe -i -l", "icon": "C:\\Program Files\\Git\\mingw64\\share\\git\\git-for-windows.ico"},
                           {"name": "Tool", "commandline": "%ProgramData%\\tool.exe", "startingDirectory": "%ProgramData%"},
                           {"name": "Secret", "commandline": "x.exe", "hidden": true}]}"#,
                    ),
                ),
                (
                    String::from(
                        r"C:\Users\Sal\AppData\Local\Microsoft\Windows Terminal\Fragments\Broken\bad.json",
                    ),
                    String::from("{ not json"),
                ),
            ],
            registry: vec![
                (lxss.clone(), "PackageFamilyName", family.into()),
                (
                    format!(r"{PACKAGES}\Packages\{full}"),
                    "PackageRootFolder",
                    ROOT.into(),
                ),
            ],
            subkeys: vec![
                (LXSS.into(), vec![lxss.rsplit('\\').next().unwrap_or("").into()]),
                (
                    format!(r"{PACKAGES}\Families\{family}"),
                    vec![
                        "CanonicalGroupLimited.Ubuntu_2604.1.75.0_neutral_split.scale-100_79rhkp1fndgsc"
                            .into(),
                        full.into(),
                    ],
                ),
            ],
            build: 0,
        }
    }

    fn wsl(name: &str) -> Detected {
        Detected {
            name: name.into(),
            command: format!(r"C:\Windows\System32\wsl.exe -d {name} --cd ~"),
            icon: Some(Icon {
                path: r"C:\Windows\System32\wsl.exe".into(),
                index: 0,
            }),
            ..Detected::default()
        }
    }

    #[test]
    fn ubuntus_package_fragment_themes_the_detected_distro() {
        let disk = ubuntu_disk();
        let files = locate(&disk);
        let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                r"C:\Users\Sal\AppData\Local\Microsoft\Windows Terminal\Fragments\broken\bad.json",
                r"C:\ProgramData\Microsoft\Windows Terminal\Fragments\git\git-bash.json",
                &format!(r"{ROOT}\Terminal\Fragments\terminal.json"),
            ]
        );
        let fragments = read(&disk, files);
        assert_eq!(fragments.problems.len(), 1);
        let scheme = fragments.scheme("Ubuntu-ColorScheme").expect("scheme");
        assert_eq!(scheme.source, "CanonicalGroupLimited.Ubuntu_79rhkp1fndgsc");
        assert_eq!(
            scheme.text,
            "palette = 0=#1b1b1b\npalette = 5=#7f5985\npalette = 15=#eeeeec\nbackground = #300a24\n\
             foreground = #ffffff\ncursor-color = #ffffff\nselection-background = #ffffff\n"
        );
        let mut detected = vec![
            Detected {
                name: "Command Prompt".into(),
                command: "cmd.exe".into(),
                ..Detected::default()
            },
            Detected {
                name: "Git Bash".into(),
                command: r#""C:\Program Files\Git\bin\bash.exe" -i -l"#.into(),
                ..Detected::default()
            },
            wsl("Ubuntu"),
        ];
        apply(&fragments, &mut detected, |_| false);
        let ubuntu = detected.get(2).expect("Ubuntu");
        // Merged by name: our command, the fragment's scheme and icon, shown.
        assert_eq!(
            ubuntu.command,
            r"C:\Windows\System32\wsl.exe -d Ubuntu --cd ~"
        );
        assert!(!ubuntu.hidden);
        assert_eq!(
            ubuntu.theme,
            Some(DefaultTheme {
                theme: "Ubuntu-ColorScheme".into(),
                origin: ThemeOrigin::Fragment("CanonicalGroupLimited.Ubuntu_79rhkp1fndgsc".into()),
            })
        );
        assert_eq!(
            ubuntu.icon.as_ref().map(|i| i.path.as_str()),
            Some(format!(r"{ROOT}\Assets\Square44x44Logo.targetsize-32.png").as_str())
        );
        // Git's own profile merges into the detected one; its icon does not
        // exist here, so the detected one stays. "Tool" is added, "Secret"
        // (hidden) is not.
        let names: Vec<&str> = detected.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Command Prompt", "Git Bash", "Ubuntu", "Tool"]);
        let tool = detected.get(3).expect("Tool");
        assert_eq!(tool.command, r"C:\ProgramData\tool.exe");
        assert_eq!(
            tool.directory,
            crate::profiles::Directory::Path(r"C:\ProgramData".into())
        );
        assert_eq!(tool.theme, None);
    }

    /// WSL 2.4's own fragment for a distribution it installed (abridged
    /// from the owner's Windows 10, 2026-11-30).
    const WSL: &str = r##"{
      "profiles": [
        { "hidden": true, "updates": "{2c4de342-38b7-51cf-b940-2309a097f518}" },
        { "colorScheme": "Ubuntu",
          "commandline": "C:\\Windows\\system32\\wsl.exe --distribution-id {6a648987-27a4-4046-bba3-cb8c0ac7a913}",
          "guid": "{0116a667-96ae-5078-b894-06715b426554}",
          "icon": "C:\\Users\\Sal\\AppData\\Local\\wsl\\{6a648987-27a4-4046-bba3-cb8c0ac7a913}\\shortcut.ico",
          "name": "Ubuntu", "startingDirectory": "~", "wsl.distribution-type": "ubuntu" } ],
      "schemes": [ { "background": "#300A24", "name": "Ubuntu" }, { "background": "#F8F8F8", "name": "Ubuntu Light" } ]
    }"##;

    #[test]
    fn wsls_own_fragment_is_found_from_the_registry_and_merged() {
        let key = format!(r"{LXSS}\{{6a648987-27a4-4046-bba3-cb8c0ac7a913}}");
        let path = String::from(
            r"D:\elsewhere\Fragments\Microsoft.WSL\{0116a667-96ae-5078-b894-06715b426554}.json",
        );
        let icon =
            r"C:\Users\Sal\AppData\Local\wsl\{6a648987-27a4-4046-bba3-cb8c0ac7a913}\shortcut.ico";
        let disk = Disk {
            files: vec![(path.clone(), WSL.into()), (icon.into(), String::new())],
            registry: vec![(key.clone(), "TerminalProfilePath", path.clone())],
            subkeys: vec![(
                LXSS.into(),
                vec![key.rsplit('\\').next().unwrap_or("").into()],
            )],
            ..Disk::default()
        };
        let files = locate(&disk);
        assert_eq!(files.len(), 1);
        assert_eq!(
            files.first().map(|f| f.source.as_str()),
            Some("Microsoft.WSL")
        );
        let fragments = read(&disk, files);
        let mut detected = vec![wsl("Ubuntu")];
        // "Ubuntu" is also a built-in theme; the fragment's scheme is used.
        apply(&fragments, &mut detected, |name| name == "Ubuntu");
        let ubuntu = detected.first().expect("Ubuntu");
        assert_eq!(detected.len(), 1);
        assert!(!ubuntu.hidden);
        assert_eq!(
            ubuntu.command,
            r"C:\Windows\System32\wsl.exe -d Ubuntu --cd ~"
        );
        assert_eq!(ubuntu.directory, crate::profiles::Directory::Inherit);
        assert_eq!(ubuntu.icon.as_ref().map(|i| i.path.as_str()), Some(icon));
        assert_eq!(
            ubuntu.theme,
            Some(DefaultTheme {
                theme: "Ubuntu".into(),
                origin: ThemeOrigin::Fragment("Microsoft.WSL".into()),
            })
        );
    }

    #[test]
    fn a_file_that_hides_one_profile_and_adds_one_replaces_it() {
        let fragment = r##"{"profiles": [
            {"updates": "GUID", "hidden": true},
            {"name": "Ubuntu 22.04 LTS", "commandline": "ubuntu2204.exe",
             "colorScheme": {"light": "Ubuntu-Light", "dark": "Ubuntu-Dark"}}],
          "schemes": [{"name": "Ubuntu-Dark", "background": "#300a24"}]}"##
            .replace("GUID", &generated_guid("Ubuntu-22.04"));
        let disk = Disk {
            files: vec![(String::from(r"C:\f\a.json"), fragment)],
            ..Disk::default()
        };
        let files = vec![FragmentFile {
            source: "Ubuntu22".into(),
            path: r"C:\f\a.json".into(),
            package: String::new(),
        }];
        let fragments = read(&disk, files);
        let mut detected = vec![wsl("Debian"), wsl("Ubuntu-22.04")];
        // "Ubuntu-Light" is neither a fragment scheme nor a known theme.
        apply(&fragments, &mut detected, |_| false);
        let ubuntu = detected.get(1).expect("Ubuntu");
        assert_eq!(detected.len(), 2);
        assert!(!ubuntu.hidden);
        assert_eq!(ubuntu.label.as_deref(), Some("Ubuntu 22.04 LTS"));
        assert_eq!(
            ubuntu.command,
            r"C:\Windows\System32\wsl.exe -d Ubuntu-22.04 --cd ~"
        );
        assert_eq!(ubuntu.theme, None);
        let mut detected = vec![wsl("Debian"), wsl("Ubuntu-22.04")];
        apply(&fragments, &mut detected, |name| name == "Ubuntu-Light");
        assert_eq!(
            detected
                .get(1)
                .and_then(|d| d.theme.as_ref())
                .map(|t| t.theme.as_str()),
            Some("light:Ubuntu-Light,dark:Ubuntu-Dark")
        );
        assert_eq!(detected.first().and_then(|d| d.theme.as_ref()), None);
    }

    #[test]
    fn an_update_alone_hides_and_windows_7_reads_nothing() {
        let fragment = format!(
            r#"{{"profiles": [{{"updates": "{}", "hidden": true}}]}}"#,
            generated_guid("Debian")
        );
        let disk = Disk {
            files: vec![(String::from(r"C:\f\a.json"), fragment)],
            ..Disk::default()
        };
        let files = vec![FragmentFile {
            source: "x".into(),
            path: r"C:\f\a.json".into(),
            package: String::new(),
        }];
        let fragments = read(&disk, files);
        let mut detected = vec![wsl("Debian")];
        apply(&fragments, &mut detected, |_| false);
        assert!(detected.first().is_some_and(|d| d.hidden));

        let seven = Disk {
            build: 7601,
            ..ubuntu_disk()
        };
        assert!(locate(&seven).is_empty());
    }

    #[test]
    fn oversized_or_hostile_files_are_skipped() {
        let big = format!(
            "{{\"profiles\": [], \"x\": \"{}\"}}",
            "a".repeat(FILE_BYTES_MAX)
        );
        let many = format!("[{}]", "0,".repeat(VALUES_MAX + 1));
        let disk = Disk {
            files: vec![
                (String::from(r"C:\f\big.json"), big),
                (String::from(r"C:\f\many.json"), many),
            ],
            ..Disk::default()
        };
        let file = |name: &str| FragmentFile {
            source: "x".into(),
            path: format!(r"C:\f\{name}"),
            package: String::new(),
        };
        let fragments = read(&disk, vec![file("big.json"), file("many.json")]);
        assert_eq!(fragments.problems.len(), 2);
        assert!(fragments.profiles.is_empty());
    }
}
