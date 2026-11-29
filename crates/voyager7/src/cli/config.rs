use super::{flag, output, unsupported, value};
use crate::platform;
use alloc::{format, string::String, vec::Vec};
use core::fmt::Write;
use v7_core::config::Config;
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
    let editor = platform::fonts::environment("EDITOR");
    let launch = if wait {
        platform::cli::editor
    } else {
        platform::cli::editor_detached
    };
    launch(
        if editor.is_empty() {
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
    Ok(config)
}
fn validate(config: &mut Config) {
    let mut keys = Vec::from(v7_core::interaction::KEYS);
    keys.extend_from_slice(v7_core::config::EXTENSION_KEYS);
    keys.extend_from_slice(v7_core::colors::KEYS);
    keys.extend_from_slice(&v7_core::splits::KEYS);
    keys.extend_from_slice(&v7_core::command_finish::KEYS);
    keys.extend_from_slice(&[
        "shell-integration",
        "shell-integration-features",
        "tab-inherit-working-directory",
        "window-inherit-working-directory",
        "window-inherit-font-size",
        "keybind",
        "class",
        "quit-after-last-window-closed",
        "window-show-tab-bar",
        "app-notifications",
        "progress-style",
    ]);
    keys.extend_from_slice(v7_core::font_config::KEYS);
    keys.extend_from_slice(&["command", "initial-command"]);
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
            k if v7_core::interaction::KEYS.contains(&k) => interaction.set(k, &val),
            k if v7_core::notifications::KEYS.contains(&k) => notifications.set(k, &val),
            k if v7_core::splits::KEYS.contains(&k) => splits.set(k, &val),
            k if v7_core::command_finish::KEYS.contains(&k) => command_finish.set(k, &val),
            _ => true,
        };
        if !valid {
            config.diagnostic(format!("{key}: invalid value: {val}"));
        }
    }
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
    let mut colors = v7_core::colors::Colors::default();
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
    let mut report = String::new();
    for (key, val) in &entries {
        if changes && defaults_entries().contains(&(key.clone(), val.clone())) {
            continue;
        }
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
        if let Some(text) = extension(name) {
            return output(text);
        }
        let docs = unpack(include_bytes!("data/config-docs.z"))?;
        if let Some(text) = lookup(&docs, name) {
            return output(&format!("{text}\n"));
        }
    }
    if value(args, "option").is_some() {
        return Err(unsupported(name));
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
fn lookup<'a>(docs: &'a str, key: &str) -> Option<&'a str> {
    extension(key)
        .or_else(|| profile_extension(key))
        .or_else(|| {
            docs.split('\0')
                .filter_map(|d| d.split_once('\n'))
                .find(|(k, _)| *k == key)
                .map(|(_, text)| text)
        })
}
fn extension(key: &str) -> Option<&'static str> {
    match key {
        "v7-tab-animations" => Some(
            "Animate tab opening, scrolling and reordering (true by default). Windows reduced motion also disables these animations.\n",
        ),
        "v7-taskbar-progress" => Some(
            "Mirror program progress (OSC 9;4, or a [N%] title with v7-title-progress) on the taskbar button (true by default), as ConEmu and Windows Terminal do on Windows 7 and later. The button follows the active tab, else the most urgent background tab: an error, then one running, then one paused. Off when progress-style is false. Reload applies it. Empty resets to true.\n",
        ),
        "v7-taskbar-tabs" => Some(
            "Give each tab its own taskbar thumbnail (true by default), as ConEmu does on Windows 7 and later: hovering the Voyager7 taskbar button shows one thumbnail per tab, in tab order, titled like the tab. Clicking one switches to that tab, hovering one previews the window with that tab shown (Aero Peek), and its close button closes that tab. A background tab's thumbnail draws its cursor hollow, like an unfocused window. A window with one tab keeps the usual whole-window thumbnail; the per-tab thumbnails come with the second tab. Each thumbnail's progress follows its tab where the taskbar shows it; the window's button keeps the combined progress. Needs desktop composition: the Windows 7 Basic and Classic themes keep the single button. false keeps one thumbnail per window. Reload applies it. Empty resets to true.\n",
        ),
        "v7-title-progress" => Some(
            "Read ConEmu's title progress (true by default): a title that starts or ends with [N%] or {N%}, N a whole number from 0 to 100, set apart from the rest of the title by a space, shows as that percentage, like OSC 9;4;1;N. An OSC 9;4 report wins over the title; the progress ends when the title loses the marker. Off when progress-style is false. Reload applies it. Empty resets to true.\n",
        ),
        "v7-legacy-default-colors" => Some(
            "Voyager7 legacy PSReadLine compatibility: true (default) rewrites exactly ESC[37m immediately followed by ESC[40m to SGR 39;49, only for the active bundled ConPTY provider. false preserves all bytes. Empty resets to true.\n",
        ),
        "v7-win7-vt" => Some(
            "Interpret VT escape sequences from hooked Windows 7 console output (true by default). False is scraper-only: the hook never takes VT ownership, even for programs that enable VT, and native console cells are shown, escape characters included. Applies to new tabs. ConPTY and the Windows 10 scraper are unaffected.\n",
        ),
        "v7-nostalgia" => Some(
            "Nostalgia mode (false by default): draw the terminal with a real bitmap font, like the classic Windows console. Every font pixel becomes a square block of whole device pixels: cells are 8x12 times a whole number chosen from font-size and the display DPI (12 pt at 100% DPI is 8x12, at 150-200% it is 16x24; font-size steps it). Characters the bitmap font lacks use the normal fonts, drawn on the same pixel grid (Arabic keeps full resolution from 2x); colour emoji are unchanged; bold and italic draw the same glyphs. v7-nostalgia-font picks the bitmap font. Window chrome is unchanged. Reload applies it. Empty resets to false.\n",
        ),
        "v7-nostalgia-font" => Some(
            "The bitmap font for v7-nostalgia: anakron (default) is ANAKRON 8x12 (SIL Open Font License 1.1), read from fonts\\anakron-8x12.v7bf.z beside voyager7.exe when nostalgia turns on; it ships with the ZIP and as the Setup component \"Nostalgia pixel font (ANAKRON)\" (checked by default), and its licence is fonts\\ANAKRON-OFL.txt. terminal is the Windows \"Terminal\" raster font that conhost uses (8x12, the system OEM code page), read from Windows at start-up. If the chosen font is unavailable (the ANAKRON file missing, as with the standalone executable, which ships without it, or corrupt; or no exact Terminal 8x12 raster strike), Voyager7 uses the other one and says so once in the debug log and the inspector; with neither, nostalgia stays off. Empty resets to anakron.\n",
        ),
        "v7-conpty" => Some(
            "Voyager7 backend: scraper forces the hidden-console agent. auto uses it when the system ConPTY API is absent. ConPTY auto (default) or bundled tries conpty.dll and OpenConsole.exe next to the executable on build 17763+; any startup failure falls back to system. system uses kernel32 only. Flags are zero.\n",
        ),
        "v7-bidi" => Some(
            "Voyager7 bidirectional text: implicit (default) applies UAX #9; off preserves logical order.\n",
        ),
        "v7-bidi-base" => Some(
            "Voyager7 paragraph base direction: auto (default), ltr or rtl. Used when v7-bidi=implicit.\n",
        ),
        _ => None,
    }
}

