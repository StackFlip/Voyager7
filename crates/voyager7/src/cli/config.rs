use super::config_docs::{extension, lookup, profile_extension, theme, windows_note};
use super::{flag, output, unsupported, value};
use crate::platform;
use alloc::{format, string::String, vec::Vec};
use core::fmt::Write;
use v7_core::config::Config;
use v7_core::quick_terminal;
const DOCS_LIMIT: usize = 256 * 1024;
pub fn run(action: &str, args: &[String]) -> Result<(), String> {
    match action {
        "explain-config" => explain(args),
        "edit-config" => edit(),
        "validate-config" => {
            let config = load(args, false)?;
            diagnostics(&config)?;
            let profiles = validate_profiles(args)?;
            if config.diagnostics.is_empty() && profiles {
                Ok(())
            } else {
                Err("configuration validation failed".into())
            }
        }
        _ => show(args),
    }
}
pub fn default_path() -> Result<String, String> {
    let root = platform::fonts::environment("APPDATA");
    if root.is_empty() {
        return Err("APPDATA is unset".into());
    }
    Ok(format!("{root}\\Voyager7\\config"))
}
/// The file this process loaded: `--config <file>` when given, else the default.
pub fn active_path() -> Result<String, String> {
    let args = crate::platform::arguments();
    match args.iter().position(|a| a == "--config") {
        Some(i) => {
            let path = args.get(i + 1).ok_or("missing config argument")?;
            Ok(if path.contains(['\\', '/']) {
                path.clone()
            } else {
                format!(".\\{path}")
            })
        }
        None => default_path(),
    }
}
pub fn edit() -> Result<(), String> {
    edit_path(&default_path()?)
}
pub fn edit_path(path: &str) -> Result<(), String> {
    edit_path_with(path, true)
}
pub fn edit_detached() -> Result<(), String> {
    edit_path_with(&active_path()?, false)
}
pub fn edit_path_detached(path: &str) -> Result<(), String> {
    edit_path_with(path, false)
}
fn edit_path_with(path: &str, wait: bool) -> Result<(), String> {
    let directory = path
        .rsplit_once(['\\', '/'])
        .ok_or("invalid config path")?
        .0;
    platform::fonts::create_directory(directory);
    match platform::read_file(path) {
        Ok(_) => {}
        Err(2 | 3) => {
            // Ghostty's template, never over a file that appeared meanwhile.
            match platform::create_file(path, template(path).as_bytes()) {
                Ok(()) | Err(80) => {}
                Err(e) => return Err(format!("create config: {e}")),
            }
        }
        Err(e) => return Err(format!("read config: {e}")),
    }
    // Ghostty prefers VISUAL over EDITOR.
    let mut editor = platform::fonts::environment("VISUAL");
    if editor.trim().is_empty() {
        editor = platform::fonts::environment("EDITOR");
    }
    let launch = if wait {
        platform::cli::editor
    } else {
        platform::cli::editor_detached
    };
    launch(
        if editor.trim().is_empty() {
            "notepad.exe"
        } else {
            &editor
        },
        path,
    )
    .map_err(|e| format!("editor: Windows error {e}"))
}
/// The commented template for a new configuration file at `path`.
pub fn template(path: &str) -> String {
    v7_core::config_template::text(path, true)
}
pub fn load(args: &[String], defaults: bool) -> Result<Config, String> {
    load_using(args, defaults, platform::read_file)
}
pub fn load_using(
    args: &[String],
    defaults: bool,
    mut read: impl FnMut(&str) -> Result<Vec<u8>, u32>,
) -> Result<Config, String> {
    let mut config = Config::default();
    config.home(&platform::fonts::environment("USERPROFILE"));
    if defaults {
        return Ok(config);
    }
    if let Some(path) = value(args, "config-file").or_else(|| {
        args.iter()
            .position(|a| a == "--config")
            .and_then(|i| args.get(i + 1))
            .map(String::as_str)
    }) {
        let bytes = read(path).map_err(|e| format!("{path}: cannot read config ({e})"))?;
        config.file(path, &bytes);
    } else {
        let path = default_path()?;
        for path in [path.clone(), format!("{path}.ghostty")] {
            match read(&path) {
                Ok(bytes) => config.file(&path, &bytes),
                Err(2 | 3) => {}
                Err(e) => config.diagnostic(format!("{path}: cannot read config ({e})")),
            }
        }
    }
    for arg in args {
        if let Some(entry) = arg.strip_prefix("--")
            && let Some((key, _)) = entry.split_once('=')
            && (v7_core::config::GHOSTTY_KEYS.contains(&key)
                || v7_core::config::EXTENSION_KEYS.contains(&key))
            && key != "config-file"
        {
            config.entry(entry, "");
        }
    }
    for (index, arg) in args.iter().enumerate() {
        if ["--v7-bidi", "--v7-bidi-base"].contains(&arg.as_str())
            && let Some(value) = args.get(index + 1)
        {
            config.entry(&format!("{}={value}", arg.trim_start_matches("--")), "");
        }
    }
    config.includes(&mut read);
    if args.iter().any(|a| a == "--no-bidi") {
        config.entry("v7-bidi=off", "");
    }
    validate(&mut config);
    // Ghostty reports a theme it cannot load (ADR 0016).
    let (_, problems) = main_theme(args, &config);
    for problem in problems {
        config.diagnostic(problem);
    }
    Ok(config)
}
/// Ghostty's defaults with the main configuration's theme (ADR 0016).
fn theme_colors(args: &[String], config: &Config) -> v7_core::colors::Colors {
    let mut colors = v7_core::colors::Colors::default();
    if let (Some(theme), _) = main_theme(args, config) {
        for (key, val) in &theme.entries {
            if v7_core::colors::KEYS.contains(&key.as_str()) {
                colors.set(key, val);
            }
        }
    }
    colors
}
/// The main configuration's theme for Windows' app mode now, and why it
/// cannot be loaded.
fn main_theme(args: &[String], config: &Config) -> (Option<Config>, Vec<String>) {
    let explicit = value(args, "config-file").or_else(|| crate::themes::config_argument(args));
    let folder = crate::themes::folder(explicit);
    let cache = crate::themes::Cache::new();
    crate::themes::main(config, &folder, platform::theme::system_dark(), &cache)
}
fn validate(config: &mut Config) {
    let keys = v7_core::config::implemented_keys();
    config.classify(&keys);
    let mut bindings = v7_core::bindings::Bindings::default();
    let mut font = v7_core::font_config::FontConfig::default();
    let mut interaction = v7_core::interaction::Interaction::default();
    let mut colors = v7_core::colors::Colors::default();
    let mut integration = v7_core::shell_integration::Integration::default();
    let mut notifications = v7_core::notifications::Notifications::default();
    let mut splits = v7_core::splits::Splits::default();
    let mut command_finish = v7_core::command_finish::CommandFinish::default();
    for (key, val) in config.entries.clone() {
        let valid = match key.as_str() {
            "shell-integration" | "shell-integration-features" => integration.set(&key, &val),
            "tab-inherit-working-directory"
            | "window-inherit-working-directory"
            | "window-inherit-font-size"
            | "quit-after-last-window-closed" => ["", "true", "false"].contains(&val.as_str()),
            "keybind" => bindings.set(&val),
            "class" => val.len() <= 96 && !val.contains('\0'),
            "window-show-tab-bar" => ["", "auto", "always", "never"].contains(&val.as_str()),
            v7_core::window_theme::KEY => v7_core::window_theme::WindowTheme::parse(&val).is_some(),
            "image-storage-limit" => val.is_empty() || val.parse::<u32>().is_ok(),
            v7_core::scrollbar::KEY => v7_core::scrollbar::Mode::parse(&val).is_some(),
            k if v7_core::font_config::KEYS.contains(&k)
                || v7_core::font_config::NOSTALGIA_KEYS.contains(&k) =>
            {
                font.set(k, &val)
            }
            "v7-bidi" => ["", "implicit", "off"].contains(&val.as_str()),
            "v7-tab-animations" | "v7-legacy-default-colors" | "v7-win7-vt" => {
                ["", "true", "false"].contains(&val.as_str())
            }
            "v7-conpty" => ["", "auto", "bundled", "system", "scraper"].contains(&val.as_str()),
            v7_core::taskbar_tabs::KEY => v7_core::taskbar_tabs::parse(&val).is_some(),
            "v7-bidi-base" => ["", "auto", "ltr", "rtl"].contains(&val.as_str()),
            k if v7_core::profiles::KEYS.contains(&k) => {
                v7_core::profiles::ProfileConfig::default().set(k, &val)
            }
            k if v7_core::colors::KEYS.contains(&k) => colors.set(k, &val),
            v7_core::themes::KEY => v7_core::themes::Theme::parse(&val).is_ok(),
            k if v7_core::interaction::KEYS.contains(&k) => interaction.set(k, &val),
            k if v7_core::notifications::KEYS.contains(&k) => notifications.set(k, &val),
            k if v7_core::splits::KEYS.contains(&k) => splits.set(k, &val),
            k if v7_core::command_finish::KEYS.contains(&k) => command_finish.set(k, &val),
            k if v7_core::scrollback::KEYS.contains(&k) || surface_key(k) => {
                v7_core::settings_editor::valid(k, &val)
            }
            k if v7_core::window_config::KEYS.contains(&k) => {
                v7_core::window_config::WindowConfig::default().set(k, &val)
            }
            k if quick_terminal::KEYS.contains(&k) => quick_terminal::valid(k, &val),
            _ => true,
        };
        if !valid {
            config.diagnostic(format!("{key}: invalid value: {val}"));
        }
    }
}
/// The cursor keys and `env`, which a profile can set too.
fn surface_key(key: &str) -> bool {
    v7_core::cursor_config::KEYS.contains(&key)
        || key == v7_core::env::KEY
        || v7_core::terminal_options::KEYS.contains(&key)
}
/// The profile files' folder: `profiles` beside the configuration file.
fn profiles_folder(args: &[String]) -> Result<String, String> {
    let path = value(args, "config-file")
        .or_else(|| {
            args.iter()
                .position(|a| a == "--config")
                .and_then(|i| args.get(i + 1))
                .map(String::as_str)
        })
        .map_or_else(default_path, |p| Ok(String::from(p)))?;
    let folder = path
        .rfind(['\\', '/'])
        .map_or(".", |i| path.get(..i).unwrap_or("."));
    Ok(format!("{folder}\\profiles"))
}
/// Profile `name`'s file and its includes, parsed (ADR 0013).
fn profile_file(
    args: &[String],
    name: &str,
) -> Result<(v7_core::profiles::ProfileFile, Config), String> {
    if !v7_core::profiles::file_name_valid(name) {
        return Err(format!("v7-profile: not a profile name: {name}"));
    }
    let path = format!(
        "{}\\{name}{}",
        profiles_folder(args)?,
        v7_core::profiles::FILE_EXTENSION
    );
    let bytes = platform::read_file(&path).map_err(|e| format!("{path}: cannot read ({e})"))?;
    let mut config = Config::default();
    config.home(&platform::fonts::environment("USERPROFILE"));
    config.file(&path, &bytes);
    config.includes(platform::read_file);
    let (file, _) = v7_core::profiles::ProfileFile::parse(name, &config);
    Ok((file, config))
}
/// `+validate-config`: the profile `--v7-profile` names, else every profile
/// file. False when any has a problem.
fn validate_profiles(args: &[String]) -> Result<bool, String> {
    let names = match value(args, "v7-profile") {
        Some(name) => alloc::vec![String::from(name)],
        None => platform::profiles::files(&profiles_folder(args)?),
    };
    let mut valid = true;
    for name in names {
        let (_, config) = profile_file(args, &name)?;
        let (_, problems) = v7_core::profiles::ProfileFile::parse(&name, &config);
        for problem in &problems {
            platform::cli::output(&format!("config error: {problem}\n"), true)
                .map_err(|e| format!("stderr: {e}"))?;
        }
        valid &= problems.is_empty();
    }
    Ok(valid)
}
fn diagnostics(config: &Config) -> Result<(), String> {
    for diagnostic in &config.diagnostics {
        platform::cli::output(&format!("config error: {diagnostic}\n"), true)
            .map_err(|e| format!("stderr: {e}"))?;
    }
    Ok(())
}
fn show(args: &[String]) -> Result<(), String> {
    let defaults = flag(args, "default", false)?;
    let changes = flag(args, "changes-only", true)? && !defaults;
    let docs = flag(args, "docs", false)?;
    let config = load(args, defaults)?;
    diagnostics(&config)?;
    let mut entries = defaults_entries();
    entries.retain(|(k, _)| !v7_core::colors::KEYS.contains(&k.as_str()));
    let mut colors = theme_colors(args, &config);
    for (key, val) in &config.entries {
        if v7_core::colors::KEYS.contains(&key.as_str()) {
            colors.set(key, val);
            continue;
        }
        if let Some((_, current)) = entries.iter_mut().find(|(k, _)| k == key) {
            *current = if val.is_empty() {
                defaults_entries()
                    .into_iter()
                    .find(|(k, _)| k == key)
                    .map_or_else(String::new, |(_, v)| v)
            } else {
                val.clone()
            };
        } else {
            entries.push((key.clone(), val.clone()));
        }
    }
    entries.extend(colors.entries());
    // `--v7-profile=NAME`: that profile's keys over the main configuration.
    if let Some(name) = value(args, "v7-profile") {
        let (_, profile) = profile_file(args, name)?;
        for (key, val) in profile.entries {
            if let Some((_, current)) = entries.iter_mut().find(|(k, _)| *k == key) {
                *current = val;
            } else {
                entries.push((key, val));
            }
        }
    }
    let documentation = if docs {
        Some(unpack(include_bytes!("data/config-docs.z"))?)
    } else {
        None
    };
    if changes {
        entries = v7_core::settings_editor::changed_entries(entries);
    }
    let mut report = String::new();
    for (key, val) in &entries {
        if let Some(data) = &documentation
            && let Some(text) = lookup(data, key)
        {
            for line in text.lines() {
                writeln!(report, "# {line}").map_err(|_| "format config")?;
            }
        }
        writeln!(report, "{key} = {val}").map_err(|_| "format config")?;
    }
    if let Some((_, path)) = args.iter().enumerate().find(|(i, a)| {
        !a.starts_with(['+', '-'])
            && i.checked_sub(1)
                .and_then(|i| args.get(i))
                .is_none_or(|p| p != "--config")
    }) {
        for diagnostic in &config.diagnostics {
            writeln!(report, "# {diagnostic}").map_err(|_| "format diagnostic")?;
        }
        platform::write_file(path, report.as_bytes()).map_err(|e| format!("report: {e}"))
    } else {
        output(&report)
    }
}
pub fn defaults_entries() -> Vec<(String, String)> {
    v7_core::settings_editor::defaults_entries()
}

