//! Shell profiles (ADR 0013): their configuration keys and the merged list of
//! detected and configured profiles. Detection rules are in
//! [`crate::profile_detect`]; the platform supplies what they read.
extern crate alloc;
use alloc::{format, string::String, vec::Vec};

/// At most this many profiles are kept; more are diagnosed and ignored.
pub const PROFILES_MAX: usize = 64;
/// A profile name longer than this is rejected (it has to fit a menu row).
pub const NAME_BYTES_MAX: usize = 128;
/// `v7-profiles` defaults to on where several shells are usual (ADR 0013).
pub const ENABLED_DEFAULT: bool = cfg!(target_os = "windows");
/// The main file's profile keys and Ghostty's two command keys (ADR 0013).
pub const KEYS: [&str; 13] = [
    "v7-profiles",
    "v7-profile-detect",
    "v7-profile-fragments",
    "v7-default-profile",
    "v7-profile-order",
    "command",
    "initial-command",
    "v7-profile-name",
    "v7-profile-icon",
    "v7-profile-tab-color",
    "v7-profile-elevate",
    "v7-profile-hidden",
    crate::drop_paths::KEY,
];
/// Voyager7's profile metadata: only in a profile file.
pub const FILE_KEYS: [&str; 6] = [
    "v7-profile-name",
    "v7-profile-icon",
    "v7-profile-tab-color",
    "v7-profile-elevate",
    "v7-profile-hidden",
    crate::drop_paths::KEY,
];
/// The Ghostty keys a profile file may change (ADR 0013, "Profile files").
pub const SURFACE_KEYS: [&str; 5] = [
    "command",
    "working-directory",
    "title",
    "shell-integration",
    "shell-integration-features",
];
/// The colour keys a profile file may set (ADR 0016): Ghostty's `theme`
/// and the colours in [`crate::colors::KEYS`].
#[must_use]
pub fn appearance_key(key: &str) -> bool {
    key == crate::themes::KEY || crate::colors::KEYS.contains(&key)
}
/// Ghostty colour keys Voyager7 does not implement yet: accepted in a
/// profile and reported "not supported yet", as in the main file.
pub const APPEARANCE_PENDING: [&str; 5] = [
    "bold-color",
    "minimum-contrast",
    "palette-generate",
    "palette-harmonious",
    "faint-opacity",
];
/// The font keys, the cursor keys and `env` a profile file may set: its
/// Surfaces draw with its font and cursor and start with its variables,
/// over the main configuration's.
#[must_use]
pub fn surface_key(key: &str) -> bool {
    crate::font_config::KEYS.contains(&key)
        || crate::cursor_config::KEYS.contains(&key)
        || key == crate::env::KEY
}
/// Whether `value` is valid for surface key `key`.
fn surface_valid(key: &str, value: &str) -> bool {
    if crate::font_config::KEYS.contains(&key) {
        crate::font_config::FontConfig::default().set(key, value)
    } else if crate::cursor_config::KEYS.contains(&key) {
        crate::cursor_config::CursorConfig::default().set(key, value)
    } else {
        crate::env::Env::default().set(value)
    }
}
/// What a profile's surface entries ([`surface_key`]) make of the main
/// configuration's font, cursor and variables: each one only when the
/// profile sets a key of its kind.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SurfaceLook {
    pub font: Option<crate::font_config::FontConfig>,
    pub cursor: Option<crate::cursor_config::CursorConfig>,
    pub env: Option<crate::env::Env>,
}
impl SurfaceLook {
    /// `entries` over the main configuration's values.
    #[must_use]
    pub fn over(
        entries: &[(String, String)],
        font: &crate::font_config::FontConfig,
        cursor: &crate::cursor_config::CursorConfig,
        env: &crate::env::Env,
    ) -> Self {
        let mut look = Self::default();
        for (key, value) in entries {
            if crate::font_config::KEYS.contains(&key.as_str()) {
                // Repeatable keys append, as Ghostty includes do: a profile
                // writes `font-family =` first for a family of its own
                // (ADR 0013, trade-off 1).
                look.font
                    .get_or_insert_with(|| font.clone())
                    .set(key, value);
            } else if crate::cursor_config::KEYS.contains(&key.as_str()) {
                look.cursor.get_or_insert(*cursor).set(key, value);
            } else if key == crate::env::KEY {
                look.env.get_or_insert_with(|| env.clone()).set(value);
            }
        }
        look
    }
}
/// The theme a detected PowerShell older than 7 gets by default (ADR 0016).
pub const POWERSHELL_THEME: &str = "Campbell Powershell";
/// A profile file's extension, as Ghostty's `config.ghostty`.
pub const FILE_EXTENSION: &str = ".ghostty";

/// Where a profile starts.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Directory {
    /// Voyager7's usual rules: the focused terminal's directory where the
    /// `*-inherit-working-directory` keys allow it, else the launch directory
    /// ("Use parent process directory").
    #[default]
    Inherit,
    /// The user's home directory.
    Home,
    /// A path; `~/` and `%VAR%` are expanded when it is used.
    Path(String),
}
impl Directory {
    /// Ghostty's `working-directory` spelling.
    #[must_use]
    pub fn parse(value: &str) -> Self {
        match value {
            "" | "inherit" => Self::Inherit,
            "home" => Self::Home,
            path => Self::Path(path.into()),
        }
    }
    /// The value as a configuration writes it.
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Inherit => "inherit",
            Self::Home => "home",
            Self::Path(path) => path,
        }
    }
}

/// An icon resource: an `.ico`, or icon `index` of an `.exe` or `.dll`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    pub path: String,
    pub index: i32,
}
impl Icon {
    /// `PATH` or `PATH,INDEX`, quotes allowed around the path.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim();
        let (path, index) = match value.rsplit_once(',') {
            Some((path, index)) if index.trim().parse::<i32>().is_ok() => {
                (path.trim(), index.trim().parse().unwrap_or(0))
            }
            _ => (value, 0),
        };
        let path = unquote(path);
        if path.is_empty() {
            return None;
        }
        Some(Self {
            path: path.into(),
            index,
        })
    }
    /// The icon of a command's program.
    #[must_use]
    pub fn of_command(command: &str) -> Option<Self> {
        let program = program(command);
        (!program.is_empty()).then(|| Self {
            path: program.into(),
            index: 0,
        })
    }
    /// The value as a configuration writes it.
    #[must_use]
    pub fn label(&self) -> String {
        if self.index == 0 {
            self.path.clone()
        } else {
            format!("{},{}", self.path, self.index)
        }
    }
}

/// Where a profile came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// Ghostty's `command`.
    Command,
    /// Found installed on this system.
    Detected,
    /// Only in the configuration.
    Config,
}

/// A profile found on this system ([`crate::profile_detect`]), with what
/// Windows Terminal fragments add ([`crate::wt_fragments`]).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Detected {
    pub name: String,
    pub command: String,
    pub icon: Option<Icon>,
    pub directory: Directory,
    /// A name to show instead of `name` (a fragment's profile that
    /// replaces this one).
    pub label: Option<String>,
    /// Hidden by a fragment.
    pub hidden: bool,
    /// Its default theme, applied by [`Profiles::default_themes`].
    pub theme: Option<DefaultTheme>,
    /// The app whose fragment changed or added it.
    pub fragment: Option<String>,
}

