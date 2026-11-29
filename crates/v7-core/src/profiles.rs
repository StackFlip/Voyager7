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
/// The global profile keys and Ghostty's two command keys.
pub const KEYS: [&str; 13] = [
    "v7-profiles",
    "v7-profile-detect",
    "v7-default-profile",
    "command",
    "initial-command",
    "v7-profile-command",
    "v7-profile-name",
    "v7-profile-working-directory",
    "v7-profile-icon",
    "v7-profile-title",
    "v7-profile-tab-color",
    "v7-profile-elevate",
    "v7-profile-hidden",
];
/// Keys whose value is `NAME=VALUE`, repeatable like Ghostty's `palette`.
pub const PROFILE_KEYS: [&str; 8] = [
    "v7-profile-command",
    "v7-profile-name",
    "v7-profile-working-directory",
    "v7-profile-icon",
    "v7-profile-title",
    "v7-profile-tab-color",
    "v7-profile-elevate",
    "v7-profile-hidden",
];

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

/// A profile found on this system ([`crate::profile_detect`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detected {
    pub name: String,
    pub command: String,
    pub icon: Option<Icon>,
    pub directory: Directory,
}

/// The configured fields of one profile; None is unset.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Fields {
    command: Option<String>,
    name: Option<String>,
    directory: Option<Directory>,
    icon: Option<Icon>,
    title: Option<String>,
    tab_color: Option<[u8; 3]>,
    elevate: Option<bool>,
    hidden: Option<bool>,
}

