//! Startup configuration; Ghostty names with Voyager7 display extensions.
use alloc::{format, string::String};
#[path = "settings_values.rs"]
mod values;
pub use values::Settings;
impl Settings {
    pub fn load(arguments: &[String]) -> Result<Self, String> {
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
            let bytes = crate::platform::read_file(path).map_err(|e| format!("config: {e}"))?;
            config.file(path, &bytes);
        } else {
            let root = crate::platform::fonts::environment("APPDATA");
            if !root.is_empty() {
                for name in ["config", "config.ghostty"] {
                    let path = format!("{root}\\Voyager7\\{name}");
                    match crate::platform::read_file(&path) {
                        Ok(bytes) => config.file(&path, &bytes),
                        Err(2 | 3) => {}
                        Err(_) => config.diagnostic(format!("{path}: cannot read config")),
                    }
                }
            }
        }
        let mut args = arguments.iter();
        while let Some(arg) = args.next() {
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
        config.includes(crate::platform::read_file);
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
