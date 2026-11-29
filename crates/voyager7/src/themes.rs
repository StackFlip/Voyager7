//! Ghostty's `theme` where files are read (ADR 0016): the themes folder,
//! loading a theme and the main configuration's theme.
use crate::platform;
use alloc::{format, string::String, vec::Vec};
use core::cell::OnceCell;
use v7_core::config::Config;
use v7_core::themes::{Collection, Found, Lookup, Theme};

/// The built-in collection, unpacked on first use.
pub type Cache = OnceCell<Option<Collection>>;

/// Ghostty's user themes folder on Windows: `themes` beside the file
/// `--config` names, else `%APPDATA%\Voyager7\themes`.
#[must_use]
pub fn folder(config: Option<&str>) -> String {
    if let Some(path) = config {
        let folder = path
            .rfind(['\\', '/'])
            .map_or(".", |i| path.get(..i).unwrap_or("."));
        return format!("{folder}\\themes");
    }
    let root = platform::fonts::environment("APPDATA");
    if root.is_empty() {
        String::new()
    } else {
        format!("{root}\\Voyager7\\themes")
    }
}

/// The file `--config` names in `arguments`, if any.
#[must_use]
pub fn config_argument(arguments: &[String]) -> Option<&str> {
    arguments
        .iter()
        .position(|a| a == "--config")
        .and_then(|i| arguments.get(i + 1))
        .map(String::as_str)
}

/// The built-in collection.
#[must_use]
pub fn collection(cache: &Cache) -> Option<&Collection> {
    cache.get_or_init(|| Collection::bundled().ok()).as_ref()
}

/// Theme `name`'s entries, or Ghostty's diagnostics.
/// # Errors
/// Where the theme was looked for, or why it could not be read.
pub fn load(name: &str, folder: &str, cache: &Cache) -> Result<Config, Vec<String>> {
    let home = platform::fonts::environment("USERPROFILE");
    let bundled = collection(cache);
    let mut lookup = Lookup {
        folder,
        home: &home,
        read: platform::read_file,
        collection: bundled,
    };
    match v7_core::themes::locate(name, &mut lookup)? {
        Found::File { path, text } => Ok(v7_core::themes::entries(&path, &text)),
        Found::Bundled(index) => {
            let bundled = bundled.ok_or_else(Vec::new)?;
            let name = bundled.names().get(index).map_or(name, String::as_str);
            Ok(v7_core::themes::entries(
                &format!("built-in theme {name}"),
                &bundled.text(index),
            ))
        }
    }
}

/// The last `theme` value in `config`: None when unset, empty or invalid
/// (an invalid value is reported where the entry is applied).
#[must_use]
pub fn configured(entries: &[(String, String)]) -> Option<Theme> {
    let value = entries
        .iter()
        .rev()
        .find(|(key, _)| key == v7_core::themes::KEY)?;
    Theme::parse(&value.1).ok().flatten()
}

/// The main configuration's theme for this app mode: its entries, and
/// Ghostty's diagnostics when it cannot be loaded.
#[must_use]
pub fn main(
    config: &Config,
    folder: &str,
    dark: bool,
    cache: &Cache,
) -> (Option<Config>, Vec<String>) {
    let Some(theme) = configured(&config.entries) else {
        return (None, Vec::new());
    };
    match load(theme.name(dark), folder, cache) {
        Ok(entries) => {
            let problems = entries.diagnostics.clone();
            (Some(entries), problems)
        }
        Err(problems) => (None, problems),
    }
}