/// Where a profile's built-in default theme comes from (ADR 0016, 0019).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ThemeOrigin {
    /// Windows Terminal's Windows PowerShell scheme: PowerShell before 7.
    PowerShell,
    /// Voyager7's default for this WSL distribution (Ubuntu).
    Distribution,
    /// A Windows Terminal fragment of this app.
    Fragment(String),
}
/// A detected profile's default theme and where it comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultTheme {
    /// A `theme` value.
    pub theme: String,
    pub origin: ThemeOrigin,
}
impl DefaultTheme {
    /// The theme and where it comes from, in a few words for Settings:
    /// "Ubuntu-ColorScheme, from Ubuntu (Windows Terminal)".
    #[must_use]
    pub fn hint(&self) -> String {
        format!("{}, {}", self.theme, self.origin_label())
    }
    /// The theme and its source for a list row: "Ubuntu · WSL".
    #[must_use]
    pub fn tag(&self) -> String {
        let source = match &self.origin {
            ThemeOrigin::PowerShell => "Windows Terminal",
            ThemeOrigin::Distribution => "built in",
            ThemeOrigin::Fragment(app) => app_name(app),
        };
        format!("{} \u{b7} {source}", self.theme)
    }
    /// Where the theme comes from, in a few words.
    #[must_use]
    pub fn origin_label(&self) -> String {
        match &self.origin {
            ThemeOrigin::PowerShell => String::from("Windows Terminal's default"),
            ThemeOrigin::Distribution => String::from("Voyager7's default"),
            ThemeOrigin::Fragment(app) => format!("from {} (Windows Terminal)", app_name(app)),
        }
    }
}
/// A fragment's app as people know it: `CanonicalGroupLimited.Ubuntu_79rhkp1fndgsc`
/// (a package family: `publisher.name_hash`) is "Ubuntu", the folder
/// `Microsoft.WSL` is "WSL" and `Git` stays "Git".
#[must_use]
pub fn app_name(source: &str) -> &str {
    let name = match source.rsplit_once('_') {
        Some((name, hash))
            if hash.len() == 13 && hash.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            name
        }
        _ => source,
    };
    name.split_once('.').map_or(name, |(_, rest)| rest).trim()
}

/// One parsed profile file: `profiles\NAME.ghostty`. None is unset, so the
/// detected layer or the main configuration shows through.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileFile {
    /// The file name without its extension: the profile's identity.
    pub key: String,
    pub command: Option<String>,
    pub name: Option<String>,
    pub directory: Option<Directory>,
    pub icon: Option<Icon>,
    pub title: Option<String>,
    pub tab_color: Option<[u8; 3]>,
    pub elevate: Option<bool>,
    pub hidden: Option<bool>,
    /// How dropped paths are written; None: detected from the command.
    pub path_style: Option<crate::drop_paths::Style>,
    /// `shell-integration` and `shell-integration-features` entries, applied
    /// over the main configuration's when a Surface starts.
    pub integration: Vec<(String, String)>,
    /// `theme` and colour entries, in order (ADR 0016).
    pub appearance: Vec<(String, String)>,
    /// Font, cursor and `env` entries, in order ([`surface_key`]).
    pub surface: Vec<(String, String)>,
}
impl ProfileFile {
    /// Read the entries of profile `key`'s file (includes already loaded, in
    /// order). Keys a profile cannot change are diagnosed and ignored.
    #[must_use]
    pub fn parse(key: &str, config: &crate::config::Config) -> (Self, Vec<String>) {
        let mut file = Self {
            key: key.into(),
            ..Self::default()
        };
        let mut diagnostics: Vec<String> = config.diagnostics.clone();
        for (index, (name, value)) in config.entries.iter().enumerate() {
            let problem = file.set(name, value).err().map(|problem| match problem {
                Problem::Invalid => crate::settings_editor::invalid(name, value),
                Problem::Scope(text) => format!("{name}: {text}"),
            });
            if let Some(mut problem) = problem {
                if let Some(location) = config.location(index) {
                    problem.push('\t');
                    problem.push_str(&location);
                }
                if !diagnostics.contains(&problem) {
                    diagnostics.push(problem);
                }
            }
        }
        (file, diagnostics)
    }
    fn set(&mut self, key: &str, value: &str) -> Result<(), Problem> {
        let empty = value.is_empty();
        match key {
            "command" => self.command = (!empty).then(|| value.into()),
            "working-directory" => self.directory = (!empty).then(|| Directory::parse(value)),
            "title" => self.title = (!empty).then(|| value.into()),
            "shell-integration" | "shell-integration-features" => {
                if !crate::shell_integration::Integration::default().set(key, value) {
                    return Err(Problem::Invalid);
                }
                self.integration.push((key.into(), value.into()));
            }
            "v7-profile-name" => {
                let shown = name(value).ok_or(Problem::Invalid)?;
                self.name = (!empty).then(|| shown.into());
            }
            key if appearance_key(key) => {
                let valid = if key == crate::themes::KEY {
                    crate::themes::Theme::parse(value).is_ok()
                } else {
                    crate::colors::Colors::default().set(key, value)
                };
                if !valid {
                    return Err(Problem::Invalid);
                }
                self.appearance.push((key.into(), value.into()));
            }
            key if APPEARANCE_PENDING.contains(&key) => {
                return Err(Problem::Scope("not supported yet"));
            }
            key if surface_key(key) => {
                if !surface_valid(key, value) {
                    return Err(Problem::Invalid);
                }
                self.surface.push((key.into(), value.into()));
            }
            "v7-profile-icon" => self.icon = (!empty).then(|| Icon::parse(value)).flatten(),
            "v7-profile-tab-color" => {
                self.tab_color = if empty {
                    None
                } else {
                    Some(crate::colors::rgb(value).ok_or(Problem::Invalid)?)
                };
            }
            crate::drop_paths::KEY => {
                if !value.is_empty() && !crate::drop_paths::VALUES.contains(&value.trim()) {
                    return Err(Problem::Invalid);
                }
                self.path_style = crate::drop_paths::Style::named(value);
            }
            "v7-profile-elevate" | "v7-profile-hidden" => {
                let on = if empty {
                    None
                } else {
                    Some(boolean(value, false).ok_or(Problem::Invalid)?)
                };
                if key == "v7-profile-elevate" {
                    self.elevate = on;
                } else {
                    self.hidden = on;
                }
            }
            _ => return Err(Problem::Scope(scope(key))),
        }
        Ok(())
    }
}
/// Why a profile file's entry was not applied.
enum Problem {
    Invalid,
    Scope(&'static str),
}
/// The diagnostic for a key a profile cannot change.
fn scope(key: &str) -> &'static str {
    let appearance = crate::colors::KEYS.contains(&key)
        || [
            "cursor-",
            "font-",
            "adjust-",
            "selection-",
            "background-",
            "minimum-contrast",
        ]
        .iter()
        .any(|prefix| key.starts_with(prefix))
        || ["theme", "palette", "bold-color"].contains(&key);
    if appearance {
        "not supported in a profile yet; it applies to every terminal"
    } else if crate::config::GHOSTTY_KEYS.binary_search(&key).is_ok() || key.starts_with("v7-") {
        "applies to the whole application; ignored in a profile"
    } else {
        "unknown key"
    }
}

