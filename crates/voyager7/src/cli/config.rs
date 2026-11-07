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
            if config.diagnostics.is_empty() {
                Ok(())
            } else {
                Err("configuration validation failed".into())
            }
        }
        _ => show(args),
    }
}
fn default_path() -> Result<String, String> {
    let root = platform::fonts::environment("APPDATA");
    if root.is_empty() {
        return Err("APPDATA is unset".into());
    }
    Ok(format!("{root}\\Voyager7\\config"))
}
pub fn edit() -> Result<(), String> {
    let path = default_path()?;
    let directory = path.rsplit_once('\\').ok_or("invalid config path")?.0;
    platform::fonts::create_directory(directory);
    match platform::read_file(&path) {
        Ok(_) => {}
        Err(2 | 3) => {
            platform::write_file(&path, b"").map_err(|e| format!("create config: {e}"))?;
        }
        Err(e) => return Err(format!("read config: {e}")),
    }
    let editor = platform::fonts::environment("EDITOR");
    platform::cli::editor(
        if editor.is_empty() {
            "notepad.exe"
        } else {
            &editor
        },
        &path,
    )
    .map_err(|e| format!("editor: Windows error {e}"))
}
pub fn load(args: &[String], defaults: bool) -> Result<Config, String> {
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
        let bytes =
            platform::read_file(path).map_err(|e| format!("{path}: cannot read config ({e})"))?;
        config.file(path, &bytes);
    } else {
        let path = default_path()?;
        for path in [path.clone(), format!("{path}.ghostty")] {
            match platform::read_file(&path) {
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
    config.includes(platform::read_file);
    let mut keys = Vec::from(v7_core::interaction::KEYS);
    keys.extend_from_slice(v7_core::config::EXTENSION_KEYS);
    keys.extend_from_slice(v7_core::colors::KEYS);
    keys.push("keybind");
    keys.extend_from_slice(v7_core::font_config::KEYS);
    config.classify(&keys);
    let mut bindings = v7_core::bindings::Bindings::default();
    let mut font = v7_core::font_config::FontConfig::default();
    let mut interaction = v7_core::interaction::Interaction::default();
    let mut colors = v7_core::colors::Colors::default();
    for (key, val) in config.entries.clone() {
        let valid = match key.as_str() {
            "keybind" => bindings.set(&val),
            k if v7_core::font_config::KEYS.contains(&k) => font.set(k, &val),
            "v7-bidi" => ["", "implicit", "off"].contains(&val.as_str()),
            "v7-legacy-default-colors" => ["", "true", "false"].contains(&val.as_str()),
            "v7-conpty" => ["", "auto", "bundled", "system"].contains(&val.as_str()),
            "v7-bidi-base" => ["", "auto", "ltr", "rtl"].contains(&val.as_str()),
            k if v7_core::colors::KEYS.contains(&k) => colors.set(k, &val),
            k if v7_core::interaction::KEYS.contains(&k) => interaction.set(k, &val),
            _ => true,
        };
        if !valid {
            config.diagnostic(format!("{key}: invalid value: {val}"));
        }
    }
    Ok(config)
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
fn defaults_entries() -> Vec<(String, String)> {
    // Only settings Voyager7 implements are effective defaults (ADR 0010).
    let interaction = v7_core::interaction::Interaction::default();
    let text = format!(
        "v7-bidi=implicit\nv7-bidi-base=auto\nv7-conpty=auto\nv7-legacy-default-colors=true\nselection-clear-on-typing={}\nselection-clear-on-copy={}\nselection-word-chars=\"\\t '\\\"│`|:;,()[]{{}}<>$\"\nmouse-reporting={}\nmouse-shift-capture={}\nmouse-scroll-multiplier=discrete:{},precision:{}\ncopy-on-select=none\nclipboard-trim-trailing-spaces={}\nclipboard-paste-protection={}\nclipboard-paste-bracketed-safe={}\nright-click-action={}\nclipboard-read={}\nclipboard-write={}\nclipboard-write-limit-bytes={}\n",
        interaction.clear_typing,
        interaction.clear_copy,
        interaction.reporting,
        interaction.shift_capture,
        interaction.discrete,
        interaction.precision,
        interaction.trim,
        interaction.paste_protection,
        interaction.bracketed_safe,
        interaction.right_click,
        interaction.clipboard_read,
        interaction.clipboard_write,
        interaction.clipboard_limit
    );
    let mut entries: Vec<_> = text
        .lines()
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.into(), v.into()))
        .collect();
    entries.extend(v7_core::colors::Colors::default().entries());
    entries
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
    extension(key).or_else(|| {
        docs.split('\0')
            .filter_map(|d| d.split_once('\n'))
            .find(|(k, _)| *k == key)
            .map(|(_, text)| text)
    })
}
fn extension(key: &str) -> Option<&'static str> {
    match key {
        "v7-legacy-default-colors" => Some(
            "Voyager7 legacy PSReadLine compatibility: true (default) rewrites exactly ESC[37m immediately followed by ESC[40m to SGR 39;49, only for the active bundled ConPTY provider. false preserves all bytes. Empty resets to true.\n",
        ),
        "v7-conpty" => Some(
            "Voyager7 ConPTY: auto (default) or bundled tries conpty.dll and OpenConsole.exe next to the executable on build 17763+; any startup failure falls back to system. system uses kernel32 only. Flags are zero.\n",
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
