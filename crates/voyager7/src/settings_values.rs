use alloc::string::String;
use core::fmt::Write;
use v7_text::bidi::BaseSetting;
#[allow(clippy::struct_excessive_bools)] // Independent user configuration switches.
#[derive(Debug, Clone)]
pub struct Settings {
    pub integration: v7_core::shell_integration::Integration,
    pub tab_inherit: bool,
    pub window_inherit: bool,
    /// `window-inherit-font-size`: new tabs and windows copy the focused tab's size.
    pub font_inherit: bool,
    pub class: String,
    pub title: Option<String>,
    pub quit_last: bool,
    pub tab_animations: bool,
    /// `v7-taskbar-tabs`: one taskbar thumbnail per tab.
    pub taskbar_tabs: bool,
    pub tab_bar: &'static str,
    /// `window-theme`: light or dark for Voyager7's own windows.
    pub window_theme: v7_core::window_theme::WindowTheme,
    pub bindings: v7_core::bindings::Bindings,
    pub font: v7_core::font_config::FontConfig,
    pub diagnostics: String,
    pub colors: v7_core::colors::Colors,
    pub interaction: v7_core::interaction::Interaction,
    pub notifications: v7_core::notifications::Notifications,
    /// Command-finish notifications and the bell.
    pub command_finish: v7_core::command_finish::CommandFinish,
    /// Split dimming, divider, focus-follows-mouse and inheritance.
    pub splits: v7_core::splits::Splits,
    pub implicit: bool,
    pub legacy_default_colors: bool,
    /// `v7-default-terminal-exclude`: programs the default-terminal hook
    /// leaves in their console window (ADR 0015).
    pub default_terminal_exclude: String,
    pub win7_vt: bool,
    pub conpty: &'static str,
    pub base: BaseSetting,
    /// The profile keys and Ghostty's `command` (ADR 0013).
    pub profile_config: v7_core::profiles::ProfileConfig,
    /// Detected and configured profiles, merged on first use
    /// (`Settings::profiles`): detection stays off the startup path.
    pub profiles: core::cell::OnceCell<v7_core::profiles::Profiles>,
    /// The folder of profile files (`profiles\NAME.ghostty`).
    pub profiles_dir: String,
    /// Ghostty's `theme` (ADR 0016).
    pub theme: Option<v7_core::themes::Theme>,
    /// The main configuration's colour entries in order, `theme` excluded:
    /// what a profile's colours start from.
    pub appearance: alloc::vec::Vec<(String, String)>,
    /// The main configuration sets `theme` or a colour key, so no profile
    /// gets a built-in default theme.
    pub colors_configured: bool,
    /// The user's themes folder (Ghostty's `$XDG_CONFIG_HOME/ghostty/themes`).
    pub themes_dir: String,
    /// Windows' app mode was dark when this was loaded: the side of a
    /// light/dark `theme` in use.
    pub dark: bool,
    /// Why the theme could not be loaded, shown when the window opens.
    pub theme_problems: String,
    /// The built-in themes, unpacked on first use.
    pub themes: core::cell::OnceCell<Option<v7_core::themes::Collection>>,
    /// `image-storage-limit`: kitty image bytes per screen; 0 turns images off.
    pub image_storage_limit: u64,
    /// `scrollback-limit-bytes` (and its old name) and `scrollback-limit-lines`.
    pub scrollback: v7_core::scrollback::Scrollback,
    /// `cursor-style`, `cursor-style-blink`.
    pub cursor: v7_core::cursor_config::CursorConfig,
    /// Ghostty's `env`: variables for the commands surfaces start.
    pub env: v7_core::env::Env,
    /// `title-report`, `cursor-opacity`, `term` and the other smaller keys.
    pub terminal: v7_core::terminal_options::TerminalOptions,
    /// Padding, initial size and position, decorations, opacity, close
    /// confirmation and saved window state (`v7_core::window_config`).
    pub window: v7_core::window_config::WindowConfig,
    /// Ghostty's `scrollbar`.
    pub scrollbar: v7_core::scrollbar::Mode,
    /// The `quick-terminal-*` keys (ADR 0021).
    pub quick_terminal: v7_core::quick_terminal::QuickTerminal,
}
const INHERIT_KEYS: &[&str] = &[
    "tab-inherit-working-directory",
    "window-inherit-working-directory",
    "window-inherit-font-size",
];
impl Settings {
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn from_config(config: v7_core::config::Config) -> Result<Self, String> {
        Self::from_themed(None, config)
    }
    /// Every key Voyager7 applies.
    fn implemented() -> alloc::vec::Vec<&'static str> {
        let mut implemented = alloc::vec::Vec::from(v7_core::config::EXTENSION_KEYS);
        implemented.extend_from_slice(v7_core::interaction::KEYS);
        implemented.extend_from_slice(&v7_core::notifications::KEYS);
        implemented.extend_from_slice(&v7_core::command_finish::KEYS);
        implemented.extend_from_slice(&v7_core::splits::KEYS);
        implemented.extend_from_slice(v7_core::colors::KEYS);
        implemented.extend_from_slice(v7_core::font_config::KEYS);
        implemented.extend_from_slice(INHERIT_KEYS);
        implemented.extend_from_slice(&v7_core::profiles::KEYS);
        implemented.extend_from_slice(&v7_core::scrollback::KEYS);
        implemented.extend_from_slice(&v7_core::cursor_config::KEYS);
        implemented.push(v7_core::env::KEY);
        implemented.extend_from_slice(&v7_core::terminal_options::KEYS);
        implemented.extend_from_slice(&v7_core::window_config::KEYS);
        implemented.extend_from_slice(&v7_core::quick_terminal::KEYS);
        implemented.extend_from_slice(&[
            "shell-integration",
            "shell-integration-features",
            "keybind",
            "window-show-tab-bar",
            v7_core::window_theme::KEY,
            "class",
            "title",
            "quit-after-last-window-closed",
            v7_core::themes::KEY,
            "image-storage-limit",
            v7_core::scrollbar::KEY,
        ]);
        implemented
    }
    /// The configuration over its theme's entries: every key the
    /// configuration sets wins over the theme, wherever it is (Ghostty).
    pub fn from_themed(
        theme: Option<&v7_core::config::Config>,
        mut config: v7_core::config::Config,
    ) -> Result<Self, String> {
        config.classify(&Self::implemented());
        let mut settings = Self::defaults();
        if let Some(theme) = theme {
            settings.apply_theme(theme);
        }
        let mut errors = config
            .diagnostics
            .iter()
            .filter(|d| !d.contains("not supported yet") && !d.contains("unknown key"))
            .cloned()
            .collect::<alloc::vec::Vec<_>>();
        for (index, (key, value)) in config.entries.iter().enumerate() {
            // A path is relative to the file it is in (Ghostty's `Path`).
            let resolved;
            let value = if key == "bell-audio-path" {
                resolved = config.path_value(index, value);
                &resolved
            } else {
                value
            };
            settings.note_appearance(key, value);
            if settings.set(key, value).is_err() {
                if key == "keybind"
                    && value.rsplit_once('=').is_some_and(|(_, a)| {
                        v7_core::bindings::Action::parse(a).is_none() && a != "unbind"
                    })
                {
                    writeln!(settings.diagnostics, "{key}: unsupported action: {value}")
                        .map_err(|_| String::from("diagnostic failed"))?;
                } else {
                    let mut error = v7_core::settings_editor::invalid(key, value);
                    if let Some(location) = config.location(index) {
                        error.push('\t');
                        error.push_str(&location);
                    }
                    errors.push(error);
                }
            }
        }
        for diagnostic in &settings.profile_config.misplaced {
            settings.diagnostics.push_str(diagnostic);
            settings.diagnostics.push('\n');
        }
        for diagnostic in &config.diagnostics {
            settings.diagnostics.push_str(diagnostic);
            settings.diagnostics.push('\n');
        }
        if !errors.is_empty() {
            return Err(errors.join("\n"));
        }
        // Different light and dark themes make `auto` follow Windows (Ghostty).
        if settings
            .theme
            .as_ref()
            .is_some_and(v7_core::themes::Theme::conditional)
            && settings.window_theme == v7_core::window_theme::WindowTheme::Auto
        {
            settings.window_theme = v7_core::window_theme::WindowTheme::System;
        }
        Ok(settings)
    }
    /// A theme file's entries, before the configuration's. Problems are
    /// reported, never fatal (Ghostty).
    fn apply_theme(&mut self, theme: &v7_core::config::Config) {
        for (index, (key, value)) in theme.entries.iter().enumerate() {
            if self.set(key, value).is_err() {
                let mut problem = v7_core::settings_editor::invalid(key, value);
                if let Some(location) = theme.location(index) {
                    problem.push('\t');
                    problem.push_str(&location);
                }
                self.theme_problems.push_str(&problem);
                self.theme_problems.push('\n');
            }
        }
    }
    /// Keep the main configuration's colour entries for profiles (ADR 0016).
    fn note_appearance(&mut self, key: &str, value: &str) {
        if v7_core::profiles::appearance_key(key)
            || v7_core::profiles::APPEARANCE_PENDING.contains(&key)
        {
            self.colors_configured = true;
        }
        if v7_core::colors::KEYS.contains(&key) {
            self.appearance.push((key.into(), value.into()));
        }
    }

    pub fn defaults() -> Self {
        Self {
            integration: v7_core::shell_integration::Integration::default(),
            tab_inherit: true,
            window_inherit: true,
            font_inherit: true,
            class: String::from("Voyager7"),
            title: None,
            quit_last: true,
            tab_animations: true,
            taskbar_tabs: true,
            tab_bar: "always",
            window_theme: v7_core::window_theme::WindowTheme::Auto,
            bindings: v7_core::bindings::Bindings::default(),
            font: v7_core::font_config::FontConfig::default(),
            diagnostics: String::new(),
            colors: v7_core::colors::Colors::default(),
            interaction: v7_core::interaction::Interaction::default(),
            notifications: v7_core::notifications::Notifications::default(),
            command_finish: v7_core::command_finish::CommandFinish::default(),
            splits: v7_core::splits::Splits::default(),
            implicit: true,
            base: BaseSetting::Auto,
            conpty: "auto",
            legacy_default_colors: true,
            default_terminal_exclude: String::new(),
            win7_vt: true,
            profile_config: v7_core::profiles::ProfileConfig::default(),
            profiles: core::cell::OnceCell::new(),
            profiles_dir: String::new(),
            theme: None,
            appearance: alloc::vec::Vec::new(),
            colors_configured: false,
            themes_dir: String::new(),
            dark: false,
            theme_problems: String::new(),
            themes: core::cell::OnceCell::new(),
            image_storage_limit: v7_vt::graphics::STORAGE_LIMIT,
            scrollback: v7_core::scrollback::Scrollback::default(),
            cursor: v7_core::cursor_config::CursorConfig::default(),
            env: v7_core::env::Env::default(),
            terminal: v7_core::terminal_options::TerminalOptions::default(),
            window: v7_core::window_config::WindowConfig::default(),
            scrollbar: v7_core::scrollbar::Mode::System,
            quick_terminal: v7_core::quick_terminal::QuickTerminal::default(),
        }
    }
    fn inherit(&mut self, key: &str, value: &str) -> Result<(), ()> {
        let enabled = match value {
            "" | "true" => true,
            "false" => false,
            _ => return Err(()),
        };
        if key == "window-inherit-font-size" {
            self.font_inherit = enabled;
        } else if key.starts_with("tab-") {
            self.tab_inherit = enabled;
        } else {
            self.window_inherit = enabled;
        }
        Ok(())
    }
    /// Keys owned by a v7-core settings group; None for any other key.
    fn section(&mut self, key: &str, value: &str) -> Option<bool> {
        if v7_core::font_config::KEYS.contains(&key)
            || v7_core::font_config::NOSTALGIA_KEYS.contains(&key)
        {
            Some(self.font.set(key, value))
        } else if v7_core::colors::KEYS.contains(&key) {
            Some(self.colors.set(key, value))
        } else if v7_core::interaction::KEYS.contains(&key) {
            Some(self.interaction.set(key, value))
        } else if v7_core::notifications::KEYS.contains(&key) {
            Some(self.notifications.set(key, value))
        } else if v7_core::splits::KEYS.contains(&key) {
            Some(self.splits.set(key, value))
        } else if v7_core::command_finish::KEYS.contains(&key) {
            Some(self.command_finish.set(key, value))
        } else if v7_core::profiles::KEYS.contains(&key) {
            Some(self.profile_config.set(key, value))
        } else if v7_core::scrollback::KEYS.contains(&key) {
            Some(self.scrollback.set(key, value))
        } else if v7_core::cursor_config::KEYS.contains(&key) {
            Some(self.cursor.set(key, value))
        } else if key == v7_core::env::KEY {
            Some(self.env.set(value))
        } else if v7_core::terminal_options::KEYS.contains(&key) {
            Some(self.terminal.set(key, value))
        } else if v7_core::window_config::KEYS.contains(&key) {
            Some(self.window.set(key, value))
        } else if key == v7_core::scrollbar::KEY {
            let mode = v7_core::scrollbar::Mode::parse(value);
            self.scrollbar = mode.unwrap_or(self.scrollbar);
            Some(mode.is_some())
        } else if v7_core::quick_terminal::KEYS.contains(&key) {
            Some(self.quick_terminal.set(key, value))
        } else if key == "image-storage-limit" {
            let limit = storage_limit(value);
            self.image_storage_limit = limit.unwrap_or(self.image_storage_limit);
            Some(limit.is_ok())
        } else {
            None
        }
    }
    fn set(&mut self, key: &str, value: &str) -> Result<(), ()> {
        if key.starts_with("shell-integration") {
            return self.integration.set(key, value).then_some(()).ok_or(());
        }
        if INHERIT_KEYS.contains(&key) {
            return self.inherit(key, value);
        }
        if key == "keybind" {
            return self.bindings.set(value).then_some(()).ok_or(());
        }
        if let Some(applied) = self.section(key, value) {
            return applied.then_some(()).ok_or(());
        }
        match (key, value) {
            ("title", value) => self.title = (!value.is_empty()).then(|| value.into()),
            (v7_core::themes::KEY, value) => {
                self.theme = v7_core::themes::Theme::parse(value).map_err(|_| ())?;
            }
            ("v7-tab-animations", "true" | "") => self.tab_animations = true,
            ("v7-tab-animations", "false") => self.tab_animations = false,
            (v7_core::window_theme::KEY, value) => {
                self.window_theme = v7_core::window_theme::WindowTheme::parse(value).ok_or(())?;
            }
            (v7_core::taskbar_tabs::KEY, value) => {
                self.taskbar_tabs = v7_core::taskbar_tabs::parse(value).ok_or(())?;
            }
            ("class", value) if value.len() <= 96 && !value.contains('\0') => {
                self.class = if value.is_empty() {
                    "Voyager7".into()
                } else {
                    value.into()
                }
            }
            ("quit-after-last-window-closed", "true" | "") => self.quit_last = true,
            ("quit-after-last-window-closed", "false") => self.quit_last = false,
            ("window-show-tab-bar", "auto") => self.tab_bar = "auto",
            ("window-show-tab-bar", "always" | "") => self.tab_bar = "always",
            ("window-show-tab-bar", "never") => self.tab_bar = "never",
            ("v7-legacy-default-colors", "" | "true") => self.legacy_default_colors = true,
            ("v7-default-terminal-exclude", value) => {
                self.default_terminal_exclude = String::from(value);
            }
            ("v7-legacy-default-colors", "false") => self.legacy_default_colors = false,
            ("v7-win7-vt", "" | "true") => self.win7_vt = true,
            ("v7-win7-vt", "false") => self.win7_vt = false,
            ("v7-conpty", "auto" | "") => self.conpty = "auto",
            ("v7-conpty", "bundled") => self.conpty = "bundled",
            ("v7-conpty", "scraper") => self.conpty = "scraper",
            ("v7-conpty", "system") => self.conpty = "system",
            ("v7-bidi", "implicit" | "") => self.implicit = true,
            ("v7-bidi", "off") => self.implicit = false,
            ("v7-bidi-base", "auto" | "") => self.base = BaseSetting::Auto,
            ("v7-bidi-base", "ltr") => self.base = BaseSetting::Ltr,
            ("v7-bidi-base", "rtl") => self.base = BaseSetting::Rtl,
            (
                "class"
                | "quit-after-last-window-closed"
                | "window-show-tab-bar"
                | "v7-tab-animations"
                | "v7-bidi"
                | "v7-bidi-base"
                | "v7-conpty"
                | "v7-legacy-default-colors"
                | "v7-win7-vt",
                _,
            ) => {
                return Err(());
            }
            _ => {}
        }
        Ok(())
    }
}

/// Ghostty's `image-storage-limit`: a u32 byte count; empty is the default.
fn storage_limit(value: &str) -> Result<u64, ()> {
    if value.is_empty() {
        return Ok(v7_vt::graphics::STORAGE_LIMIT);
    }
    value.parse::<u32>().map(u64::from).map_err(|_| ())
}