/// The profile keys as configured, in the order profiles first appear.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileConfig {
    /// `v7-profiles`.
    pub enabled: bool,
    /// `v7-profile-detect`.
    pub detect: bool,
    /// `v7-default-profile`.
    pub default: Option<String>,
    /// Ghostty's `command`: every new Surface's command.
    pub command: Option<String>,
    /// Ghostty's `initial-command`: the first Surface's command.
    pub initial: Option<String>,
    overrides: Vec<(String, Fields)>,
}
impl Default for ProfileConfig {
    fn default() -> Self {
        Self {
            enabled: ENABLED_DEFAULT,
            detect: true,
            default: None,
            command: None,
            initial: None,
            overrides: Vec::new(),
        }
    }
}
impl ProfileConfig {
    /// Apply one entry; false for an invalid value (the setting is unchanged).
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
            "v7-default-profile" => {
                let Some(name) = name(value) else {
                    return false;
                };
                self.default = (!name.is_empty()).then(|| name.into());
            }
            "command" => self.command = (!value.is_empty()).then(|| value.into()),
            "initial-command" => self.initial = (!value.is_empty()).then(|| value.into()),
            _ => return self.set_field(key, value).is_some(),
        }
        true
    }
    fn set_field(&mut self, key: &str, value: &str) -> Option<()> {
        let (profile, field) = value.split_once('=')?;
        let profile = name(profile)?;
        if profile.is_empty() {
            return None;
        }
        let field = unquote(field.trim());
        let mut fields = self.fields(profile).cloned().unwrap_or_default();
        let empty = field.is_empty();
        match key {
            "v7-profile-command" => fields.command = (!empty).then(|| field.into()),
            "v7-profile-name" => {
                let shown = name(field)?;
                fields.name = (!empty).then(|| shown.into());
            }
            "v7-profile-working-directory" => {
                fields.directory = (!empty).then(|| Directory::parse(field));
            }
            "v7-profile-icon" => fields.icon = (!empty).then(|| Icon::parse(field)).flatten(),
            "v7-profile-title" => fields.title = (!empty).then(|| field.into()),
            "v7-profile-tab-color" => {
                fields.tab_color = if empty {
                    None
                } else {
                    Some(crate::colors::rgb(field)?)
                };
            }
            "v7-profile-elevate" | "v7-profile-hidden" => {
                let on = if empty {
                    None
                } else {
                    Some(boolean(field, false)?)
                };
                if key == "v7-profile-elevate" {
                    fields.elevate = on;
                } else {
                    fields.hidden = on;
                }
            }
            _ => return None,
        }
        self.store(profile, fields)
    }
    fn fields(&self, profile: &str) -> Option<&Fields> {
        self.overrides
            .iter()
            .find(|(name, _)| same(name, profile))
            .map(|(_, fields)| fields)
    }
    fn store(&mut self, profile: &str, fields: Fields) -> Option<()> {
        if let Some((_, slot)) = self.overrides.iter_mut().find(|(n, _)| same(n, profile)) {
            *slot = fields;
            return Some(());
        }
        if self.overrides.len() >= PROFILES_MAX {
            return None;
        }
        self.overrides.push((profile.into(), fields));
        Some(())
    }
    /// The configured profile names, in the order they first appear.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.overrides.iter().map(|(name, _)| name.as_str())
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
    pub source: Source,
    /// Per-profile appearance (Ghostty keys and values) comes after themes;
    /// always empty today (ADR 0013, "Seams left for later").
    pub appearance: Vec<(String, String)>,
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
}
impl Profiles {
    /// Merge `detected` (platform shell first), `command` and the configured
    /// profiles. `comspec` runs `shell:` commands. Problems are appended to
    /// `diagnostics`.
    #[must_use]
    pub fn resolve(
        config: &ProfileConfig,
        detected: &[Detected],
        comspec: &str,
        diagnostics: &mut Vec<String>,
    ) -> Self {
        let mut list = Vec::with_capacity(detected.len() + config.overrides.len() + 1);
        if let Some(command) = &config.command {
            let command = launch_command(command, comspec);
            let key = String::from(program_name(&command));
            list.push(base(
                &key,
                &command,
                None,
                Directory::Inherit,
                Source::Command,
            ));
        }
        for found in detected.iter().take(PROFILES_MAX) {
            if !list.iter().any(|p: &Profile| same(&p.key, &found.name)) {
                list.push(base(
                    &found.name,
                    &found.command,
                    found.icon.clone(),
                    found.directory.clone(),
                    Source::Detected,
                ));
            }
        }
        for (key, fields) in &config.overrides {
            let at = list.iter().position(|p| same(&p.key, key));
            let at = if let Some(at) = at {
                at
            } else if let Some(command) = &fields.command {
                if list.len() >= PROFILES_MAX {
                    diagnostics.push(format!("{key}: more than {PROFILES_MAX} profiles"));
                    continue;
                }
                list.push(base(key, command, None, Directory::Inherit, Source::Config));
                list.len() - 1
            } else {
                diagnostics.push(format!(
                    "v7-profile-command: profile \"{key}\" has no command and is not installed"
                ));
                continue;
            };
            if let Some(profile) = list.get_mut(at) {
                apply(profile, fields);
            }
        }
        for profile in &mut list {
            if profile.icon.is_none() {
                profile.icon = Icon::of_command(&profile.command);
            }
        }
        if !config.enabled {
            // Without profiles every Surface runs `command`, else the shell.
            list.truncate(1);
        }
        let default = default_index(config, &list, diagnostics);
        Self {
            enabled: config.enabled,
            list,
            default,
            initial: config.initial.clone(),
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
}

fn base(
    key: &str,
    command: &str,
    icon: Option<Icon>,
    directory: Directory,
    source: Source,
) -> Profile {
    Profile {
        key: key.into(),
        name: key.into(),
        command: command.into(),
        directory,
        icon,
        title: None,
        tab_color: None,
        elevate: false,
        hidden: false,
        source,
        appearance: Vec::new(),
    }
}
fn apply(profile: &mut Profile, fields: &Fields) {
    if let Some(command) = &fields.command {
        profile.command.clone_from(command);
    }
    if let Some(name) = &fields.name {
        profile.name.clone_from(name);
    }
    if let Some(directory) = &fields.directory {
        profile.directory = directory.clone();
    }
    if let Some(icon) = &fields.icon {
        profile.icon = Some(icon.clone());
    }
    profile.title.clone_from(&fields.title);
    profile.tab_color = fields.tab_color;
    profile.elevate = fields.elevate.unwrap_or(false);
    profile.hidden = fields.hidden.unwrap_or(false);
}
fn default_index(config: &ProfileConfig, list: &[Profile], diagnostics: &mut Vec<String>) -> usize {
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
        diagnostics.push(format!(
            "v7-default-profile: no profile is named \"{name}\""
        ));
    }
    // `command`'s profile is first when set; the platform shell otherwise.
    0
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
            },
            Detected {
                name: "Git Bash".into(),
                command: r#""C:\Program Files\Git\bin\bash.exe" --login -i"#.into(),
                icon: Icon::parse(r"C:\Program Files\Git\git-bash.exe"),
                directory: Directory::Inherit,
            },
        ]
    }
    fn config(lines: &[(&str, &str)]) -> ProfileConfig {
        let mut config = ProfileConfig {
            enabled: true,
            ..ProfileConfig::default()
        };
        for (key, value) in lines {
            assert!(config.set(key, value), "{key} = {value}");
        }
        config
    }
    fn names(profiles: &Profiles) -> Vec<&str> {
        profiles.visible().map(|(_, p)| p.name.as_str()).collect()
    }

    #[test]
    fn without_configuration_the_platform_shell_is_the_default() {
        let mut diagnostics = Vec::new();
        let profiles = Profiles::resolve(&config(&[]), &detected(), "cmd.exe", &mut diagnostics);
        assert_eq!(names(&profiles), ["Command Prompt", "Git Bash"]);
        assert_eq!(profiles.default, 0);
        assert_eq!(profiles.nth(2).unwrap().key, "Git Bash");
        assert!(profiles.nth(3).is_none());
        assert!(profiles.nth(0).is_none());
        assert!(diagnostics.is_empty());
    }

    #[test]
    fn configured_profiles_follow_detected_ones_and_override_them() {
        let mut diagnostics = Vec::new();
        let config = config(&[
            ("v7-profile-command", "Work = pwsh.exe -NoLogo"),
            ("v7-profile-working-directory", "Work = D:\\work"),
            ("v7-profile-tab-color", "work = #2d6cdf"),
            ("v7-profile-hidden", "Git Bash = true"),
            ("v7-profile-name", "Command Prompt = cmd"),
            ("v7-profile-title", "Work = \"  Build  \""),
            ("v7-profile-elevate", "Work=true"),
            ("v7-default-profile", "WORK"),
        ]);
        let profiles = Profiles::resolve(&config, &detected(), "cmd.exe", &mut diagnostics);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert_eq!(names(&profiles), ["cmd", "Work"]);
        let work = profiles.default_profile().unwrap();
        assert_eq!(work.key, "Work");
        assert_eq!(work.source, Source::Config);
        assert_eq!(work.command, "pwsh.exe -NoLogo");
        assert_eq!(work.directory, Directory::Path("D:\\work".into()));
        assert_eq!(work.tab_color, Some([0x2d, 0x6c, 0xdf]));
        assert_eq!(work.title.as_deref(), Some("  Build  "));
        assert!(work.elevate);
        // The icon of a configured profile is its program's.
        assert_eq!(work.icon, Icon::parse("pwsh.exe"));
        // Hidden profiles keep their place but leave the menus and numbering.
        assert_eq!(profiles.nth(2).unwrap().key, "Work");
        assert!(profiles.find("git bash").unwrap().hidden);
        assert!(profiles.find("cmd").is_some());
    }

    #[test]
    fn ghosttys_command_adds_the_default_profile() {
        let mut diagnostics = Vec::new();
        let config = config(&[("command", "direct:nu --login")]);
        let profiles = Profiles::resolve(&config, &detected(), "cmd.exe", &mut diagnostics);
        assert_eq!(names(&profiles), ["nu", "Command Prompt", "Git Bash"]);
        let default = profiles.default_profile().unwrap();
        assert_eq!(default.command, "nu --login");
        assert_eq!(default.source, Source::Command);
        // An explicit default wins over `command`.
        let config2 = {
            let mut c = config.clone();
            assert!(c.set("v7-default-profile", "Git Bash"));
            c
        };
        let profiles = Profiles::resolve(&config2, &detected(), "cmd.exe", &mut diagnostics);
        assert_eq!(profiles.default_profile().unwrap().key, "Git Bash");
        assert_eq!(
            launch_command("shell:dir /w", r"C:\Windows\system32\cmd.exe"),
            r"C:\Windows\system32\cmd.exe /c dir /w"
        );
    }

    #[test]
    fn disabled_profiles_leave_only_the_command() {
        let mut diagnostics = Vec::new();
        let mut off = config(&[("v7-profile-command", "Work = pwsh.exe")]);
        assert!(off.set("v7-profiles", "false"));
        assert!(off.set("v7-default-profile", "Work"));
        let profiles = Profiles::resolve(&off, &detected(), "cmd.exe", &mut diagnostics);
        assert_eq!(profiles.list.len(), 1);
        assert_eq!(profiles.default_profile().unwrap().key, "Command Prompt");
        assert!(profiles.nth(1).is_none());
        assert!(off.set("command", "nu"));
        let profiles = Profiles::resolve(&off, &detected(), "cmd.exe", &mut diagnostics);
        assert_eq!(profiles.default_profile().unwrap().command, "nu");
        assert!(off.set("v7-profiles", ""));
        assert_eq!(off.enabled, ENABLED_DEFAULT);
    }

    #[test]
    fn invalid_values_are_rejected_and_keep_the_setting() {
        let mut c = config(&[("v7-profile-command", "Work = pwsh.exe")]);
        for (key, value) in [
            ("v7-profiles", "yes"),
            ("v7-profile-command", "no equals sign"),
            ("v7-profile-command", " = pwsh.exe"),
            ("v7-profile-tab-color", "Work = not-a-colour"),
            ("v7-profile-elevate", "Work = maybe"),
            ("v7-profile-hidden", "Work = 2"),
            ("v7-default-profile", "a=b"),
            ("v7-profile-name", "Work = a=b"),
        ] {
            assert!(!c.set(key, value), "{key} = {value}");
        }
        let long = format!("{}=x", "n".repeat(NAME_BYTES_MAX + 1));
        assert!(!c.set("v7-profile-command", &long));
        // An empty field resets it; the last value wins.
        assert!(c.set("v7-profile-title", "Work = One"));
        assert!(c.set("v7-profile-title", "Work = Two"));
        assert!(c.set("v7-profile-title", "Work ="));
        let mut diagnostics = Vec::new();
        let profiles = Profiles::resolve(&c, &[], "cmd.exe", &mut diagnostics);
        assert_eq!(profiles.find("Work").unwrap().title, None);
        // A profile with neither a command nor a detected match is reported.
        assert!(c.set("v7-profile-title", "Ghost = Boo"));
        assert!(c.set("v7-default-profile", "Nobody"));
        let profiles = Profiles::resolve(&c, &[], "cmd.exe", &mut diagnostics);
        assert!(profiles.find("Ghost").is_none());
        assert_eq!(diagnostics.len(), 2, "{diagnostics:?}");
        assert_eq!(profiles.default, 0);
    }

    #[test]
    fn the_profile_count_is_bounded() {
        let mut c = config(&[]);
        for i in 0..PROFILES_MAX {
            assert!(c.set("v7-profile-command", &format!("p{i} = cmd.exe")));
        }
        assert!(!c.set("v7-profile-command", "one more = cmd.exe"));
        let mut diagnostics = Vec::new();
        let profiles = Profiles::resolve(&c, &detected(), "cmd.exe", &mut diagnostics);
        assert_eq!(profiles.list.len(), PROFILES_MAX);
        assert_eq!(diagnostics.len(), 2);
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
