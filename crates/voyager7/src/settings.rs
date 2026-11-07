//! Startup configuration; Ghostty names with Voyager7 display extensions.
use alloc::{format, string::String};
use core::fmt::Write;
use v7_text::bidi::BaseSetting;
pub struct Settings {
    pub colors: v7_core::colors::Colors,
    pub interaction: v7_core::interaction::Interaction,
    pub implicit: bool,
    pub legacy_default_colors: bool,
    pub conpty: &'static str,
    pub base: BaseSetting,
}
impl Settings {
    pub fn load(arguments: &[String]) -> Result<Self, ()> {
        let mut config = v7_core::config::Config::default();
        config.home(&crate::platform::fonts::environment("USERPROFILE"));
        let explicit = arguments
            .iter()
            .position(|a| a == "--config")
            .map(|i| arguments.get(i + 1).ok_or(()))
            .transpose()?;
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
            } else if arg == "--v7-bidi" || arg == "--v7-bidi-base" {
                config.entry(
                    &format!("{}={}", arg.trim_start_matches('-'), args.next().ok_or(())?),
                    "",
                );
            } else if arg == "--config" {
                let _ = args.next();
            }
        }
        config.includes(crate::platform::read_file);
        let mut implemented = alloc::vec::Vec::from(v7_core::config::EXTENSION_KEYS);
        implemented.extend_from_slice(v7_core::interaction::KEYS);
        implemented.extend_from_slice(v7_core::colors::KEYS);
        config.classify(&implemented);
        if config
            .entries
            .iter()
            .any(|(k, v)| k == "right-click-action" && v == "context-menu")
        {
            config.diagnostic(String::from(
                "right-click-action=context-menu: not supported yet",
            ));
        }
        let mut settings = Self::defaults();
        for (key, value) in &config.entries {
            if settings.set(key, value).is_err() {
                crate::platform::debug(&format!("Voyager7 config: {key}: invalid value\n"));
            }
        }
        for diagnostic in &config.diagnostics {
            crate::platform::debug(&format!("Voyager7 config: {diagnostic}\n"));
        }
        report(&config, arguments)?;
        if arguments.iter().any(|a| a == "--no-bidi") {
            settings.implicit = false;
        }
        Ok(settings)
    }
    fn defaults() -> Self {
        Self {
            colors: v7_core::colors::Colors::default(),
            interaction: v7_core::interaction::Interaction::default(),
            implicit: crate::render::IMPLICIT_BIDI,
            base: BaseSetting::Auto,
            conpty: "auto",
            legacy_default_colors: true,
        }
    }
    fn set(&mut self, key: &str, value: &str) -> Result<(), ()> {
        if v7_core::colors::KEYS.contains(&key) {
            return self.colors.set(key, value).then_some(()).ok_or(());
        }
        if v7_core::interaction::KEYS.contains(&key) {
            return if self.interaction.set(key, value) {
                Ok(())
            } else {
                Err(())
            };
        }
        match (key, value) {
            ("v7-legacy-default-colors", "" | "true") => self.legacy_default_colors = true,
            ("v7-legacy-default-colors", "false") => self.legacy_default_colors = false,
            ("v7-conpty", "auto" | "") => self.conpty = "auto",
            ("v7-conpty", "bundled") => self.conpty = "bundled",
            ("v7-conpty", "system") => self.conpty = "system",
            ("v7-bidi", "implicit" | "") => self.implicit = crate::render::IMPLICIT_BIDI,
            ("v7-bidi", "off") => self.implicit = false,
            ("v7-bidi-base", "auto" | "") => self.base = BaseSetting::Auto,
            ("v7-bidi-base", "ltr") => self.base = BaseSetting::Ltr,
            ("v7-bidi-base", "rtl") => self.base = BaseSetting::Rtl,
            ("v7-bidi" | "v7-bidi-base" | "v7-conpty" | "v7-legacy-default-colors", _) => {
                return Err(());
            }
            _ => {}
        }
        Ok(())
    }
}

fn report(config: &v7_core::config::Config, arguments: &[String]) -> Result<(), ()> {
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
    Ok(())
}
