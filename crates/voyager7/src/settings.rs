//! Startup configuration; Ghostty names with Voyager7 display extensions.
use alloc::{format, string::String};
#[path = "settings_values.rs"]
mod values;
pub use values::Settings;
impl Settings {
    pub fn load(arguments: &[String]) -> Result<Self, String> {
        let config = load_config(arguments, crate::platform::read_file)?;
        report(&config, arguments)?;
        let mut settings = Self::from_config(config)?;
        if arguments.iter().any(|a| a == "--no-bidi") {
            settings.implicit = false;
        }
        if !settings.diagnostics.is_empty() {
            crate::platform::debug(&settings.diagnostics);
        }
        Ok(settings)
    }
    /// Every profile, detected and configured (ADR 0013). Installed shells
    /// are detected on the first call; problems go to the debug output.
    pub fn profiles(&self) -> &v7_core::profiles::Profiles {
        self.profiles.get_or_init(|| {
            let config = &self.profile_config;
            let detected = crate::platform::profiles::detect(config.enabled && config.detect);
            let (profiles, problems) = self.resolve(&detected);
            for problem in problems {
                crate::platform::debug(&format!("Voyager7: {problem}\n"));
            }
            profiles
        })
    }
    /// The default profile without detection when the configuration alone
    /// names it: Command Prompt, `command`'s or a configured one.
    pub fn default_profile(&self) -> Option<v7_core::profiles::Profile> {
        if self.profiles.get().is_none() {
            let (quick, _) = self.resolve(&crate::platform::profiles::detect(false));
            let named = self.profile_config.default.as_deref();
            if named.is_none_or(|name| quick.find(name).is_some()) || !self.profile_config.enabled {
                return quick.default_profile().cloned();
            }
        }
        self.profiles().default_profile().cloned()
    }
    fn resolve(
        &self,
        detected: &[v7_core::profiles::Detected],
    ) -> (v7_core::profiles::Profiles, alloc::vec::Vec<String>) {
        let mut problems = alloc::vec::Vec::new();
        let profiles = v7_core::profiles::Profiles::resolve(
            &self.profile_config,
            detected,
            &crate::platform::shell(),
            &mut problems,
        );
        (profiles, problems)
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
        let bytes = read(path).map_err(|e| format!("config: {e}"))?;
        config.file(path, &bytes);
    } else {
        let root = crate::platform::fonts::environment("APPDATA");
        if !root.is_empty() {
            for name in ["config", "config.ghostty"] {
                let path = format!("{root}\\Voyager7\\{name}");
                match read(&path) {
                    Ok(bytes) => config.file(&path, &bytes),
                    Err(2 | 3) => {}
                    Err(_) => config.diagnostic(format!("{path}: cannot read config")),
                }
            }
        }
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
    let original = match crate::platform::read_file(&path) {
        Ok(b) => Some(b),
        Err(2 | 3) => None,
        Err(e) => return Err(format!("read config: {e}")),
    };
    let config = load_config(&args, crate::platform::read_file)?;
    let mut model = v7_core::settings_editor::Editor::new(
        &config,
        crate::cli::config::defaults_entries(),
        original,
    );
    for row in &mut model.rows {
        row.documentation = crate::cli::config::documentation(&row.key)?;
    }
    Ok((model, path))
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
    Settings::from_config(config).map(|_| ())
}
