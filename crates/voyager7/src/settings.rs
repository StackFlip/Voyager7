//! Startup configuration; Ghostty names with Voyager7 display extensions.
use alloc::{format, string::String};
#[path = "settings_values.rs"]
mod values;
pub use values::Settings;
impl Settings {
    pub fn load(arguments: &[String]) -> Result<Self, String> {
        let config = load_config(arguments, crate::platform::read_file)?;
        report(&config, arguments)?;
        // The theme first: the configuration's own keys win over it (ADR 0016).
        let themes_dir = crate::themes::folder(crate::themes::config_argument(arguments));
        let dark = crate::platform::theme::system_dark();
        let themes = crate::themes::Cache::new();
        let (theme, problems) = crate::themes::main(&config, &themes_dir, dark, &themes);
        let mut settings = Self::from_themed(theme.as_ref(), config)?;
        for problem in problems {
            settings.theme_problems.push_str(&problem);
            settings.theme_problems.push('\n');
        }
        settings.diagnostics.push_str(&settings.theme_problems);
        settings.themes_dir = themes_dir;
        settings.dark = dark;
        settings.themes = themes;
        settings.profiles_dir = profiles_dir(arguments);
        if arguments.iter().any(|a| a == "--no-bidi") {
            settings.implicit = false;
        }
        if !settings.diagnostics.is_empty() {
            crate::platform::debug(&settings.diagnostics);
        }
        // Voyager7's own windows follow `window-theme` from the first one on;
        // a reload restyles the open ones.
        crate::platform::theme::configure(settings.window_theme, settings.colors.background);
        Ok(settings)
    }
    /// A profile's colours (ADR 0016): the main configuration's, then the
    /// profile's theme, then its colour keys. None when it sets none. A default theme from a
    /// Windows Terminal fragment is that fragment's scheme even where a
    /// theme of the same name exists, as in Windows Terminal (ADR 0019):
    /// WSL's own fragment names its scheme "Ubuntu".
    pub fn profile_colors_of(
        &self,
        profile: &v7_core::profiles::Profile,
    ) -> Option<v7_core::colors::Colors> {
        let fragment = profile.default_theme.as_ref().is_some_and(|theme| {
            matches!(theme.origin, v7_core::profiles::ThemeOrigin::Fragment(_))
        });
        self.colors_of(&profile.appearance, fragment)
    }
    fn colors_of(
        &self,
        appearance: &[(String, String)],
        fragment_first: bool,
    ) -> Option<v7_core::colors::Colors> {
        if appearance.is_empty() {
            return None;
        }
        let theme = appearance
            .iter()
            .rev()
            .find(|(key, _)| key == v7_core::themes::KEY)
            .map(|(_, value)| value.as_str());
        let mut colors = if theme == Some("") {
            // An empty `theme =` drops the main configuration's theme.
            let mut colors = v7_core::colors::Colors::default();
            for (key, value) in &self.appearance {
                colors.set(key, value);
            }
            colors
        } else {
            self.colors.clone()
        };
        if let Some(Ok(Some(theme))) = theme.map(v7_core::themes::Theme::parse) {
            let name = theme.name(self.dark);
            let found = match self.fragment_scheme(name).filter(|_| fragment_first) {
                Some(scheme) => Ok(scheme),
                None => crate::themes::load(name, &self.themes_dir, &self.themes)
                    .or_else(|problems| self.fragment_scheme(name).ok_or(problems)),
            };
            match found {
                Ok(entries) => {
                    for (key, value) in &entries.entries {
                        if v7_core::colors::KEYS.contains(&key.as_str()) {
                            colors.set(key, value);
                        }
                    }
                }
                Err(problems) => {
                    for problem in problems {
                        crate::platform::debug(&format!("Voyager7: {problem}\n"));
                    }
                }
            }
        }
        for (key, value) in appearance {
            if key != v7_core::themes::KEY {
                colors.set(key, value);
            }
        }
        Some(colors)
    }
    /// A Windows Terminal fragment's colour scheme as a theme (ADR 0019):
    /// found after the themes folder and the built-in collection.
    fn fragment_scheme(&self, name: &str) -> Option<v7_core::config::Config> {
        let scheme = self.profiles().schemes.iter().find(|s| s.name == name)?;
        Some(v7_core::themes::entries(
            &format!("Windows Terminal scheme {name}"),
            &scheme.text,
        ))
    }
    /// Every profile, detected and configured (ADR 0013). Installed shells
    /// are detected, Windows Terminal's fragments and every profile file
    /// read on the first call; problems go to the debug output.
    pub fn profiles(&self) -> &v7_core::profiles::Profiles {
        self.profiles.get_or_init(|| {
            let config = &self.profile_config;
            let all = config.enabled && config.detect;
            let mut detected = crate::platform::profiles::detect(all);
            let mut fragments = v7_core::wt_fragments::Fragments::default();
            if all && config.fragments {
                fragments = crate::platform::profiles::fragments();
                let bundled = crate::themes::collection(&self.themes);
                v7_core::wt_fragments::apply(&fragments, &mut detected, |name| {
                    bundled.is_some_and(|c| c.find(name).is_some())
                });
                for problem in &fragments.problems {
                    crate::platform::debug(&format!("Voyager7: {problem}\n"));
                }
            }
            let mut files = alloc::vec::Vec::new();
            if config.enabled {
                for key in crate::platform::profiles::files(&self.profiles_dir) {
                    files.extend(self.profile_file(&key));
                }
            }
            let mut profiles = v7_core::profiles::Profiles::resolve(
                config,
                &detected,
                &files,
                &crate::platform::shell(),
            );
            profiles.default_themes(self.colors_configured, major_version);
            profiles.schemes = fragments.schemes;
            profiles.fragment_files = fragments.files;
            profiles
        })
    }
    /// The default profile, reading only its own file when the configuration
    /// and that file name it fully: Command Prompt, `command`'s, or a profile
    /// file with a `command`. A detected default needs detection.
    pub fn default_profile(&self) -> Option<v7_core::profiles::Profile> {
        let config = &self.profile_config;
        if self.profiles.get().is_none() {
            if let Some(quick) = self.quick_default.get() {
                return quick.clone();
            }
            let shell = crate::platform::profiles::detect(false);
            let fallback = config.command.as_deref().map_or_else(
                || shell.first().map_or("", |d| d.name.as_str()),
                v7_core::profiles::program_name,
            );
            let key = config
                .default
                .as_deref()
                .filter(|_| config.enabled)
                .unwrap_or(fallback);
            let file = self.profile_file(key).filter(|_| config.enabled);
            let complete = config.default.is_none()
                || file.as_ref().is_some_and(|f| f.command.is_some())
                || v7_core::profiles::same(key, fallback);
            if complete || !config.enabled {
                let files: alloc::vec::Vec<_> = file.into_iter().collect();
                let mut quick = v7_core::profiles::Profiles::resolve(
                    config,
                    &shell,
                    &files,
                    &crate::platform::shell(),
                );
                quick.default_themes(self.colors_configured, major_version);
                return self
                    .quick_default
                    .get_or_init(|| quick.default_profile().cloned())
                    .clone();
            }
        }
        self.profiles().default_profile().cloned()
    }
    /// Read `profiles\KEY.ghostty` with its includes; None when it does not
    /// exist. Problems go to the debug output.
    fn profile_file(&self, key: &str) -> Option<v7_core::profiles::ProfileFile> {
        if self.profiles_dir.is_empty() || !v7_core::profiles::file_name_valid(key) {
            return None;
        }
        let path = format!(
            "{}\\{key}{}",
            self.profiles_dir,
            v7_core::profiles::FILE_EXTENSION
        );
        let bytes = crate::platform::read_file(&path).ok()?;
        let mut config = v7_core::config::Config::default();
        config.home(&crate::platform::fonts::environment("USERPROFILE"));
        config.file(&path, &bytes);
        config.includes(crate::platform::read_file);
        let (file, problems) = v7_core::profiles::ProfileFile::parse(key, &config);
        for problem in problems {
            crate::platform::debug(&format!("Voyager7: {problem}\n"));
        }
        Some(file)
    }
}