/// Shell profiles (ADR 0013).
fn profile_extension(key: &str) -> Option<&'static str> {
    Some(match key {
        "v7-profiles" => {
            "Shell profiles (true by default on Windows, false on Linux and macOS): a \u{25be} button beside + lists the installed shells and the profiles in the profiles folder beside the configuration file (one Ghostty-syntax file per profile, NAME.ghostty, loaded after this configuration for that profile's terminals), Ctrl+Shift+1 to 9 open them, and the Command Palette and the right-click menu offer them. false runs command (or the platform shell) in every new terminal, as Ghostty does. Empty resets to the platform default.\n"
        }
        "v7-profile-detect" => {
            "Add the shells installed on this computer to the profiles (true by default): Command Prompt, Windows PowerShell, PowerShell 7 (every install kind), Git Bash, Nushell, MSYS2, Cygwin and WSL distributions. Only files and the registry are read; nothing is started. A profile file with the same name overrides or hides one. false keeps Command Prompt and your profile files. Reload re-detects.\n"
        }
        "v7-default-profile" => {
            "The profile that +, new_tab, new_window, new_split and Voyager7's first window start, by name (case does not matter). Unset: command's profile when command is set, else Command Prompt.\n"
        }
        "v7-profile-order" => {
            "Profile names to list first, in this order (repeat the key; empty clears the list). The others follow: command's, the installed shells, then profile files by name. Ctrl+Shift+N counts in this order.\n"
        }
        "v7-profile-name" => {
            "In a profile file: the name shown in menus and tabs. Unset: the file name.\n"
        }
        "v7-profile-icon" => {
            "In a profile file: the icon, an .ico, or an .exe or .dll with an optional ,INDEX. Unset: the installed shell's icon, else its program's.\n"
        }
        "v7-profile-tab-color" => "In a profile file: the tab colour (#RRGGBB or an X11 name).\n",
        "v7-profile-elevate" => {
            "In a profile file: true runs the profile as Administrator. It opens in an Administrator Voyager7 window after the Windows UAC prompt, or in place when Voyager7 already runs as Administrator.\n"
        }
        "v7-profile-hidden" => {
            "In a profile file: true keeps the profile out of the menus and Ctrl+Shift+N numbering. Installed shells are hidden this way; they cannot be deleted.\n"
        }
        _ => return None,
    })
}

pub fn documentation(key: &str) -> Result<String, String> {
    let docs = unpack(include_bytes!("data/config-docs.z"))?;
    Ok(lookup(&docs, key).unwrap_or("").into())
}