/// The main file's profile keys, as configured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileConfig {
    /// `v7-profiles`.
    pub enabled: bool,
    /// `v7-profile-detect`.
    pub detect: bool,
    /// `v7-profile-fragments`: read Windows Terminal's fragments (ADR 0019).
    pub fragments: bool,
    /// `v7-default-profile`.
    pub default: Option<String>,
    /// `v7-profile-order`: these profiles first, in this order.
    pub order: Vec<String>,
    /// Ghostty's `command`: every new Surface's.
    pub command: Option<String>,
    /// Ghostty's `initial-command`: the first Surface's.
    pub initial: Option<String>,
    /// Profile-file keys found in the main file, reported and ignored.
    pub misplaced: Vec<String>,
}
impl Default for ProfileConfig {
    fn default() -> Self {
        Self {
            enabled: ENABLED_DEFAULT,
            detect: true,
            fragments: true,
            default: None,
            order: Vec::new(),
            command: None,
            initial: None,
            misplaced: Vec::new(),
        }
    }
}
impl ProfileConfig {
    /// Apply one main-file entry; false for an invalid value.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        match key {
            "v7-profiles" => {
                let Some(on) = boolean(value, ENABLED_DEFAULT) else {
                    return false;
                };
                self.enabled = on;
            }
            "v7-profile-detect" => {
                let Some(on) = boolean(value, true) else {
                    return false;
                };
                self.detect = on;
            }
            "v7-profile-fragments" => {
                let Some(on) = boolean(value, true) else {
                    return false;
                };
                self.fragments = on;
            }
            "v7-default-profile" => {
                let Some(name) = name(value) else {
                    return false;
                };
                self.default = (!name.is_empty()).then(|| name.into());
            }
            "v7-profile-order" => {
                let Some(name) = name(value) else {
                    return false;
                };
                if name.is_empty() {
                    self.order.clear();
                } else if self.order.len() < PROFILES_MAX {
                    self.order.push(name.into());
                }
            }
            "command" => self.command = (!value.is_empty()).then(|| value.into()),
            "initial-command" => self.initial = (!value.is_empty()).then(|| value.into()),
            key if FILE_KEYS.contains(&key) => {
                let text =
                    format!("{key}: only in a profile file (profiles\\NAME{FILE_EXTENSION})");
                if !self.misplaced.contains(&text) {
                    self.misplaced.push(text);
                }
            }
            _ => return false,
        }
        true
    }
}

/// One profile, merged from detection, `command` and the configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    /// Its identity: the detected or configured name keys refer to.
    pub key: String,
    /// The name shown (`v7-profile-name`, else the key).
    pub name: String,
    pub command: String,
    pub directory: Directory,
    /// Configured, else detected, else the command's program.
    pub icon: Option<Icon>,
    /// A fixed tab title (Ghostty's `title`, for this profile's Surfaces).
    pub title: Option<String>,
    pub tab_color: Option<[u8; 3]>,
    pub elevate: bool,
    pub hidden: bool,
    /// `v7-profile-path-style`; None: detected from the command a Surface
    /// runs.
    pub path_style: Option<crate::drop_paths::Style>,
    pub source: Source,
    /// The profile file's `shell-integration*` entries.
    pub integration: Vec<(String, String)>,
    /// Its `theme` and colour entries (ADR 0016): the profile file's, else a
    /// built-in default theme. Empty: the main configuration's colours.
    pub appearance: Vec<(String, String)>,
    /// The profile file's font, cursor and `env` entries ([`surface_key`]).
    pub surface: Vec<(String, String)>,
    /// Its default theme: a candidate until [`Profiles::default_themes`],
    /// then only when `appearance` is that theme.
    pub default_theme: Option<DefaultTheme>,
    /// Hidden before its profile file: a fragment hid it (ADR 0019).
    pub hidden_default: bool,
    /// The app whose Windows Terminal fragment changed or added it.
    pub fragment: Option<String>,
}