/// The major version in a program's file version resource (ADR 0016).
fn major_version(path: &str) -> Option<u32> {
    crate::platform::file_version(path)
        .split('.')
        .next()?
        .parse()
        .ok()
}

/// Where profile files are: `profiles` beside the configuration file that
/// `--config` names, else in `%APPDATA%\Voyager7`.
fn profiles_dir(arguments: &[String]) -> String {
    let explicit = arguments
        .iter()
        .position(|a| a == "--config")
        .and_then(|i| arguments.get(i + 1));
    if let Some(path) = explicit {
        let folder = path
            .rfind(['\\', '/'])
            .map_or(".", |i| path.get(..i).unwrap_or("."));
        return format!("{folder}\\profiles");
    }
    let root = crate::platform::fonts::environment("APPDATA");
    if root.is_empty() {
        String::new()
    } else {
        format!("{root}\\Voyager7\\profiles")
    }
}

fn load_config(
    arguments: &[String],
    mut read: impl FnMut(&str) -> Result<alloc::vec::Vec<u8>, u32>,
) -> Result<v7_core::config::Config, String> {
    let mut config = v7_core::config::Config::default();
    config.home(&crate::platform::fonts::environment("USERPROFILE"));
    let explicit = arguments
        .iter()
        .position(|a| a == "--config")
        .map(|i| {
            arguments
                .get(i + 1)
                .ok_or_else(|| String::from("missing config argument"))
        })
        .transpose()?;
    if let Some(path) = explicit {
        // Unreadable is a diagnostic, never fatal, as for `config-file`.
        match read(path) {
            Ok(bytes) => config.file(path, &bytes),
            Err(_) => config.diagnostic(format!("{path}: cannot read config")),
        }
    } else {
        default_files(&mut config, &mut read);
    }
    let mut args = arguments.iter();
    while let Some(arg) = args.next() {
        if arg == "-e" {
            break;
        }
        // Launch options name the first Surface, not configuration. The CLI's
        // `--command=` is Ghostty's `command` as well (ADR 0013).
        if [
            "--working-directory=",
            "--title=",
            "--v7-profile=",
            v7_core::default_terminal::HANDOFF_PREFIX,
        ]
        .iter()
        .any(|prefix| arg.starts_with(prefix))
        {
            continue;
        }
        if let Some(entry) = arg.strip_prefix("--").filter(|a| a.contains('=')) {
            config.entry(entry, "");
        } else if arg == "--v7-bidi" || arg == "--v7-bidi-base" {
            config.entry(
                &format!(
                    "{}={}",
                    arg.trim_start_matches('-'),
                    args.next()
                        .ok_or_else(|| String::from("missing config argument"))?
                ),
                "",
            );
        } else if arg == "--config" {
            let _ = args.next();
        }
    }
    config.includes(read);
    if arguments.iter().any(|a| a == "--no-bidi") {
        config.entry("v7-bidi=off", "");
    }
    Ok(config)
}