fn explain(args: &[String]) -> Result<(), String> {
    let name = value(args, "option")
        .or_else(|| value(args, "keybind"))
        .or_else(|| {
            args.iter()
                .find(|a| !a.starts_with(['+', '-']))
                .map(String::as_str)
        })
        .ok_or("Usage: voyager7 +explain-config <option>")?;
    if value(args, "keybind").is_none() {
        if let Some(text) = extension(name)
            .or_else(|| profile_extension(name))
            .or_else(|| theme(name))
        {
            return output(text);
        }
        let docs = unpack(include_bytes!("data/config-docs.z"))?;
        if let Some(text) = lookup(&docs, name) {
            return output(&format!("{text}\n{}", windows_note(name).unwrap_or("")));
        }
    }
    if value(args, "option").is_some() {
        return Err(unsupported(name));
    }
    if let Some(text) = v7_core::action_list::documentation(name) {
        return output(&format!("{text}\n"));
    }
    let docs = unpack(include_bytes!("data/keybind-docs.z"))?;
    if let Some(text) = lookup(&docs, name) {
        return output(&format!("{text}\n"));
    }
    Err(unsupported(name))
}
pub(super) fn unpack(bytes: &[u8]) -> Result<String, String> {
    let data = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(bytes, DOCS_LIMIT)
        .map_err(|_| String::from("invalid compressed documentation"))?;
    String::from_utf8(data).map_err(|_| "invalid documentation UTF-8".into())
}
pub fn documentation(key: &str) -> Result<String, String> {
    let docs = unpack(include_bytes!("data/config-docs.z"))?;
    Ok(super::config_docs::documentation(&docs, key))
}
