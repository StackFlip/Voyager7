//! Small bounded display configuration, loaded before entering the render loop.
use alloc::string::String;
use v7_text::bidi::BaseSetting;

pub struct Settings {
    pub implicit: bool,
    pub base: BaseSetting,
}
impl Settings {
    pub fn load(arguments: &[String]) -> Result<Self, ()> {
        let mut settings = Self {
            implicit: crate::render::IMPLICIT_BIDI,
            base: BaseSetting::Auto,
        };
        if let Some(i) = arguments.iter().position(|a| a == "--config") {
            let path = arguments.get(i + 1).ok_or(())?;
            let bytes = crate::platform::read_file(path).map_err(|_| ())?;
            if bytes.len() > 65536 {
                return Err(());
            }
            for line in core::str::from_utf8(&bytes).map_err(|_| ())?.lines() {
                if line.len() > 1024 {
                    return Err(());
                }
                let line = line.split('#').next().unwrap_or("").trim();
                if line.is_empty() {
                    continue;
                }
                let (key, value) = line.split_once('=').ok_or(())?;
                settings.set(key.trim(), value.trim())?;
            }
        }
        let mut args = arguments.iter();
        while let Some(arg) = args.next() {
            if arg == "--bidi" || arg == "--bidi-base" {
                settings.set(arg.strip_prefix("--").ok_or(())?, args.next().ok_or(())?)?;
            }
        }
        if arguments.iter().any(|a| a == "--no-bidi") {
            settings.implicit = false;
        }
        Ok(settings)
    }
    fn set(&mut self, key: &str, value: &str) -> Result<(), ()> {
        match (key, value) {
            ("bidi", "implicit") => self.implicit = true,
            ("bidi", "off") => self.implicit = false,
            ("bidi-base", "auto") => self.base = BaseSetting::Auto,
            ("bidi-base", "ltr") => self.base = BaseSetting::Ltr,
            ("bidi-base", "rtl") => self.base = BaseSetting::Rtl,
            _ => return Err(()),
        }
        Ok(())
    }
}