/// `%APPDATA%\\Voyager7\\config`, then `config.ghostty`; with neither, write
/// the commented template as Ghostty does (it sets nothing, never overwrites).
fn default_files(
    config: &mut v7_core::config::Config,
    read: &mut impl FnMut(&str) -> Result<alloc::vec::Vec<u8>, u32>,
) {
    let root = crate::platform::fonts::environment("APPDATA");
    if root.is_empty() {
        return;
    }
    let mut found = false;
    for name in ["config", "config.ghostty"] {
        let path = format!("{root}\\Voyager7\\{name}");
        match read(&path) {
            Ok(bytes) => {
                config.file(&path, &bytes);
                found = true;
            }
            Err(2 | 3) => {}
            Err(_) => {
                config.diagnostic(format!("{path}: cannot read config"));
                found = true;
            }
        }
    }
    if !found {
        crate::platform::fonts::create_directory(&format!("{root}\\Voyager7"));
        let path = format!("{root}\\Voyager7\\config");
        let text = v7_core::config_template::text(&path, true);
        let _ = crate::platform::create_file(&path, text.as_bytes());
    }
}

fn report(config: &v7_core::config::Config, arguments: &[String]) -> Result<(), String> {
    use core::fmt::Write;
    if let Some(i) = arguments.iter().position(|a| a == "+show-config") {
        let path = arguments
            .get(i + 1)
            .ok_or_else(|| String::from("missing report path"))?;
        let mut text = String::new();
        for (key, value) in &config.entries {
            writeln!(text, "{key} = {value}").map_err(|_| String::from("report failed"))?;
        }
        for diagnostic in &config.diagnostics {
            writeln!(text, "# {diagnostic}").map_err(|_| String::from("report failed"))?;
        }
        crate::platform::write_file(path, text.as_bytes())
            .map_err(|_| String::from("report failed"))?;
    }
    Ok(())
}

/// Snapshot used by the native Settings editor; source paths come from the parser.
#[cfg(windows)]
pub fn editor() -> Result<(v7_core::settings_editor::Editor, String), String> {
    let args = crate::platform::arguments();
    let path = args
        .iter()
        .position(|a| a == "--config")
        .and_then(|i| args.get(i + 1))
        .cloned()
        .map_or_else(crate::cli::config::default_path, Ok)?;
    // Loading first may create the default file from the template; the
    // snapshot is taken after, so Apply never sees that as a conflict.
    let config = load_config(&args, crate::platform::read_file)?;
    let original = match crate::platform::read_file(&path) {
        Ok(b) => Some(b),
        Err(2 | 3) => None,
        Err(e) => return Err(format!("read config: {e}")),
    };
    let missing = original.is_none();
    let mut model = v7_core::settings_editor::Editor::new(
        &config,
        crate::cli::config::defaults_entries(),
        original,
    );
    if missing {
        model.template = Some(crate::cli::config::template(&path));
    }
    model.default_fonts = crate::fonts::default_families();
    for row in &mut model.rows {
        row.documentation = crate::cli::config::documentation(&row.key)?;
    }
    Ok((model, path))
}

/// The Settings window's Profiles category: every profile as a fresh load
/// resolves it, and the folder of profile files (ADR 0013).
#[cfg(windows)]
pub fn profile_snapshot() -> Result<(v7_core::profiles::Profiles, String), String> {
    let settings = Settings::load(&crate::platform::arguments())?;
    let profiles = settings.profiles().clone();
    Ok((profiles, settings.profiles_dir))
}

#[cfg(windows)]
pub fn open_file() -> Result<(), String> {
    let (_, path) = editor()?;
    crate::cli::config::edit_path_detached(&path)
}

#[cfg(windows)]
pub fn validate_editor(path: &str, text: &str) -> Result<(), String> {
    let config = load_config(&crate::platform::arguments(), |name| {
        if name == path {
            Ok(text.as_bytes().to_vec())
        } else {
            crate::platform::read_file(name)
        }
    })?;
    // The editor saves only a configuration without errors.
    let settings = Settings::from_config(config)?;
    if settings.errors.is_empty() {
        Ok(())
    } else {
        Err(settings.errors.trim_end().into())
    }
}
