//! Startup configuration; Ghostty names with Voyager7 display extensions.
use alloc::{format, string::String};
use core::fmt::Write;
use v7_text::bidi::BaseSetting;
pub struct Settings {
    pub implicit: bool,
    pub base: BaseSetting,
}
impl Settings {
    pub fn load(arguments: &[String]) -> Result<Self, ()> {
        let mut config = v7_core::config::Config::default();
        let explicit = arguments
            .iter()
            .position(|a| a == "--config")
            .and_then(|i| arguments.get(i + 1));
        if let Some(path) = explicit {
            let bytes = crate::platform::read_file(path).map_err(|_| ())?;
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
            } else if arg == "--bidi" || arg == "--bidi-base" {
                config.entry(
                    &format!("{}={}", arg.trim_start_matches('-'), args.next().ok_or(())?),
                    "",
                );
            } else if arg == "--config" {
                let _ = args.next();
            }
        }
        config.includes(crate::platform::read_file);
        config.classify(&["bidi", "bidi-base"]);
        let mut settings = Self {
            implicit: crate::render::IMPLICIT_BIDI,
            base: BaseSetting::Auto,
        };
        for (key, value) in &config.entries {
            if settings.set(key, value).is_err() {
                crate::platform::debug(&format!("Voyager7 config: {key}: invalid value\n"));
            }
        }
        for diagnostic in &config.diagnostics {
            crate::platform::debug(&format!("Voyager7 config: {diagnostic}\n"));
        }
        if let Some(i) = arguments.iter().position(|a| a == "+show-config") {
            let path = arguments.get(i + 1).ok_or(())?;
            let mut report = String::new();
            for (key, value) in &config.entries {
                writeln!(report, "{key} = {value}").map_err(|_| ())?;
            }
            for diagnostic in &config.diagnostics {
                writeln!(report, "# {diagnostic}").map_err(|_| ())?;
            }
            crate::platform::write_file(path, report.as_bytes()).map_err(|_| ())?;
        }
        if arguments.iter().any(|a| a == "--no-bidi") {
            settings.implicit = false;
        }
        Ok(settings)
    }
    fn set(&mut self, key: &str, value: &str) -> Result<(), ()> {
        match (key, value) {
            ("bidi", "implicit" | "") => self.implicit = crate::render::IMPLICIT_BIDI,
            ("bidi", "off") => self.implicit = false,
            ("bidi-base", "auto" | "") => self.base = BaseSetting::Auto,
            ("bidi-base", "ltr") => self.base = BaseSetting::Ltr,
            ("bidi-base", "rtl") => self.base = BaseSetting::Rtl,
            ("bidi" | "bidi-base", _) => return Err(()),
            _ => {}
        }
        Ok(())
    }
}