/// Every profile in menu order, and the default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profiles {
    pub enabled: bool,
    pub list: Vec<Profile>,
    /// Index of the default profile in `list`.
    pub default: usize,
    /// Ghostty's `initial-command`, for the first Surface only.
    pub initial: Option<String>,
    /// Windows Terminal fragments' colour schemes, found as themes after
    /// the themes folder and the built-in collection (ADR 0019).
    pub schemes: Vec<crate::wt_fragments::Scheme>,
    /// The fragment files read.
    pub fragment_files: Vec<crate::wt_fragments::FragmentFile>,
}
impl Profiles {
    /// Merge `detected` (platform shell first), `command` and the profile
    /// `files` (sorted by name). `comspec` runs `shell:` commands.
    #[must_use]
    pub fn resolve(
        config: &ProfileConfig,
        detected: &[Detected],
        files: &[ProfileFile],
        comspec: &str,
    ) -> Self {
        let mut list = Vec::with_capacity(detected.len() + files.len() + 1);
        // A profile file without `command` runs the main configuration's.
        let inherited = config
            .command
            .as_deref()
            .map(|command| launch_command(command, comspec));
        if let Some(command) = &inherited {
            let key = String::from(program_name(command));
            list.push(base(
                &Detected {
                    name: key,
                    command: command.clone(),
                    ..Detected::default()
                },
                Source::Command,
            ));
        }
        for found in detected.iter().take(PROFILES_MAX) {
            if !list.iter().any(|p: &Profile| same(&p.key, &found.name)) {
                list.push(base(found, Source::Detected));
            }
        }
        let shell = inherited.unwrap_or_else(|| comspec.into());
        for file in files {
            let at = if let Some(at) = list.iter().position(|p| same(&p.key, &file.key)) {
                at
            } else if list.len() < PROFILES_MAX {
                list.push(base(
                    &Detected {
                        name: file.key.clone(),
                        command: shell.clone(),
                        ..Detected::default()
                    },
                    Source::Config,
                ));
                list.len() - 1
            } else {
                break;
            };
            if let Some(profile) = list.get_mut(at) {
                apply(profile, file, comspec);
            }
        }
        for profile in &mut list {
            if profile.icon.is_none() {
                profile.icon = Icon::of_command(&profile.command);
            }
        }
        // `command`'s profile, else the platform shell, is the fallback default.
        let fallback = list.first().map(|p| p.key.clone()).unwrap_or_default();
        if config.enabled {
            order(&mut list, &config.order);
        } else {
            // Without profiles every Surface runs `command`, else the shell.
            list.truncate(1);
        }
        let default = default_index(config, &list, &fallback);
        Self {
            enabled: config.enabled,
            list,
            default,
            initial: config.initial.clone(),
            schemes: Vec::new(),
            fragment_files: Vec::new(),
        }
    }
    /// The visible profiles in menu order, with their index in `list`.
    pub fn visible(&self) -> impl Iterator<Item = (usize, &Profile)> {
        self.list
            .iter()
            .enumerate()
            .filter(|(_, profile)| !profile.hidden)
    }
    /// The `n`th visible profile, counting from 1, as Ctrl+Shift+N does.
    #[must_use]
    pub fn nth(&self, n: u16) -> Option<&Profile> {
        if !self.enabled || n == 0 {
            return None;
        }
        self.visible()
            .nth(usize::from(n) - 1)
            .map(|(_, profile)| profile)
    }
    /// A profile by its key or shown name, ignoring case.
    #[must_use]
    pub fn find(&self, name: &str) -> Option<&Profile> {
        let name = name.trim();
        self.list
            .iter()
            .find(|p| same(&p.key, name))
            .or_else(|| self.list.iter().find(|p| same(&p.name, name)))
    }
    /// The profile +, `new_tab`, `new_window` and `new_split` use.
    #[must_use]
    pub fn default_profile(&self) -> Option<&Profile> {
        self.list.get(self.default)
    }
    /// Give each detected profile its default theme: a fragment's scheme or
    /// a distribution's theme (ADR 0019), else [`POWERSHELL_THEME`] for a
    /// PowerShell older than 7 (ADR 0016). Not for the default profile, nor
    /// when the main configuration sets a theme or colour (`configured`) or
    /// the profile's file does. `version` reads the major version of a
    /// program's file version resource.
    pub fn default_themes(&mut self, configured: bool, version: impl Fn(&str) -> Option<u32>) {
        let default = self.default;
        for (index, profile) in self.list.iter_mut().enumerate() {
            let candidate = profile.default_theme.take();
            if configured
                || index == default
                || profile.source != Source::Detected
                || !profile.appearance.is_empty()
            {
                continue;
            }
            let theme = candidate.or_else(|| {
                powershell_major(&profile.command, &version)
                    .is_some_and(|major| major < 7)
                    .then(|| DefaultTheme {
                        theme: POWERSHELL_THEME.into(),
                        origin: ThemeOrigin::PowerShell,
                    })
            });
            if let Some(theme) = theme {
                profile
                    .appearance
                    .push((crate::themes::KEY.into(), theme.theme.clone()));
                profile.default_theme = Some(theme);
            }
        }
    }
}

/// The major version of the PowerShell a command runs, None for any other
/// program or an unknown version. Windows PowerShell (`powershell.exe`) is
/// at most 5; `pwsh.exe` takes its MSI folder's version
/// (`PowerShell\6\pwsh.exe`), else its file version, without starting it.
#[must_use]
pub fn powershell_major(command: &str, version: impl Fn(&str) -> Option<u32>) -> Option<u32> {
    let name = program_name(command);
    if name.eq_ignore_ascii_case("powershell") {
        return Some(5);
    }
    if !name.eq_ignore_ascii_case("pwsh") {
        return None;
    }
    let path = program(command);
    let mut folders = path.rsplit(['\\', '/']).skip(1);
    let folder = folders.next().unwrap_or("");
    let parent = folders.next().unwrap_or("");
    let digits = folder
        .find(|c: char| !c.is_ascii_digit())
        .map_or(folder, |end| folder.get(..end).unwrap_or(""));
    if parent.eq_ignore_ascii_case("PowerShell")
        && let Ok(major) = digits.parse()
    {
        return Some(major);
    }
    version(path)
}

fn base(found: &Detected, source: Source) -> Profile {
    Profile {
        key: found.name.clone(),
        name: found.label.clone().unwrap_or_else(|| found.name.clone()),
        command: found.command.clone(),
        directory: found.directory.clone(),
        icon: found.icon.clone(),
        title: None,
        tab_color: None,
        elevate: false,
        hidden: found.hidden,
        path_style: None,
        source,
        integration: Vec::new(),
        appearance: Vec::new(),
        surface: Vec::new(),
        default_theme: found.theme.clone(),
        hidden_default: found.hidden,
        fragment: found.fragment.clone(),
    }
}
fn apply(profile: &mut Profile, file: &ProfileFile, comspec: &str) {
    if let Some(command) = &file.command {
        profile.command = launch_command(command, comspec);
        if profile.source != Source::Config {
            // The detected icon belongs to the detected command.
            profile.icon = None;
        }
    }
    if let Some(name) = &file.name {
        profile.name.clone_from(name);
    }
    if let Some(directory) = &file.directory {
        profile.directory = directory.clone();
    }
    if let Some(icon) = &file.icon {
        profile.icon = Some(icon.clone());
    }
    profile.title.clone_from(&file.title);
    profile.tab_color = file.tab_color;
    profile.elevate = file.elevate.unwrap_or(false);
    if let Some(hidden) = file.hidden {
        profile.hidden = hidden;
    }
    profile.path_style.clone_from(&file.path_style);
    profile.integration.clone_from(&file.integration);
    profile.appearance.clone_from(&file.appearance);
    profile.surface.clone_from(&file.surface);
}
/// `v7-profile-order`'s profiles first, in its order; the rest keep theirs.
fn order(list: &mut [Profile], names: &[String]) {
    let mut next = 0;
    for name in names {
        let found = list
            .iter()
            .skip(next)
            .position(|p| same(&p.key, name) || same(&p.name, name));
        if let Some(offset) = found {
            if let Some(span) = list.get_mut(next..=next + offset) {
                span.rotate_right(1);
            }
            next += 1;
        }
    }
}
fn default_index(config: &ProfileConfig, list: &[Profile], fallback: &str) -> usize {
    if let Some(name) = &config.default
        && config.enabled
    {
        let named = list
            .iter()
            .position(|p| same(&p.key, name))
            .or_else(|| list.iter().position(|p| same(&p.name, name)));
        if let Some(index) = named {
            return index;
        }
    }
    list.iter().position(|p| p.key == fallback).unwrap_or(0)
}
/// Whether `name` can be a profile file's name on Windows: no reserved
/// characters, no trailing dot or space, not a device name.
#[must_use]
pub fn file_name_valid(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim();
    let device = ["CON", "PRN", "AUX", "NUL"]
        .iter()
        .any(|d| stem.eq_ignore_ascii_case(d))
        || ((stem.len() == 4)
            && ["COM", "LPT"]
                .iter()
                .any(|d| stem.get(..3).is_some_and(|s| s.eq_ignore_ascii_case(d)))
            && stem.as_bytes().get(3).is_some_and(u8::is_ascii_digit));
    !name.is_empty()
        && name.len() <= NAME_BYTES_MAX
        && !name.ends_with(['.', ' '])
        && !name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|', '='])
        && !name.chars().any(char::is_control)
        && !device
}

/// Ghostty's `command` as `CreateProcess` runs it: `direct:` is how Windows
/// starts every program, and `shell:` goes through `comspec /c`.
#[must_use]
pub fn launch_command(command: &str, comspec: &str) -> String {
    if let Some(rest) = command.strip_prefix("direct:") {
        return rest.trim_start().into();
    }
    if let Some(rest) = command.strip_prefix("shell:") {
        return format!("{comspec} /c {}", rest.trim_start());
    }
    command.into()
}
/// The program of a command line: its first word, or its quoted start.
#[must_use]
pub fn program(command: &str) -> &str {
    let command = command.trim_start();
    if let Some(rest) = command.strip_prefix('"') {
        return rest.split('"').next().unwrap_or(rest);
    }
    command.split(char::is_whitespace).next().unwrap_or(command)
}
/// A command's program without its folder or `.exe`: `nu` for `nu --login`.
#[must_use]
pub fn program_name(command: &str) -> &str {
    let program = program(command);
    let file = program.rsplit(['\\', '/']).next().unwrap_or(program);
    let cut = file.len().saturating_sub(4);
    match (file.get(..cut), file.get(cut..)) {
        (Some(stem), Some(extension))
            if !stem.is_empty() && extension.eq_ignore_ascii_case(".exe") =>
        {
            stem
        }
        _ => file,
    }
}
/// Expand `~` and `%VAR%` in a configured directory. An unknown or
/// unterminated variable is kept as written, as Windows does.
#[must_use]
pub fn expand(path: &str, home: &str, environment: impl Fn(&str) -> String) -> String {
    let path = if path == "~" {
        String::from(home)
    } else if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        format!("{home}\\{rest}")
    } else {
        String::from(path)
    };
    let mut result = String::with_capacity(path.len());
    let mut rest = path.as_str();
    // Each pass consumes at least one character, so this ends.
    while let Some(start) = rest.find('%') {
        result.push_str(rest.get(..start).unwrap_or(""));
        let after = rest.get(start + 1..).unwrap_or("");
        let value = after
            .find('%')
            .and_then(|end| after.get(..end).map(|name| (name, end)))
            .filter(|(name, _)| !name.is_empty())
            .map(|(name, end)| (environment(name), end));
        match value {
            Some((value, end)) if !value.is_empty() => {
                result.push_str(&value);
                rest = after.get(end + 1..).unwrap_or("");
            }
            _ => {
                result.push('%');
                rest = after;
            }
        }
    }
    result.push_str(rest);
    result
}

/// Names compare without regard to case.
#[must_use]
pub fn same(a: &str, b: &str) -> bool {
    a.chars()
        .flat_map(char::to_lowercase)
        .eq(b.chars().flat_map(char::to_lowercase))
}
fn name(value: &str) -> Option<&str> {
    let value = unquote(value.trim());
    (value.len() <= NAME_BYTES_MAX && !value.contains(['=', '\n', '\r', '\0'])).then_some(value)
}
fn unquote(value: &str) -> &str {
    value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(value)
}
fn boolean(value: &str, empty: bool) -> Option<bool> {
    match value {
        "" => Some(empty),
        "true" => Some(true),
        "false" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn detected() -> Vec<Detected> {
        vec![
            Detected {
                name: "Command Prompt".into(),
                command: r"C:\Windows\system32\cmd.exe".into(),
                icon: Icon::parse(r"C:\Windows\system32\cmd.exe"),
                directory: Directory::Inherit,
                ..Detected::default()
            },
            Detected {
                name: "Git Bash".into(),
                command: r#""C:\Program Files\Git\bin\bash.exe" --login -i"#.into(),
                icon: Icon::parse(r"C:\Program Files\Git\git-bash.exe"),
                directory: Directory::Inherit,
                ..Detected::default()
            },
        ]
    }
    fn config(lines: &[(&str, &str)]) -> ProfileConfig {
        let mut config = ProfileConfig::default();
        assert!(config.set("v7-profiles", "true"));
        for (key, value) in lines {
            assert!(config.set(key, value), "{key} = {value}");
        }
        config
    }
    /// A profile file parsed as Voyager7 reads it.
    fn file(key: &str, text: &str) -> (ProfileFile, Vec<String>) {
        let mut parsed = crate::config::Config::default();
        parsed.file(&format!(r"C:\cfg\profiles\{key}.ghostty"), text.as_bytes());
        ProfileFile::parse(key, &parsed)
    }
    fn names(profiles: &Profiles) -> Vec<&str> {
        profiles.visible().map(|(_, p)| p.name.as_str()).collect()
    }

    #[test]
    fn without_files_the_platform_shell_is_the_default() {
        let profiles = Profiles::resolve(&config(&[]), &detected(), &[], "cmd.exe");
        assert_eq!(names(&profiles), ["Command Prompt", "Git Bash"]);
        assert_eq!(profiles.default, 0);
        assert_eq!(profiles.nth(2).unwrap().key, "Git Bash");
        assert!(profiles.nth(3).is_none());
        assert!(profiles.nth(0).is_none());
    }

    #[test]
    fn profile_files_add_and_override_profiles() {
        let (work, problems) = file(
            "Work",
            "command = pwsh.exe -NoLogo\nworking-directory = D:\\work\ntitle = \"  Build  \"\nv7-profile-tab-color = #2d6cdf\nv7-profile-elevate = true\nshell-integration = none\n",
        );
        assert!(problems.is_empty(), "{problems:?}");
        let (git, _) = file("git bash", "v7-profile-hidden = true\n");
        let (cmd, _) = file("Command Prompt", "v7-profile-name = cmd\n");
        let (plain, _) = file("Plain", "title = Plain\n");
        let config = config(&[("v7-default-profile", "WORK")]);
        let files = [cmd, git, plain, work];
        let profiles = Profiles::resolve(&config, &detected(), &files, "cmd.exe");
        assert_eq!(names(&profiles), ["cmd", "Plain", "Work"]);
        let work = profiles.default_profile().unwrap();
        assert_eq!(work.key, "Work");
        assert_eq!(work.source, Source::Config);
        assert_eq!(work.command, "pwsh.exe -NoLogo");
        assert_eq!(work.directory, Directory::Path("D:\\work".into()));
        assert_eq!(work.tab_color, Some([0x2d, 0x6c, 0xdf]));
        assert_eq!(work.title.as_deref(), Some("  Build  "));
        assert!(work.elevate);
        assert_eq!(
            work.integration,
            [("shell-integration".into(), "none".into())]
        );
        assert_eq!(work.icon, Icon::parse("pwsh.exe"));
        // A file without `command` runs the main configuration's shell.
        assert_eq!(profiles.find("plain").unwrap().command, "cmd.exe");
        // A detected profile keeps its command and icon unless the file sets them.
        let git = profiles.find("Git Bash").unwrap();
        assert!(git.hidden);
        assert_eq!(
            git.icon.as_ref().unwrap().path,
            r"C:\Program Files\Git\git-bash.exe"
        );
        assert_eq!(profiles.nth(3).unwrap().key, "Work");
    }

    #[test]
    fn scope_and_value_problems_are_reported_not_fatal() {
        let (parsed, problems) = file(
            "X",
            "command = nu\nkeybind = ctrl+a=ignore\nbackground = #000000\nv7-profile-elevate = maybe\nv7-profile-tab-color = nope\nmade-up = 1\ninitial-command = x\n",
        );
        assert_eq!(parsed.command.as_deref(), Some("nu"));
        assert_eq!(parsed.elevate, None);
        let text = problems.join("\n");
        assert!(
            text.contains("keybind: applies to the whole application"),
            "{text}"
        );
        assert!(text.contains("initial-command: applies to the whole application"));
        // Colours are profile-scoped (ADR 0016).
        assert!(!text.contains("background"), "{text}");
        assert_eq!(parsed.appearance, [("background".into(), "#000000".into())]);
        assert!(text.contains("made-up: unknown key"));
        assert!(text.contains("v7-profile-elevate: invalid value"));
        assert!(text.contains("v7-profile-tab-color: invalid value"));
        assert!(text.contains(r"C:\cfg\profiles\X.ghostty, line 2"));
        assert_eq!(problems.len(), 5);
        // An empty value resets; the last value wins (Ghostty).
        let (reset, _) = file("Y", "title = One\ntitle = Two\ntitle =\n");
        assert_eq!(reset.title, None);
    }

    #[test]
    fn a_profile_names_how_dropped_paths_are_written() {
        use crate::drop_paths::Style;
        let (wsl, problems) = file("Box", "command = ssh box\nv7-profile-path-style = wsl\n");
        assert!(problems.is_empty(), "{problems:?}");
        assert_eq!(wsl.path_style, Some(Style::Wsl(None)));
        let (auto, _) = file(
            "A",
            "v7-profile-path-style = msys2\nv7-profile-path-style = auto\n",
        );
        assert_eq!(auto.path_style, None);
        let (bad, problems) = file("B", "v7-profile-path-style = bash\n");
        assert_eq!(bad.path_style, None);
        assert!(
            problems
                .join("")
                .contains("v7-profile-path-style: invalid value")
        );
        let profiles = Profiles::resolve(&config(&[]), &detected(), &[wsl], "cmd.exe");
        let found = profiles.find("Box").unwrap();
        assert_eq!(found.path_style, Some(Style::Wsl(None)));
        // In the main file the key is diagnosed, as the other profile keys.
        let mut main = ProfileConfig::default();
        assert!(main.set("v7-profile-path-style", "wsl"));
        assert_eq!(main.misplaced.len(), 1);
    }

    #[test]
    fn ghosttys_command_adds_the_default_profile() {
        let config = config(&[("command", "direct:nu --login")]);
        let (plain, _) = file("Plain", "title = x\n");
        let profiles = Profiles::resolve(&config, &detected(), &[plain], "cmd.exe");
        assert_eq!(
            names(&profiles),
            ["nu", "Command Prompt", "Git Bash", "Plain"]
        );
        let default = profiles.default_profile().unwrap();
        assert_eq!(default.command, "nu --login");
        assert_eq!(default.source, Source::Command);
        // Profile files inherit the main `command`.
        assert_eq!(profiles.find("Plain").unwrap().command, "nu --login");
        let mut named = config.clone();
        assert!(named.set("v7-default-profile", "Git Bash"));
        let profiles = Profiles::resolve(&named, &detected(), &[], "cmd.exe");
        assert_eq!(profiles.default_profile().unwrap().key, "Git Bash");
        assert_eq!(
            launch_command("shell:dir /w", r"C:\Windows\system32\cmd.exe"),
            r"C:\Windows\system32\cmd.exe /c dir /w"
        );
    }

    #[test]
    fn order_puts_listed_profiles_first() {
        let config = config(&[
            ("v7-profile-order", "Work"),
            ("v7-profile-order", "git bash"),
            ("v7-profile-order", "Nobody"),
        ]);
        let (work, _) = file("Work", "command = pwsh.exe\n");
        let profiles = Profiles::resolve(&config, &detected(), &[work], "cmd.exe");
        assert_eq!(names(&profiles), ["Work", "Git Bash", "Command Prompt"]);
        // The default stays the platform shell wherever the order puts it.
        assert_eq!(profiles.default_profile().unwrap().key, "Command Prompt");
        let mut cleared = config.clone();
        assert!(cleared.set("v7-profile-order", ""));
        assert!(cleared.order.is_empty());
    }

    #[test]
    fn disabled_profiles_leave_only_the_command() {
        let mut off = config(&[("v7-default-profile", "Work")]);
        assert!(off.set("v7-profiles", "false"));
        let (work, _) = file("Work", "command = pwsh.exe\n");
        let profiles =
            Profiles::resolve(&off, &detected(), core::slice::from_ref(&work), "cmd.exe");
        assert_eq!(profiles.list.len(), 1);
        assert_eq!(profiles.default_profile().unwrap().key, "Command Prompt");
        assert!(profiles.nth(1).is_none());
        assert!(off.set("command", "nu"));
        let profiles = Profiles::resolve(&off, &detected(), &[work], "cmd.exe");
        assert_eq!(profiles.default_profile().unwrap().command, "nu");
        assert!(off.set("v7-profiles", ""));
        assert_eq!(off.enabled, ENABLED_DEFAULT);
    }

    #[test]
    fn main_file_values() {
        let mut c = config(&[]);
        for (key, value) in [
            ("v7-profiles", "yes"),
            ("v7-default-profile", "a=b"),
            ("v7-profile-detect", "2"),
            ("working-directory", "x"),
        ] {
            assert!(!c.set(key, value), "{key} = {value}");
        }
        // Profile metadata in the main file is reported and ignored.
        assert!(c.set("v7-profile-hidden", "true"));
        assert!(c.set("v7-profile-icon", "x.ico"));
        assert_eq!(c.misplaced.len(), 2);
        assert!(c.misplaced[0].contains("only in a profile file"));
    }

    #[test]
    fn fonts_cursors_and_env_are_profile_scoped() {
        let (file, problems) = file(
            "F",
            "font-family =\nfont-family = Consolas\nfont-size = 14\nfont-feature = -calt\nfont-variation = wght=300\nfont-style-bold = false\ncursor-style = bar\ncursor-style-blink = false\nenv = EDITOR=notepad\nenv = NOPE\nadjust-cell-height = 10%\nfont-size = huge\n",
        );
        let text = problems.join("\n");
        assert!(text.contains("env: invalid value"), "{text}");
        assert!(text.contains("font-size: invalid value"), "{text}");
        assert!(
            text.contains("adjust-cell-height: not supported in a profile yet"),
            "{text}"
        );
        assert_eq!(problems.len(), 3, "{text}");
        assert_eq!(file.surface.len(), 9);
        let mut main_font = crate::font_config::FontConfig::default();
        main_font.set("font-family", "Cascadia Mono");
        main_font.set("font-family", "Segoe UI Symbol");
        main_font.set("font-feature", "ss01");
        let mut main_env = crate::env::Env::default();
        main_env.set("LANG=C");
        let look = SurfaceLook::over(
            &file.surface,
            &main_font,
            &crate::cursor_config::CursorConfig::default(),
            &main_env,
        );
        let font = look.font.unwrap();
        // `font-family =` first: the profile's own family list.
        assert_eq!(font.families, ["Consolas"]);
        assert_eq!(font.family, "Consolas");
        assert!((font.size - 14.0).abs() < f32::EPSILON);
        assert_eq!(font.features, [("ss01".into(), 1), ("calt".into(), 0)]);
        assert_eq!(font.variations[0], [(*b"wght", 300.0)]);
        assert!(font.style_disabled(1));
        let cursor = look.cursor.unwrap();
        assert_eq!(cursor.style, crate::cursor_config::Style::Bar);
        assert_eq!(cursor.blink, Some(false));
        let env = look.env.unwrap();
        assert_eq!(env.get("LANG"), Some("C"));
        assert_eq!(env.get("EDITOR"), Some("notepad"));
    }

    #[test]
    fn a_profile_without_surface_keys_keeps_the_main_ones() {
        let look = SurfaceLook::over(
            &[("cursor-style".into(), "underline".into())],
            &crate::font_config::FontConfig::default(),
            &crate::cursor_config::CursorConfig::default(),
            &crate::env::Env::default(),
        );
        assert_eq!(look.font, None);
        assert_eq!(look.env, None);
        assert!(look.cursor.is_some());
        // A size alone keeps the main family list.
        let mut main = crate::font_config::FontConfig::default();
        main.set("font-family", "Consolas");
        let sized = SurfaceLook::over(
            &[("font-size".into(), "20".into())],
            &main,
            &crate::cursor_config::CursorConfig::default(),
            &crate::env::Env::default(),
        );
        assert_eq!(sized.font.unwrap().families, ["Consolas"]);
        // Without the reset line a family appends, as a Ghostty include does.
        let appended = SurfaceLook::over(
            &[("font-family".into(), "Courier New".into())],
            &main,
            &crate::cursor_config::CursorConfig::default(),
            &crate::env::Env::default(),
        );
        assert_eq!(appended.font.unwrap().families, ["Consolas", "Courier New"]);
    }

    #[test]
    fn colours_and_themes_are_profile_scoped() {
        let (file, problems) = file(
            "W",
            "theme = light:A,dark:B\nbackground = #102030\npalette = 1=red\nfont-size = 9\nbold-color = red\ncursor-color = nope\ntheme = light:A\n",
        );
        assert_eq!(
            file.appearance,
            [
                ("theme".into(), "light:A,dark:B".into()),
                ("background".into(), "#102030".into()),
                ("palette".into(), "1=red".into()),
            ]
        );
        let text = problems.join("\n");
        // Fonts are profile-scoped too.
        assert!(!text.contains("font-size"), "{text}");
        assert_eq!(file.surface, [("font-size".into(), "9".into())]);
        assert!(text.contains("bold-color: not supported yet"), "{text}");
        assert!(text.contains("cursor-color: invalid value"), "{text}");
        assert!(text.contains("theme: invalid value"), "{text}");
        assert_eq!(problems.len(), 3);
    }

    fn shells() -> Vec<Detected> {
        let mut shells = detected();
        for (name, command) in [
            (
                "Windows PowerShell",
                r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
            ),
            ("PowerShell", r#""C:\Program Files\PowerShell\7\pwsh.exe""#),
            (
                "PowerShell Core 6",
                r#""C:\Program Files\PowerShell\6\pwsh.exe""#,
            ),
            ("PowerShell (scoop)", r"C:\Users\me\scoop\shims\pwsh.exe"),
        ] {
            shells.push(Detected {
                name: name.into(),
                command: command.into(),
                icon: None,
                directory: Directory::Inherit,
                ..Detected::default()
            });
        }
        shells
    }
    fn themed(profiles: &Profiles) -> Vec<&str> {
        profiles
            .list
            .iter()
            .filter(|p| p.appearance == [("theme".into(), POWERSHELL_THEME.into())])
            .map(|p| p.key.as_str())
            .collect()
    }

    #[test]
    fn powershell_before_7_defaults_to_campbell_powershell() {
        let unknown = |_: &str| None;
        let mut profiles = Profiles::resolve(&config(&[]), &shells(), &[], "cmd.exe");
        profiles.default_themes(false, unknown);
        assert_eq!(
            themed(&profiles),
            ["Windows PowerShell", "PowerShell Core 6"]
        );
        // The file version decides for a shim; 6.2 is older than 7.
        let mut profiles = Profiles::resolve(&config(&[]), &shells(), &[], "cmd.exe");
        profiles.default_themes(false, |path: &str| path.contains("scoop").then_some(6));
        assert_eq!(
            themed(&profiles),
            [
                "Windows PowerShell",
                "PowerShell Core 6",
                "PowerShell (scoop)"
            ]
        );
        // The main configuration's colours win everywhere.
        let mut profiles = Profiles::resolve(&config(&[]), &shells(), &[], "cmd.exe");
        profiles.default_themes(true, unknown);
        assert!(themed(&profiles).is_empty());
        // The default profile keeps Ghostty's colours.
        let named = config(&[("v7-default-profile", "Windows PowerShell")]);
        let mut profiles = Profiles::resolve(&named, &shells(), &[], "cmd.exe");
        profiles.default_themes(false, unknown);
        assert_eq!(themed(&profiles), ["PowerShell Core 6"]);
        // A profile file's own colour wins; one without colours keeps the default.
        let (own, _) = file("Windows PowerShell", "palette = 0=#000000\n");
        let (plain, _) = file("PowerShell Core 6", "title = six\n");
        let mut profiles = Profiles::resolve(&config(&[]), &shells(), &[own, plain], "cmd.exe");
        profiles.default_themes(false, unknown);
        assert_eq!(themed(&profiles), ["PowerShell Core 6"]);
        // A profile file that is not detected never gets it.
        let (mine, _) = file("Mine", "command = powershell.exe\n");
        let mut profiles = Profiles::resolve(&config(&[]), &detected(), &[mine], "cmd.exe");
        profiles.default_themes(false, unknown);
        assert!(themed(&profiles).is_empty());
    }

    #[test]
    fn distributions_take_their_default_theme_by_the_same_rules() {
        let unknown = |_: &str| None;
        let ubuntu = Detected {
            name: "Ubuntu".into(),
            command: r"C:\Windows\System32\wsl.exe -d Ubuntu --cd ~".into(),
            theme: Some(DefaultTheme {
                theme: "Ubuntu-ColorScheme".into(),
                origin: ThemeOrigin::Fragment("CanonicalGroupLimited.Ubuntu_79rhkp1fndgsc".into()),
            }),
            fragment: Some("CanonicalGroupLimited.Ubuntu_79rhkp1fndgsc".into()),
            ..Detected::default()
        };
        let mut shells = shells();
        shells.push(ubuntu);
        let theme = |profiles: &Profiles| {
            let profile = profiles.find("Ubuntu").expect("Ubuntu");
            (
                profile.appearance.clone(),
                profile.default_theme.as_ref().map(DefaultTheme::hint),
            )
        };
        let mut profiles = Profiles::resolve(&config(&[]), &shells, &[], "cmd.exe");
        profiles.default_themes(false, unknown);
        assert_eq!(
            theme(&profiles),
            (
                vec![("theme".into(), "Ubuntu-ColorScheme".into())],
                Some("Ubuntu-ColorScheme, from Ubuntu (Windows Terminal)".into())
            )
        );
        // Not the default profile, not over the user's colours or its file's.
        let none = (Vec::new(), None);
        let named = config(&[("v7-default-profile", "ubuntu")]);
        let mut profiles = Profiles::resolve(&named, &shells, &[], "cmd.exe");
        profiles.default_themes(false, unknown);
        assert_eq!(theme(&profiles), none);
        let mut profiles = Profiles::resolve(&config(&[]), &shells, &[], "cmd.exe");
        profiles.default_themes(true, unknown);
        assert_eq!(theme(&profiles), none);
        let (own, _) = file("Ubuntu", "theme = Dracula\n");
        let mut profiles = Profiles::resolve(&config(&[]), &shells, &[own], "cmd.exe");
        profiles.default_themes(false, unknown);
        assert_eq!(
            theme(&profiles),
            (vec![("theme".into(), "Dracula".into())], None)
        );
        // A file that changes only the command keeps the distribution's theme.
        let (command, _) = file("Ubuntu", "command = cmd.exe /k ver\n");
        let mut profiles = Profiles::resolve(&config(&[]), &shells, &[command], "cmd.exe");
        profiles.default_themes(false, unknown);
        assert_eq!(theme(&profiles).0.len(), 1);
        // Windows PowerShell says where its theme comes from too.
        let powershell = profiles.find("Windows PowerShell").expect("PowerShell");
        assert_eq!(
            powershell
                .default_theme
                .as_ref()
                .map(DefaultTheme::hint)
                .as_deref(),
            Some("Campbell Powershell, Windows Terminal's default")
        );
        assert_eq!(
            powershell
                .default_theme
                .as_ref()
                .map(DefaultTheme::tag)
                .as_deref(),
            Some("Campbell Powershell \u{b7} Windows Terminal")
        );
        assert_eq!(app_name("Git"), "Git");
        assert_eq!(app_name("Microsoft.WSL"), "WSL");
    }

    #[test]
    fn a_fragment_hidden_profile_stays_hidden_until_its_file_says_otherwise() {
        let hidden = Detected {
            name: "Debian".into(),
            command: "wsl.exe -d Debian".into(),
            hidden: true,
            ..Detected::default()
        };
        let profiles =
            Profiles::resolve(&config(&[]), core::slice::from_ref(&hidden), &[], "cmd.exe");
        assert!(
            profiles
                .find("Debian")
                .is_some_and(|p| p.hidden && p.hidden_default)
        );
        let (title, _) = file("Debian", "title = deb\n");
        let profiles = Profiles::resolve(
            &config(&[]),
            core::slice::from_ref(&hidden),
            &[title],
            "cmd.exe",
        );
        assert!(profiles.find("Debian").is_some_and(|p| p.hidden));
        let (shown, _) = file("Debian", "v7-profile-hidden = false\n");
        let profiles = Profiles::resolve(&config(&[]), &[hidden], &[shown], "cmd.exe");
        assert!(profiles.find("Debian").is_some_and(|p| !p.hidden));
    }

    #[test]
    fn powershell_versions_come_from_folder_or_file_version() {
        let none = |_: &str| None;
        assert_eq!(
            powershell_major(r"C:\x\POWERSHELL.EXE -NoLogo", none),
            Some(5)
        );
        assert_eq!(
            powershell_major(r#""C:\Program Files\PowerShell\6-preview\pwsh.exe""#, none),
            Some(6)
        );
        assert_eq!(
            powershell_major(r"C:\Programs\PowerShell\7.4\pwsh.exe -NoLogo", none),
            Some(7)
        );
        assert_eq!(powershell_major(r"C:\tools\pwsh.exe", none), None);
        assert_eq!(
            powershell_major(r"C:\tools\pwsh.exe", |_: &str| Some(6)),
            Some(6)
        );
        assert_eq!(powershell_major("cmd.exe", |_: &str| Some(6)), None);
    }

    #[test]
    fn the_profile_count_is_bounded() {
        let files: Vec<ProfileFile> = (0..PROFILES_MAX)
            .map(|i| ProfileFile {
                key: format!("p{i}"),
                ..ProfileFile::default()
            })
            .collect();
        let profiles = Profiles::resolve(&config(&[]), &detected(), &files, "cmd.exe");
        assert_eq!(profiles.list.len(), PROFILES_MAX);
    }

    #[test]
    fn file_names_follow_windows_rules() {
        for good in ["Work", "Git Bash", "R&D", "pwsh 7.4", "日本語"] {
            assert!(file_name_valid(good), "{good}");
        }
        for bad in [
            "", "a/b", "a:b", "x?", "end.", "end ", "CON", "nul.txt", "COM1", "a=b",
        ] {
            assert!(!file_name_valid(bad), "{bad}");
        }
        assert!(file_name_valid("COM10"));
    }

    #[test]
    fn icons_commands_and_directories_parse() {
        assert_eq!(
            Icon::parse(r#""C:\a b\x.dll",-3"#),
            Some(Icon {
                path: r"C:\a b\x.dll".into(),
                index: -3
            })
        );
        assert_eq!(Icon::parse("x.ico").unwrap().label(), "x.ico");
        assert_eq!(Icon::parse("a,b.ico").unwrap().path, "a,b.ico");
        assert_eq!(Icon::parse(" "), None);
        assert_eq!(program(r#""C:\a b\bash.exe" --login"#), r"C:\a b\bash.exe");
        assert_eq!(program("  nu --login"), "nu");
        assert_eq!(program_name(r#""C:\a b\Bash.EXE" -l"#), "Bash");
        assert_eq!(program_name("/usr/bin/fish"), "fish");
        assert_eq!(program_name(".exe"), ".exe");
        assert_eq!(Directory::parse("home"), Directory::Home);
        assert_eq!(Directory::parse("inherit"), Directory::Inherit);
        assert_eq!(Directory::parse("D:\\x").label(), "D:\\x");
        let env = |name: &str| match name {
            "USERPROFILE" => String::from(r"C:\Users\me"),
            _ => String::new(),
        };
        assert_eq!(expand("~/src", r"C:\Users\me", env), r"C:\Users\me\src");
        assert_eq!(expand("~", "H", env), "H");
        assert_eq!(
            expand(r"%USERPROFILE%\a%NOPE%b%%c%", "", env),
            r"C:\Users\me\a%NOPE%b%%c%"
        );
        assert!(same("Git Bash", "git BASH"));
        assert!(!same("Git", "Git Bash"));
    }
}
